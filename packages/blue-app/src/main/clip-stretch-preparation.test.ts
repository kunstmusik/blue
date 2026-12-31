import { spawnSync } from 'node:child_process';
import { getEventListeners } from 'node:events';
import { existsSync, type BigIntStats } from 'node:fs';
import {
  copyFile,
  mkdir,
  mkdtemp,
  readFile,
  realpath,
  rm,
  stat,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { AUDIO_CLIP_STRETCH_ORC } from '@blue/data';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import type {
  CsoundExecutionResult,
  CsoundPerformanceExecutionRequest,
} from '../shared/csound-runtime';
import { readAudioFileMetadataHeader } from './audio-file-metadata';
import {
  ClipStretchPreparation,
  type ClipStretchPreparationRequest,
} from './clip-stretch-preparation';
import { EngineRuntimeService } from './engine-runtime';

const blockedRemovals = vi.hoisted(() => new Set<string>());
const staging = vi.hoisted(() => ({
  crossVolume: false,
  failScan: false,
  availableBytes: null as bigint | null,
}));
const unchangedStats = vi.hoisted(() => new Map<string, BigIntStats>());
vi.mock('node:fs/promises', async (load) => {
  const actual = await load<typeof import('node:fs/promises')>();
  return {
    ...actual,
    statfs: async (...args: Parameters<typeof actual.statfs>) => {
      if (staging.availableBytes !== null && args[1]?.bigint) {
        return { bavail: staging.availableBytes, bsize: 1n };
      }
      return actual.statfs(...args);
    },
    readdir: async (...args: Parameters<typeof actual.readdir>) => {
      if (staging.failScan) {
        staging.failScan = false;
        throw Object.assign(new Error('Temporary directory is unavailable'), { code: 'EACCES' });
      }
      return actual.readdir(...args);
    },
    link: async (...args: Parameters<typeof actual.link>) => {
      if (staging.crossVolume)
        throw Object.assign(new Error('Different volume'), { code: 'EXDEV' });
      return actual.link(...args);
    },
    stat: async (...args: Parameters<typeof actual.stat>) => {
      const [path, options] = args;
      if (typeof path === 'string' && options?.bigint && unchangedStats.has(path))
        return unchangedStats.get(path)!;
      return actual.stat(...args);
    },
    rm: async (...args: Parameters<typeof actual.rm>) => {
      if (typeof args[0] === 'string' && blockedRemovals.has(args[0])) {
        throw Object.assign(new Error('The reader still holds this file'), { code: 'EPERM' });
      }
      return actual.rm(...args);
    },
  };
});

const rate = 48000;
const frames = 6400;
const held: Array<{ release(): void }> = [];
const coordinators: ClipStretchPreparation[] = [];
let directory: string;
let request: ClipStretchPreparationRequest;

function wave(samples: number, bits: 16 | 32 | 64 = 32, sampleRate = rate, tones = [440]): Buffer {
  const width = bits / 8;
  const channels = tones.length;
  const frameWidth = channels * width;
  const bytes = Buffer.alloc(44 + samples * frameWidth);
  bytes.write('RIFF', 0);
  bytes.writeUInt32LE(bytes.length - 8, 4);
  bytes.write('WAVEfmt ', 8);
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(bits === 16 ? 1 : 3, 20);
  bytes.writeUInt16LE(channels, 22);
  bytes.writeUInt32LE(sampleRate, 24);
  bytes.writeUInt32LE(sampleRate * frameWidth, 28);
  bytes.writeUInt16LE(frameWidth, 32);
  bytes.writeUInt16LE(bits, 34);
  bytes.write('data', 36);
  bytes.writeUInt32LE(samples * frameWidth, 40);
  for (let frame = 0; frame < samples; frame++) {
    for (let channel = 0; channel < channels; channel++) {
      const gain = channel === 0 ? 0.4 : -0.18;
      const value = gain * Math.sin((2 * Math.PI * tones[channel]! * frame) / sampleRate);
      const offset = 44 + frame * frameWidth + channel * width;
      if (bits === 64) bytes.writeDoubleLE(value, offset);
      else if (bits === 32) bytes.writeFloatLE(value, offset);
      else bytes.writeInt16LE(Math.round(32767 * value), offset);
    }
  }
  return bytes;
}

function completed(worker: CsoundPerformanceExecutionRequest): CsoundExecutionResult {
  return {
    operationId: worker.operationId,
    state: 'completed',
    exitCode: 0,
    signal: null,
    errorCode: null,
    stdout: '',
    stderr: '',
    message: '',
  };
}

function output(worker: CsoundPerformanceExecutionRequest): string {
  return resolve(worker.cwd, worker.args[worker.args.indexOf('-o') + 1]!);
}

function gate() {
  let resolve!: () => void;
  const wait = new Promise<void>((done) => {
    resolve = done;
  });
  return { wait, resolve };
}

function setup(
  executeCsound: ConstructorParameters<typeof ClipStretchPreparation>[0]['executeCsound'],
) {
  const coordinator = new ClipStretchPreparation({ executeCsound });
  coordinators.push(coordinator);
  return coordinator;
}

async function copyToLongSource(): Promise<string> {
  const deep = join(directory, ...Array.from({ length: 5 }, () => 'recording'.repeat(16)));
  await mkdir(deep, { recursive: true });
  const sourcePath = join(deep, 'excerpt.wav');
  await copyFile(request.sourcePath, sourcePath);
  return sourcePath;
}

function useTemporaryRoot(root: string) {
  vi.stubEnv('TMPDIR', root);
  vi.stubEnv('TEMP', root);
  vi.stubEnv('TMP', root);
}

beforeEach(async ({ onTestFinished }) => {
  // ClipStretchPreparation scans tmpdir() for abandoned jobs on first use.
  // Keep the scan and all workers inside this case's disposable directory.
  const root = await mkdtemp(join(tmpdir(), 'bcs-'));
  onTestFinished(async () => {
    vi.unstubAllEnvs();
    await rm(root, { recursive: true, force: true });
  });
  directory = root;
  useTemporaryRoot(directory);
  const fileName = process.platform === 'win32' ? 'Töm $1 Room.wav' : 'Töm "$1" Room.wav';
  request = {
    sourcePath: join(directory, fileName),
    sourceInSeconds: 0,
    sourceOutSeconds: frames / rate,
    sourceSampleRate: rate,
    sourceFrames: frames,
    channels: 1,
    sourceBpm: 100,
    targetBpm: 100,
    outputSampleRate: rate,
    outputKsmps: 64,
    clipName: 'Test AudioClip',
  };
  await writeFile(request.sourcePath, wave(frames, 16));
});

afterEach(async () => {
  staging.crossVolume = false;
  staging.availableBytes = null;
  staging.failScan = false;
  unchangedStats.clear();
  blockedRemovals.clear();
  for (const lease of held.splice(0)) lease.release();
  await Promise.all(coordinators.splice(0).map((coordinator) => coordinator.dispose()));
});

it('retries preparation after the temporary directory scan fails', async () => {
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(frames));
    return completed(operation);
  });
  const coordinator = setup(worker);
  staging.failScan = true;
  await expect(coordinator.prepare(request)).rejects.toThrow(/temporary directory is unavailable/i);
  const lease = await coordinator.prepare(request);
  held.push(lease);
  expect(dirname(dirname(lease.path))).toBe(directory);
  expect(worker).toHaveBeenCalledOnce();
});

