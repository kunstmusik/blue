import type { ProjectAudioOwner } from '../../../../../../shared/audio-player-formats';
import { parseAudioFileMetadata } from '@blue/data';

export interface WaveformCacheEntry {
  key: string;
  filePath: string;
  sourceDurationSeconds?: number;
  pixelSecond: number;
  loading: boolean;
  error?: string;
  channels: Array<{
    min: number[];
    max: number[];
  }>;
}

function readUint32BE(data: Uint8Array, offset: number): number {
  return (
    data[offset] * 0x1000000 +
    data[offset + 1] * 0x10000 +
    data[offset + 2] * 0x100 +
    data[offset + 3]
  );
}

function fourCC(data: Uint8Array, offset: number): string {
  return String.fromCharCode(data[offset], data[offset + 1], data[offset + 2], data[offset + 3]);
}

/** Summarize uncompressed AIFF PCM without relying on Chromium codec support. */
export function summarizeAiffPcmBytes(
  data: Uint8Array,
  pixelSecond: number,
  maxBuckets = Infinity,
): WaveformCacheEntry['channels'] | null {
  if (data.length < 38 || fourCC(data, 0) !== 'FORM' || fourCC(data, 8) !== 'AIFF') {
    return null;
  }

  const metadata = parseAudioFileMetadata(data);
  const bytesPerSample = metadata.bitsPerSample / 8;
  if (![1, 2, 3, 4].includes(bytesPerSample)) return null;

  let sampleDataOffset = -1;
  let offset = 12;
  while (offset + 8 <= data.length) {
    const chunkSize = readUint32BE(data, offset + 4);
    const chunkStart = offset + 8;
    if (fourCC(data, offset) === 'SSND' && chunkStart + 8 <= data.length) {
      sampleDataOffset = chunkStart + 8 + readUint32BE(data, chunkStart);
      break;
    }
    offset = chunkStart + chunkSize + (chunkSize % 2);
  }
  if (sampleDataOffset < 0 || sampleDataOffset >= data.length) return null;

  const frameSize = metadata.channels * bytesPerSample;
  const frameCount = Math.min(
    metadata.frameCount,
    Math.floor((data.length - sampleDataOffset) / frameSize),
  );
  const samplesPerBucket = Math.max(
    1,
    Math.floor(metadata.sampleRate / normalizePixelSecond(pixelSecond)),
    Math.ceil(frameCount / maxBuckets),
  );
  const bucketCount = Math.max(1, Math.ceil(frameCount / samplesPerBucket));
  const channels = Array.from({ length: metadata.channels }, () => ({
    min: Array.from({ length: bucketCount }, () => 1),
    max: Array.from({ length: bucketCount }, () => -1),
  }));
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);

  for (let frame = 0; frame < frameCount; frame++) {
    const bucket = Math.floor(frame / samplesPerBucket);
    for (let channel = 0; channel < metadata.channels; channel++) {
      const sampleOffset =
        sampleDataOffset + (frame * metadata.channels + channel) * bytesPerSample;
      let sample: number;
      if (bytesPerSample === 1) {
        const value = data[sampleOffset];
        sample = (value >= 0x80 ? value - 0x100 : value) / 0x80;
      } else if (bytesPerSample === 2) {
        sample = view.getInt16(sampleOffset, false) / 0x8000;
      } else if (bytesPerSample === 3) {
        const raw =
          data[sampleOffset] * 0x10000 + data[sampleOffset + 1] * 0x100 + data[sampleOffset + 2];
        sample = (raw >= 0x800000 ? raw - 0x1000000 : raw) / 0x800000;
      } else {
        sample = view.getInt32(sampleOffset, false) / 0x80000000;
      }
      channels[channel].min[bucket] = Math.min(channels[channel].min[bucket], sample);
      channels[channel].max[bucket] = Math.max(channels[channel].max[bucket], sample);
    }
  }

  return channels;
}

