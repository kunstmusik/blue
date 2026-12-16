import { createHash } from 'node:crypto';
import { closeSync, fstatSync, openSync, readSync } from 'node:fs';
import { open, type FileHandle } from 'node:fs/promises';
import {
  parseAudioFileMetadata,
  type AudioClipChannelMode,
  type AudioFileMetadata,
} from '@blue/data';

/** Recognize supported audio in a file whose canonical name supplies no format. */
export async function hasRecognizedAudioHeader(filePath: string): Promise<boolean> {
  if (await readAudioFileMetadataHeader(filePath)) return true;
  const file = await open(filePath, 'r');
  try {
    // An Ogg page starts with 27 fixed bytes and up to 255 lacing values.
    // Identify the first packet's audio codec; video and other Ogg streams share the container.
    const header = Buffer.alloc(27 + 255 + 30);
    const { bytesRead } = await file.read(header, 0, header.length, 0);
    if (
      bytesRead < 28 ||
      header.toString('latin1', 0, 4) !== 'OggS' ||
      header[4] !== 0 ||
      (header[5]! & 3) !== 2 ||
      header[26] === 0
    )
      return false;
    const start = 27 + header[26]!;
    const packet = header.subarray(start, Math.min(bytesRead, start + header[27]!));
    return (
      (packet.length >= 19 && packet.toString('latin1', 0, 8) === 'OpusHead' && packet[9]! > 0) ||
      (packet.length >= 30 &&
        packet.toString('latin1', 0, 7) === '\x01vorbis' &&
        packet.readUInt32LE(7) === 0 &&
        packet[11]! > 0 &&
        packet.readUInt32LE(12) > 0)
    );
  } finally {
    await file.close();
  }
}

interface HeaderRead {
  readonly offset: number;
  readonly length: number;
}

interface AudioHeader {
  readonly metadata: AudioFileMetadata;
  readonly samples?: {
    readonly offset: number;
    readonly frameSize: number;
    readonly header: Buffer;
  };
}

function* scanAudioHeader(
  fileSize: number,
  verifySamples: boolean,
): Generator<HeaderRead, AudioHeader | null, Buffer | null> {
  if (fileSize < 12) return null;
  const header = yield { offset: 0, length: 12 };
  if (!header) return null;
  const container = header.toString('ascii', 8, 12);
  const wav = header.toString('ascii', 0, 4) === 'RIFF' && container === 'WAVE';
  const aiff = header.toString('ascii', 0, 4) === 'FORM' && ['AIFF', 'AIFC'].includes(container);
  if (!wav && !aiff) return null;
  const declaredSize = (wav ? header.readUInt32LE(4) : header.readUInt32BE(4)) + 8;
  if (verifySamples && (declaredSize < 12 || declaredSize > fileSize)) return null;
  const scanEnd = verifySamples ? declaredSize : fileSize;
  let format: Buffer | null = null;
  let data: Buffer | null = null;
  let sampleBytes = 0;
  let sampleOffset: number | undefined;
  let offset = 12;
  let chunks = 0;
  // Bound malformed files with arbitrarily many tiny chunks. Large valid metadata and sample
  // bodies are bypassed with positioned reads, never allocated or read as part of the header.
  while (offset + 8 <= scanEnd) {
    if (++chunks > 1024) return null;
    const chunk = yield { offset, length: 8 };
    if (!chunk) return null;
    const id = chunk.toString('ascii', 0, 4);
    const size = wav ? chunk.readUInt32LE(4) : chunk.readUInt32BE(4);
    const chunkStart = offset + 8;
    if (verifySamples && chunkStart + size > scanEnd) return null;
    if ((wav && id === 'fmt ') || (aiff && id === 'COMM')) {
      if (verifySamples && format) return null;
      const minimum = wav ? 16 : container === 'AIFC' && (verifySamples || size >= 22) ? 22 : 18;
      if (size < minimum) return null;
      // Keep all format bytes addressable by the 16-bit WAVEFORMATEX extension size.
      const length = wav ? Math.min(size, 18 + 0xffff) : minimum;
      const body = yield { offset: chunkStart, length };
      if (!body) return null;
      if (wav) chunk.writeUInt32LE(length, 4);
      else chunk.writeUInt32BE(length, 4);
      format = Buffer.concat([chunk, body], 8 + length + (length % 2));
    } else if (wav && id === 'data') {
      if (verifySamples && sampleOffset !== undefined) return null;
      data = chunk;
      sampleBytes = size;
      sampleOffset = chunkStart;
    } else if (verifySamples && aiff && id === 'SSND') {
      if (size < 8 || sampleOffset !== undefined) return null;
      const prefix = yield { offset: chunkStart, length: 8 };
      if (!prefix) return null;
      const leadingBytes = prefix.readUInt32BE(0);
      sampleBytes = size - 8 - leadingBytes;
      sampleOffset = chunkStart + 8 + leadingBytes;
    }
    offset = chunkStart + size + (size % 2);
  }
  if (!format) return null;
  const layout = Buffer.concat([header, format, ...(wav ? [data ?? Buffer.alloc(8)] : [])]);
  const metadata = { ...parseAudioFileMetadata(layout), byteLength: fileSize };
  if (verifySamples) {
    const frameSize = Math.ceil(metadata.bitsPerSample / 8) * metadata.channels;
    if (
      !['PCM', 'IEEE_FLOAT', 'ALAW', 'MULAW'].includes(metadata.encodingType) ||
      !Number.isSafeInteger(metadata.sampleRate) ||
      sampleOffset === undefined ||
      metadata.sampleRate <= 0 ||
      frameSize <= 0 ||
      metadata.frameCount <= 0 ||
      (wav && (format.readUInt16LE(20) !== frameSize || sampleBytes % frameSize !== 0)) ||
      metadata.frameCount * frameSize > sampleBytes
    )
      return null;
    return { metadata, samples: { offset: sampleOffset, frameSize, header: layout } };
  }
  return { metadata };
}

