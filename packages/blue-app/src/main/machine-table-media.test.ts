import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { BlueSynthBuilder, BSBFileSelector, type SharedMachineTableBank } from '@blue/data';
import { MachineSampleTables, validateMachineTableMedia } from './machine-table-media';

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

function sampleFixture(channel = 1) {
  const model = new BlueSynthBuilder();
  const selector = new BSBFileSelector();
  selector.id = 'file';
  selector.objectName = 'source';
  selector.fileName = 'new.wav';
  selector.stringChannelEnabled = false;
  model.getGraphicInterface().getRootGroup().addChild(selector);
  model.setGlobalOrc('giSample ftgen 0,0,0,-1,"<source>",0.25,0,' + channel);
  const bank: SharedMachineTableBank = {
    ownerId: 'owner',
    name: 'Granular',
    namespace: 'mt1',
    startup: 'giBlueMachineTable_mt1_0 ftgen 0, 0, 0, -1, "old.wav", 0.25, 0, ' + channel,
    files: [{ path: 'old.wav', skipSeconds: 0.25 }],
    sampleWidgets: { giBlueMachineTable_mt1_0: selector.id },
  };
  const tables = new MachineSampleTables();
  const evaluate = vi.fn(
    async () => ({ ok: true, routedTo: 'shared', disposition: 'evaluated' }) as const,
  );
  const prepare = (current = () => true) =>
    tables.prepare(bank, model, dir, null, evaluate, current);
  return { tables, model, bank, evaluate, prepare, selector };
}

it('keeps missing, empty, incompatible and superseded samples out of the engine', async () => {
  const { prepare, evaluate } = sampleFixture();
  const file = join(dir, 'new.wav');
  await expect(prepare()).rejects.toThrow(/Granular.*new.wav.*readable/);
  await writeFile(file, buildWavBytes(1, 8000, 16, 2000));
  await expect(prepare()).rejects.toThrow(/skip time/);
  await writeFile(file, buildWavBytes(1, 8000, 16, 4000));
  await expect(sampleFixture(2).prepare()).rejects.toThrow(/channel/);
  await expect(prepare(() => false)).resolves.toBeUndefined();
  expect(evaluate).not.toHaveBeenCalled();
});

it('requires confirmed evaluation, never reuses a failed name and reuses resident samples', async () => {
  const { tables, model, bank, evaluate, prepare, selector } = sampleFixture();
  await writeFile(join(dir, 'new.wav'), buildWavBytes(1, 8000, 16, 4000));
  const reject = vi.fn(
    async () =>
      ({
        ok: false,
        routedTo: 'shared',
        disposition: 'runtime-failure',
        message: 'GEN01 failed',
      }) as const,
  );
  await expect(tables.prepare(bank, model, dir, null, reject, () => true)).rejects.toThrow(
    'GEN01 failed',
  );
  expect(reject).toHaveBeenCalledWith(
    expect.objectContaining({ text: expect.stringContaining('_load1 ftgen') }),
    expect.any(Function),
  );
  const installed = (await prepare())!;
  expect(installed.sampleBinding?.aliases.giBlueMachineTable_mt1_0).toContain('_load2');
  selector.setPresetValue('old.wav');
  const prior = await tables.prepare(installed, model, dir, null, evaluate, () => true);
  expect(prior?.sampleBinding).toBeUndefined();
  selector.setPresetValue('new.wav');
  expect(await prepare()).toBe(installed);
  expect(evaluate).toHaveBeenCalledTimes(1);
});

it('bounds replacement allocations and keeps resident selections available at capacity', async () => {
  const { prepare, selector, evaluate } = sampleFixture();
  const recording = buildWavBytes(1, 8000, 16, 2016);
  for (let i = 0; i < 65; i++) {
    selector.setPresetValue('sample-' + i + '.wav');
    await writeFile(join(dir, selector.fileName), recording);
    if (i < 64) await expect(prepare()).resolves.toBeDefined();
    else await expect(prepare()).rejects.toThrow(/Reopen Project Audio/);
  }
  selector.setPresetValue('sample-0.wav');
  await expect(prepare()).resolves.toBeDefined();
  expect(evaluate).toHaveBeenCalledTimes(64);
});
