/**
 * Audio layout preflight service (Electron main process).
 * Implements T008, T054, T058, T060 of Spec 112.
 *
 * Inspects referenced audio clips using actual file headers before launch.
 * Real file header channel count is authoritative over cached AudioClip.numChannels.
 * Native paths and identities are preserved.
 */
import * as path from 'node:path';
import { freemem } from 'node:os';
import {
  AudioClip,
  AudioLayoutCompileError,
  TrackLayerGroup,
  collectAudibleScoreAudioReaderUses,
  createAudioLayoutManifest,
  getScoreAudioClipSourceBounds,
  usesScoreAudioClipTable,
  type AudioFileLayoutObservation,
  type AudioLayoutManifest,
  type BlueData,
} from '@blue/data';
import { isAudioLayoutDiagnostic, type AudioLayoutDiagnostic } from '../shared/audio-layout';
import {
  findClipAudioFile,
  defaultFileProbe,
  type MissingAudioFileProbe,
  type MissingAudioResolutionContext,
} from './missing-audio-assets';
import { canonicalAudioFileIdentity, type AudioFileIdentityOptions } from './audio-file-identity';
import { readAudioFileMetadataBytes, readAudioFileMetadataHeaderSync } from './audio-file-metadata';
import { resolveAudioPath } from './audio-path';
import {
  DISKIN2_FILENAME_LIMIT,
  needsWindowsReaderSpelling,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
  STOCK_CSOUND_FILENAME_LIMIT,
} from './csound-windows-filename';

export interface PreflightAudioLayoutOptions {
  readonly isDiskRender?: boolean;
  readonly projectDirectory?: string | null;
  /** Host sample directory for a bare filename after the normal project lookup. */
  readonly sfDir?: string | null;
  /** Resolve playback filenames for CSD inspection without probing or reading samples. */
  readonly inspectHeaders?: boolean;
  /** A Clips launch inspects just the selected files, including on Tracks with panning disabled. */
  readonly clipAudioFiles?: ReadonlySet<string>;
  /** Selected bin sources with an explicit excerpt require a complete sample payload. */
  readonly boundedClipAudioFiles?: ReadonlySet<string>;
  /** Selected Clips sources read directly by Csound, excluding private preparation inputs. */
  readonly windowsReaderFiles?: ReadonlySet<string>;
  readonly includeScoreExcerpts?: boolean;
}

export interface AudioLayoutPreflightDeps {
  readonly probe?: MissingAudioFileProbe;
  readonly readFileBytes?: (filePath: string) => Uint8Array;
  readonly platform?: string;
  readonly realpath?: (filePath: string) => string;
  readonly availableMemory?: number;
  readonly resolveWindowsAudioPaths?: typeof resolveStockWindowsAudioPaths;
  readonly resolveWindowsUtf8AudioPaths?: typeof resolveWindowsUtf8AudioPaths;
}

export interface AudioLayoutPreflightResult {
  readonly success: boolean;
  readonly manifest: AudioLayoutManifest | null;
  readonly diagnostics: readonly AudioLayoutDiagnostic[];
}

export function audioLayoutDiagnosticFromError(error: unknown): AudioLayoutDiagnostic | null {
  if (!(error instanceof AudioLayoutCompileError)) return null;

  const candidate = {
    code: error.code,
    message: error.message,
    ...(error.filePath !== undefined ? { filePath: error.filePath } : {}),
    ...(typeof error.observedChannels === 'number'
      ? { observedChannels: error.observedChannels }
      : {}),
    ...(typeof error.outputChannels === 'number' ? { outputChannels: error.outputChannels } : {}),
  };
  return isAudioLayoutDiagnostic(candidate) ? candidate : null;
}

function legacyScoreAudioFiles(project: BlueData, includeProcessed: boolean): Set<string> {
  const files = new Set<string>();
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      for (const item of track) {
        if (
          item instanceof AudioClip &&
          !item.getExcerpt() &&
          (includeProcessed || !usesScoreAudioClipTable(item)) &&
          item.getAudioFile()
        )
          files.add(item.getAudioFile());
      }
    }
  }
  return files;
}

export function preflightAudioLayout(
  project: BlueData,
  options?: PreflightAudioLayoutOptions,
  deps?: AudioLayoutPreflightDeps,
): AudioLayoutPreflightResult {
  return preflight(project, options, deps, 'stock-csound');
}