async function readAudioHeaderFromFile(file: FileHandle, size: number, verifySamples: boolean) {
  const scan = scanAudioHeader(size, verifySamples);
  let next = scan.next();
  while (!next.done) {
    const { offset, length } = next.value;
    const bytes = Buffer.alloc(length);
    next = scan.next(
      (await file.read(bytes, 0, length, offset)).bytesRead === length ? bytes : null,
    );
  }
  return next.value;
}

/** Read WAV/AIFF metadata by seeking over sample data and unrelated chunks. */
export async function readAudioFileMetadataHeader(
  filePath: string,
  verifySamples = false,
): Promise<AudioFileMetadata | null> {
  const file = await open(filePath, 'r');
  try {
    const stat = await file.stat();
    if (!stat.isFile()) return null;
    return (await readAudioHeaderFromFile(file, stat.size, verifySamples))?.metadata ?? null;
  } finally {
    await file.close();
  }
}

function audioSampleReader(
  metadata: AudioFileMetadata,
  bytesPerSample: number,
): ((bytes: Buffer, offset: number) => number) | null {
  const { encodingType, isBigEndian } = metadata;
  if (encodingType === 'PCM' && bytesPerSample >= 1 && bytesPerSample <= 4) {
    if (bytesPerSample === 1 && metadata.format === 'WAV') {
      return (bytes, offset) => (bytes[offset]! - 128) / 128;
    }
    const scale = 2 ** (8 * bytesPerSample - 1);
    return isBigEndian
      ? (bytes, offset) => bytes.readIntBE(offset, bytesPerSample) / scale
      : (bytes, offset) => bytes.readIntLE(offset, bytesPerSample) / scale;
  }
  if (encodingType === 'IEEE_FLOAT') {
    if (bytesPerSample === 4) {
      return isBigEndian
        ? (bytes, offset) => bytes.readFloatBE(offset)
        : (bytes, offset) => bytes.readFloatLE(offset);
    }
    if (bytesPerSample === 8) {
      return isBigEndian
        ? (bytes, offset) => bytes.readDoubleBE(offset)
        : (bytes, offset) => bytes.readDoubleLE(offset);
    }
  }
  if (bytesPerSample === 1 && encodingType === 'ALAW') {
    return (bytes, offset) => {
      const value = bytes[offset]! ^ 0x55;
      const segment = (value >> 4) & 7;
      const magnitude = ((value & 15) << 4) + (segment > 0 ? 264 : 8);
      return ((value & 128 ? 1 : -1) * (magnitude << Math.max(0, segment - 1))) / 32768;
    };
  }
  if (bytesPerSample === 1 && encodingType === 'MULAW') {
    return (bytes, offset) => {
      const value = bytes[offset]! ^ 0xff;
      const magnitude = ((((value & 15) << 3) + 132) << ((value >> 4) & 7)) - 132;
      return ((value & 128 ? -1 : 1) * magnitude) / 32768;
    };
  }
  return null;
}