it('deduplicates equal requests before publishing a verified file and retains independent leases', async () => {
  const ready = gate();
  const entered = gate();
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    expect(operation.kind).toBe('performance');
    expect(operation.operationId).toMatch(/^clip-stretch-/);
    await writeFile(output(operation), wave(frames));
    await expect(stat(join(operation.cwd, 'ready.wav'))).rejects.toMatchObject({ code: 'ENOENT' });
    entered.resolve();
    await ready.wait;
    return completed(operation);
  });
  const coordinator = setup(worker);
  const first = coordinator.prepare(request);
  const second = coordinator.prepare({ ...request, clipName: 'A different name' });
  await entered.wait;
  ready.resolve();
  const leases = await Promise.all([first, second]);
  held.push(...leases);
  expect(worker).toHaveBeenCalledOnce();
  expect(leases[0]).toMatchObject({ frames, channels: 1, sampleRate: rate });
  expect(leases[0]!.path).toBe(leases[1]!.path);
  await expect(stat(leases[0]!.path)).resolves.toBeTruthy();
  leases[0]!.release();
  leases[0]!.release();
  await coordinator.dispose();
  await expect(stat(leases[1]!.path)).resolves.toBeTruthy();
  leases[1]!.release();
  await coordinator.dispose();
  await expect(stat(leases[1]!.path)).rejects.toMatchObject({ code: 'ENOENT' });
});