const waveformCache = new Map<string, WeakRef<WaveformCacheEntry>>();
const waveformFinalizer = new FinalizationRegistry<{
  key: string;
  reference: WeakRef<WaveformCacheEntry>;
}>(({ key, reference }) => {
  // An older result may be finalized after the same key has been reloaded.
  if (waveformCache.get(key) === reference) waveformCache.delete(key);
});
const waveformListeners = new Map<string, Set<(entry: WaveformCacheEntry) => void>>();
const pendingWaveformLoads = new Map<string, WaveformCacheEntry>();
const cancelledLoads = new WeakSet<WaveformCacheEntry>();
const cacheResetListeners = new Set<() => void>();
export const AUDIO_PLAYER_MAX_BUCKETS = 2048;
let cacheGeneration = 0;
let loadQueue: Promise<void> = Promise.resolve();

function deleteWaveformCacheEntry(key: string): void {
  const reference = waveformCache.get(key);
  if (reference) waveformFinalizer.unregister(reference);
  waveformCache.delete(key);
}

function normalizePixelSecond(pixelSecond: number): number {
  if (!Number.isFinite(pixelSecond) || pixelSecond <= 0) {
    return 1;
  }
  return Math.max(1, Math.round(pixelSecond * 1000) / 1000);
}

function emitWaveformUpdate(entry: WaveformCacheEntry): void {
  const listeners = waveformListeners.get(entry.key);
  if (!listeners) {
    return;
  }
  for (const listener of listeners) {
    listener(entry);
  }
}

let sharedAudioContext: AudioContext | null = null;
let sharedAudioContextCtor: typeof AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  const AudioContextCtor =
    globalThis.AudioContext ??
    (globalThis as typeof globalThis & { webkitAudioContext?: typeof AudioContext })
      .webkitAudioContext;
  if (!AudioContextCtor) {
    return null;
  }
  if (
    sharedAudioContext &&
    sharedAudioContextCtor === AudioContextCtor &&
    sharedAudioContext.state !== 'closed'
  ) {
    return sharedAudioContext;
  }
  sharedAudioContext = new AudioContextCtor();
  sharedAudioContextCtor = AudioContextCtor;
  return sharedAudioContext;
}

function closeSharedAudioContext(): void {
  if (!sharedAudioContext) return;
  const ctx = sharedAudioContext;
  sharedAudioContext = null;
  sharedAudioContextCtor = null;
  void ctx.close?.().catch(() => undefined);
}

function normalizeAudioBytes(bytes: unknown): ArrayBuffer | null {
  if (!bytes) {
    return null;
  }

  if (bytes instanceof ArrayBuffer) {
    return bytes;
  }

  if (ArrayBuffer.isView(bytes)) {
    return new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength).slice().buffer;
  }

  if (Array.isArray(bytes)) {
    return Uint8Array.from(bytes).buffer;
  }

  return null;
}

export function buildWaveformCacheKey(key: string, pixelSecond: number): string {
  return `${key}@${normalizePixelSecond(pixelSecond)}`;
}

export function getWaveformCacheEntry(
  key: string,
  pixelSecond?: number,
): WaveformCacheEntry | undefined {
  const cacheKey = pixelSecond === undefined ? key : buildWaveformCacheKey(key, pixelSecond);
  const reference = waveformCache.get(cacheKey);
  const entry = reference?.deref();
  if (reference && !entry) deleteWaveformCacheEntry(cacheKey);
  return entry;
}

export function setWaveformCacheEntry(entry: WaveformCacheEntry): void {
  deleteWaveformCacheEntry(entry.key);
  const reference = new WeakRef(entry);
  waveformCache.set(entry.key, reference);
  waveformFinalizer.register(entry, { key: entry.key, reference }, reference);
  // Mounted views strongly own their current result; the reuse cache does not.
  emitWaveformUpdate(entry);
}

export function getWaveformCacheGeneration(): number {
  return cacheGeneration;
}

export function subscribeWaveformCacheReset(listener: () => void): () => void {
  cacheResetListeners.add(listener);
  return () => {
    cacheResetListeners.delete(listener);
  };
}

export function clearWaveformCache(): void {
  cacheGeneration += 1;
  for (const reference of waveformCache.values()) waveformFinalizer.unregister(reference);
  waveformCache.clear();
  waveformListeners.clear();
  pendingWaveformLoads.clear();
  closeSharedAudioContext();
  for (const listener of cacheResetListeners) listener();
}

