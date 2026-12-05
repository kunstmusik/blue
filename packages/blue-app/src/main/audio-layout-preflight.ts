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
  collectAudibleScoreAudioExcerpts,
  createAudioLayoutManifest,
  getAudioClipStretchBounds,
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
  resolveStockWindowsAudioPaths,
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
  readonly includeScoreExcerpts?: boolean;
}

export interface AudioLayoutPreflightDeps {
  readonly probe?: MissingAudioFileProbe;
  readonly readFileBytes?: (filePath: string) => Uint8Array;
  readonly platform?: string;
  readonly realpath?: (filePath: string) => string;
  readonly resolveWindowsAudioPaths?: typeof resolveStockWindowsAudioPaths;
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

function legacyScoreAudioFiles(project: BlueData): Set<string> {
  const files = new Set<string>();
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      for (const item of track) {
        if (item instanceof AudioClip && !item.getExcerpt() && item.getAudioFile())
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
  const bounded =
    options?.clipAudioFiles === undefined && options?.includeScoreExcerpts !== false
      ? collectAudibleScoreAudioExcerpts(project, options?.isDiskRender)
      : [];
  const byFile = new Map(bounded.map((clip) => [clip.getAudioFile(), clip]));
  const inspectLegacy =
    options?.clipAudioFiles !== undefined ||
    (options?.inspectHeaders !== false && project.getMixer().isPanningEnabled());
  const inspectHeaders = options?.inspectHeaders !== false && (inspectLegacy || byFile.size > 0);
  const windows = (deps?.platform ?? process.platform) === 'win32';
  const nativePathApi = windows ? path.win32 : path.posix;
  const playbackFilename = (nativePath: string) =>
    windows ? nativePath.replaceAll('\\', '/') : nativePath;

  const clipFilePaths =
    options?.clipAudioFiles ?? new Set([...legacyScoreAudioFiles(project), ...byFile.keys()]);
  if (options?.inspectHeaders === false && bounded[0]) {
    const first = bounded[0];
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
  if (!inspectHeaders) {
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

  if (nchnls > 2) {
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
    if (!inspectLegacy && !byFile.has(rawPath)) continue;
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

  const tables = new Map<string, number>();
  let allocated = 0;
  for (const clip of bounded) {
    const filePath = clip.getAudioFile();
    const observation = observations.get(filePath);
    const excerpt = clip.getExcerpt()!;
    const rate = observation?.sampleRate ?? 0;
    const inFrame = Math.round(clip.getFileStartTime() * rate);
    const outFrame = Math.round(excerpt.endSeconds * rate);
    try {
      if (
        observation?.status !== 'verified' ||
        !rate ||
        outFrame <= inFrame ||
        outFrame > (observation?.frameCount ?? 0)
      )
        throw new Error(
          'Relink a verified mono or stereo WAV/AIFF file or select an excerpt within the recording.',
        );
      if (excerpt.mode === 'sync') {
        const playbackPath = playbackPaths.get(filePath) ?? filePath;
        if (!windows && Buffer.byteLength(playbackPath, 'utf8') > STOCK_CSOUND_FILENAME_LIMIT)
          throw new Error(
            'the original filename is too long for stock Csound GEN01. Relink the recording from a shorter path.',
          );
        const { sampleCount } = getAudioClipStretchBounds({
          sourceInSeconds: clip.getFileStartTime(),
          sourceOutSeconds: excerpt.endSeconds,
          sourceSampleRate: rate,
          sourceFrames: observation.frameCount!,
          channels: Number(observation.channels),
        });
        const table = JSON.stringify([
          playbackPaths.get(filePath),
          inFrame,
          outFrame,
          rate,
          observation.channels,
        ]);
        if (!tables.has(table)) {
          const bytes = sampleCount * 8;
          allocated += bytes;
          tables.set(table, bytes);
          if (allocated > freemem())
            throw new Error(
              'There is insufficient memory for the selected audio. Select a shorter excerpt.',
            );
        }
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
  if (windows && (process.platform === 'win32' || deps?.resolveWindowsAudioPaths)) {
    const syncFiles = new Set(
      bounded
        .filter((clip) => clip.getExcerpt()?.mode === 'sync')
        .map((clip) => clip.getAudioFile()),
    );
    const candidatesByLimit = new Map<
      number,
      Map<string, { nativePath: string; clip: AudioClip }>
    >();
    for (const [filePath, clip] of byFile) {
      const playbackPath = playbackPaths.get(filePath);
      const limit = syncFiles.has(filePath) ? STOCK_CSOUND_FILENAME_LIMIT : 1023;
      if (
        playbackPath &&
        (/[^\x20-\x7e]/.test(playbackPath) || Buffer.byteLength(playbackPath, 'utf8') > limit) &&
        observations.get(filePath)?.status === 'verified'
      ) {
        const candidates = candidatesByLimit.get(limit) ?? new Map();
        candidates.set(filePath, { nativePath: path.win32.normalize(playbackPath), clip });
        candidatesByLimit.set(limit, candidates);
      }
    }
    const resolver = deps?.resolveWindowsAudioPaths ?? resolveStockWindowsAudioPaths;
    for (const [limit, candidates] of candidatesByLimit) {
      let resolved: ReadonlyMap<string, readonly number[] | null> = new Map();
      let failure: string | undefined;
      try {
        resolved = resolver(
          [...candidates.values()].map(({ nativePath }) => nativePath),
          limit,
        );
      } catch (error) {
        failure = error instanceof Error ? error.message : String(error);
      }
      for (const [filePath, { nativePath, clip }] of candidates) {
        const bytes = resolved.get(nativePath);
        if (bytes && bytes.length <= limit) {
          windowsPlaybackPathBytes.set(filePath, bytes);
          continue;
        }
        diagnostics.unshift({
          code: 'UNREADABLE_AUDIO_FILE',
          filePath,
          message: `AudioClip "${clip.getName() || filePath}": ${failure ?? 'the original path has no lossless spelling for stock Windows Csound. Relink the recording from a path Windows Csound can open.'}`,
        });
      }
    }
  }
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