it('keeps float64 and legacy float32 leases separate and invalidates a stale cached WAV format', async () => {
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    const bits = operation.args.includes('--format=wav:double') ? 64 : 32;
    await writeFile(output(operation), wave(frames, bits));
    return completed(operation);
  });
  const coordinator = setup(worker);
  const qualified = { ...request, outputPrecision: 'float64' } as const;
  const legacy = await coordinator.prepare(request);
  const first = await coordinator.prepare(qualified);
  held.push(legacy, first);
  expect(first.path).not.toBe(legacy.path);
  expect(decodeWavFile(first.path).bitsPerSample).toBe(64);
  expect(decodeWavFile(legacy.path).bitsPerSample).toBe(32);
  expect(worker).toHaveBeenCalledTimes(2);

  await writeFile(first.path, wave(frames, 32));
  await expect(coordinator.prepare(qualified)).rejects.toThrow(/expected float64/i);
  expect(worker).toHaveBeenCalledTimes(2);
  const rebuilt = await coordinator.prepare(qualified);
  held.push(rebuilt);
  expect(rebuilt.path).not.toBe(first.path);
  expect(decodeWavFile(rebuilt.path).bitsPerSample).toBe(64);
  expect(worker).toHaveBeenCalledTimes(3);
  await expect(stat(first.path)).resolves.toBeTruthy();
  first.release();
  await coordinator.dispose();
  await expect(stat(first.path)).rejects.toMatchObject({ code: 'ENOENT' });
  await expect(stat(rebuilt.path)).resolves.toBeTruthy();
});

it('rejects a preparation before starting the worker when temporary storage is full', async () => {
  staging.availableBytes = 0n;
  const worker = vi.fn();
  await expect(setup(worker).prepare(request)).rejects.toThrow(
    /Free space in the temporary directory/,
  );
  expect(worker).not.toHaveBeenCalled();
});

it('counts float64 bytes before starting the worker and rejects a float32 result for a float64 request', async () => {
  // The worker writes a tiny fixture. Isolate the cache budget from host disk space.
  staging.availableBytes = 1024n ** 3n;
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(frames, 32));
    return completed(operation);
  });
  const coordinator = setup(worker);
  const qualified = { ...request, outputPrecision: 'float64' } as const;
  const targetBpm = (100 * frames) / 70_000_000;
  await expect(coordinator.prepare({ ...qualified, targetBpm })).rejects.toThrow(/shorter excerpt/);
  expect(worker).not.toHaveBeenCalled();
  await expect(coordinator.prepare({ ...request, targetBpm })).rejects.toThrow(
    /complete expected float32/,
  );
  expect(worker).toHaveBeenCalledTimes(1);
  await expect(coordinator.prepare(qualified)).rejects.toThrow(/complete expected float64/);
  expect(worker).toHaveBeenCalledTimes(2);
});

it.each([6_000, 768_000])('prepares a WAV at %i Hz', async (sampleRate) => {
  const expectedFrames = Math.round((frames / rate) * sampleRate);
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    const csd = await readFile(join(operation.cwd, 'prepare.csd'), 'utf8');
    expect(csd).toContain(`sr = ${sampleRate}\n`);
    await writeFile(output(operation), wave(expectedFrames, 32, sampleRate));
    return completed(operation);
  });
  const lease = await setup(worker).prepare({ ...request, outputSampleRate: sampleRate });
  held.push(lease);
  expect(lease).toMatchObject({ sampleRate, frames: expectedFrames });
  expect(worker).toHaveBeenCalledOnce();
});

