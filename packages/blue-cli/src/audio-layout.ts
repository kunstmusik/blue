import fs from 'node:fs';
import { freemem } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  AudioClip,
  TrackLayerGroup,
  collectAudibleScoreAudioReaderUses,
  createAudioLayoutManifest,
  getScoreAudioClipSourceBounds,
  parseAudioFileMetadata,
  usesScoreAudioClipTable,
  type AudioFileLayoutObservation,
  type AudioFileMetadata,
  type BlueData,
} from '@blue/data';
import {
  resolveStockWindowsAudioPaths,
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
} from '@blue/score-host';
import { readBoundedAudioHeader } from './bounded-audio-header';
import type { CompileMode } from './cli';

function decodeFileUrl(filename: string): string {
  try {
    const source = fileURLToPath(filename);
    if (source.includes('\0')) throw new Error('Decoded filename contains a null character');
    return source;
  } catch (error) {
    throw new Error('Cannot resolve audio file URL ' + filename + ': ' + String(error));
  }
}

function resolveRecording(filename: string, projectDirectory: string, preserveTraversal: boolean) {
  // Resolving away `..` before a POSIX symlink has been opened can select a different file.
  if (preserveTraversal && path.isAbsolute(filename)) return filename;
  const local = preserveTraversal
    ? projectDirectory + '/' + filename
    : path.resolve(projectDirectory, filename);
  if (fs.existsSync(local)) return local;
  return preserveTraversal ? process.cwd() + '/' + filename : path.resolve(filename);
}

function recordingIdentity(nativePath: string): string {
  try {
    return fs.realpathSync.native(nativePath);
  } catch {
    // Header inspection and Windows short-path resolution use the original path.
    return nativePath;
  }
}

function readLegacyHeader(source: string): AudioFileMetadata {
  const file = fs.openSync(source, 'r');
  try {
    const header = Buffer.alloc(Math.min(fs.fstatSync(file).size, 65536));
    const bytesRead = fs.readSync(file, header, 0, header.length, 0);
    return parseAudioFileMetadata(header.subarray(0, bytesRead));
  } finally {
    fs.closeSync(file);
  }
}

function clipError(clip: AudioClip, cause: unknown): Error {
  const reason = cause instanceof Error ? cause.message : String(cause);
  return new Error(`AudioClip "${clip.getName() || clip.getAudioFile()}": ${reason}`);
}

