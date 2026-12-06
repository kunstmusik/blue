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
const staging = vi.hoisted(() => ({ crossVolume: false }));
const unchangedStats = vi.hoisted(() => new Map<string, BigIntStats>());
vi.mock('node:fs/promises', async (load) => {
  const actual = await load<typeof import('node:fs/promises')>();
  return {
    ...actual,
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

function wave(samples: number, bits: 16 | 32 = 32, sampleRate = rate, tones = [440]): Buffer {
  const width = bits / 8;
  const channels = tones.length;
  const frameWidth = channels * width;
  const bytes = Buffer.alloc(44 + samples * frameWidth);
  bytes.write('RIFF', 0);
  bytes.writeUInt32LE(bytes.length - 8, 4);
  bytes.write('WAVEfmt ', 8);
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(bits === 32 ? 3 : 1, 20);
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
      if (bits === 32) bytes.writeFloatLE(value, offset);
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

beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'blue-audio-clip-preparation-test-'));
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
    clipName: 'Test AudioClip',
  };
  await writeFile(request.sourcePath, wave(frames, 16));
});

afterEach(async () => {
  staging.crossVolume = false;
  unchangedStats.clear();
  blockedRemovals.clear();
  for (const lease of held.splice(0)) lease.release();
  await Promise.all(coordinators.splice(0).map((coordinator) => coordinator.dispose()));
  await rm(directory, { recursive: true, force: true });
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

it('rejects an equal-metadata rewrite during a worker and removes its unpublished output', async () => {
  const ready = gate();
  const entered = gate();
  const worker = vi.fn(async (operation: CsoundPerformanceExecutionRequest) => {
    await writeFile(output(operation), wave(frames));
    entered.resolve();
    await ready.wait;
    return completed(operation);
  });
  const coordinator = setup(worker);
  const canonical = await realpath(request.sourcePath);
  const facts = await stat(canonical, { bigint: true });
  unchangedStats.set(canonical, facts);
  const pending = coordinator.prepare(request);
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
});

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
  const second = coordinator.prepare(request);
  await entered.wait;
  // Both asynchronous verifications must have a chance to join the same worker.
  await new Promise<void>((resolve) => setImmediate(resolve));
  cancel.abort();
  await cancelled;
  finish.resolve();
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

it.skipIf(!requiresAudio && !nativeProbe?.ok)(
  'prepares audible float audio with Blue Engine from and into Unicode paths',
  async () => {
    expect(nativeProbe?.ok, nativeProbe?.message).toBe(true);
    const privateRoot = join(directory, 'Private 部屋');
    await mkdir(privateRoot);
    const coordinator = setup((operation, hooks) => runtime.executeCsound(operation, hooks));
    vi.stubEnv('TMPDIR', privateRoot);
    vi.stubEnv('TEMP', privateRoot);
    vi.stubEnv('TMP', privateRoot);
    const lease = await coordinator
      .prepare({ ...request, targetBpm: 92 })
      .finally(() => vi.unstubAllEnvs());
    held.push(lease);
    expect(dirname(dirname(lease.path))).toBe(privateRoot);
    const metadata = await readAudioFileMetadataHeader(lease.path, true);
    expect(metadata).toMatchObject({
      encodingType: 'IEEE_FLOAT',
      frameCount: Math.round((frames * 100) / 92),
      channels: 1,
      sampleRate: rate,
    });
    const wav = await readFile(lease.path);
    let position = 12;
    while (wav.toString('ascii', position, position + 4) !== 'data') {
      const size = wav.readUInt32LE(position + 4);
      position += 8 + size + (size % 2);
    }
    expect(Math.abs(wav.readFloatLE(position + 8 + 100 * 4))).toBeGreaterThan(0.1);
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
