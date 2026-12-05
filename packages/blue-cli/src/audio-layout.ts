import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  AudioClip,
  TrackLayerGroup,
  collectAudibleScoreAudioExcerpts,
  createAudioLayoutManifest,
  getAudioClipStretchBounds,
  parseAudioFileMetadata,
  type AudioFileLayoutObservation,
  type AudioFileMetadata,
  type BlueData,
} from '@blue/data';
import { resolveStockWindowsAudioPaths, STOCK_CSOUND_FILENAME_LIMIT } from '@blue/score-host';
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

function verifyClip(clip: AudioClip, metadata: AudioFileMetadata): void {
  const excerpt = clip.getExcerpt()!;
  const start = Math.round(clip.getFileStartTime() * metadata.sampleRate);
  const end = Math.round(excerpt.endSeconds * metadata.sampleRate);
  if (start < 0 || end <= start || end > metadata.frameCount)
    throw new Error('Select an excerpt within the verified recording.');
  if (excerpt.mode === 'sync') {
    getAudioClipStretchBounds({
      sourceInSeconds: clip.getFileStartTime(),
      sourceOutSeconds: excerpt.endSeconds,
      sourceSampleRate: metadata.sampleRate,
      sourceFrames: metadata.frameCount,
      channels: metadata.channels,
    });
  }
}

/** Build the host observations for the selected Score generation mode. */
export function prepareCliAudioLayout(
  project: BlueData,
  projectDirectory: string,
  mode: CompileMode,
  outputPath: string,
) {
  const panning = project.getMixer().isPanningEnabled();
  const windows = process.platform === 'win32';
  const bounded = new Map<string, AudioClip[]>();
  if (mode !== 'bluelive') {
    for (const clip of collectAudibleScoreAudioExcerpts(project, mode === 'disk')) {
      const filename = clip.getAudioFile();
      const list = bounded.get(filename) ?? [];
      list.push(clip);
      bounded.set(filename, list);
    }
  }
  const names = new Set(bounded.keys());
  for (const group of project.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group)
      for (const item of track)
        if (item instanceof AudioClip && !item.getExcerpt()) names.add(item.getAudioFile());
  }

  const observations = new Map<string, AudioFileLayoutObservation>();
  const playbackPaths = new Map<string, string>();
  const aliases = new Map<string, { native: string; fileKey: string }>();
  const requireFrames = new Set<string>();
  const output = bounded.size
    ? fs.statSync(outputPath, { throwIfNoEntry: false, bigint: true })
    : undefined;
  for (const filename of names) {
    const first = bounded.get(filename)?.[0];
    const inspect = panning || !!first;
    const fileUrl = /^file:/i.test(filename);
    let native: string;
    try {
      native = fileUrl ? decodeFileUrl(filename) : filename;
    } catch (error) {
      throw first ? clipError(first, error) : error;
    }
    try {
      if (!fileUrl && inspect)
        native = resolveRecording(filename, projectDirectory, !!first && !windows);

      // Keep the legacy no-panning file-URL and Windows path behavior.
      if (inspect || fileUrl || windows)
        playbackPaths.set(filename, windows ? native.replaceAll('\\', '/') : native);
      if (!inspect) continue;

      const fileKey = fs.realpathSync.native(native);
      if (first) {
        const playback = playbackPaths.get(filename)!;
        if (playback.includes('\0') || playback.includes('\\'))
          throw new Error('Relink the recording to a path Csound can open.');
        if (output) {
          const source = fs.statSync(fileKey, { bigint: true });
          if (source.dev === output.dev && source.ino === output.ino)
            throw new Error('The CSD output must be a different file from the original recording.');
        }
        requireFrames.add(fileKey);
      }
      aliases.set(filename, { native, fileKey });
    } catch (error) {
      if (first) throw clipError(first, error);
      throw new Error('Cannot inspect audio file ' + filename + ': ' + String(error));
    }
  }

  const headers = new Map<string, AudioFileMetadata>();
  const windowsCandidates = new Map<number, Map<string, string>>();
  for (const [filename, { native, fileKey }] of aliases) {
    const clips = bounded.get(filename);
    let metadata = headers.get(fileKey);
    try {
      metadata ??= requireFrames.has(fileKey)
        ? readBoundedAudioHeader(native)
        : readLegacyHeader(native);
      headers.set(fileKey, metadata);
    } catch (error) {
      if (clips) throw clipError(clips[0]!, error);
      throw new Error('Cannot inspect audio file ' + filename + ': ' + String(error));
    }
    if (metadata.channels !== 1 && metadata.channels !== 2) {
      const reason = 'Unsupported audio channel count for ' + filename + ': ' + metadata.channels;
      throw clips ? clipError(clips[0]!, reason) : new Error(reason);
    }
    for (const clip of clips ?? []) {
      try {
        verifyClip(clip, metadata);
      } catch (error) {
        throw clipError(clip, error);
      }
    }
    observations.set(filename, {
      filePath: filename,
      channels: metadata.channels,
      status: 'verified',
      sampleRate: metadata.sampleRate,
      duration: metadata.durationSeconds,
      frameCount: metadata.frameCount,
    });

    if (!clips) continue;
    const sync = clips.find((clip) => clip.getExcerpt()?.mode === 'sync');
    const playback = playbackPaths.get(filename)!;
    const limit = sync ? STOCK_CSOUND_FILENAME_LIMIT : 1023;
    const tooLong = Buffer.byteLength(playback, 'utf8') > limit;
    if (!windows && sync && tooLong)
      throw clipError(
        sync,
        'Relink the original recording from a shorter path for stock Csound GEN01.',
      );
    if (windows && (tooLong || /[^\x20-\x7e]/.test(playback))) {
      const candidates = windowsCandidates.get(limit) ?? new Map<string, string>();
      candidates.set(filename, native);
      windowsCandidates.set(limit, candidates);
    }
  }

  const windowsPlaybackPathBytes = new Map<string, readonly number[]>();
  for (const [limit, candidates] of windowsCandidates) {
    let resolved: ReturnType<typeof resolveStockWindowsAudioPaths>;
    try {
      resolved = resolveStockWindowsAudioPaths(candidates.values(), limit);
    } catch (error) {
      throw clipError(bounded.get(candidates.keys().next().value!)![0]!, error);
    }
    for (const [filename, native] of candidates) {
      const bytes = resolved.get(native);
      if (!bytes?.length || bytes.length > limit)
        throw clipError(
          bounded.get(filename)![0]!,
          'Relink the recording from a path stock Windows Csound can open.',
        );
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
