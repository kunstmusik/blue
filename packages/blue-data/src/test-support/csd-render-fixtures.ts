import * as fs from 'fs';
import { Buffer as NodeBuffer } from 'buffer';

export function extractScoreEvents(csd: string): string[] {
  const match = csd.match(/<CsScore>([\s\S]*?)<\/CsScore>/);
  if (!match) {
    throw new Error('CSD is missing a <CsScore> section');
  }

  return match[1]
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('i'));
}

export function extractInstrumentSequence(scoreEvents: string[]): string[] {
  return scoreEvents.map((line) => {
    const match = line.match(/^i\s*"?([^"\s]+)"?/);
    if (!match) {
      throw new Error(`Unable to parse score event: ${line}`);
    }
    return match[1];
  });
}

export function normalizeWhitespace(line: string): string {
  return line
    .replace(/\s+/g, ' ')
    .trim()
    .split(' ')
    .map((token) => {
      if (/^-?\d+\.0+$/.test(token)) {
        return String(Number.parseInt(token, 10));
      }
      return token;
    })
    .join(' ');
}

export function extractCsdSection(
  csd: string,
  tag: 'CsOptions' | 'CsInstruments' | 'CsScore',
): string {
  const match = csd.match(new RegExp(`<${tag}>([\\s\\S]*?)<\\/${tag}>`));
  if (!match) {
    throw new Error(`CSD is missing a <${tag}> section`);
  }
  return match[1];
}

// ─── Optimized vs pruning-disabled render comparison ───

/**
 * Spec 111: optimized and unoptimized disk renders of the same project must
 * differ by no more than this peak residual. Pruning must be inaudible.
 */
export const PRUNE_COMPARISON_PEAK_RESIDUAL_DBFS = -120;

export interface RenderAudioComparison {
  readonly sampleCountsMatch: boolean;
  readonly expectedSampleCount: number;
  readonly actualSampleCount: number;
  /** Peak |a-b| in dBFS; -Infinity for identical buffers. */
  readonly peakResidualDbfs: number;
  readonly withinThreshold: boolean;
}

function toFloat32(samples: ReadonlyArray<number> | Float32Array): Float32Array {
  return samples instanceof Float32Array ? samples : Float32Array.from(samples);
}

export function compareRenderAudio(
  expected: ReadonlyArray<number> | Float32Array,
  actual: ReadonlyArray<number> | Float32Array,
  thresholdDbfs: number = PRUNE_COMPARISON_PEAK_RESIDUAL_DBFS,
): RenderAudioComparison {
  const a = toFloat32(expected);
  const b = toFloat32(actual);
  let peak = 0;
  const min = Math.min(a.length, b.length);
  for (let i = 0; i < min; i++) {
    const delta = Math.abs(a[i] - b[i]);
    if (delta > peak) peak = delta;
  }
  // Length mismatches are reported, not folded into the residual.
  if (a.length !== b.length) peak = Math.max(peak, 1);
  const peakResidualDbfs = peak === 0 ? Number.NEGATIVE_INFINITY : 20 * Math.log10(peak);
  return {
    sampleCountsMatch: a.length === b.length,
    expectedSampleCount: a.length,
    actualSampleCount: b.length,
    peakResidualDbfs,
    withinThreshold: peakResidualDbfs <= thresholdDbfs,
  };
}

/**
 * Asserts the optimized render is audibly identical to the unoptimized
 * reference: identical sample counts (duration preserved) and residual at or
 * below `thresholdDbfs`.
 */
export function assertEquivalentRenderAudio(
  expected: ReadonlyArray<number> | Float32Array,
  actual: ReadonlyArray<number> | Float32Array,
  thresholdDbfs: number = PRUNE_COMPARISON_PEAK_RESIDUAL_DBFS,
): RenderAudioComparison {
  const comparison = compareRenderAudio(expected, actual, thresholdDbfs);
  if (!comparison.sampleCountsMatch) {
    throw new Error(
      `Render sample counts differ: expected ${comparison.expectedSampleCount}, ` +
        `actual ${comparison.actualSampleCount}`,
    );
  }
  if (!comparison.withinThreshold) {
    throw new Error(
      `Render peak residual ${comparison.peakResidualDbfs.toFixed(2)} dBFS exceeds ` +
        `${thresholdDbfs} dBFS threshold`,
    );
  }
  return comparison;
}

// ─── WAV decode and render-comparison helpers (Spec 111 T072) ───

export interface DecodedWav {
  readonly sampleRate: number;
  readonly channels: number;
  readonly bitsPerSample: number;
  readonly isFloat: boolean;
  /** Interleaved samples as doubles. */
  readonly samples: Float64Array;
}

/**
 * Decodes interleaved RIFF WAVE samples as 16-bit PCM values or IEEE 32-bit or
 * 64-bit float values. Double-float renders retain the stock Csound precision.
 */