it.each([0, -1, 96_000.5, NaN, Infinity])(
  'rejects an unsupported prepared WAV rate of %s Hz before running Csound',
  async (outputSampleRate) => {
    const worker = vi.fn();
    await expect(setup(worker).prepare({ ...request, outputSampleRate })).rejects.toThrow(
      /positive whole number of Hz/,
    );
    expect(worker).not.toHaveBeenCalled();
  },
);

it('rejects a byte rate that the prepared WAV header cannot store', async () => {
  const worker = vi.fn();
  await expect(
    setup(worker).prepare({
      ...request,
      outputPrecision: 'float64',
      outputSampleRate: 2 ** 29,
    }),
  ).rejects.toThrow(/too high for the prepared WAV file/);
  expect(worker).not.toHaveBeenCalled();
});

it('caches prepared excerpt audio by the project control block size', async () => {
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(frames));
    return completed(operation);
  });
  const coordinator = setup(worker);
  const baseline = await coordinator.prepare(request);
  const largerBlock = await coordinator.prepare({ ...request, outputKsmps: 96 });
  const sameBlock = await coordinator.prepare({ ...request, outputKsmps: 96 });
  held.push(baseline, largerBlock, sameBlock);
  expect(worker).toHaveBeenCalledTimes(2);
  expect(largerBlock.path).not.toBe(baseline.path);
  expect(sameBlock.path).toBe(largerBlock.path);
});

it.each([0, 1.5, 2 ** 31])(
  'rejects an invalid project ksmps %i before starting a worker',
  async (outputKsmps) => {
    const worker = vi.fn();
    await expect(setup(worker).prepare({ ...request, outputKsmps })).rejects.toThrow(
      /project ksmps/,
    );
    expect(worker).not.toHaveBeenCalled();
  },
);

it('accounts for both float64 jobs against the same private cache budget', async () => {
  staging.availableBytes = 1024n ** 3n;
  const started = gate();
  const finish = gate();
  const worker = vi.fn(async () => {
    started.resolve();
    await finish.wait;
    throw new Error('End the test worker without creating a large file.');
  });
  const coordinator = setup(worker);
  const large = {
    ...request,
    outputPrecision: 'float64',
    targetBpm: (100 * frames) / 35_000_000,
  } as const;
  const first = expect(coordinator.prepare(large)).rejects.toThrow(/End the test worker/);
  await started.wait;
  try {
    await expect(coordinator.prepare({ ...large, reverse: true })).rejects.toThrow(/cache is full/);
    expect(worker).toHaveBeenCalledTimes(1);
  } finally {
    finish.resolve();
    await first;
  }
});

it('stages changed audio with identical file metadata while an earlier lease remains readable', async () => {
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(frames));
    return completed(operation);
  });
  const coordinator = setup(worker);
  const canonical = await realpath(request.sourcePath);
  const facts = await stat(canonical, { bigint: true });
  unchangedStats.set(canonical, facts);
  const first = await coordinator.prepare(request);
  held.push(first);
  const changed = wave(frames, 16);
  changed.writeInt16LE(123, 46);
  await writeFile(request.sourcePath, changed);
  expect(BigInt(changed.byteLength)).toBe(facts.size);
  expect(await stat(canonical, { bigint: true })).toBe(facts);
  const next = await coordinator.prepare(request);
  held.push(next);
  expect(worker).toHaveBeenCalledTimes(2);
  expect(worker.mock.calls[0]![0].operationId).not.toBe(worker.mock.calls[1]![0].operationId);
  expect(next.path).not.toBe(first.path);
  await expect(stat(first.path)).resolves.toBeTruthy();
});