/** The Blue Engine executable declares UTF-8 as its active Windows code page. */
export function preflightBlueEngineScoreAudioLayout(
  project: BlueData,
  options?: PreflightAudioLayoutOptions,
  deps?: AudioLayoutPreflightDeps,
): AudioLayoutPreflightResult {
  return preflight(project, options, deps, 'blue-engine');
}

function preflight(
  project: BlueData,
  options: PreflightAudioLayoutOptions | undefined,
  deps: AudioLayoutPreflightDeps | undefined,
  consumer: 'stock-csound' | 'blue-engine',
): AudioLayoutPreflightResult {
  const bounded =
    options?.clipAudioFiles === undefined && options?.includeScoreExcerpts !== false
      ? collectAudibleScoreAudioReaderUses(project, options?.isDiskRender)
      : [];
  const byFile = new Map(bounded.map(({ clip }) => [clip.getAudioFile(), clip]));
  const panningEnabled = project.getMixer().isPanningEnabled();
  const inspectLegacy =
    options?.clipAudioFiles !== undefined || (options?.inspectHeaders !== false && panningEnabled);
  const inspectHeaders = options?.inspectHeaders !== false && (inspectLegacy || byFile.size > 0);
  const windows = (deps?.platform ?? process.platform) === 'win32';
  const stockWindowsPaths = windows && consumer === 'stock-csound';
  const nativePathApi = windows ? path.win32 : path.posix;
  const playbackFilename = (nativePath: string) =>
    windows ? nativePath.replaceAll('\\', '/') : nativePath;

  const clipFilePaths =
    options?.clipAudioFiles ??
    new Set([
      ...legacyScoreAudioFiles(project, options?.includeScoreExcerpts === false),
      ...byFile.keys(),
    ]);
  if (options?.inspectHeaders === false && bounded[0]) {
    const first = bounded[0].clip;
    return {
      success: false,
      manifest: null,
      diagnostics: [
        {
          code: 'MISSING_AUDIO_LAYOUT',
          filePath: first.getAudioFile(),
          message: `AudioClip "${first.getName() || first.getAudioFile()}" requires a verified recording. Generate or export the CSD from the workbench to verify the file.`,
        },
      ],
    };
  }

  // Decode URLs and convert Windows separators for Csound even without channel inspection.
  const playbackPaths = new Map<string, string>();
  for (const filePath of clipFilePaths) {
    if (!/^file:/i.test(filePath)) {
      if (windows && filePath.includes('\\')) {
        playbackPaths.set(filePath, playbackFilename(filePath));
      }
      continue;
    }
    const nativePath = resolveAudioPath(filePath, null);
    if (!nativePath || nativePath.includes('\0')) {
      return {
        success: false,
        manifest: null,
        diagnostics: [
          {
            code: 'UNREADABLE_AUDIO_FILE',
            filePath,
            message: `Invalid audio file URL '${filePath}'.`,
          },
        ],
      };
    }
    playbackPaths.set(filePath, playbackFilename(nativePath));
  }
  if (!inspectHeaders && (!windows || options?.inspectHeaders === false)) {
    return {
      success: true,
      manifest: playbackPaths.size ? { ...createAudioLayoutManifest(), playbackPaths } : null,
      diagnostics: [],
    };
  }

  const diagnostics: AudioLayoutDiagnostic[] = [];
  const props = project.getProjectProperties();
  const nchnlsStr = options?.isDiskRender ? props.diskChannels || props.channels : props.channels;
  const nchnls = parseInt(nchnlsStr || '2', 10);

  if (inspectHeaders && project.getMixer().isEnabled() && panningEnabled && nchnls > 2) {
    diagnostics.push({
      code: 'UNSUPPORTED_OUTPUT_CHANNELS',
      message: `Unsupported project output channel count (${nchnls})`,
      outputChannels: nchnls,
    });
  }

  const probe = deps?.probe ?? defaultFileProbe;
  const resolutionContext: MissingAudioResolutionContext = {
    projectDirectory: options?.projectDirectory ?? null,
    sfDir: options?.sfDir ?? null,
  };

  const observations = new Map<string, AudioFileLayoutObservation>();

  // Group aliases by resolved native identity, but retain every original path
  // as a manifest key. Header reads happen once per actual file.
  const identityOptions: AudioFileIdentityOptions = {
    platform: deps?.platform,
    realpath: deps?.realpath,
  };
  const fileGroups = new Map<string, { aliases: string[]; resolvedPath: string | null }>();

  for (const rawPath of clipFilePaths) {
    const inspectFile = inspectLegacy || byFile.has(rawPath);
    if (!inspectFile && !windows) continue;
    if (
      !inspectFile &&
      !needsWindowsReaderSpelling(playbackPaths.get(rawPath) ?? rawPath) &&
      !(stockWindowsPaths && /[^\x20-\x7e]/.test(playbackPaths.get(rawPath) ?? rawPath))
    )
      continue;
    const resolvedPath = findClipAudioFile(rawPath, resolutionContext, probe, nativePathApi);
    if (resolvedPath) {
      // Keep this alias's filename for playback after its header is verified below.
      let absolutePath = resolvedPath;
      if (!nativePathApi.isAbsolute(resolvedPath)) {
        // Preserve POSIX symlink traversal in a cwd-relative match.
        absolutePath = windows
          ? nativePathApi.resolve(resolvedPath)
          : process.cwd() + '/' + resolvedPath;
      }
      playbackPaths.set(rawPath, playbackFilename(absolutePath));
    }
    if (!inspectFile) continue;
    const identity = canonicalAudioFileIdentity(resolvedPath ?? rawPath, identityOptions);
    const key = `${resolvedPath ? 'file' : 'missing'}:${identity}`;
    const group = fileGroups.get(key) ?? { aliases: [], resolvedPath };
    group.aliases.push(rawPath);
    fileGroups.set(key, group);
  }

  for (const { aliases, resolvedPath } of fileGroups.values()) {
    const rawPath = aliases[0]!;
    const setObservation = (observation: Omit<AudioFileLayoutObservation, 'filePath'>): void => {
      for (const alias of aliases) {
        observations.set(alias, { filePath: alias, ...observation });
      }
    };

    if (!resolvedPath) {
      setObservation({
        channels: 'unsupported',
        status: 'missing',
      });
      diagnostics.push({
        code: 'MISSING_AUDIO_LAYOUT',
        filePath: rawPath,
        message: `Missing audio file: '${rawPath}'`,
      });
      continue;
    }

    try {
      const verifySamples = aliases.some(
        (alias) => byFile.has(alias) || options?.boundedClipAudioFiles?.has(alias),
      );
      const metadata = deps?.readFileBytes
        ? readAudioFileMetadataBytes(deps.readFileBytes(resolvedPath), verifySamples)
        : readAudioFileMetadataHeaderSync(resolvedPath, verifySamples);
      if (!metadata) throw new Error('Unsupported or incomplete audio header');
      if (metadata.channels === 1) {
        setObservation({
          channels: 1,
          status: 'verified',
          sampleRate: metadata.sampleRate,
          duration: metadata.durationSeconds,
          frameCount: metadata.frameCount,
        });
      } else if (metadata.channels === 2) {
        setObservation({
          channels: 2,
          status: 'verified',
          sampleRate: metadata.sampleRate,
          duration: metadata.durationSeconds,
          frameCount: metadata.frameCount,
        });
      } else {
        setObservation({
          channels: 'unsupported',
          status: 'unsupported',
        });
        diagnostics.push({
          code: 'UNSUPPORTED_SOURCE_CHANNELS',
          filePath: rawPath,
          observedChannels: metadata.channels,
          message: `Audio file '${rawPath}' has ${metadata.channels} channels; only mono (1) and stereo (2) are supported`,
        });
      }
    } catch {
      setObservation({
        channels: 'unsupported',
        status: 'unreadable',
      });
      diagnostics.push({
        code: 'UNREADABLE_AUDIO_FILE',
        filePath: rawPath,
        message: `Failed to parse audio header for '${rawPath}'`,
      });
    }
  }

  const tables = new Set<string>();
  const tableFiles = new Set<string>();
  const availableMemory = deps?.availableMemory ?? freemem();
  let allocated = 0;
  for (const use of bounded) {
    const { clip } = use;
    const filePath = clip.getAudioFile();
    const observation = observations.get(filePath);
    try {
      const bounds = getScoreAudioClipSourceBounds(use, observation);
      if (!bounds?.sampleCount) continue;
      tableFiles.add(filePath);
      const playbackPath = playbackPaths.get(filePath) ?? filePath;
      if (!windows && Buffer.byteLength(playbackPath, 'utf8') > STOCK_CSOUND_FILENAME_LIMIT)
        throw new Error(
          'The original filename is too long for stock Csound GEN01. Relink the recording from a shorter path.',
        );
      const table = JSON.stringify([
        playbackPath,
        bounds.sourceInFrame,
        bounds.sourceOutFrame,
        observation?.sampleRate,
        observation?.channels,
      ]);
      if (!tables.has(table)) {
        allocated += bounds.sampleCount * 8;
        tables.add(table);
        if (allocated > availableMemory)
          throw new Error(
            'There is insufficient memory for the selected audio. Select a shorter excerpt.',
          );
      }
    } catch (error) {
      diagnostics.unshift({
        code: 'INVALID_AUDIO_CLIP_EXCERPT',
        filePath,
        message: `AudioClip "${clip.getName() || filePath}": ${(error as Error).message}`,
      });
    }
  }
  const windowsPlaybackPathBytes = new Map<string, readonly number[]>();
  const windowsResolver = stockWindowsPaths
    ? deps?.resolveWindowsAudioPaths
    : deps?.resolveWindowsUtf8AudioPaths;
  if (windows && (!stockWindowsPaths || process.platform === 'win32' || windowsResolver)) {
    const candidatesByLimit = new Map<number, Map<string, string>>();
    for (const filePath of options?.windowsReaderFiles ?? clipFilePaths) {
      const playbackPath = playbackPaths.get(filePath) ?? filePath;
      const limit = tableFiles.has(filePath) ? STOCK_CSOUND_FILENAME_LIMIT : DISKIN2_FILENAME_LIMIT;
      if (
        (needsWindowsReaderSpelling(playbackPath, limit) ||
          (stockWindowsPaths && /[^\x20-\x7e]/.test(playbackPath))) &&
        (observations.get(filePath)?.status ?? 'verified') === 'verified'
      ) {
        const candidates = candidatesByLimit.get(limit) ?? new Map<string, string>();
        candidates.set(filePath, playbackPath.replaceAll('/', '\\'));
        candidatesByLimit.set(limit, candidates);
      }
    }
    const resolver =
      windowsResolver ??
      (stockWindowsPaths ? resolveStockWindowsAudioPaths : resolveWindowsUtf8AudioPaths);
    for (const [limit, candidates] of candidatesByLimit) {
      let resolved: ReadonlyMap<string, readonly number[] | null> = new Map();
      let failure: string | undefined;
      try {
        resolved = resolver([...candidates.values()], limit);
      } catch (error) {
        failure = error instanceof Error ? error.message : String(error);
      }
      for (const [filePath, nativePath] of candidates) {
        const bytes = resolved.get(nativePath);
        if (bytes && bytes.length <= limit) {
          windowsPlaybackPathBytes.set(filePath, bytes);
          continue;
        }
        const reader = limit === STOCK_CSOUND_FILENAME_LIMIT ? 'GEN01' : 'diskin2';
        const reason = stockWindowsPaths
          ? 'the original path has no lossless spelling for stock Windows Csound. Relink the recording from a path Windows Csound can open.'
          : `the filename exceeds the Windows path limit or the Csound ${reader} limit (${limit} bytes) and has no verified shorter spelling. Relink the recording from a shorter path.`;
        diagnostics.unshift({
          code: 'UNREADABLE_AUDIO_FILE',
          filePath,
          message: `AudioClip "${byFile.get(filePath)?.getName() || filePath}": ${failure ?? reason}`,
        });
      }
    }
  }
  if (!inspectHeaders && !playbackPaths.size && !windowsPlaybackPathBytes.size)
    return { success: true, manifest: null, diagnostics };
  const manifest = createAudioLayoutManifest(observations);

  return {
    success: diagnostics.length === 0,
    manifest: {
      ...manifest,
      ...(playbackPaths.size ? { playbackPaths } : {}),
      ...(windowsPlaybackPathBytes.size ? { windowsPlaybackPathBytes } : {}),
    },
    diagnostics,
  };
}
