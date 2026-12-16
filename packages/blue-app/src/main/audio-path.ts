import * as path from 'node:path';
import { fileURLToPath } from 'node:url';

/** Resolve authored audio path text at the native filesystem boundary. */
export function resolveAudioPath(
  input: unknown,
  projectFile: string | null,
  platform = process.platform,
): string | null {
  return resolveNativeAudioPath(input, projectFile, platform, false);
}

/** Resolve project-owned media while leaving POSIX parent traversal to the filesystem. */
export function resolveOwnedAudioPath(
  input: unknown,
  projectFile: string | null,
  platform = process.platform,
): string | null {
  return resolveNativeAudioPath(input, projectFile, platform, true);
}

export function joinPosixAudioPath(directory: string, filename: string): string {
  return directory + (directory.endsWith('/') ? '' : '/') + filename;
}

function resolveNativeAudioPath(
  input: unknown,
  projectFile: string | null,
  platform: string,
  preserveTraversal: boolean,
): string | null {
  if (typeof input !== 'string' || !input.trim() || input.includes('\0')) return null;
  if (/^file:/i.test(input)) {
    try {
      return fileURLToPath(input, { windows: platform === 'win32' });
    } catch {
      return null;
    }
  }
  const native = platform === 'win32' ? path.win32 : path.posix;
  if (preserveTraversal && native === path.posix) {
    return native.isAbsolute(input)
      ? input
      : joinPosixAudioPath(projectFile ? native.dirname(projectFile) : process.cwd(), input);
  }
  return projectFile ? native.resolve(native.dirname(projectFile), input) : native.resolve(input);
}