it.each([false, true])(
  'uses and removes a private ASCII input when cross-volume is %s',
  async (crossVolume) => {
    staging.crossVolume = crossVolume;
    const sourcePath = await copyToLongSource();
    const original = await readFile(sourcePath);
    const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
      expect(operation.args.slice(-2)).toEqual(['./preparing.wav', './prepare.csd']);
      const staged = join(operation.cwd, 'source.wav');
      expect(await readFile(staged)).toEqual(original);
      const [sourceFacts, stagedFacts] = await Promise.all([stat(sourcePath), stat(staged)]);
      expect(sourceFacts.ino === stagedFacts.ino && sourceFacts.dev === stagedFacts.dev).toBe(
        !crossVolume,
      );
      const csd = await readFile(join(operation.cwd, 'prepare.csd'), 'utf8');
      expect(csd).toContain('fillarray 46,47,115,111,117,114,99,101,46,119,97,118');
      await writeFile(output(operation), wave(frames));
      return completed(operation);
    });
    const recording = await setup(worker).prepare({ ...request, sourcePath });
    held.push(recording);
    await expect(stat(join(dirname(recording.path), 'source.wav'))).rejects.toMatchObject({
      code: 'ENOENT',
    });
    expect(await readFile(sourcePath)).toEqual(original);
  },
);

it('writes UTF-8 source bytes for the Blue Engine worker without staging another file', async () => {
  const sourcePath = await realpath(request.sourcePath);
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await expect(stat(join(operation.cwd, 'source.wav'))).rejects.toMatchObject({ code: 'ENOENT' });
    const csd = await readFile(join(operation.cwd, 'prepare.csd'), 'utf8');
    expect(csd).toContain(
      `fillarray ${[...Buffer.from(sourcePath.replaceAll('\\', '/'))].join(',')}`,
    );
    await writeFile(output(operation), wave(frames));
    return completed(operation);
  });
  held.push(await setup(worker).prepare(request));
  expect(worker).toHaveBeenCalledOnce();
});

it.each([32, 64] as const)(
  'rejects an equal-metadata rewrite during a float%d worker and removes its unpublished output',
  async (bits) => {
    const ready = gate();
    const entered = gate();
    const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
      await writeFile(output(operation), wave(frames, bits));
      entered.resolve();
      await ready.wait;
      return completed(operation);
    });
    const coordinator = setup(worker);
    const canonical = await realpath(request.sourcePath);
    const facts = await stat(canonical, { bigint: true });
    unchangedStats.set(canonical, facts);
    const pending = coordinator.prepare({
      ...request,
      outputPrecision: bits === 64 ? 'float64' : 'float32',
    });
    const failed = expect(pending).rejects.toThrow(/Test AudioClip.*recording changed/i);
    await entered.wait;
    const changed = wave(frames, 16);
    changed.writeInt16LE(123, 46);
    await writeFile(request.sourcePath, changed);
    expect(await stat(canonical, { bigint: true })).toBe(facts);
    ready.resolve();
    await failed;
    await coordinator.dispose();
    await expect(stat(worker.mock.calls[0]![0].cwd)).rejects.toMatchObject({ code: 'ENOENT' });
  },
);

it('cancels only its own subscriber while an equal request still needs the private worker', async () => {
  const entered = gate();
  const finish = gate();
  const worker = vi.fn(
    async (operation: CsoundPerformanceExecutionRequest, { signal }: { signal: AbortSignal }) => {
      entered.resolve();
      await finish.wait;
      expect(signal.aborted).toBe(false);
      await writeFile(output(operation), wave(frames));
      return completed(operation);
    },
  );
  const coordinator = setup(worker);
  const cancel = new AbortController();
  const first = coordinator.prepare(request, cancel.signal);
  const cancelled = expect(first).rejects.toMatchObject({ name: 'AbortError' });
  await entered.wait;
  const remaining = new AbortController().signal;
  const second = coordinator.prepare(request, remaining);
  try {
    // The second request subscribes only after verifying the recording.
    await vi.waitUntil(() => getEventListeners(remaining, 'abort').length > 0);
    cancel.abort();
    await cancelled;
  } finally {
    finish.resolve();
  }
  held.push(await second);
  expect(worker).toHaveBeenCalledOnce();
});