/** Measures the source frames whose timestamps are in the half-open selection. */
export async function measureAudioExcerptPeak(
  filePath: string,
  start: number,
  end: number | undefined,
  channelMode: AudioClipChannelMode,
  isCurrent: () => boolean,
): Promise<number | null> {
  const file = await open(filePath, 'r');
  try {
    const stat = await file.stat();
    if (!stat.isFile() || !isCurrent()) return null;
    const audio = await readAudioHeaderFromFile(file, stat.size, true);
    if (!audio?.samples || ![1, 2].includes(audio.metadata.channels)) return null;
    const { metadata, samples } = audio;
    const { frameSize, offset } = samples;
    const out = end ?? metadata.durationSeconds;
    if (!Number.isFinite(start) || start < 0 || out <= start || out > metadata.durationSeconds)
      return null;
    const firstFrameAtOrAfter = (seconds: number) => {
      const position = seconds * metadata.sampleRate;
      return Math.ceil(position - 4 * Number.EPSILON * position);
    };
    const firstFrame = firstFrameAtOrAfter(start);
    const lastFrame = firstFrameAtOrAfter(out);
    if (lastFrame <= firstFrame) return null;
    const sampleSize = frameSize / metadata.channels;
    const readSample = audioSampleReader(metadata, sampleSize);
    if (!readSample) return null;
    const chunkFrames = Math.max(1, Math.floor((64 * 1024) / frameSize));
    const buffer = Buffer.allocUnsafe(Math.min(chunkFrames, lastFrame - firstFrame) * frameSize);
    let peak = 0;
    for (let frame = firstFrame; frame < lastFrame; frame += chunkFrames) {
      if (!isCurrent()) return null;
      const length = Math.min(chunkFrames, lastFrame - frame) * frameSize;
      for (let read = 0; read < length;) {
        const position = offset + frame * frameSize + read;
        const { bytesRead } = await file.read(buffer, read, length - read, position);
        if (bytesRead === 0 || !isCurrent()) return null;
        read += bytesRead;
      }
      for (let index = 0; index < length; index += frameSize) {
        const left = readSample(buffer, index);
        let magnitude = Math.abs(left);
        if (metadata.channels === 2 && channelMode !== 'left') {
          const right = readSample(buffer, index + sampleSize);
          if (channelMode === 'right') magnitude = Math.abs(right);
          else if (channelMode === 'mono') magnitude = Math.abs((left + right) / 2);
          else magnitude = Math.max(magnitude, Math.abs(right));
        }
        if (!Number.isFinite(magnitude)) return null;
        peak = Math.max(peak, magnitude);
      }
    }
    return peak;
  } finally {
    await file.close();
  }
}

/** Fingerprint the verified WAV/AIFF frames used by GEN01, including its guard sample. */
export async function fingerprintAudioFileExcerpt(
  filePath: string,
  startFrame: number,
  endFrame: number,
  signal?: AbortSignal,
): Promise<{ metadata: AudioFileMetadata; digest: string } | null> {
  signal?.throwIfAborted();
  const file = await open(filePath, 'r');
  try {
    const facts = await file.stat();
    if (!facts.isFile()) return null;
    const audio = await readAudioHeaderFromFile(file, facts.size, true);
    if (
      !audio?.samples ||
      !Number.isSafeInteger(startFrame) ||
      !Number.isSafeInteger(endFrame) ||
      startFrame < 0 ||
      endFrame <= startFrame ||
      endFrame > audio.metadata.frameCount
    )
      return null;
    const { offset, frameSize, header } = audio.samples;
    const end = offset + Math.min(endFrame + 1, audio.metadata.frameCount) * frameSize;
    let position = offset + startFrame * frameSize;
    const hash = createHash('sha256')
      .update(JSON.stringify([offset, position, end]))
      .update(header);
    const buffer = Buffer.allocUnsafe(Math.min(64 * 1024, end - position));
    while (position < end) {
      signal?.throwIfAborted();
      const { bytesRead } = await file.read(
        buffer,
        0,
        Math.min(buffer.length, end - position),
        position,
      );
      if (bytesRead === 0) return null;
      hash.update(buffer.subarray(0, bytesRead));
      position += bytesRead;
    }
    return { metadata: audio.metadata, digest: hash.digest('hex') };
  } finally {
    await file.close();
  }
}

function readAudioHeader(
  fileSize: number,
  verifySamples: boolean,
  read: (request: HeaderRead) => Buffer | null,
) {
  const scan = scanAudioHeader(fileSize, verifySamples);
  let next = scan.next();
  while (!next.done) next = scan.next(read(next.value));
  return next.value?.metadata ?? null;
}

/** Inspect an in-memory recording with the same container and payload rules as file preflight. */
export function readAudioFileMetadataBytes(bytes: Uint8Array, verifySamples = false) {
  return readAudioHeader(bytes.byteLength, verifySamples, ({ offset, length }) =>
    offset + length > bytes.byteLength
      ? null
      : Buffer.from(bytes.subarray(offset, offset + length)),
  );
}

/** Synchronous positioned reads for the host's preflight before compilation. */
export function readAudioFileMetadataHeaderSync(filePath: string, verifySamples = false) {
  const file = openSync(filePath, 'r');
  try {
    const stat = fstatSync(file);
    if (!stat.isFile()) return null;
    return readAudioHeader(stat.size, verifySamples, ({ offset, length }) => {
      const bytes = Buffer.alloc(length);
      return readSync(file, bytes, 0, length, offset) === length ? bytes : null;
    });
  } finally {
    closeSync(file);
  }
}
