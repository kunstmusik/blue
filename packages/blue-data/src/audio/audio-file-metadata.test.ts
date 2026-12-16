import { describe, expect, it } from 'vite-plus/test';

import { parseAudioFileMetadata, AudioFileMetadataError } from './audio-file-metadata';
import {
  buildWavBytes,
  buildAiffBytes,
  buildAifcBytes,
  buildExtensibleWavBytes,
} from '../test-support/audio-fixtures';

describe('parseAudioFileMetadata', () => {
  describe('WAV', () => {
    it('parses stereo 44100Hz 16-bit WAV with full metadata', () => {
      const bytes = buildWavBytes(2, 44100, 16, 44100);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('WAV');
      expect(meta.channels).toBe(2);
      expect(meta.sampleRate).toBe(44100);
      expect(meta.bitsPerSample).toBe(16);
      expect(meta.frameCount).toBe(44100);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
      expect(meta.byteLength).toBe(bytes.length);
      expect(meta.encodingType).toBe('PCM');
      expect(meta.isBigEndian).toBe(false);
      expect(meta.unavailableFields).toEqual([]);
    });

    it('parses mono 48000Hz 24-bit WAV', () => {
      const bytes = buildWavBytes(1, 48000, 24, 96000);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.channels).toBe(1);
      expect(meta.sampleRate).toBe(48000);
      expect(meta.bitsPerSample).toBe(24);
      expect(meta.frameCount).toBe(96000);
      expect(meta.durationSeconds).toBeCloseTo(2.0, 5);
      expect(meta.byteLength).toBe(bytes.length);
      expect(meta.encodingType).toBe('PCM');
      expect(meta.isBigEndian).toBe(false);
    });

    it('parses 6-channel 96000Hz WAV', () => {
      const bytes = buildWavBytes(6, 96000, 16, 96000);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.channels).toBe(6);
      expect(meta.sampleRate).toBe(96000);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
    });

    it.each([
      [44100, 24, 1, 'PCM'],
      [96000, 16, 1, 'PCM'],
      [96000, 32, 3, 'IEEE_FLOAT'],
    ] as const)('reads %i Hz %i-bit extensible WAV metadata', (sampleRate, bits, tag, encoding) => {
      const bytes = buildExtensibleWavBytes(2, sampleRate, bits, 19, tag);
      const header = new DataView(bytes.buffer);
      if (bits === 24) header.setUint16(38, 20, true);
      expect(parseAudioFileMetadata(bytes)).toMatchObject({
        channels: 2,
        sampleRate,
        bitsPerSample: bits,
        frameCount: 19,
        durationSeconds: 19 / sampleRate,
        encodingType: encoding,
      });
    });

    it.each([
      ['wrong GUID tail', 58, 0],
      ['nonzero high GUID bits', 46, 1],
      ['undersized extension', 36, 21],
      ['overstated extension', 36, 23],
      ['impossible valid-bit count', 38, 25],
    ] as const)('does not identify extensible PCM with %s', (_name, offset, value) => {
      const bytes = buildExtensibleWavBytes(2, 44100, 24, 2);
      bytes[offset] = value;
      expect(parseAudioFileMetadata(bytes).encodingType).toBe('UNKNOWN');
    });

    it('handles zero-length data chunk', () => {
      const bytes = buildWavBytes(2, 44100, 16, 0);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('WAV');
      expect(meta.channels).toBe(2);
      expect(meta.sampleRate).toBe(44100);
      expect(meta.frameCount).toBe(0);
      expect(meta.durationSeconds).toBe(0);
      expect(meta.unavailableFields).toEqual([]);
    });

    it('reports duration fields as unavailable when the data chunk is absent', () => {
      const bytes = buildWavBytes(2, 44100, 16, 0);
      bytes.set([0x4a, 0x55, 0x4e, 0x4b], 36); // JUNK instead of data

      const meta = parseAudioFileMetadata(bytes);

      expect(meta.channels).toBe(2);
      expect(meta.sampleRate).toBe(44100);
      expect(meta.unavailableFields).toEqual(['frameCount', 'durationSeconds']);
    });
  });

  describe('AIFF', () => {
    it('parses stereo 44100Hz 16-bit AIFF with full metadata', () => {
      const bytes = buildAiffBytes(2, 44100, 16, 44100);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('AIFF');
      expect(meta.channels).toBe(2);
      expect(meta.sampleRate).toBe(44100);
      expect(meta.bitsPerSample).toBe(16);
      expect(meta.frameCount).toBe(44100);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
      expect(meta.byteLength).toBe(bytes.length);
      expect(meta.encodingType).toBe('PCM');
      expect(meta.isBigEndian).toBe(true);
    });

    it('parses the normalized 80-bit 44100Hz value written by Csound AIFF files', () => {
      const bytes = buildAiffBytes(2, 44100, 16, 5_194_048);
      // Standard extended-float representation observed in Csound output:
      // 0x400e ac440000 00000000.
      bytes.set([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0], 28);

      const meta = parseAudioFileMetadata(bytes);

      expect(meta.sampleRate).toBe(44100);
      expect(meta.durationSeconds).toBeCloseTo(117.778866, 5);
    });

    it('parses mono 48000Hz AIFF', () => {
      const bytes = buildAiffBytes(1, 48000, 16, 48000);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.channels).toBe(1);
      expect(meta.sampleRate).toBe(48000);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
    });

    it('parses 8000Hz AIFF', () => {
      const bytes = buildAiffBytes(1, 8000, 8, 8000);
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.channels).toBe(1);
      expect(meta.sampleRate).toBe(8000);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
    });
  });

  describe('AIFC', () => {
    it('parses AIFC with NONE compression (big-endian PCM)', () => {
      const bytes = buildAifcBytes(2, 44100, 16, 44100, 'NONE');
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('AIFC');
      expect(meta.channels).toBe(2);
      expect(meta.sampleRate).toBe(44100);
      expect(meta.bitsPerSample).toBe(16);
      expect(meta.frameCount).toBe(44100);
      expect(meta.durationSeconds).toBeCloseTo(1.0, 5);
      expect(meta.byteLength).toBe(bytes.length);
      expect(meta.encodingType).toBe('PCM');
      expect(meta.isBigEndian).toBe(true);
    });

    it('parses AIFC with sowt compression (little-endian PCM)', () => {
      const bytes = buildAifcBytes(2, 44100, 16, 44100, 'sowt');
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('AIFC');
      expect(meta.encodingType).toBe('PCM');
      expect(meta.isBigEndian).toBe(false);
    });

    it('parses AIFC with fl32 compression (IEEE_FLOAT)', () => {
      const bytes = buildAifcBytes(2, 48000, 32, 48000, 'fl32');
      const meta = parseAudioFileMetadata(bytes);

      expect(meta.format).toBe('AIFC');
      expect(meta.encodingType).toBe('IEEE_FLOAT');
      expect(meta.isBigEndian).toBe(true);
    });
  });

  describe('error handling', () => {
    it('rejects empty data', () => {
      expect(() => parseAudioFileMetadata(new Uint8Array(0))).toThrow(AudioFileMetadataError);
    });

    it('rejects unknown format', () => {
      const bytes = new Uint8Array([0x00, 0x01, 0x02, 0x03, 0, 0, 0, 0, 0, 0, 0, 0]);
      expect(() => parseAudioFileMetadata(bytes)).toThrow(AudioFileMetadataError);
    });

    it('rejects truncated WAV', () => {
      const bytes = buildWavBytes(2, 44100, 16, 100).slice(0, 20);
      expect(() => parseAudioFileMetadata(bytes)).toThrow(AudioFileMetadataError);
    });

    it('rejects RIFF without WAVE', () => {
      const buf = Array.from({ length: 44 }, () => 0);
      buf[0] = 0x52;
      buf[1] = 0x49;
      buf[2] = 0x46;
      buf[3] = 0x46; // RIFF
      buf[8] = 0x58;
      buf[9] = 0x58;
      buf[10] = 0x58;
      buf[11] = 0x58; // XXXX
      expect(() => parseAudioFileMetadata(new Uint8Array(buf))).toThrow(/WAVE/);
    });

    it('rejects FORM without AIFF/AIFC', () => {
      const buf = Array.from({ length: 44 }, () => 0);
      buf[0] = 0x46;
      buf[1] = 0x4f;
      buf[2] = 0x52;
      buf[3] = 0x4d; // FORM
      buf[8] = 0x58;
      buf[9] = 0x58;
      buf[10] = 0x58;
      buf[11] = 0x58; // XXXX
      expect(() => parseAudioFileMetadata(new Uint8Array(buf))).toThrow(/AIFF/);
    });
  });
});
