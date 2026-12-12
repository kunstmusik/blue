/**
 * Render to Disk — main-process service.
 *
 * Generates a disk-profile CSD from the canonical project, combines
 * Program Disk Render settings with project-owned ProjectProperties,
 * executes Csound in Blue Engine, and verifies the output.
 */
import * as fs from 'fs';
import * as path from 'path';

import {
  BlueData,
  collectAudibleScoreAudioExcerpts,
  type AudioLayoutManifest,
  type JavaRuntimeClientContract,
  type JavaScriptSession,
} from '@blue/data';

import type {
  DiskRenderSettingsSnapshot,
  GeneralSettingsSnapshot,
} from '../shared/program-settings';
import type {
  RenderOperationResult,
  RenderOperationStatus,
  DiskRenderAction,
} from '../shared/render-freeze-contract';
import type { AudioLayoutDiagnostic } from '../shared/audio-layout';
import { planDiskCommand } from './disk-render-command';
import { writeTempCsdSnapshot, cleanupTempCsdSnapshots } from './render-command';
import { canonicalAudioFileIdentity } from './audio-file-identity';
import { joinPosixAudioPath } from './audio-path';
import {
  audioLayoutDiagnosticFromError,
  preflightBlueEngineScoreAudioLayout,
} from './audio-layout-preflight';
import { prepareProjectTuningDependencies } from './tuning-scale-dependencies';

// ─── Types ───

export interface RenderToDiskContext {
  data: BlueData;
  projectDirectory: string;
  diskRender: DiskRenderSettingsSnapshot;
  general: Pick<GeneralSettingsSnapshot, 'messageColorsEnabled'>;
  /** Resolved output path (already selected via dialog or project fileName). */
  outputFile: string | null;
  /** True after the operation has been cancelled by its main-process owner. */
  isCancelled?: () => boolean;
  javaScriptSession?: JavaScriptSession;
  javaRuntimeClient?: JavaRuntimeClientContract | null;
}

export type RenderStatusCallback = (status: RenderOperationStatus) => void;

export type RenderBeforeLaunchCheck = () =>
  | { readonly ok: true }
  | { readonly ok: false; readonly code: string; readonly message: string };

export interface ConfinedCsoundRunRequest {
  readonly rootPath: string;
  readonly rootDev: string;
  readonly rootIno: string;
  readonly outputFilename: string;
  readonly csdText: string;
  readonly args: string[];
  readonly totalDuration?: number;
  readonly beforeLaunch: RenderBeforeLaunchCheck;
  readonly beforePublish: RenderBeforeLaunchCheck;
}

export interface RenderExecutionSeam {
  runCsound(
    args: string[],
    cwd: string,
    onProgress?: (progress: number) => void,
    totalDuration?: number,
  ): Promise<{ exitCode: number; stderr: string; stdout?: string }>;
  runConfinedCsound?(request: ConfinedCsoundRunRequest): Promise<{
    exitCode: number;
    stderr: string;
    stdout?: string;
    cancelled?: boolean;
    errorCode?: string | null;
    message?: string;
  }>;
}

// ─── Service ───

/**
 * Execute a Render-to-Disk operation.
 *
 * Steps:
 *   1. Generate disk CSD from the canonical project
 *   2. Plan the command from three-layer settings
 *   3. Run Csound in the Blue Engine subprocess
 *   4. Verify output file exists
 *   5. Return verified output path
 *
 * Does NOT mutate project content. Cancellation is handled by the caller
 * through the execution seam.
 */
