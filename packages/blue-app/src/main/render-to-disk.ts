/**
 * Render to Disk — main-process service.
 *
 * Generates a disk-profile CSD from the canonical project, combines
 * Program Disk Render settings with project-owned ProjectProperties,
 * executes Csound in Blue Engine, and verifies the output.
 */
import fs from 'node:fs';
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
import { writeTempCsdSnapshot, cleanupTempCsdSnapshot } from './render-command';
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
  /** The coordinator stops accepting cancellation when publication starts. */
  beginPublication?: () => void;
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
  ): Promise<{ exitCode: number; stderr: string; stdout?: string; cancelled?: boolean }>;
  runConfinedCsound?(request: ConfinedCsoundRunRequest): Promise<{
    exitCode: number;
    stderr: string;
    stdout?: string;
    cancelled?: boolean;
    errorCode?: string | null;
    message?: string;
  }>;
}

// Resolve the parent before joining names. A lexical join can collapse a
// symlink followed by ".." and stage the file on a different filesystem.
function renderDestination(requested: string) {
  // basename silently drops a trailing separator, which could turn a malformed
  // project output directory into permission to overwrite a file.
  if (requested.endsWith(path.sep) || requested.endsWith('/'))
    throw new Error('Choose an output filename, not a directory.');
  const directory = fs.realpathSync.native(path.dirname(requested));
  const parent = fs.statSync(directory, { bigint: true });
  const filename = path.join(directory, path.basename(requested));
  const file = fs.lstatSync(filename, { bigint: true, throwIfNoEntry: false });
  if (file) {
    if (!file.isFile()) throw new Error('Choose a regular output file, not a link or directory.');
  }
  return { directory, parent, filename, file };
}

function sameEntry(before: fs.BigIntStats, after: fs.BigIntStats) {
  return before.dev === after.dev && before.ino === after.ino;
}

