import fs from 'node:fs';
import { parseAudioFileMetadata, type AudioFileMetadata } from '@blue/data';

/** Verify fixed-width WAV/AIFF sample frames without reading the recording or ancillary chunks. */
export function readBoundedAudioHeader(filename: string): AudioFileMetadata {
  const fd = fs.openSync(filename, 'r');
  try {
    const stat = fs.fstatSync(fd);
    if (!stat.isFile()) throw new Error('Expected a regular audio file.');
    const read = (offset: number, length: number): Buffer => {
      const buffer = Buffer.alloc(length);
      for (let filled = 0; filled < length;) {
        const count = fs.readSync(fd, buffer, filled, length - filled, offset + filled);
        if (!count) throw new Error('Incomplete audio header.');
        filled += count;
      }
      return buffer;
    };

    const header = read(0, 12);
    const id = header.toString('ascii', 0, 4);
    const type = header.toString('ascii', 8, 12);
    const wav = id === 'RIFF' && type === 'WAVE';
    if (!wav && !(id === 'FORM' && (type === 'AIFF' || type === 'AIFC')))
      throw new Error('Expected WAV, AIFF, or AIFC.');

    const integer = (buffer: Buffer, offset: number) =>
      wav ? buffer.readUInt32LE(offset) : buffer.readUInt32BE(offset);
    const end = integer(header, 4) + 8;
    if (end < 12 || end > stat.size) throw new Error('Truncated audio container.');
    const layoutId = wav ? 'fmt ' : 'COMM';
    const minimumLayoutLength = wav ? 16 : type === 'AIFC' ? 22 : 18;
    let layout: Buffer | undefined;
    let samples: { header: Buffer; byteCount: number } | undefined;

    // Each step reads only a chunk header. Even very large metadata bodies are skipped.
    let offset = 12;
    for (let chunks = 0; offset + 8 <= end; chunks++) {
      if (chunks === 1024) throw new Error('Too many chunks in the audio container.');
      const chunk = read(offset, 8);
      const chunkId = chunk.toString('ascii', 0, 4);
      const length = integer(chunk, 4);
      const body = offset + 8;
      if (body + length > end) throw new Error('Truncated audio chunk.');
      if (chunkId === layoutId) {
        if (layout) throw new Error('Duplicate audio layout chunk.');
        if (length < minimumLayoutLength) throw new Error('Incomplete audio layout chunk.');
        // Keep all format bytes addressable by the 16-bit WAVEFORMATEX extension size.
        const layoutLength = wav ? Math.min(length, 18 + 0xffff) : minimumLayoutLength;
        const compact = read(body, layoutLength);
        if (wav) chunk.writeUInt32LE(layoutLength, 4);
        else chunk.writeUInt32BE(layoutLength, 4);
        layout = Buffer.concat([chunk, compact], 8 + layoutLength + (layoutLength % 2));
      } else if (chunkId === (wav ? 'data' : 'SSND')) {
        if (samples) throw new Error('Duplicate audio sample chunk.');
        if (wav) {
          samples = { header: chunk, byteCount: length };
        } else {
          if (length < 8) throw new Error('Incomplete AIFF sound chunk.');
          const leadingBytes = read(body, 8).readUInt32BE(0);
          samples = { header: chunk, byteCount: length - 8 - leadingBytes };
        }
      }
      offset = body + length + (length % 2);
    }

    if (!layout || !samples) throw new Error('Could not find the audio layout and sample data.');
    const metadata = parseAudioFileMetadata(Buffer.concat([header, layout, samples.header]));
    const frameBytes = Math.ceil(metadata.bitsPerSample / 8) * metadata.channels;
    const frames = wav ? samples.byteCount / frameBytes : metadata.frameCount;
    if (
      !['PCM', 'IEEE_FLOAT', 'ALAW', 'MULAW'].includes(metadata.encodingType) ||
      !Number.isSafeInteger(metadata.sampleRate) ||
      metadata.sampleRate <= 0 ||
      frameBytes <= 0 ||
      !Number.isSafeInteger(frames) ||
      frames < 1 ||
      frames * frameBytes > samples.byteCount ||
      (wav && layout.readUInt16LE(20) !== frameBytes)
    ) {
      throw new Error('Audio must contain complete frames in a supported fixed-width format.');
    }
    return {
      ...metadata,
      frameCount: frames,
      durationSeconds: frames / metadata.sampleRate,
      byteLength: stat.size,
    };
  } finally {
    fs.closeSync(fd);
  }
}
