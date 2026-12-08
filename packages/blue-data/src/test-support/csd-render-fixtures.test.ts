import { describe, expect, it } from 'vite-plus/test';
import { buildWavBytes } from './audio-fixtures';
import { assertExactRenderAudio, decodeWavBuffer } from './csd-render-fixtures';

function decodeFloat64(samples: number[], channels = 2) {
  const bytes = buildWavBytes(channels, 48000, 64, samples.length / channels);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  view.setUint16(20, 3, true);
  samples.forEach((sample, i) => view.setFloat64(44 + i * 8, sample, true));
  return decodeWavBuffer(bytes);
}

const expected = [0.25 + Number.EPSILON, -0.25, 0.5, -1e-20];

describe('native-precision render comparison', () => {
  it('preserves doubles through WAV decoding', () => {
    const wav = decodeFloat64(expected);
    expect(wav).toEqual({
      sampleRate: 48000,
      channels: 2,
      bitsPerSample: 64,
      isFloat: true,
      samples: new Float64Array(expected),
    });
    expect(() => assertExactRenderAudio(wav, decodeFloat64(expected))).not.toThrow();
  });

  it.each([
    [0, 0.25, 'frame 0, channel 0'],
    [3, 0, 'frame 1, channel 1'],
  ] as const)('detects a one-sample change at index %d', (index, sample, location) => {
    const changed = [...expected];
    changed[index] = sample;
    expect(() => assertExactRenderAudio(decodeFloat64(expected), decodeFloat64(changed))).toThrow(
      location,
    );
  });

  it('rejects a short tail, a channel difference and a sample rate difference', () => {
    const wav = decodeFloat64(expected);
    expect(() => assertExactRenderAudio(wav, decodeFloat64(expected.slice(0, 2)))).toThrow(
      'frame counts',
    );
    expect(() => assertExactRenderAudio(wav, decodeFloat64(expected, 1))).toThrow('channel counts');
    expect(() => assertExactRenderAudio(wav, { ...wav, sampleRate: 44100 })).toThrow(
      'sample rates',
    );
    expect(() => assertExactRenderAudio(wav, { ...wav, samples: wav.samples.subarray(1) })).toThrow(
      'whole number of frames',
    );
  });

  it.each([NaN, Infinity, -Infinity])('rejects non-finite sample %s in either render', (sample) => {
    const wav = decodeFloat64(expected);
    const invalid = decodeFloat64([sample, ...expected.slice(1)]);
    expect(() => assertExactRenderAudio(wav, invalid)).toThrow('Non-finite actual sample');
    expect(() => assertExactRenderAudio(invalid, wav)).toThrow('Non-finite expected sample');
    expect(() => assertExactRenderAudio(invalid, invalid)).toThrow('frame 0, channel 0');
  });
});