function verifyDestination(requested: string, original: ReturnType<typeof renderDestination>) {
  const current = renderDestination(requested);
  const before = original.file;
  const after = current.file;
  if (
    original.filename !== current.filename ||
    !sameEntry(original.parent, current.parent) ||
    (before && after
      ? !sameEntry(before, after) ||
        before.size !== after.size ||
        before.mtimeNs !== after.mtimeNs ||
        before.ctimeNs !== after.ctimeNs
      : before !== after)
  ) {
    throw new Error('The render destination changed. Choose the output file again.');
  }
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

  // Bind the user-selected name before asynchronous generation. Complete
  // overrides own their command and keep their existing output semantics.
  let destination;
  try {
    if (plan.mode === 'normal') {
      destination = renderDestination(verifyPath);
      if (destination.file) await fs.promises.access(destination.filename, fs.constants.W_OK);
    }
  } catch (err) {
    return reportFailure(err instanceof Error ? err.message : String(err));
  }
  if (isCancelled?.()) return reportCancelled();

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
  let stagingIdentity: fs.BigIntStats | undefined;
  let stagedFile: fs.BigIntStats | undefined;
  let failureContext = 'Could not prepare Csound render';
  let publishPath = verifyPath;
  let renderPath = verifyPath;
  const args = [...plan.args];

  const totalDuration = estimateTotalScoreDuration(csdText);

  try {
    if (destination || excerpts.length) {
      const parent =
        destination?.directory ?? (await fs.promises.realpath(path.dirname(verifyPath)));
      publishPath = path.join(parent, path.basename(verifyPath));
      if (overwritesSource(publishPath)) return reportFailure(protectedRecording);
      staging = await fs.promises.mkdtemp(path.join(parent, '.blue-render-'));
      stagingIdentity = await fs.promises.lstat(staging, { bigint: true });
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
    if (isCancelled?.()) return reportCancelled();
    failureContext = 'Could not start Csound';
    let result;
    try {
      result = await executionSeam.runCsound(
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
    } finally {
      // Capture what this worker left, including partial output on failure.
      if (staging) stagedFile = fs.lstatSync(renderPath, { bigint: true, throwIfNoEntry: false });
    }
    failureContext = 'Could not complete Csound render';
    if (result.cancelled || isCancelled?.()) return reportCancelled();
    if (result.exitCode !== 0)
      return reportFailure(`Csound exited with code ${result.exitCode}. ${result.stderr}`);
    if (!fs.existsSync(renderPath))
      return reportFailure(`Render completed but output file not found: ${verifyPath}`);
    if (staging && stagingIdentity) {
      if (destination?.file) {
        try {
          await fs.promises.access(publishPath, fs.constants.W_OK);
        } catch (error) {
          if ((error as NodeJS.ErrnoException).code === 'ENOENT')
            throw new Error('The render destination changed. Choose the output file again.');
          throw error;
        }
      }
      // Keep the final metadata checks and publication in one event-loop turn.
      // An external writer can still race the OS checks and replacement rename.
      if (destination) verifyDestination(verifyPath, destination);
      if (overwritesSource(publishPath)) return reportFailure(protectedRecording);
      const staged = fs.lstatSync(renderPath, { bigint: true });
      if (
        !sameEntry(stagingIdentity, fs.lstatSync(staging, { bigint: true })) ||
        !stagedFile ||
        !sameEntry(stagedFile, staged) ||
        stagedFile.size !== staged.size ||
        stagedFile.mtimeNs !== staged.mtimeNs ||
        stagedFile.ctimeNs !== staged.ctimeNs ||
        !staged.isFile() ||
        staged.nlink !== 1n ||
        staged.size === 0n
      )
        return reportFailure('Csound did not produce a valid staged output file.');
      if (destination?.file && process.platform !== 'win32') {
        // Replacing a private output must not make its contents world-readable.
        fs.chmodSync(renderPath, Number(destination.file.mode & 0o777n));
      }
      if (isCancelled?.()) return reportCancelled();
      context.beginPublication?.();
      // Never overwrite a file created after a new destination was chosen.
      if (destination && !destination.file) {
        try {
          fs.linkSync(renderPath, publishPath);
        } catch (error) {
          if ((error as NodeJS.ErrnoException).code === 'EEXIST')
            throw new Error('The render destination changed. Choose the output file again.');
          throw new Error(
            'Cannot safely publish new audio. Choose a writable folder on a filesystem supporting hard links. ' +
              String(error),
          );
        }
      } else {
        fs.renameSync(renderPath, publishPath);
        stagedFile = undefined; // The old staging name is no longer ours.
      }
    }
  } catch (err) {
    return reportFailure(`${failureContext}: ${err instanceof Error ? err.message : String(err)}`);
  } finally {
    if (staging && stagingIdentity) {
      try {
        const current = fs.lstatSync(staging, { bigint: true });
        if (sameEntry(stagingIdentity, current)) {
          if (stagedFile) {
            const file = fs.lstatSync(renderPath, { bigint: true, throwIfNoEntry: false });
            if (
              file &&
              sameEntry(stagedFile, file) &&
              stagedFile.size === file.size &&
              stagedFile.mtimeNs === file.mtimeNs
            )
              fs.unlinkSync(renderPath);
          }
          fs.rmdirSync(staging);
        }
      } catch {
        // Never recursively remove a nonempty or replaced staging directory.
      }
    }
    await cleanupTempCsdSnapshot(csdPath);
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
export function resolveOutputFilePath(
  data: BlueData,
  projectDirectory: string,
  platform = process.platform,
): string | null {
  const props = data.getProjectProperties();

  if (props.askOnRender || !props.fileName || props.fileName.trim().length === 0) {
    return null;
  }

  return absoluteOutputPath(projectDirectory, props.fileName, platform);
}

function absoluteOutputPath(
  projectDirectory: string,
  filename: string,
  platform = process.platform,
): string {
  if (platform === 'win32') {
    if (path.win32.isAbsolute(filename)) return filename;
    const resolved = path.win32.resolve(projectDirectory, filename);
    // Preserve an authored directory suffix through Windows normalization.
    return (filename.endsWith('/') || filename.endsWith(path.win32.sep)) &&
      !resolved.endsWith(path.win32.sep)
      ? resolved + path.win32.sep
      : resolved;
  }
  if (path.isAbsolute(filename)) return filename;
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
