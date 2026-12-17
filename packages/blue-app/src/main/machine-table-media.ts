import { stat } from 'node:fs/promises';
import { basename, join, sep } from 'node:path';
import {
  prepareMachineSampleChange,
  type BlueSynthBuilder,
  type SharedMachineTableBank,
} from '@blue/data';
import type { SharedPlaybackEngineHandle } from './engine-bridge';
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

// Old voices can still hold pointers to these tables. Keep them for the life of
// one graph, bound cumulative loads, and reuse resident bindings on undo/redo.
export class MachineSampleTables {
  private readonly resident = new Map<string, SharedMachineTableBank>();
  private loads = 0;
  private samples = 0;

  async prepare(
    bank: SharedMachineTableBank,
    model: BlueSynthBuilder,
    directory: string | null,
    sfDir: string | null,
    evaluate: SharedPlaybackEngineHandle['evaluate'],
    current: () => boolean,
  ) {
    const change = prepareMachineSampleChange(bank, model, 'load' + (this.loads + 1));
    if (!change) return;
    if (!change.declarations) return change.bank;
    const key = JSON.stringify([bank.ownerId, change.bank.sampleBinding!.startup]);
    const existing = this.resident.get(key);
    if (existing) return existing;
    if (!evaluate) throw new Error('Reopen Project Audio to load this Machine sample.');
    let count = 0;
    for (const { path, skipSeconds, channel } of change.files) {
      const metadata = await inspectMachineTableMedia(path, directory, sfDir);
      if (!current()) return;
      const file = basename(path.replaceAll(/[\\/]/g, sep));
      const label = 'Machine “' + bank.name + '” cannot load “' + file + '”. ';
      if (!metadata) throw new Error(label + 'Choose a readable WAV or AIFF recording.');
      if (channel > metadata.channels) throw new Error(label + 'The selected channel is missing.');
      const skip = Math.round(skipSeconds * metadata.sampleRate);
      if (skip >= metadata.frameCount)
        throw new Error(label + 'Reduce the skip time or choose a longer recording.');
      count += (metadata.frameCount - skip) * (channel === 0 ? metadata.channels : 1);
    }
    if (this.loads + change.files.length > 64 || this.samples + count > 32 * 1024 * 1024)
      throw new Error(
        'Machine sample capacity reached. Reopen Project Audio to release prior recordings.',
      );
    // Even an interrupted or unsuccessful evaluation can have installed tables.
    this.loads += change.files.length;
    this.samples += count;
    const result = await evaluate(
      {
        editorKind: 'orc',
        sourcePanelId: 'machine-sample',
        requestId: this.loads,
        text: change.declarations,
        fence: null,
      },
      current,
    );
    if (!result.ok || result.disposition !== 'evaluated')
      throw new Error(result.message || 'Csound could not load the Machine sample.');
    this.resident.set(key, change.bank);
    return change.bank;
  }
}