export function subscribeWaveformCacheEntry(
  key: string,
  listener: (entry: WaveformCacheEntry) => void,
): () => void {
  const listeners = waveformListeners.get(key) ?? new Set();
  listeners.add(listener);
  waveformListeners.set(key, listeners);

  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && waveformListeners.get(key) === listeners) {
      waveformListeners.delete(key);
      const pending = pendingWaveformLoads.get(key);
      if (pending) {
        cancelledLoads.add(pending);
        pendingWaveformLoads.delete(key);
        if (getWaveformCacheEntry(key) === pending) deleteWaveformCacheEntry(key);
      }
    }
  };
}

export function summarizeWaveformChannels(
  channelData: Float32Array[],
  sampleRate: number,
  pixelSecond: number,
  maxBuckets = Infinity,
): WaveformCacheEntry['channels'] {
  const normalizedPixelSecond = normalizePixelSecond(pixelSecond);

  return channelData.map((samples) => {
    const samplesPerBucket = Math.max(
      1,
      Math.floor(sampleRate / normalizedPixelSecond),
      Math.ceil(samples.length / maxBuckets),
    );
    const bucketCount = Math.max(1, Math.ceil(samples.length / samplesPerBucket));
    const min = Array.from({ length: bucketCount }, () => 0);
    const max = Array.from({ length: bucketCount }, () => 0);

    for (let bucketIndex = 0; bucketIndex < bucketCount; bucketIndex += 1) {
      const start = bucketIndex * samplesPerBucket;
      const end = Math.min(samples.length, start + samplesPerBucket);
      let bucketMin = 1;
      let bucketMax = -1;

      for (let sampleIndex = start; sampleIndex < end; sampleIndex += 1) {
        const sample = samples[sampleIndex] ?? 0;
        if (sample < bucketMin) bucketMin = sample;
        if (sample > bucketMax) bucketMax = sample;
      }

      if (end <= start) {
        bucketMin = 0;
        bucketMax = 0;
      }

      min[bucketIndex] = bucketMin;
      max[bucketIndex] = bucketMax;
    }

    return { min, max };
  });
}

export interface AudioWaveformOverview {
  channels: WaveformCacheEntry['channels'];
  sampleRate: number;
  numberOfChannels: number;
  durationSeconds?: number;
}

function readWaveformData(
  filePath: string,
  pixelSecond: number,
  isCancelled: () => boolean,
  authorized = false,
  maxBuckets = Infinity,
  owner: ProjectAudioOwner = 'score',
  expectedIdentity?: string,
): Promise<AudioWaveformOverview | null> {
  // Only the running job owns file bytes/decoded PCM. Queued jobs hold paths and callbacks.
  const result = loadQueue.then(async () => {
    if (isCancelled()) return null;
    const bytes = normalizeAudioBytes(
      await (authorized
        ? window.blueAPI.readAuthorizedAudioFileBytes(filePath)
        : expectedIdentity === undefined
          ? window.blueAPI.readAudioFileBytes(filePath, owner)
          : window.blueAPI.readAudioFileBytes(filePath, owner, expectedIdentity)),
    );
    if (isCancelled()) return null;
    if (!bytes) throw new Error('Unable to read audio file.');

    let metadata = null;
    try {
      metadata = parseAudioFileMetadata(new Uint8Array(bytes));
    } catch {
      /* Chromium handles other codecs. */
    }
    const aiffChannels = summarizeAiffPcmBytes(new Uint8Array(bytes), pixelSecond, maxBuckets);
    if (aiffChannels && metadata) {
      return {
        channels: aiffChannels,
        sampleRate: metadata.sampleRate,
        numberOfChannels: metadata.channels,
        durationSeconds: metadata.durationSeconds,
      };
    }

    const context = getAudioContext();
    if (!context) throw new Error('AudioContext is unavailable.');
    try {
      // The IPC result belongs to this job; decodeAudioData may detach it without a copy.
      const decoded = await context.decodeAudioData(bytes);
      if (isCancelled()) return null;
      return {
        channels: summarizeWaveformChannels(
          Array.from({ length: decoded.numberOfChannels }, (_, index) =>
            decoded.getChannelData(index),
          ),
          decoded.sampleRate,
          pixelSecond,
          maxBuckets,
        ),
        sampleRate: metadata?.sampleRate ?? decoded.sampleRate,
        numberOfChannels: decoded.numberOfChannels,
        durationSeconds: decoded.duration,
      };
    } catch (error) {
      if (context.state === 'closed' && sharedAudioContext === context) {
        sharedAudioContext = null;
        sharedAudioContextCtor = null;
      }
      throw error;
    }
  });
  loadQueue = result.then(
    () => undefined,
    () => undefined,
  );
  return result;
}

