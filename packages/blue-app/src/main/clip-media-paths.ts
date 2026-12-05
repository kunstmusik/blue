import { realpathSync } from 'node:fs';
import * as path from 'node:path';
import {
  AudioClip,
  AudioFile,
  FrozenSoundObject,
  PolyObject,
  type BlueData,
  type TrackItem,
} from '@blue/data';
import { joinPosixAudioPath } from './audio-path';
import type { ProjectSessionSnapshot } from './project-session';
import { isSameProjectPathIdentity } from './project-path';

export function clipMediaBasePath(
  project: Pick<ProjectSessionSnapshot, 'filePath' | 'clipMediaBasePath'>,
) {
  return project.clipMediaBasePath === undefined ? project.filePath : project.clipMediaBasePath;
}

// Relative references and Windows root-relative references take their anchor
// from the document. Fully qualified references already carry their anchor.
export function relocateClipMediaPath(
  file: string,
  from: string | null,
  to: string | null,
  platform = process.platform,
): string {
  return clipMediaRelocation(from, to, platform)(file);
}

function clipMediaRelocation(from: string | null, to: string | null, platform = process.platform) {
  const native = platform === 'win32' ? path.win32 : path.posix;
  const fromDirectory = from ? native.dirname(from) : native.resolve('.');
  const toDirectory = to ? native.dirname(to) : native.resolve('.');
  let relocateRelative: ((file: string) => string) | undefined;
  return (file: string): string => {
    const windowsRootRelative = platform === 'win32' && /^[\\/](?![\\/])/.test(file);
    if (
      !file.trim() ||
      /^file:/i.test(file) ||
      (!windowsRootRelative && (path.win32.isAbsolute(file) || path.posix.isAbsolute(file)))
    )
      return file;
    if (windowsRootRelative) {
      const source = native.resolve(fromDirectory, file);
      return isSameProjectPathIdentity(source, native.resolve(toDirectory, file), platform)
        ? file
        : source;
    }
    relocateRelative ??= relativeMediaRelocation(fromDirectory, toDirectory, native, platform);
    return relocateRelative(file);
  };
}

function relativeMediaRelocation(
  from: string,
  to: string,
  native: typeof path.posix,
  platform: string,
): (file: string) => string {
  if (from === to) return (file) => file;
  let sourceDirectory: string;
  let destinationDirectory: string;
  try {
    sourceDirectory = realpathSync.native(from);
    destinationDirectory = realpathSync.native(to);
    if (isSameProjectPathIdentity(sourceDirectory, destinationDirectory, platform)) {
      return (file) => file;
    }
  } catch {
    if (native === path.posix) {
      // Without both physical anchors, preserve the original source path and let the host walk it.
      const originalDirectory = native.isAbsolute(from)
        ? from
        : joinPosixAudioPath(process.cwd(), from);
      return (file) => joinPosixAudioPath(originalDirectory, file);
    }
    if (native.resolve(from) === native.resolve(to)) return (file) => file;
    return (file) => native.relative(to, native.resolve(from, file));
  }
  if (native === path.win32) return (file) => native.relative(to, native.resolve(from, file));

  const prefix = native.relative(destinationDirectory, sourceDirectory);
  return (file) =>
    // A parent component can depend on a preceding symlink, even if it is dangling.
    file.split('/').includes('..')
      ? joinPosixAudioPath(prefix, file)
      : native.relative(destinationDirectory, joinPosixAudioPath(sourceDirectory, file));
}

export function forEachOwnedClipMedia(
  data: Pick<BlueData, 'getClips'>,
  visit: (file: string, setPath: (file: string) => void) => void,
): void {
  for (const scene of data.getClips().scenes) {
    for (const cell of scene.cells) {
      if (cell.kind === 'clip') visitClipItemMedia(cell.item, visit);
    }
  }
}

export function visitClipItemMedia(
  item: TrackItem,
  visit: (file: string, setPath: (file: string) => void) => void,
): void {
  const seen = new Set<TrackItem>();
  const walk = (node: TrackItem) => {
    if (seen.has(node)) return;
    seen.add(node);
    if (node instanceof AudioClip) visit(node.getAudioFile(), (file) => node.setAudioFile(file));
    else if (node instanceof AudioFile)
      visit(node.getSoundFileName(), (file) => node.setSoundFileName(file));
    else if (node instanceof FrozenSoundObject) {
      visit(node.getFrozenWaveFileName(), (file) => node.setFrozenWaveFileName(file));
      const original = node.getFrozenSoundObject();
      if (original) walk(original);
    } else if (node instanceof PolyObject) {
      for (const layer of node) for (const child of layer) walk(child);
    }
  };
  walk(item);
}

/** Serialize moved clip paths from a detached copy so history keeps its original anchor. */
export function prepareProjectForSave(
  data: BlueData,
  base: string | null,
  destination: string,
): BlueData {
  let changed = false;
  const relocate = clipMediaRelocation(base, destination);
  forEachOwnedClipMedia(data, (file) => {
    changed ||= relocate(file) !== file;
  });
  if (!changed) return data;
  const copy = data.historyCopy();
  forEachOwnedClipMedia(copy, (file, setPath) => setPath(relocate(file)));
  return copy;
}