/** Build the host observations for the selected Score generation mode. */
export function prepareCliAudioLayout(
  project: BlueData,
  projectDirectory: string,
  mode: CompileMode,
  outputPath: string,
  availableMemory = freemem(),
) {
  const panning = project.getMixer().isPanningEnabled();
  const windows = process.platform === 'win32';
  const bounded = new Map<string, ReturnType<typeof collectAudibleScoreAudioReaderUses>>();
  if (mode !== 'bluelive') {
    for (const use of collectAudibleScoreAudioReaderUses(project, mode === 'disk')) {
      const filename = use.clip.getAudioFile();
      const list = bounded.get(filename) ?? [];
      list.push(use);
      bounded.set(filename, list);
    }
  }
  const required = new Set(bounded.keys());
  const pannerSources = new Set<string>();
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group)
      for (const item of track) {
        if (!(item instanceof AudioClip)) continue;
        if (!item.getExcerpt() && (mode === 'bluelive' || !usesScoreAudioClipTable(item)))
          required.add(item.getAudioFile());
        if (panning) pannerSources.add(item.getAudioFile());
      }
  }

  const observations = new Map<string, AudioFileLayoutObservation>();
  const playbackPaths = new Map<string, string>();
  const aliases = new Map<string, { native: string; fileKey: string }>();
  const requireFrames = new Set<string>();
  const output = bounded.size
    ? fs.statSync(outputPath, { throwIfNoEntry: false, bigint: true })
    : undefined;
  for (const filename of new Set([...required, ...pannerSources])) {
    const first = bounded.get(filename)?.[0]?.clip;
    const inspect = panning || !!first;
    const fileUrl = /^file:/i.test(filename);
    let native: string;
    try {
      native = fileUrl ? decodeFileUrl(filename) : filename;
    } catch (error) {
      if (!required.has(filename)) continue;
      throw first ? clipError(first, error) : error;
    }
    try {
      if (!fileUrl && inspect)
        native = resolveRecording(filename, projectDirectory, !!first && !windows);

      // Keep the legacy no-panning file-URL and Windows path behavior.
      if (inspect || fileUrl || windows)
        playbackPaths.set(filename, windows ? native.replaceAll('\\', '/') : native);
      if (!inspect) continue;

      const fileKey = recordingIdentity(native);
      if (first) {
        const playback = playbackPaths.get(filename)!;
        if (playback.includes('\0') || playback.includes('\\'))
          throw new Error('Relink the recording to a path Csound can open.');
        if (output) {
          const source = fs.statSync(native, { bigint: true });
          if (source.dev === output.dev && source.ino === output.ino)
            throw new Error('The CSD output must be a different file from the original recording.');
        }
        requireFrames.add(fileKey);
      }
      aliases.set(filename, { native, fileKey });
    } catch (error) {
      if (!required.has(filename)) continue;
      if (first) throw clipError(first, error);
      throw new Error('Cannot inspect audio file ' + filename + ': ' + String(error));
    }
  }

  const headers = new Map<string, AudioFileMetadata>();
  const tables = new Set<string>();
  let allocatedTableBytes = 0;
  const windowsTableFiles = new Set<string>();
  for (const [filename, { native, fileKey }] of aliases) {
    const clips = bounded.get(filename);
    let metadata = headers.get(fileKey);
    try {
      metadata ??= requireFrames.has(fileKey)
        ? readBoundedAudioHeader(native)
        : readLegacyHeader(native);
      headers.set(fileKey, metadata);
    } catch (error) {
      if (!required.has(filename)) continue;
      if (clips) throw clipError(clips[0]!.clip, error);
      throw new Error('Cannot inspect audio file ' + filename + ': ' + String(error));
    }
    if (metadata.channels !== 1 && metadata.channels !== 2) {
      if (!required.has(filename)) continue;
      const reason = 'Unsupported audio channel count for ' + filename + ': ' + metadata.channels;
      throw clips ? clipError(clips[0]!.clip, reason) : new Error(reason);
    }
    const observation = {
      filePath: filename,
      channels: metadata.channels,
      status: 'verified',
      sampleRate: metadata.sampleRate,
      duration: metadata.durationSeconds,
      frameCount: metadata.frameCount,
    } satisfies AudioFileLayoutObservation;
    observations.set(filename, observation);
    if (!clips) continue;
    const playback = playbackPaths.get(filename)!;
    let tableClip: AudioClip | undefined;
    for (const use of clips) {
      try {
        const bounds = getScoreAudioClipSourceBounds(use, observation);
        if (!bounds?.sampleCount) continue;
        tableClip ??= use.clip;
        const table = JSON.stringify([
          playback,
          bounds.sourceInFrame,
          bounds.sourceOutFrame,
          metadata.sampleRate,
          metadata.channels,
        ]);
        if (!tables.has(table)) {
          tables.add(table);
          allocatedTableBytes += bounds.sampleCount * 8;
          if (allocatedTableBytes > availableMemory)
            throw new Error(
              'There is insufficient memory for the selected audio. Select a shorter excerpt.',
            );
        }
      } catch (error) {
        throw clipError(use.clip, error);
      }
    }
    const limit = tableClip ? STOCK_CSOUND_FILENAME_LIMIT : 1023;
    const tooLong = Buffer.byteLength(playback, 'utf8') > limit;
    if (!windows && tableClip && tooLong)
      throw clipError(
        tableClip,
        'Relink the original recording from a shorter path for stock Csound GEN01.',
      );
    if (tableClip) windowsTableFiles.add(filename);
  }

  const windowsCandidates = new Map<number, Map<string, string>>();
  if (windows) {
    for (const filename of required) {
      const playback = playbackPaths.get(filename);
      if (!playback) continue;
      const limit = windowsTableFiles.has(filename) ? STOCK_CSOUND_FILENAME_LIMIT : 1023;
      if (
        Buffer.byteLength(playback, 'utf8') > limit ||
        playback.length > WINDOWS_AUDIO_PATH_CHARACTER_LIMIT ||
        playback.startsWith('//?/') ||
        /[^\x20-\x7e]/.test(playback)
      ) {
        const native =
          aliases.get(filename)?.native ??
          (/^file:/i.test(filename)
            ? decodeFileUrl(filename)
            : resolveRecording(filename, projectDirectory, false));
        const candidates = windowsCandidates.get(limit) ?? new Map<string, string>();
        candidates.set(filename, native);
        windowsCandidates.set(limit, candidates);
      }
    }
  }

  const windowsPlaybackPathBytes = new Map<string, readonly number[]>();
  for (const [limit, candidates] of windowsCandidates) {
    let resolved: ReturnType<typeof resolveStockWindowsAudioPaths>;
    try {
      resolved = resolveStockWindowsAudioPaths(candidates.values(), limit);
    } catch (error) {
      const clip = bounded.get(candidates.keys().next().value!)?.[0]?.clip;
      throw clip ? clipError(clip, error) : error;
    }
    for (const [filename, native] of candidates) {
      const bytes = resolved.get(native);
      if (!bytes?.length || bytes.length > limit) {
        const reason = 'Relink the recording from a path stock Windows Csound can open.';
        const clip = bounded.get(filename)?.[0]?.clip;
        throw clip ? clipError(clip, reason) : new Error(filename + ': ' + reason);
      }
      windowsPlaybackPathBytes.set(filename, bytes);
    }
  }

  if (!panning && observations.size === 0 && playbackPaths.size === 0) return undefined;
  return {
    ...createAudioLayoutManifest(observations),
    ...(playbackPaths.size ? { playbackPaths } : {}),
    ...(windowsPlaybackPathBytes.size ? { windowsPlaybackPathBytes } : {}),
  };
}
