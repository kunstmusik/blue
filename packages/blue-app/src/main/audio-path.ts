import * as path from 'node:path';
import { fileURLToPath } from 'node:url';

/** Resolve authored audio path text at the native filesystem boundary. */
export function resolveAudioPath(
  input: unknown,
  projectFile: string | null,
  platform = process.platform,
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
  return projectFile ? native.resolve(native.dirname(projectFile), input) : native.resolve(input);
}
