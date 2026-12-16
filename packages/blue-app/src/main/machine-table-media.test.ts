import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { validateMachineTableMedia } from './machine-table-media';

let dir: string;

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), 'blue-machine-media-'));
  vi.stubEnv('SSDIR', '');
});

afterEach(async () => {
  vi.unstubAllEnvs();
  await rm(dir, { recursive: true, force: true });
});

it('identifies the Machine and recording when its GEN01 offset is beyond EOF', async () => {
  const path = join(dir, 'take.wav');
  await writeFile(path, buildWavBytes(1, 44100, 16, 12204));

  await expect(
    validateMachineTableMedia([{ name: 'partikkel', path, skipSeconds: 1.9239194 }], null, null),
  ).rejects.toThrow(
    'Machine "partikkel" cannot load "take.wav" because its GEN01 offset of 1.9239194 seconds exceeds the recording duration of 0.27673469 seconds.',
  );
  await expect(
    validateMachineTableMedia([{ name: 'partikkel', path, skipSeconds: 0.25 }], null, null),
  ).resolves.toBeUndefined();
});

it('rejects offsets beyond the 32-bit frame range and defers drive-relative names', async () => {
  await writeFile(join(dir, 'sample.wav'), buildWavBytes(1, 8000, 16, 8000));
  await expect(
    validateMachineTableMedia(
      [{ name: 'Machine', path: 'sample.wav', skipSeconds: 1e9 }],
      dir,
      null,
    ),
  ).rejects.toThrow(/exceeds/);
  if (process.platform !== 'win32')
    await writeFile(join(dir, 'C:sample.wav'), buildWavBytes(1, 8000, 16, 8000));
  await expect(
    validateMachineTableMedia(
      [{ name: 'Machine', path: 'C:sample.wav', skipSeconds: 2 }],
      dir,
      null,
    ),
  ).resolves.toBeUndefined();
});

it('prefers the sidecar working directory before the configured sample directory', async () => {
  const project = await mkdtemp(join(dir, 'project-'));
  const samples = await mkdtemp(join(dir, 'samples-'));
  await writeFile(join(project, 'local.wav'), buildWavBytes(1, 8000, 16, 16000));
  await writeFile(join(samples, 'local.wav'), buildWavBytes(1, 8000, 16, 8000));
  await writeFile(join(samples, 'external.wav'), buildWavBytes(1, 8000, 16, 8000));

  await expect(
    validateMachineTableMedia(
      [{ name: 'Source', path: 'local.wav', skipSeconds: 1.5 }],
      project,
      samples,
    ),
  ).resolves.toBeUndefined();
  await expect(
    validateMachineTableMedia(
      [{ name: 'Source', path: 'external.wav', skipSeconds: 1.5 }],
      project,
      samples,
    ),
  ).rejects.toThrow(/external\.wav.*duration of 1 second/);
});

it('defers unchecked formats, missing files and ambiguous search paths to Csound', async () => {
  const samples = await mkdtemp(join(dir, 'samples-'));
  await writeFile(join(dir, 'unknown.wav'), 'unknown audio header');
  await writeFile(join(samples, 'unknown.wav'), buildWavBytes(1, 8000, 16, 8));
  await writeFile(join(samples, 'shadowed.wav'), buildWavBytes(1, 8000, 16, 8));
  await expect(
    validateMachineTableMedia(
      ['unknown.wav', 'missing.wav'].map((path) => ({ name: 'Source', path, skipSeconds: 1.5 })),
      dir,
      samples,
    ),
  ).resolves.toBeUndefined();

  vi.stubEnv('SSDIR', dir);
  await expect(
    validateMachineTableMedia(
      [{ name: 'Source', path: 'shadowed.wav', skipSeconds: 1.5 }],
      dir,
      samples,
    ),
  ).resolves.toBeUndefined();
});