export async function executeRenderToDisk(
  context: RenderToDiskContext,
  action: DiskRenderAction,
  operationId: string,
  statusCallback: RenderStatusCallback,
  executionSeam: RenderExecutionSeam,
): Promise<RenderOperationResult> {
  const {
    data,
    projectDirectory,
    diskRender,
    general,
    outputFile,
    isCancelled,
    javaScriptSession,
    javaRuntimeClient,
  } = context;

  const reportFailure = (
    message: string,
    layoutDiagnostic: AudioLayoutDiagnostic | null = null,
    error = message,
  ): RenderOperationResult => {
    statusCallback({
      operationId,
      kind: 'diskRender',
      phase: 'failed',
      message,
      progress: null,
      outputPath: null,
      error,
      layoutDiagnostic,
    });
    return { ok: false, operationId, cancelled: false, outputPath: null, error };
  };

  const reportCancelled = (): RenderOperationResult => {
    statusCallback({
      operationId,
      kind: 'diskRender',
      phase: 'cancelled',
      message: 'Render cancelled.',
      progress: null,
      outputPath: null,
      error: null,
    });
    return { ok: false, operationId, cancelled: true, outputPath: null, error: null };
  };

  statusCallback({
    operationId,
    kind: 'diskRender',
    phase: 'preparing',
    message: 'Generating disk CSD...',
    progress: 0,
    outputPath: outputFile,
    error: null,
  });

  const props = data.getProjectProperties();
  const messageColorsEnabled = general.messageColorsEnabled;

  let plan;
  try {
    plan = planDiskCommand({
      diskRender,
      props,
      outputFile,
      messageColorsEnabled,
    });
  } catch (err) {
    return reportFailure(err instanceof Error ? err.message : String(err));
  }

  const verifyPath = absoluteOutputPath(projectDirectory, plan.outputPath!);

  if (isCancelled?.()) return reportCancelled();

  const preflightResult = preflightBlueEngineScoreAudioLayout(data, {
    isDiskRender: true,
    projectDirectory,
  });

  if (!preflightResult.success) {
    const firstDiag = preflightResult.diagnostics[0] ?? null;
    return reportFailure(firstDiag?.message ?? 'Audio layout preflight failed', firstDiag);
  }

  let csdText: string;
  try {
    csdText = await generateDiskCsd(
      data,
      javaScriptSession,
      javaRuntimeClient,
      preflightResult.manifest,
    );
  } catch (err) {
    const error = err instanceof Error ? err.message : String(err);
    return reportFailure(
      `CSD generation failed: ${error}`,
      audioLayoutDiagnosticFromError(err),
      error,
    );
  }

  const excerpts = collectAudibleScoreAudioExcerpts(data, true);
  const sourcePaths = excerpts.flatMap((clip) => {
    const source = preflightResult.manifest?.playbackPaths?.get(clip.getAudioFile());
    return source ? [source] : [];
  });
  const overwritesSource = (destination: string) => {
    const outputIdentity = canonicalAudioFileIdentity(destination);
    return sourcePaths.some((source) => canonicalAudioFileIdentity(source) === outputIdentity);
  };
  const protectedRecording =
    'Choose a render destination other than the original AudioClip recording.';
  if (overwritesSource(verifyPath)) return reportFailure(protectedRecording);
  const csdPath = await writeTempCsdSnapshot(csdText, projectDirectory);
  if (!csdPath) return reportFailure('Failed to write temporary CSD file.');

  statusCallback({
    operationId,
    kind: 'diskRender',
    phase: 'rendering',
    message: `Rendering to ${path.basename(verifyPath)}...`,
    progress: null,
    outputPath: verifyPath,
    error: null,
  });

  let staging: string | undefined;
  let publishPath = verifyPath;
  let renderPath = verifyPath;
  const args = [...plan.args];

  const totalDuration = estimateTotalScoreDuration(csdText);

  try {
    if (excerpts.length) {
      // Keep the previous output through Csound initialization failure, cancellation and media races.
      // Resolve the parent before joining names. A lexical join can collapse a
      // symlink followed by ".." and stage the file on a different filesystem.
      const parent = await fs.promises.realpath(path.dirname(verifyPath));
      publishPath = path.join(parent, path.basename(verifyPath));
      if (overwritesSource(publishPath)) return reportFailure(protectedRecording);
      staging = await fs.promises.mkdtemp(path.join(parent, '.blue-render-'));
      renderPath = path.join(staging, path.basename(verifyPath));
      let output = args.length - 1;
      while (
        output >= 0 &&
        !(
          (args[output] === '-o' && args[output + 1] === plan.outputPath) ||
          args[output] === '-o' + plan.outputPath
        )
      )
        output--;
      if (output >= 0) {
        if (args[output] === '-o') args[output + 1] = renderPath;
        else args[output] = '-o' + renderPath;
      } else {
        const fallback = args.lastIndexOf(plan.outputPath!);
        if (fallback >= 0) args.splice(fallback, 1, '-o', renderPath);
        else args.push('-o', renderPath);
      }
    }
    const result = await executionSeam.runCsound(
      [...args, csdPath],
      projectDirectory,
      (progress) => {
        statusCallback({
          operationId,
          kind: 'diskRender',
          phase: 'rendering',
          message: `Rendering to ${path.basename(verifyPath)}...`,
          progress,
          outputPath: verifyPath,
          error: null,
        });
      },
      totalDuration,
    );
    if (isCancelled?.()) return reportCancelled();
    if (result.exitCode !== 0)
      return reportFailure(`Csound exited with code ${result.exitCode}. ${result.stderr}`);
    if (!fs.existsSync(renderPath))
      return reportFailure(`Render completed but output file not found: ${verifyPath}`);
    if (staging) {
      if (overwritesSource(publishPath)) return reportFailure(protectedRecording);
      await fs.promises.rename(renderPath, publishPath);
    }
  } catch (err) {
    return reportFailure(
      `${staging ? 'Could not complete Csound render' : 'Could not start Csound'}: ${err instanceof Error ? err.message : String(err)}`,
    );
  } finally {
    await cleanupTempCsdSnapshots();
    if (staging) await fs.promises.rm(staging, { recursive: true, force: true }).catch(() => {});
  }

  statusCallback({
    operationId,
    kind: 'diskRender',
    phase: 'completed',
    message: 'Render complete.',
    progress: 100,
    outputPath: verifyPath,
    error: null,
  });

  return {
    ok: true,
    operationId,
    cancelled: false,
    outputPath: verifyPath,
    error: null,
  };
}