export function loadAudioPlayerWaveform(
  filePath: string,
  isCancelled: () => boolean,
): Promise<AudioWaveformOverview | null> {
  return readWaveformData(
    filePath,
    Number.MAX_SAFE_INTEGER,
    isCancelled,
    true,
    AUDIO_PLAYER_MAX_BUCKETS,
  );
}

export function requestWaveform(
  key: string,
  filePath: string,
  pixelSecond: number,
  owner?: ProjectAudioOwner,
  expectedIdentity?: string,
): WaveformCacheEntry {
  const cacheKey = buildWaveformCacheKey(key, pixelSecond);
  const existing = getWaveformCacheEntry(cacheKey) ?? pendingWaveformLoads.get(cacheKey);
  if (existing) return existing;

  const entry: WaveformCacheEntry = {
    key: cacheKey,
    filePath,
    pixelSecond: normalizePixelSecond(pixelSecond),
    loading: true,
    channels: [],
  };
  const generation = cacheGeneration;
  const isCancelled = () => generation !== cacheGeneration || cancelledLoads.has(entry);
  pendingWaveformLoads.set(cacheKey, entry);
  setWaveformCacheEntry(entry);
  void readWaveformData(
    filePath,
    pixelSecond,
    isCancelled,
    false,
    owner ? 65536 : Infinity,
    owner,
    expectedIdentity,
  )
    .then((result) => {
      if (result && !isCancelled())
        setWaveformCacheEntry({
          ...entry,
          loading: false,
          channels: result.channels,
          sourceDurationSeconds: result.durationSeconds,
        });
    })
    .catch((error: unknown) => {
      if (!isCancelled())
        setWaveformCacheEntry({
          ...entry,
          loading: false,
          error: error instanceof Error ? error.message : String(error),
        });
    })
    .finally(() => {
      if (pendingWaveformLoads.get(cacheKey) === entry) pendingWaveformLoads.delete(cacheKey);
    });
  return entry;
}

