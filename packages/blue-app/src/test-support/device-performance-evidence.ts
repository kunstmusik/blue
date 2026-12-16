import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

export const coreAudioConverter = fileURLToPath(
  new URL('../../../../scripts/performance/convert-coreaudio-fixture.mjs', import.meta.url),
);
export const coreAudioTraceName = 'coreaudio.trace';

interface CoreAudioCapture {
  device: number;
  sampleRate: number;
  bufferFrames: number;
  matchedFrames: number;
  callbackCount: number;
  closeFade: { startFrame: number; endFrame: number } | null;
  rawSha256: string;
}

export interface DriverCallback {
  deviceFrame: string;
  frames: number;
  deviceTimestampNs: string;
  callbackStartNs: string;
  callbackEndNs: string;
  deadlineNs: string;
  xruns: number;
  discontinuities: number;
}

export interface DriverTrace {
  rawTrace: string;
  complete: boolean;
  droppedEvents: number;
  anchors: Array<{ nativeFrame: string; deviceFrame: string; evidence: string }>;
  callbacks: DriverCallback[];
}

export class Inconclusive extends Error {}

export function requireEvidence(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Inconclusive(message);
}

export function readEvidence<T>(file: string): T {
  requireEvidence(existsSync(file), `Missing ${file}`);
  try {
    return JSON.parse(readFileSync(file, 'utf8')) as T;
  } catch (error) {
    if (error instanceof SyntaxError) throw new Inconclusive(`Invalid JSON in ${file}`);
    throw error;
  }
}

export function attachedEvidence(directory: string, item: string): string {
  requireEvidence(
    typeof item === 'string' && item.trim() !== '' && !isAbsolute(item),
    'Specify a relative evidence path.',
  );
  const path = resolve(directory, item);
  const child = relative(directory, path);
  requireEvidence(
    child && child !== '..' && !child.startsWith(`..${sep}`) && !isAbsolute(child),
    'Evidence must stay in its run directory.',
  );
  requireEvidence(
    existsSync(path) && statSync(path).size > 0,
    `Missing or empty attached evidence ${path}`,
  );
  return path;
}

export function verifyAttachedCoreAudio(directory: string, platform: string, buffer: number) {
  if (!existsSync(join(directory, coreAudioTraceName))) return {};
  requireEvidence(platform === 'darwin', 'The raw AUHAL trace requires a macOS profile.');
  // A dropout can prevent the converter from writing driver.json. The
  // converter checks the raw PCM before it checks the normalized record.
  const checked = spawnSync(
    process.execPath,
    [coreAudioConverter, directory, '--verify', String(buffer)],
    { encoding: 'utf8' },
  );
  if (checked.status === 2)
    return { devicePcmFailure: checked.stderr.trim() || 'AUHAL PCM comparison failed.' };
  requireEvidence(
    checked.status === 0,
    checked.stderr?.trim() || checked.error?.message || 'The raw AUHAL trace could not be checked.',
  );
  return { coreAudio: JSON.parse(checked.stdout) as CoreAudioCapture };
}

export function decimal(value: string): bigint {
  requireEvidence(
    typeof value === 'string' && /^\d+$/.test(value),
    'Expected a lossless unsigned decimal frame, timestamp or identity.',
  );
  return BigInt(value);
}

export function verifyNativeCpu(
  rawThreadTrace: string,
  observation: {
    cpuClock: string;
    sampleRate: number;
    ksmps: number;
    steadyStartFrame: number;
    steadyEndFrame: number;
    steadyThreadCpuNs: string;
  },
  platform: string,
) {
  const clock = platform === 'win32' ? 'GetThreadTimes' : 'CLOCK_THREAD_CPUTIME_ID';
  const capture = readEvidence<{
    clock: string;
    sampleRate: number;
    ksmps: number;
    requestedStartFrame: number;
    requestedEndFrame: number;
    complete: boolean;
    samples: Array<{ frame: number; threadCpuNs: string }>;
  }>(rawThreadTrace);
  requireEvidence(
    capture.complete === true &&
      capture.clock === clock &&
      observation.cpuClock === clock &&
      capture.sampleRate === observation.sampleRate &&
      capture.ksmps === observation.ksmps &&
      capture.requestedStartFrame === observation.steadyStartFrame &&
      capture.requestedEndFrame === observation.steadyEndFrame &&
      capture.samples?.length === 2,
    'The native performing-thread CPU capture does not describe the observed window.',
  );
  const [first, last] = capture.samples;
  const observedCpuNs = decimal(observation.steadyThreadCpuNs);
  requireEvidence(
    first?.frame === observation.steadyStartFrame &&
      last?.frame === observation.steadyEndFrame &&
      observedCpuNs > 0n &&
      decimal(last.threadCpuNs) - decimal(first.threadCpuNs) === observedCpuNs,
    'The native performing-thread CPU samples do not match the observed frames or CPU interval.',
  );
}

