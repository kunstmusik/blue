import { stat } from 'node:fs/promises';
import { basename, join, sep } from 'node:path';
import { readAudioFileMetadataHeader } from './audio-file-metadata';
import { resolveOwnedAudioPath } from './audio-path';

interface MachineTableMedia {
  readonly name: string;
  readonly path: string;
  readonly skipSeconds: number;
}

async function inspectAudioHeader(path: string) {
  try {
    if (!(await stat(path)).isFile()) return null;
    return await readAudioFileMetadataHeader(path, true);
  } catch (error) {
    // Distinguish missing files from existing files we cannot identify. Csound can
    // read audio formats omitted by the bounded WAV and AIFF metadata parser.
    const { code } = (error ?? {}) as NodeJS.ErrnoException;
    if (code === 'ENOENT' || code === 'ENOTDIR') return undefined;
    return null;
  }
}

async function inspectMachineTableMedia(
  file: string,
  directory: string | null,
  sfDir: string | null,
) {
  // GEN01 converts path separators for the host. Leave URL and other container
  // conventions for Csound to resolve.
  if (/^file:/i.test(file) || /^[a-z]:(?![\\/])/i.test(file)) return null;
  const native = file.replaceAll(/[\\/]/g, sep);
  const projectFile = join(directory ?? process.cwd(), 'machine.blue');
  const direct = resolveOwnedAudioPath(native, projectFile);
  if (!direct) return null;
  const metadata = await inspectAudioHeader(direct);
  // Check a single known SFDIR only for a bare name without a competing SSDIR.
  // Respect Csound's first lookup in the sidecar working directory.
  if (
    metadata !== undefined ||
    native.includes(sep) ||
    !sfDir ||
    sfDir.includes(';') ||
    (sep === '/' && sfDir.includes(':')) ||
    process.env.SSDIR
  )
    return metadata;

  const sampleDirectory = resolveOwnedAudioPath(sfDir, projectFile);
  return sampleDirectory ? inspectAudioHeader(join(sampleDirectory, native)) : null;
}

/** Diagnose an out-of-range static offset in a deferred-size Machine sample table.
 * This projection reads only verified headers and delegates ambiguous inputs to Csound.
 */
export async function validateMachineTableMedia(
  files: readonly MachineTableMedia[],
  directory: string | null,
  sfDir: string | null,
): Promise<void> {
  const headers = new Map<string, Awaited<ReturnType<typeof inspectMachineTableMedia>>>();
  for (const { name, path, skipSeconds } of files) {
    if (!Number.isFinite(skipSeconds) || skipSeconds <= 0) continue;
    if (!headers.has(path))
      headers.set(path, await inspectMachineTableMedia(path, directory, sfDir));
    const metadata = headers.get(path);
    if (!metadata) continue;
    // GEN01 rounds seconds to the nearest source frame. A position beyond the
    // last frame of a deferred-size table produces a negative sample count.
    const skipFrames = Math.round(skipSeconds * metadata.sampleRate);
    if (skipFrames > metadata.frameCount) {
      const duration = Number(metadata.durationSeconds.toPrecision(8));
      const filename = basename(path.replaceAll(/[\\/]/g, sep));
      throw new Error(
        `Machine ${JSON.stringify(name)} cannot load ${JSON.stringify(filename)} because its GEN01 offset of ${skipSeconds} seconds exceeds the recording duration of ${duration} seconds. Reduce the skip time or select a longer recording.`,
      );
    }
  }
}
