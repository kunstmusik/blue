import { open } from 'node:fs/promises';
import path from 'node:path';
import { parseAudioFileMetadata } from '@blue/data';
import {
  buildWavBytes,
  buildAiffBytes,
  buildExtensibleWavBytes,
} from '@blue/data/test-support/audio-fixtures';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  fingerprintAudioFileExcerpt,
  hasRecognizedAudioHeader,
  measureAudioExcerptPeak,
  readAudioFileMetadataHeader,
} from './audio-file-metadata';

vi.mock('node:fs/promises', () => ({ open: vi.fn() }));

function mockFile(bytes: Uint8Array, size = bytes.length) {
  const read = vi.fn(async (buffer: Buffer, start: number, length: number, position: number) => {
    const source = bytes.subarray(position, position + length);
    buffer.set(source, start);
    return { bytesRead: source.length, buffer };
  });
  const file = {
    stat: vi.fn(async () => ({ size, isFile: () => true })),
    read,
    close: vi.fn(async () => undefined),
  };
  vi.mocked(open).mockResolvedValue(file as never);
  return file;
}

afterEach(() => vi.resetAllMocks());

describe('bounded audio metadata reads', () => {
  it('measures only the requested native frames and honors Stereo, Left, Right and Mono', async () => {
    const wav = Buffer.from(buildWavBytes(2, 8000, 16, 8));
    wav.writeInt16LE(32767, 44 + 4);
    wav.writeInt16LE(4096, 44 + 8);
    wav.writeInt16LE(-8192, 46 + 8);
    wav.writeInt16LE(32767, 44 + 16);
    const from = 1.1 / 8000;
    const to = 3.7 / 8000;
    for (const [mode, peak] of [
      ['stereo', 0.25],
      ['left', 0.125],
      ['right', 0.25],
      ['mono', 0.0625],
      ['swap', 0.25],
    ] as const) {
      const file = mockFile(wav);
      expect(await measureAudioExcerptPeak('sample.wav', from, to, mode, () => true)).toBe(peak);
      expect(file.read.mock.calls.at(-1)?.slice(2)).toEqual([8, 52]);
    }
  });

  it('recognizes an Ogg Vorbis identification page and rejects a different codec', async () => {
    // First page of a silent stereo stream generated with ffmpeg's anullsrc and Vorbis encoder.
    const page = Buffer.from(
      'T2dnUwACAAAAAAAAAADrLzzwAAAAANBFqc8BHgF2b3JiaXMAAAAAAkSsAAAAAAAAAAAAAAAAAAC7AQ==',
      'base64',
    );
    mockFile(page);
    expect(await hasRecognizedAudioHeader('sample')).toBe(true);
    page.write('theora', 29, 'ascii');
    expect(await hasRecognizedAudioHeader('sample')).toBe(false);
  });
  const aifc = new Uint8Array(42);
  aifc.set(buildAiffBytes(1, 32000, 32, 8));
  aifc.set(Buffer.from('AIFC'), 8);
  new DataView(aifc.buffer).setUint32(4, 34);
  new DataView(aifc.buffer).setUint32(16, 22);
  aifc.set(Buffer.from('fl32'), 38);
  for (const [name, bytes] of [
    ['WAV', buildWavBytes(2, 44100, 16, 8)],
    ['AIFF', buildAiffBytes(2, 48000, 24, 8)],
    ['AIFC', aifc],
  ] as const) {
    it(`matches the existing ${name} metadata interpretation without reading samples`, async () => {
      const file = mockFile(bytes);
      expect(await readAudioFileMetadataHeader('audio')).toEqual(parseAudioFileMetadata(bytes));
      expect(file.close).toHaveBeenCalledOnce();
      expect(file.read.mock.calls.reduce((sum, call) => sum + call[2], 0)).toBeLessThanOrEqual(50);
    });
  }

  it('reads only 44 bytes for a declared 1 GiB WAV and preserves a native Windows path', async () => {
    const bytes = buildWavBytes(2, 48000, 16, 0);
    new DataView(bytes.buffer).setUint32(40, 1024 * 1024 * 1024, true);
    const file = mockFile(bytes, 44 + 1024 * 1024 * 1024);
    const filePath = path.win32.join('C:\\', 'Users', 'Composer', 'large.wav');
    expect(await readAudioFileMetadataHeader(filePath)).toMatchObject({
      frameCount: 268435456,
      byteLength: 44 + 1024 * 1024 * 1024,
    });
    expect(open).toHaveBeenCalledWith(filePath, 'r');
    expect(file.read.mock.calls.map((call) => call[2])).toEqual([12, 8, 16, 8]);
  });

  it('fingerprints only a far WAV excerpt and the GEN01 guard inside a 1 GiB recording', async () => {
    const header = Buffer.from(buildWavBytes(2, 48000, 16, 0));
    const sampleBytes = 1024 * 1024 * 1024;
    header.writeUInt32LE(sampleBytes + 36, 4);
    header.writeUInt32LE(sampleBytes, 40);
    const start = sampleBytes / 4 - 9;
    const file = mockFile(header, header.length + sampleBytes);
    const readHeader = file.read.getMockImplementation()!;
    file.read.mockImplementation((buffer, offset, length, position) => {
      if (position < header.length) return readHeader(buffer, offset, length, position);
      buffer.fill(0x5a, offset, offset + length);
      return Promise.resolve({ bytesRead: length, buffer });
    });

    const revision = await fingerprintAudioFileExcerpt('sparse.wav', start, start + 2);
    expect(revision?.digest).toMatch(/^[a-f0-9]{64}$/);
    expect(file.read.mock.calls.map(([, , length, position]) => [position, length])).toEqual([
      [0, 12],
      [12, 8],
      [20, 16],
      [36, 8],
      [44 + start * 4, 12],
    ]);
  });

  it('verifies and measures a 24-bit stereo WAV with an extensible header', async () => {
    const wav = Buffer.from(buildExtensibleWavBytes(2, 44100, 24, 3));
    wav.writeIntLE(2 ** 21, 68, 3);
    const file = mockFile(wav);
    expect(await readAudioFileMetadataHeader('take.wav', true)).toMatchObject({
      channels: 2,
      sampleRate: 44100,
      frameCount: 3,
      bitsPerSample: 24,
      encodingType: 'PCM',
    });
    expect(file.read.mock.calls.map((call) => call.slice(2))).toEqual([
      [12, 0],
      [8, 12],
      [40, 20],
      [8, 60],
    ]);
    expect(await measureAudioExcerptPeak('take.wav', 0, undefined, 'left', () => true)).toBe(0.25);
    wav[59] = 0;
    expect(await readAudioFileMetadataHeader('take.wav', true)).toBeNull();
  });

  it('fingerprints AIFF samples after a nonzero SSND offset', async () => {
    const comm = Buffer.from(buildAiffBytes(1, 48000, 16, 5));
    const ssnd = Buffer.alloc(16 + 6 + 10);
    ssnd.write('SSND');
    ssnd.writeUInt32BE(ssnd.length - 8, 4);
    ssnd.writeUInt32BE(6, 8);
    const recording = Buffer.concat([comm, ssnd]);
    recording.writeUInt32BE(recording.length - 8, 4);
    const file = mockFile(recording);
    const original = await fingerprintAudioFileExcerpt('excerpt.aiff', 2, 4);
    expect(original?.metadata).toMatchObject({ frameCount: 5, isBigEndian: true });
    expect(file.read.mock.calls.at(-1)?.slice(2)).toEqual([6, comm.length + 16 + 6 + 4]);
    recording.writeInt16BE(77, comm.length + 16 + 6 + 4);
    expect((await fingerprintAudioFileExcerpt('excerpt.aiff', 2, 4))?.digest).not.toBe(
      original?.digest,
    );
  });

  it('seeks past large unrelated chunks, including word padding', async () => {
    const original = buildWavBytes(1, 8000, 16, 4);
    const junkSize = 1_000_001;
    const fmtOffset = 20 + junkSize + 1;
    const read = vi.fn(async (buffer: Buffer, start: number, length: number, position: number) => {
      const chunk =
        position === 0
          ? original.subarray(0, 12)
          : position === 12
            ? Buffer.concat([Buffer.from('JUNK'), Buffer.from([0x41, 0x42, 0x0f, 0])])
            : original.subarray(position - fmtOffset + 12, position - fmtOffset + 12 + length);
      buffer.set(chunk.subarray(0, length), start);
      return { bytesRead: Math.min(length, chunk.length), buffer };
    });
    const file = {
      stat: async () => ({ size: fmtOffset + original.length - 12, isFile: () => true }),
      read,
      close: vi.fn(),
    };
    vi.mocked(open).mockResolvedValue(file as never);
    expect(await readAudioFileMetadataHeader('padded.wav')).toMatchObject({
      sampleRate: 8000,
      frameCount: 4,
    });
    expect(read.mock.calls.map((call) => call[3])).toEqual([
      0,
      12,
      fmtOffset,
      fmtOffset + 8,
      fmtOffset + 24,
    ]);
    expect(file.close).toHaveBeenCalledOnce();
  });

  it('returns unavailable for other codecs and closes the file after read failures', async () => {
    const file = mockFile(new Uint8Array(20));
    expect(await readAudioFileMetadataHeader('other.mp3')).toBeNull();
    file.read.mockRejectedValueOnce(new Error('read failed'));
    await expect(readAudioFileMetadataHeader('broken.wav')).rejects.toThrow('read failed');
    expect(file.close).toHaveBeenCalledTimes(2);
  });
});