export function decodeWavBuffer(buffer: Uint8Array): DecodedWav {
  const view = NodeBuffer.from(buffer.buffer, buffer.byteOffset, buffer.byteLength);
  if (view.toString('ascii', 0, 4) !== 'RIFF' || view.toString('ascii', 8, 12) !== 'WAVE') {
    throw new Error('Not a RIFF WAVE file');
  }
  let offset = 12;
  let channels = 0;
  let sampleRate = 0;
  let bitsPerSample = 0;
  let audioFormat = 0;
  let dataStart = -1;
  let dataLength = 0;
  while (offset + 8 <= view.length) {
    const chunkId = view.toString('ascii', offset, offset + 4);
    const chunkSize = view.readUInt32LE(offset + 4);
    if (offset + 8 + chunkSize > view.length) {
      throw new Error(`Truncated WAV ${chunkId} chunk`);
    }
    if (chunkId === 'fmt ') {
      if (chunkSize < 16) throw new Error('Truncated WAV fmt chunk');
      audioFormat = view.readUInt16LE(offset + 8);
      channels = view.readUInt16LE(offset + 10);
      sampleRate = view.readUInt32LE(offset + 12);
      bitsPerSample = view.readUInt16LE(offset + 22);
    } else if (chunkId === 'data') {
      dataStart = offset + 8;
      dataLength = chunkSize;
    }
    offset += 8 + chunkSize + (chunkSize % 2);
  }
  if (dataStart < 0) {
    throw new Error('WAV file has no data chunk');
  }
  const isFloat = audioFormat === 3;
  const isPcm16 = audioFormat === 1 && bitsPerSample === 16;
  if (!isPcm16 && !(isFloat && (bitsPerSample === 32 || bitsPerSample === 64))) {
    throw new Error(`Unsupported WAV sample format: ${bitsPerSample}-bit fmt=${audioFormat}`);
  }
  const bytesPerSample = bitsPerSample / 8;
  if (!sampleRate || !channels || dataLength % (bytesPerSample * channels) !== 0) {
    throw new Error('Invalid WAV sample rate, channels or frame count');
  }
  const count = dataLength / bytesPerSample;
  const samples = new Float64Array(count);
  for (let i = 0; i < count; i++) {
    const sampleOffset = dataStart + i * bytesPerSample;
    if (isPcm16) {
      samples[i] = view.readInt16LE(sampleOffset);
    } else if (bitsPerSample === 32) {
      samples[i] = view.readFloatLE(sampleOffset);
    } else {
      samples[i] = view.readDoubleLE(sampleOffset);
    }
  }
  return {
    sampleRate,
    channels,
    bitsPerSample,
    isFloat,
    samples,
  };
}

export function decodeWavFile(filePath: string): DecodedWav {
  // Node-only test support: this module already hosts fs usage.
  return decodeWavBuffer(fs.readFileSync(filePath));
}

type ExactRenderAudio = Pick<DecodedWav, 'sampleRate' | 'channels' | 'samples'>;

/** Requires equal layout and finite, exactly equal samples. Reports the first difference by zero-based frame and channel. */
export function assertExactRenderAudio(expected: ExactRenderAudio, actual: ExactRenderAudio): void {
  if (expected.sampleRate !== actual.sampleRate) {
    throw new Error(
      `Render sample rates differ: expected ${expected.sampleRate}, actual ${actual.sampleRate}`,
    );
  }
  const channels = expected.channels;
  if (channels !== actual.channels) {
    throw new Error(
      `Render channel counts differ: expected ${channels}, actual ${actual.channels}`,
    );
  }
  if (
    !Number.isSafeInteger(channels) ||
    channels < 1 ||
    expected.samples.length % channels !== 0 ||
    actual.samples.length % channels !== 0
  ) {
    throw new Error('Render samples must form a whole number of frames');
  }
  if (expected.samples.length !== actual.samples.length) {
    throw new Error(
      `Render frame counts differ: expected ${expected.samples.length / channels}, actual ${actual.samples.length / channels}`,
    );
  }
  for (let i = 0; i < expected.samples.length; i++) {
    const a = expected.samples[i];
    const b = actual.samples[i];
    if (Number.isFinite(a) && Number.isFinite(b) && a === b) continue;
    const location = `frame ${Math.floor(i / channels)}, channel ${i % channels}`;
    if (!Number.isFinite(a)) throw new Error(`Non-finite expected sample at ${location}: ${a}`);
    if (!Number.isFinite(b)) throw new Error(`Non-finite actual sample at ${location}: ${b}`);
    throw new Error(`Render samples differ at ${location}: expected ${a}, actual ${b}`);
  }
}

/** Peak residual in dBFS between two interleaved buffers; -Infinity when identical. */
export function peakResidualDbfs(a: Float64Array, b: Float64Array): number {
  if (a.length !== b.length) return 0;
  let peak = 0;
  for (let i = 0; i < a.length; i++) {
    const delta = Math.abs(a[i] - b[i]);
    if (delta > peak) peak = delta;
  }
  return peak === 0 ? Number.NEGATIVE_INFINITY : 20 * Math.log10(peak);
}