it('drops a cancelled worker result before rename, preserves private operation scope, and allows retry', async () => {
  const entered = gate();
  let calls = 0;
  const worker = vi.fn(
    async (operation: CsoundPerformanceExecutionRequest, { signal }: { signal: AbortSignal }) => {
      await writeFile(output(operation), wave(frames));
      if (++calls === 1) {
        entered.resolve();
        await new Promise<void>((resolve) => {
          if (signal.aborted) resolve();
          else signal.addEventListener('abort', () => resolve(), { once: true });
        });
      }
      return completed(operation);
    },
  );
  const coordinator = setup(worker);
  const abort = new AbortController();
  const first = coordinator.prepare(request, abort.signal);
  const cancelled = expect(first).rejects.toMatchObject({ name: 'AbortError' });
  await entered.wait;
  abort.abort();
  await cancelled;
  const retried = await coordinator.prepare(request);
  held.push(retried);
  const [previous, next] = worker.mock.calls.map(([operation, signal]) => ({ operation, signal }));
  expect(previous?.signal.signal.aborted).toBe(true);
  expect(next?.signal.signal.aborted).toBe(false);
  expect(previous?.operation.operationId).not.toBe(next?.operation.operationId);
  await coordinator.dispose();
  await expect(stat(previous!.operation.cwd)).rejects.toMatchObject({ code: 'ENOENT' });
  await expect(stat(retried.path)).resolves.toBeTruthy();
});

it('rejects incorrect rendered lengths and retries a Windows-style sharing violation after release', async () => {
  let outputFrames = frames - 1;
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(outputFrames));
    return completed(operation);
  });
  const coordinator = setup(worker);
  await expect(coordinator.prepare(request)).rejects.toThrow(/complete expected float/);
  outputFrames = frames;
  const lease = await coordinator.prepare(request);
  held.push(lease);
  expect(worker).toHaveBeenCalledTimes(2);

  const staging = dirname(lease.path);
  blockedRemovals.add(staging);
  lease.release();
  await coordinator.dispose();
  await expect(stat(lease.path)).resolves.toBeTruthy();
  blockedRemovals.delete(staging);
  await coordinator.dispose();
  await expect(stat(lease.path)).rejects.toMatchObject({ code: 'ENOENT' });
});

it('aborts unfinished workers on app disposal while keeping an existing lease alive', async () => {
  const started = gate();
  const worker = vi.fn(
    async (operation: CsoundPerformanceExecutionRequest, { signal }: { signal: AbortSignal }) => {
      if (worker.mock.calls.length > 1) {
        started.resolve();
        await new Promise<void>((resolve) => {
          if (signal.aborted) resolve();
          else signal.addEventListener('abort', () => resolve(), { once: true });
        });
      }
      await writeFile(output(operation), wave(frames));
      return completed(operation);
    },
  );
  const coordinator = setup(worker);
  const ready = await coordinator.prepare(request);
  held.push(ready);
  const pending = coordinator.prepare({ ...request, sourceBpm: 90, targetBpm: 90 });
  const cancelled = expect(pending).rejects.toThrow(/aborted|stopped/i);
  await started.wait;
  await coordinator.dispose();
  await cancelled;
  await expect(stat(ready.path)).resolves.toBeTruthy();
  await expect(stat(worker.mock.calls[1]![0].cwd)).rejects.toMatchObject({ code: 'ENOENT' });
});

const repoRoot = fileURLToPath(new URL('../../../../', import.meta.url));
const engineName = process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine';
const engine =
  process.env.BLUE_ENGINE_PATH ||
  join(
    repoRoot,
    'native',
    'blue-engine',
    'dist',
    `${process.platform}-${process.arch}`,
    engineName,
  );