export function buildWaveformSegments(
  entry: WaveformCacheEntry,
  options: {
    width: number;
    height: number;
    pixelsPerBeat: number;
    startOffsetBeats?: number;
    sourceStartSeconds?: number;
    sourceSecondsPerPixel?: number;
    sourceSecondsAtPixel?: (pixel: number) => number;
    samplesPerPixel?: number;
    looping?: boolean;
    clipStartPx?: number;
    clipEndPx?: number;
  },
): {
  left: number;
  width: number;
  height: number;
  segments: number[];
  channelOffsets: number[];
  channelHeight: number;
  channelMiddle: number;
} | null {
  const width = Math.max(0, Math.floor(options.width));
  const height = Math.max(1, Math.floor(options.height));
  const pixelsPerBeat = Math.max(1, options.pixelsPerBeat);
  const startOffsetBeats = Math.max(0, options.startOffsetBeats ?? 0);
  const looping = options.looping === true;
  const spp = Math.max(1, Math.min(4, Math.round(options.samplesPerPixel ?? 1)));

  const startX = Math.max(0, Math.floor(options.clipStartPx ?? 0));
  const endX = Math.min(width, Math.ceil(options.clipEndPx ?? width));
  if (endX <= startX || entry.channels.length === 0) return null;

  // Java Blue gives each channel its own equal-height band, using integer
  // geometry for the center so mono and multichannel files scale the same way.
  const channelHeight = Math.floor(height / entry.channels.length);
  const channelMiddle = Math.floor(channelHeight / 2);
  const amplitude = spp > 1 ? Math.max(1, channelMiddle - 1) : channelMiddle;
  const startOffsetPixels = Math.max(0, startOffsetBeats * pixelsPerBeat);
  const segments: number[] = [];
  const channelOffsets: number[] = [];
  const useContinuousProjection =
    options.sourceSecondsPerPixel !== undefined &&
    options.sourceSecondsAtPixel === undefined &&
    Boolean(entry.sourceDurationSeconds);

  for (const [channelIndex, channel] of entry.channels.entries()) {
    const sampleCount = Math.min(channel.min.length, channel.max.length);
    if (sampleCount === 0) continue;
    channelOffsets.push(segments.length);
    const center = channelMiddle + channelIndex * channelHeight;

    if (useContinuousProjection && entry.sourceDurationSeconds) {
      const sppSeconds = options.sourceSecondsPerPixel!;
      const sourceStart = options.sourceStartSeconds ?? 0;
      const stepPx = 1 / spp;
      const colCount = Math.ceil((endX - startX) * spp);
      const xCenterOffset = spp === 1 ? 0.5 : 0.5 * stepPx;
      for (let col = 0; col < colCount; col += 1) {
        const x = startX + col * stepPx;
        const t0 = sourceStart + x * sppSeconds;
        const t1 = t0 + stepPx * sppSeconds;
        const f0 = (t0 * sampleCount) / entry.sourceDurationSeconds;
        const f1 = (t1 * sampleCount) / entry.sourceDurationSeconds;
        if (!looping && f0 >= sampleCount) break;
        const i0 = Math.floor(f0);
        const i1 = Math.floor(f1);
        let min: number;
        let max: number;
        if (i1 > i0) {
          min = Infinity;
          max = -Infinity;
          const limit = looping ? i1 : Math.min(sampleCount - 1, i1);
          const maxSteps = Math.min(limit, i0 + 4096);
          for (let i = Math.max(0, i0); i <= maxSteps; i += 1) {
            const idx = looping ? ((i % sampleCount) + sampleCount) % sampleCount : i;
            const lo = channel.min[idx] ?? 0;
            const hi = channel.max[idx] ?? 0;
            if (lo < min) min = lo;
            if (hi > max) max = hi;
          }
          if (min === Infinity) {
            min = 0;
            max = 0;
          }
        } else {
          const idx0 = looping
            ? ((i0 % sampleCount) + sampleCount) % sampleCount
            : Math.max(0, Math.min(sampleCount - 1, i0));
          const idx1 = looping ? (idx0 + 1) % sampleCount : Math.min(sampleCount - 1, idx0 + 1);
          const frac = Math.max(0, Math.min(1, f0 - i0));
          const min0 = channel.min[idx0] ?? 0;
          const min1 = channel.min[idx1] ?? 0;
          const max0 = channel.max[idx0] ?? 0;
          const max1 = channel.max[idx1] ?? 0;
          min = min0 + (min1 - min0) * frac;
          max = max0 + (max1 - max0) * frac;
        }
        segments.push(
          x - startX + xCenterOffset,
          center - max * amplitude,
          center - min * amplitude,
        );
      }
      continue;
    }

    for (let x = startX; x < endX; x += 1) {
      const seconds =
        options.sourceSecondsAtPixel?.(x) ??
        (options.sourceSecondsPerPixel === undefined
          ? undefined
          : (options.sourceStartSeconds ?? 0) + x * options.sourceSecondsPerPixel);
      let sampleIndex =
        seconds !== undefined && entry.sourceDurationSeconds
          ? Math.floor((seconds * sampleCount) / entry.sourceDurationSeconds)
          : Math.floor(startOffsetPixels + x);
      if (looping) {
        sampleIndex = ((sampleIndex % sampleCount) + sampleCount) % sampleCount;
      } else if (sampleIndex < 0 || sampleIndex >= sampleCount) {
        if (options.sourceSecondsAtPixel) continue;
        break;
      }
      const min = channel.min[sampleIndex] ?? 0;
      const max = channel.max[sampleIndex] ?? 0;
      segments.push(x - startX + 0.5, center - max * channelMiddle, center - min * channelMiddle);
    }
  }
  return segments.length
    ? {
        left: startX,
        width: endX - startX,
        height,
        segments,
        channelOffsets,
        channelHeight,
        channelMiddle,
      }
    : null;
}