export async function generateDiskCsd(
  data: Pick<BlueData, 'toDiskCSD' | 'toDiskCSDAsync'>,
  javaScriptSession?: JavaScriptSession,
  javaRuntimeClient?: JavaRuntimeClientContract | null,
  layoutManifest?: AudioLayoutManifest | null,
): Promise<string> {
  const compileData = data instanceof BlueData ? prepareProjectTuningDependencies(data) : data;
  return javaRuntimeClient
    ? compileData.toDiskCSDAsync(javaScriptSession, javaRuntimeClient, layoutManifest)
    : compileData.toDiskCSD(javaScriptSession, layoutManifest);
}

// ─── Output Path Resolution ───

/**
 * Resolve the output file path for Render to Disk.
 *
 * Uses the project's `fileName` when configured and `askOnRender` is false.
 * Returns null when the caller should show a dialog (askOnRender or empty fileName).
 */
export function resolveOutputFilePath(data: BlueData, projectDirectory: string): string | null {
  const props = data.getProjectProperties();

  if (props.askOnRender || !props.fileName || props.fileName.trim().length === 0) {
    return null;
  }

  return absoluteOutputPath(projectDirectory, props.fileName);
}

function absoluteOutputPath(projectDirectory: string, filename: string): string {
  if (path.isAbsolute(filename)) return filename;
  if (process.platform === 'win32') return path.resolve(projectDirectory, filename);
  const directory = path.isAbsolute(projectDirectory)
    ? projectDirectory
    : joinPosixAudioPath(process.cwd(), projectDirectory);
  return joinPosixAudioPath(directory, filename);
}

/** Unsaved projects render from the app temp directory; only freezing requires a saved project. */
export function resolveRenderWorkingDirectory(
  currentFilePath: string | null,
  tempDirectory: string,
): string {
  return currentFilePath ? path.dirname(currentFilePath) : tempDirectory;
}

/**
 * Estimate the total score duration (in seconds) from generated CSD text.
 *
 * Scans `<CsScore>` `i` statements for the maximum `p2 + p3` (start + duration).
 * Used to compute determinate progress from Csound's `B` line `TT` values.
 * Returns 0 when the score is empty or unparseable.
 */
export function estimateTotalScoreDuration(csdText: string): number {
  const scoreMatch = csdText.match(/<CsScore>\s*([\s\S]*?)<\/CsScore>/);
  if (!scoreMatch) return 0;

  let maxEndTime = 0;

  for (const line of scoreMatch[1]!.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith(';') || trimmed.startsWith('i') === false) continue;

    const fields = trimmed.split(/\s+/);
    if (fields.length < 3) continue;

    const start = Number(fields[1]);
    const duration = Number(fields[2]);
    if (Number.isFinite(start) && Number.isFinite(duration)) {
      maxEndTime = Math.max(maxEndTime, start + duration);
    }
  }

  return maxEndTime;
}

/**
 * Parse a Csound "B" progress line and compute a percentage.
 *
 * Csound emits lines like:
 *   B  0.000 ..  5.000 T  5.000 TT  5.000 M:  ...
 *
 * where `TT` is the cumulative total time across all score sections.
 * Returns `null` when the line is not a B-line or progress can't be computed.
 */
export function parseCsoundProgressLine(line: string, totalDuration: number): number | null {
  const match = line.match(/B\s+[\d.]+\s+\.\.\s*[\d.]+\s+T\s*([\d.]+)\s+TT\s*([\d.]+)/);
  if (!match) return null;

  const cumulativeTime = Number(match[2]);
  if (!Number.isFinite(cumulativeTime)) return null;

  if (totalDuration > 0) {
    return Math.max(0, Math.min(100, (cumulativeTime / totalDuration) * 100));
  }

  const sectionTime = Number(match[1]);
  if (Number.isFinite(sectionTime) && sectionTime > 0 && cumulativeTime > 0) {
    return 100;
  }

  return null;
}