const nativePcmRoot = process.env.BLUE_PREPARED_CLIP_PCM_ROOT;
const requiresAudio = Boolean(nativePcmRoot || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1');
const csoundLibraryPath = process.env.CSOUND_LIBRARY_PATH;
const runtime = new EngineRuntimeService({
  isPackaged: false,
  resourcesPath: repoRoot,
  repoRoot,
  getSettingsEnginePath: () => engine,
  getCsoundLibraryPath: () => csoundLibraryPath ?? '',
});

const nativeProbe =
  requiresAudio || existsSync(engine) ? await runtime.probe({ csoundLibraryPath }) : undefined;

const stockVersion = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const stockDouble =
  stockVersion.status === 0 &&
  /Csound version 7\..*\(double samples\)/.test(stockVersion.stdout + stockVersion.stderr);

it.skipIf(!requiresAudio && (!nativeProbe?.ok || !stockDouble)).each([
  ['original', 100, rate, 4_800, 64],
  ['sync', 120, rate, 4_000, 64],
  ['repitch', 120, rate, 4_000, 64],
  ['sync', 120, 6_000, 500, 64],
  ['sync', 120, 32_000, 2_667, 64],
  ['sync', 120, 88_200, 7_350, 64],
  ['sync', 120, 96_000, 8_000, 64],
  ['sync', 120, 192_000, 16_000, 64],
  ['sync', 120, 768_000, 64_000, 64],
  ['sync', 120, rate, 4_000, 96],
  ['repitch', 120, rate, 4_000, 1536],
] as const)(
  'preserves stock double samples for %s at %i BPM and %i Hz with %i frames at ksmps %i',
  async (mode, targetBpm, outputSampleRate, expectedFrames, outputKsmps) => {
    expect(nativeProbe?.ok, nativeProbe?.message).toBe(true);
    expect(stockDouble, stockVersion.stdout + stockVersion.stderr).toBe(true);
    const sourceFrames = 4800;
    const original = wave(sourceFrames, 16, rate, [227, 613]);
    await writeFile(request.sourcePath, original);
    const selection = {
      ...request,
      sourceFrames,
      sourceOutSeconds: sourceFrames / rate,
      channels: 2,
      targetBpm,
      outputSampleRate,
      outputKsmps,
      mode,
    } as const;
    const coordinator = setup((operation, hooks) => runtime.executeCsound(operation, hooks));
    const native = await coordinator.prepare({ ...selection, outputPrecision: 'float64' });
    const rounded = await coordinator.prepare(selection);
    held.push(native, rounded);

    const duration = expectedFrames / outputSampleRate;
    const directoryForOracle = join(directory, 'stock-reference');
    await mkdir(directoryForOracle);
    await writeFile(join(directoryForOracle, 'original.wav'), original);
    const opcode = mode === 'sync' ? 'BlueAudioClipRead' : 'BlueAudioClipRepitchRead';
    const optional = mode === 'sync' ? ', 1, 0' : ', 0';
    await writeFile(
      join(directoryForOracle, 'reference.csd'),
      `<CsoundSynthesizer>
<CsInstruments>
sr = ${outputSampleRate}
ksmps = 1
nchnls = 2
0dbfs = 1
${AUDIO_CLIP_STRETCH_ORC}
giRecording BlueAudioClipTable "original.wav", 0, ${sourceFrames}, ${rate}, 2
instr 1
  aLeft, aRight ${opcode} giRecording, 0, ${sourceFrames}, ${rate}, 2, ${duration}, 0, ${outputKsmps / outputSampleRate}${optional}
  outs aLeft, aRight
endin
</CsInstruments>
<CsScore>
i1 0 ${duration}
e
</CsScore>
</CsoundSynthesizer>`,
    );
    const result = spawnSync(
      'csound',
      ['-d', '-m0', '--format=wav:double', '-o', 'reference.wav', 'reference.csd'],
      {
        cwd: directoryForOracle,
        encoding: 'utf8',
      },
    );
    expect(result.status, result.stdout + result.stderr).toBe(0);
    const expected = decodeWavFile(join(directoryForOracle, 'reference.wav'));
    expect(expected.samples.length).toBe(expectedFrames * 2);
    expect(decodeWavFile(native.path).bitsPerSample).toBe(64);
    assertExactRenderAudio(expected, decodeWavFile(native.path));
    expect(() => assertExactRenderAudio(expected, decodeWavFile(rounded.path))).toThrow(
      /Render samples differ at frame \d+, channel [01]/,
    );
  },
);

it.skipIf(!requiresAudio && !nativeProbe?.ok).each([32, 64] as const)(
  'prepares audible float%d audio with Blue Engine from and into Unicode paths',
  async (bits) => {
    expect(nativeProbe?.ok, nativeProbe?.message).toBe(true);
    const privateRoot = join(directory, 'Private 部屋');
    await mkdir(privateRoot);
    const coordinator = setup((operation, hooks) => runtime.executeCsound(operation, hooks));
    useTemporaryRoot(privateRoot);
    const lease = await coordinator.prepare({
      ...request,
      targetBpm: 92,
      outputPrecision: bits === 64 ? 'float64' : 'float32',
    });
    held.push(lease);
    expect(dirname(dirname(lease.path))).toBe(privateRoot);
    const metadata = await readAudioFileMetadataHeader(lease.path, true);
    expect(metadata).toMatchObject({
      encodingType: 'IEEE_FLOAT',
      bitsPerSample: bits,
      frameCount: Math.round((frames * 100) / 92),
      channels: 1,
      sampleRate: rate,
    });
    expect(Math.abs(decodeWavFile(lease.path).samples[100]!)).toBeGreaterThan(0.1);
  },
);

it.skipIf(!requiresAudio && !nativeProbe?.ok)(
  'prepares a long original through a bounded-lifetime relative filename',
  async () => {
    expect(nativeProbe?.ok, nativeProbe?.message).toBe(true);
    const sourcePath = await copyToLongSource();
    const original = await readFile(request.sourcePath);
    const coordinator = setup((operation, hooks) => runtime.executeCsound(operation, hooks));
    const lease = await coordinator.prepare({ ...request, sourcePath });
    held.push(lease);
    expect(lease).toMatchObject({ frames, channels: 1, sampleRate: rate });
    expect((await readAudioFileMetadataHeader(lease.path, true))?.frameCount).toBe(frames);
    expect(await readFile(sourcePath)).toEqual(original);
  },
);

it.runIf(Boolean(nativePcmRoot))(
  'exports the four verified private-worker files for native playback',
  async () => {
    expect(nativeProbe?.ok, nativeProbe?.message).toBe(true);
    await mkdir(nativePcmRoot!, { recursive: true });
    const coordinator = setup((operation, hooks) => runtime.executeCsound(operation, hooks));
    for (const sampleRate of [44100, 48000]) {
      for (const [label, sourceSeconds, tones] of [
        ['short', 0.12, [440, 660]],
        ['long', 0.18, [560, 880]],
      ] as const) {
        const inputFrames = Math.round(sourceSeconds * sampleRate);
        const sourcePath = join(directory, `source-${label}-${sampleRate}.wav`);
        await writeFile(sourcePath, wave(inputFrames, 16, sampleRate, [...tones]));
        const lease = await coordinator.prepare({
          ...request,
          sourcePath,
          sourceInSeconds: 0,
          sourceOutSeconds: sourceSeconds,
          sourceSampleRate: sampleRate,
          sourceFrames: inputFrames,
          channels: 2,
          sourceBpm: 125,
          targetBpm: 150,
          outputSampleRate: sampleRate,
        });
        held.push(lease);
        await copyFile(lease.path, join(nativePcmRoot!, `${label}-${sampleRate}.wav`));
      }
    }
  },
);

it('distinguishes cache keys and worker CSDs by mode and audio processing options', async () => {
  const csdTexts: string[] = [];
  const coordinator = setup(async (operation) => {
    const csd = await readFile(join(operation.cwd!, 'prepare.csd'), 'utf8');
    csdTexts.push(csd);
    await writeFile(join(operation.cwd!, 'preparing.wav'), wave(frames, 32, rate, [440]));
    return completed(operation);
  });

  const leaseRepitch = await coordinator.prepare({
    ...request,
    mode: 'repitch',
    gainDb: -3,
    reverse: true,
    invertPolarity: true,
    channelMode: 'mono',
  });
  held.push(leaseRepitch);
  expect(csdTexts[0]).toContain('BlueAudioClipRepitchRead');
  expect(csdTexts[0]).toContain('BlueAudioClipCondition');

  const leaseSyncPitch = await coordinator.prepare({
    ...request,
    mode: 'sync',
    transposeSemitones: 5,
    detuneCents: -10,
  });
  held.push(leaseSyncPitch);
  expect(csdTexts[1]).toContain('BlueAudioClipRead');
  expect(leaseSyncPitch.path).not.toBe(leaseRepitch.path);
});