export function measureDriver(
  trace: DriverTrace,
  rate: number,
  callbackFrames: number,
  captureFrames: number,
) {
  requireEvidence(
    trace.complete === true && trace.droppedEvents === 0,
    'The driver trace is incomplete or dropped events.',
  );
  const [origin, end] = trace.anchors ?? [];
  requireEvidence(
    trace.anchors?.length === 2 &&
      typeof origin?.evidence === 'string' &&
      origin.evidence.trim() &&
      typeof end?.evidence === 'string' &&
      end.evidence.trim() &&
      origin.evidence !== end.evidence &&
      decimal(origin.nativeFrame) === 0n &&
      decimal(end.nativeFrame) === BigInt(captureFrames),
    'Attach two independently observed driver/native anchors, at frame zero and the capture end.',
  );
  const offset = decimal(origin.deviceFrame);
  const endsAt = decimal(end.deviceFrame);
  requireEvidence(
    endsAt - offset === BigInt(captureFrames),
    'The two measured frame anchors disagree.',
  );
  requireEvidence(
    Array.isArray(trace.callbacks) && trace.callbacks.length > 1,
    'Measured callback rows are missing.',
  );

  const periodNs = (callbackFrames * 1e9) / rate;
  const durations: number[] = [];
  let firstFrame: bigint | undefined;
  let nextFrame = 0n;
  let startNs = 0n;
  let endNs = 0n;
  let previousTimestamp: bigint | undefined;
  let previousDeadline = 0n;
  let missed = 0;
  let xruns = 0;
  let discontinuities = 0;
  let maxTimestampGapNs = 0;
  for (const callback of trace.callbacks) {
    const frame = decimal(callback.deviceFrame);
    const timestamp = decimal(callback.deviceTimestampNs);
    const start = decimal(callback.callbackStartNs);
    const finish = decimal(callback.callbackEndNs);
    const deadline = decimal(callback.deadlineNs);
    requireEvidence(
      callback.frames === callbackFrames &&
        finish > start &&
        deadline > timestamp &&
        Number.isSafeInteger(callback.xruns) &&
        callback.xruns >= 0 &&
        Number.isSafeInteger(callback.discontinuities) &&
        callback.discontinuities >= 0,
      'A driver callback row has invalid timings, period or failure counters.',
    );
    if (previousTimestamp !== undefined) {
      const gap = Number(timestamp - previousTimestamp);
      maxTimestampGapNs = Math.max(maxTimestampGapNs, gap);
      // An interval 1.5 periods or longer indicates a missing whole cycle.
      if (
        frame !== nextFrame ||
        gap <= 0 ||
        gap >= 1.5 * periodNs ||
        deadline <= previousDeadline
      ) {
        discontinuities++;
      }
    } else {
      firstFrame = frame;
      startNs = start;
    }
    const duration = Number(finish - start);
    durations.push(duration);
    if (finish > deadline || duration > Math.ceil(periodNs)) missed++;
    xruns += callback.xruns;
    discontinuities += callback.discontinuities;
    nextFrame = frame + BigInt(callbackFrames);
    previousTimestamp = timestamp;
    previousDeadline = deadline;
    endNs = finish;
  }
  requireEvidence(
    firstFrame !== undefined &&
      firstFrame <= offset &&
      offset < firstFrame + BigInt(callbackFrames) &&
      endsAt <= nextFrame &&
      endsAt > nextFrame - BigInt(callbackFrames),
    'Measured callbacks must cover the entire aligned capture, allowing partial first and last periods.',
  );
  return { durations, startNs, endNs, periodNs, missed, xruns, discontinuities, maxTimestampGapNs };
}

export function sha256(bytes: string | Uint8Array): string {
  return createHash('sha256').update(bytes).digest('hex');
}

export function measurement(metric: Record<string, unknown>) {
  console.log(`BLUE_PERFORMANCE ${JSON.stringify(metric)}`);
}

export function masterFile(path: string, rate: number, blockFrames = 64) {
  requireEvidence(existsSync(path), 'The native master was not captured.');
  const pcm = readFileSync(path);
  requireEvidence(
    pcm.length > 16 &&
      pcm.subarray(0, 8).toString() === 'BLUEMAST' &&
      pcm.readUInt32LE(8) === rate &&
      pcm.readUInt32LE(12) === 2 &&
      (pcm.length - 16) % (8 * 2 * blockFrames) === 0,
    'The BLUEMAST header, channel layout or native block count is invalid.',
  );
  const frames = (pcm.length - 16) / 16;
  return {
    frames,
    sampleRate: rate,
    channels: 2,
    samples: Float64Array.from({ length: frames * 2 }, (_, sample) =>
      pcm.readDoubleLE(16 + sample * 8),
    ),
  };
}

export function percentile99(samples: readonly number[]) {
  const ordered = [...samples].sort((a, b) => a - b);
  return ordered[Math.ceil(samples.length * 0.99) - 1];
}

export function maximum(samples: readonly number[]) {
  return samples.reduce((max, next) => Math.max(max, next), 0);
}
