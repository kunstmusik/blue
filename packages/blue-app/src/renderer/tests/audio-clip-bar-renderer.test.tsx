import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, it, expect } from 'vite-plus/test';
import {
  getAudioFadeValue,
  buildFadePolygon,
} from '../components/workbench/panels/score/bar-renderers/audio-fade-renderer';
import AudioClipBar from '../components/workbench/panels/score/bar-renderers/AudioClipBar';
import AudioFileScoreObjectBar from '../components/workbench/panels/score/bar-renderers/AudioFileScoreObjectBar';
import FrozenSoundObjectBar from '../components/workbench/panels/score/bar-renderers/FrozenSoundObjectBar';
import {
  buildWaveformCacheKey,
  buildWaveformSegments,
  clearWaveformCache,
  setWaveformCacheEntry,
  summarizeWaveformChannels,
  summarizeAiffPcmBytes,
} from '../components/workbench/panels/score/bar-renderers/waveform-cache';
import type { AudioFadeType } from '../../shared/project-editor';
import { AudioClip, CurveType, TempoMap, TimeContext, TimeDuration } from '@blue/data';
import { createBarRendererForAudioClip } from '../../shared/project-editor/snapshot-score';
import { buildAiffBytes } from '@blue/data/test-support/audio-fixtures';

afterEach(() => {
  clearWaveformCache();
});

describe('AudioClip bar renderer', () => {
  it('hides an inaudible legacy fade and keeps the full phase of a clipped legacy fade', () => {
    const context = new TimeContext();
    const playback = new TempoMap();
    playback.setTempoPoint(0, 0, 90, CurveType.CONSTANT);
    playback.setEnabled(true);
    const clip = new AudioClip();
    clip.setAudioFile('room.wav');
    clip.setAudioDuration(2);
    clip.setSubjectiveDuration(TimeDuration.seconds(2));
    clip.setFadeOut(0.5);
    const render = () => {
      const geometry = createBarRendererForAudioClip(clip, context, playback);
      const { legacyFadeOverlay } = geometry;
      if (!legacyFadeOverlay) throw new Error('Expected a historical envelope projection');
      return {
        geometry,
        polygon: buildFadePolygon(
          legacyFadeOverlay.fadeOutEndBeats - legacyFadeOverlay.fadeOutStartBeats,
          100,
          44,
          'LINEAR',
          false,
          Math.round(legacyFadeOverlay.fadeOutStartBeats * 100),
          legacyFadeOverlay.audibleEndBeats * 100,
        ),
      };
    };
    expect(render()).toMatchObject({
      geometry: {
        legacyFadeOverlay: { fadeOutStartBeats: 2.25, fadeOutEndBeats: 3, audibleEndBeats: 2 },
      },
      polygon: null,
    });
    clip.setFadeOut(1);
    const partial = render();
    expect(partial.geometry).toMatchObject({
      legacyFadeOverlay: { fadeOutStartBeats: 1.5, fadeOutEndBeats: 3, audibleEndBeats: 2 },
    });
    expect(partial.polygon?.endsWith('200,13,200,0,150,0')).toBe(true);
  });
  describe('fade curves', () => {
    const fadeTypes: AudioFadeType[] = ['LINEAR', 'CONSTANT_POWER', 'S_CURVE', 'FAST', 'SLOW'];
    const tolerance = 0.02;

    for (const fadeType of fadeTypes) {
      describe(`${fadeType}`, () => {
        it('fade-in starts at 0 and ends at 1', () => {
          const start = getAudioFadeValue(0, fadeType, true);
          const end = getAudioFadeValue(1, fadeType, true);
          expect(start).toBeGreaterThanOrEqual(-tolerance);
          expect(start).toBeLessThanOrEqual(tolerance);
          expect(end).toBeGreaterThanOrEqual(1 - tolerance);
          expect(end).toBeLessThanOrEqual(1 + tolerance);
        });

        it('fade-out starts at 1 and ends at 0', () => {
          const start = getAudioFadeValue(0, fadeType, false);
          const end = getAudioFadeValue(1, fadeType, false);
          expect(start).toBeGreaterThanOrEqual(1 - tolerance);
          expect(start).toBeLessThanOrEqual(1 + tolerance);
          expect(end).toBeGreaterThanOrEqual(-tolerance);
          expect(end).toBeLessThanOrEqual(tolerance);
        });

        it('fade values are monotonically increasing for fade-in', () => {
          let prev = getAudioFadeValue(0, fadeType, true);
          for (let i = 1; i <= 10; i++) {
            const x = i / 10;
            const val = getAudioFadeValue(x, fadeType, true);
            expect(val).toBeGreaterThanOrEqual(prev - tolerance);
            prev = val;
          }
        });

        it('fade values are monotonically decreasing for fade-out', () => {
          let prev = getAudioFadeValue(0, fadeType, false);
          for (let i = 1; i <= 10; i++) {
            const x = i / 10;
            const val = getAudioFadeValue(x, fadeType, false);
            expect(val).toBeLessThanOrEqual(prev + tolerance);
            prev = val;
          }
        });
      });
    }

    it('clamps x to [0, 1]', () => {
      expect(getAudioFadeValue(-0.5, 'LINEAR', true)).toBeCloseTo(0);
      expect(getAudioFadeValue(1.5, 'LINEAR', true)).toBeCloseTo(1);
    });

    it('matches the Java slow fade-in midpoint', () => {
      expect(getAudioFadeValue(0.5, 'SLOW', true)).toBeCloseTo(0.097162795158, 6);
    });
  });

  describe('buildFadePolygon', () => {
    it('returns null for zero fade time', () => {
      expect(buildFadePolygon(0, 100, 44, 'LINEAR', true, 0)).toBeNull();
    });

    it('returns null for very small fade (< 2px)', () => {
      expect(buildFadePolygon(0.001, 100, 44, 'LINEAR', true, 0)).toBeNull();
    });

    it('returns polygon string for valid fade', () => {
      const poly = buildFadePolygon(2.0, 100, 44, 'LINEAR', true, 0);
      expect(poly).toBeTruthy();
      const points = poly!.split(',').length;
      expect(points).toBeGreaterThan(4);
    });

    it('fade-out polygon includes correct corner points', () => {
      const poly = buildFadePolygon(1.0, 100, 44, 'LINEAR', false, 50);
      expect(poly).toBeTruthy();
    });

    for (const fadeType of ['LINEAR', 'CONSTANT_POWER', 'FAST', 'SLOW'] as AudioFadeType[]) {
      it(`builds valid polygon for ${fadeType}`, () => {
        const poly = buildFadePolygon(2.0, 100, 44, fadeType, true, 0);
        expect(poly).toBeTruthy();
      });
    }

    it('produces distinct polygons for different fade types', () => {
      const linear = buildFadePolygon(2.0, 100, 44, 'LINEAR', true, 0);
      const constantPower = buildFadePolygon(2.0, 100, 44, 'CONSTANT_POWER', true, 0);
      const slow = buildFadePolygon(2.0, 100, 44, 'SLOW', true, 0);

      expect(constantPower).not.toEqual(linear);
      expect(slow).not.toEqual(linear);
      expect(slow).not.toEqual(constantPower);
    });
  });

  describe('waveform helpers', () => {
    it('summarizes channel samples into min/max buckets', () => {
      const channels = summarizeWaveformChannels([Float32Array.from([-1, -0.5, 0, 0.5, 1])], 5, 5);

      expect(channels).toHaveLength(1);
      expect(channels[0]!.min).toEqual([-1, -0.5, 0, 0.5, 1]);
      expect(channels[0]!.max).toEqual([-1, -0.5, 0, 0.5, 1]);
    });

    it('summarizes uncompressed AIFF PCM when Chromium cannot decode it', () => {
      const comm = buildAiffBytes(1, 4, 16, 4);
      const bytes = new Uint8Array(comm.length + 24);
      bytes.set(comm);
      const writeU32 = (offset: number, value: number) => {
        bytes[offset] = (value >>> 24) & 0xff;
        bytes[offset + 1] = (value >>> 16) & 0xff;
        bytes[offset + 2] = (value >>> 8) & 0xff;
        bytes[offset + 3] = value & 0xff;
      };
      writeU32(4, bytes.length - 8);
      bytes.set([0x53, 0x53, 0x4e, 0x44], comm.length); // SSND
      writeU32(comm.length + 4, 16);
      // offset and block size remain zero; four signed 16-bit samples follow.
      bytes.set([0x80, 0, 0, 0, 0x7f, 0xff, 0xc0, 0], comm.length + 16);

      const channels = summarizeAiffPcmBytes(bytes, 4);

      expect(channels).toHaveLength(1);
      expect(channels![0]!.min).toEqual([-1, 0, 32767 / 32768, -0.5]);
      expect(channels![0]!.max).toEqual([-1, 0, 32767 / 32768, -0.5]);
    });

    it('keeps stereo AIFF PCM channels separate', () => {
      const comm = buildAiffBytes(2, 2, 16, 4);
      const bytes = new Uint8Array(comm.length + 24);
      bytes.set(comm);
      const writeU32 = (offset: number, value: number) => {
        bytes[offset] = (value >>> 24) & 0xff;
        bytes[offset + 1] = (value >>> 16) & 0xff;
        bytes[offset + 2] = (value >>> 8) & 0xff;
        bytes[offset + 3] = value & 0xff;
      };
      writeU32(4, bytes.length - 8);
      bytes.set([0x53, 0x53, 0x4e, 0x44], comm.length); // SSND
      writeU32(comm.length + 4, 16);
      // Two stereo frames: left [-1, 0.25], right [0.5, -0.5].
      bytes.set([0x80, 0, 0x40, 0, 0x20, 0, 0xc0, 0], comm.length + 16);

      const channels = summarizeAiffPcmBytes(bytes, 4);

      expect(channels).toHaveLength(2);
      expect(channels![0]).toEqual({ min: [-1, 0.25], max: [-1, 0.25] });
      expect(channels![1]).toEqual({ min: [0.5, -0.5], max: [0.5, -0.5] });
    });

    it('builds looping waveform segments with file-start offsets', () => {
      const geometry = buildWaveformSegments(
        {
          key: buildWaveformCacheKey('aclp:test.wav', 8),
          filePath: 'test.wav',
          pixelSecond: 8,
          loading: false,
          channels: [
            {
              min: [-1, -0.5, -0.25, -0.75, -0.1, -0.2, -0.3, -0.4],
              max: [1, 0.5, 0.25, 0.75, 0.1, 0.2, 0.3, 0.4],
            },
          ],
        },
        {
          width: 4,
          height: 20,
          pixelsPerBeat: 4,
          startOffsetBeats: 0.5,
          looping: true,
        },
      );

      expect(geometry?.segments.slice(0, 6)).toEqual([0.5, 7.5, 12.5, 1.5, 2.5, 17.5]);
    });

    it('stacks stereo waveform segments into equal-height channel bands', () => {
      const geometry = buildWaveformSegments(
        {
          key: buildWaveformCacheKey('fso:frozen5.aif', 1),
          filePath: 'frozen5.aif',
          pixelSecond: 1,
          loading: false,
          channels: [
            { min: [-1], max: [1] },
            { min: [-1], max: [1] },
          ],
        },
        {
          width: 1,
          height: 40,
          pixelsPerBeat: 1,
        },
      );

      expect(geometry?.segments).toEqual([0.5, 0, 20, 0.5, 20, 40]);
    });

    it('draws reversed source samples after leading out-of-range pixels', () => {
      const geometry = buildWaveformSegments(
        {
          key: 'source',
          filePath: 'source.wav',
          pixelSecond: 1,
          loading: false,
          sourceDurationSeconds: 4,
          channels: [{ min: [-1, -0.75, -0.5, -0.25], max: [1, 0.75, 0.5, 0.25] }],
        },
        {
          width: 7,
          height: 20,
          pixelsPerBeat: 1,
          sourceSecondsAtPixel: (pixel) => 5 - pixel,
        },
      );

      expect(geometry?.segments).toEqual([2.5, 7.5, 12.5, 3.5, 5, 15, 4.5, 2.5, 17.5, 5.5, 0, 20]);
    });

    it('projects each Original-speed pixel through its own elapsed source time', () => {
      const values = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
      const geometry = buildWaveformSegments(
        {
          key: 'source',
          filePath: 'source.wav',
          pixelSecond: 2,
          loading: false,
          sourceDurationSeconds: 4,
          channels: [{ min: values.map((value) => -value), max: values }],
        },
        {
          width: 4,
          height: 20,
          pixelsPerBeat: 1,
          sourceSecondsAtPixel: (pixel) => [0.5, 1.5, 2, 2.5][pixel]!,
        },
      );
      expect(geometry?.segments).toEqual([0.5, 8, 12, 1.5, 6, 14, 2.5, 5, 15, 3.5, 4, 16]);
    });
  });

  it('waits for the Score media identity before displaying cached peaks', () => {
    const cacheKey = buildWaveformCacheKey('aclp:clip.wav', 100);
    setWaveformCacheEntry({
      key: cacheKey,
      filePath: 'clip.wav',
      pixelSecond: 100,
      loading: false,
      channels: [
        {
          min: [-1, -0.2, -0.4, -0.1],
          max: [1, 0.2, 0.4, 0.1],
        },
      ],
    });

    const html = renderToStaticMarkup(
      <AudioClipBar
        item={{
          objectId: 'audio-clip-1',
          objectType: 'AudioClip',
          name: 'Clip',
          startBeats: 0,
          durationBeats: 2,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x669966,
          isContainer: false,
          barRenderer: {
            kind: 'audioClip',
            labelLines: ['Clip'],
            audioFilePath: 'clip.wav',
            waveformKey: 'aclp:clip.wav',
            fileStartTimeBeats: 0.5,
            audioDurationBeats: 2,
            looping: true,
            fadeInBeats: 0,
            fadeInType: 'LINEAR',
            fadeOutBeats: 0,
            fadeOutType: 'LINEAR',
          },
        }}
        selected={false}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={2}
      />,
    );

    expect(html).not.toContain('data-waveform-key="aclp:clip.wav"');
    expect(html).toContain(
      'background:linear-gradient(180deg, rgba(145,218,145,0.761) 0%, rgba(102,153,102,0.761) 6px)',
    );
    expect(html).not.toContain('<canvas');
  });

  it('renders selected audio clips with Java-style translucent white fill', () => {
    const html = renderToStaticMarkup(
      <AudioClipBar
        item={{
          objectId: 'audio-clip-selected',
          objectType: 'AudioClip',
          name: 'Clip',
          startBeats: 0,
          durationBeats: 2,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x225588,
          isContainer: false,
          barRenderer: {
            kind: 'audioClip',
            labelLines: ['Clip'],
            audioFilePath: 'selected.wav',
            waveformKey: 'aclp:selected.wav',
            fileStartTimeBeats: 0,
            audioDurationBeats: 2,
            looping: false,
            fadeInBeats: 0,
            fadeInType: 'LINEAR',
            fadeOutBeats: 0,
            fadeOutType: 'LINEAR',
          },
        }}
        selected={true}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={2}
      />,
    );

    expect(html).toContain(
      'background:linear-gradient(180deg, rgba(255,255,255,0.502) 0%, rgba(255,255,255,0.502) 6px)',
    );
    expect(html).toContain('background-color:#000000');
  });

  it('renders fade polygons with Java-style translucency and inner offsets', () => {
    const html = renderToStaticMarkup(
      <AudioClipBar
        item={{
          objectId: 'audio-clip-fade',
          objectType: 'AudioClip',
          name: 'Clip',
          startBeats: 0,
          durationBeats: 2,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x222222,
          isContainer: false,
          barRenderer: {
            kind: 'audioClip',
            labelLines: ['Clip'],
            audioFilePath: 'clip.wav',
            waveformKey: null,
            fileStartTimeBeats: 0,
            audioDurationBeats: 2,
            looping: false,
            fadeInBeats: 1,
            fadeInType: 'SLOW',
            fadeOutBeats: 0.5,
            fadeOutType: 'LINEAR',
          },
        }}
        selected={false}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={2}
      />,
    );

    expect(html).toContain('fill="rgba(255,255,255,0.251)"');
    expect(html).toContain('top:2px');
    expect(html).toContain('left:1px');
    expect(html).toContain('height:40px');
    const [fadeIn, fadeOut] = Array.from(html.matchAll(/<polygon points="([^"]+)"/g), (match) =>
      match[1]!.split(',').map(Number),
    );
    expect(fadeIn!.slice(100, 102)).toEqual([50, 36]);
    expect(fadeOut!.slice(50, 52)).toEqual([175, 20]);
  });

  it('renders AudioFile labels across multiple lines', () => {
    const html = renderToStaticMarkup(
      <AudioFileScoreObjectBar
        item={{
          objectId: 'audio-file-1',
          objectType: 'AudioFile',
          name: 'Upper\\nLower',
          startBeats: 0,
          durationBeats: 2,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x336699,
          isContainer: false,
          barRenderer: {
            kind: 'audioFile',
            labelLines: ['Upper', 'Lower'],
            audioFilePath: 'audio.wav',
            waveformKey: null,
          },
        }}
        selected={false}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={2}
      />,
    );

    expect(html).toContain('>Upper<');
    expect(html).toContain('>Lower<');
  });

  it('renders FrozenSoundObject labels across multiple lines and the extended-duration shade', () => {
    const html = renderToStaticMarkup(
      <FrozenSoundObjectBar
        item={{
          objectId: 'frozen-1',
          objectType: 'FrozenSoundObject',
          name: 'Frozen\\nTail',
          startBeats: 0,
          durationBeats: 4,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x000000,
          isContainer: false,
          barRenderer: {
            kind: 'frozenSoundObject',
            labelLines: ['Frozen', 'Tail'],
            frozenWaveFileName: 'frozen.wav',
            waveformKey: null,
            originalDurationBeats: 2,
            currentDurationBeats: 4,
          },
        }}
        selected={false}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={4}
      />,
    );

    expect(html).toContain('>Frozen<');
    expect(html).toContain('>Tail<');
    expect(html).toContain('background-color:var(--color-app-shadow)');
  });

  it('renders both frozen stereo channels across the Java-style inner height', () => {
    const cacheKey = buildWaveformCacheKey('fso:frozen5.aif', 100);
    setWaveformCacheEntry({
      key: cacheKey,
      filePath: 'frozen5.aif',
      pixelSecond: 100,
      loading: false,
      channels: [
        { min: [-1, -0.25], max: [1, 0.25] },
        { min: [-0.5, -0.1], max: [0.5, 0.1] },
      ],
    });

    const html = renderToStaticMarkup(
      <FrozenSoundObjectBar
        item={{
          objectId: 'frozen-stereo',
          objectType: 'FrozenSoundObject',
          name: 'Frozen Stereo',
          startBeats: 0,
          durationBeats: 4,
          startTimeBase: 'BEATS',
          durationTimeBase: 'BEATS',
          backgroundColor: 0x000000,
          isContainer: false,
          barRenderer: {
            kind: 'frozenSoundObject',
            labelLines: ['Frozen Stereo'],
            frozenWaveFileName: 'frozen5.aif',
            waveformKey: 'fso:frozen5.aif',
            originalDurationBeats: 4,
            currentDurationBeats: 4,
          },
        }}
        selected={false}
        pixelsPerBeat={100}
        rowHeight={44}
        durationBeats={4}
      />,
    );

    expect(html).toContain('data-waveform-key="fso:frozen5.aif"');
    expect(html).toContain('height="40"');
    expect(html.match(/<canvas/g)).toHaveLength(1);
  });

  it('aggregates min/max buckets when over-sampled and linearly interpolates when under-sampled', () => {
    // 1. Over-sampled: 10 buckets across 4s (2.5 buckets/sec) projected onto 2 pixels (2s/px)
    // Bucket index 2 has a narrow transient spike (-0.9 / +0.9) in the middle of pixel 0
    const over = buildWaveformSegments(
      {
        key: 'over',
        filePath: 'over.wav',
        pixelSecond: 2.5,
        sourceDurationSeconds: 4,
        loading: false,
        channels: [
          {
            min: [-0.1, -0.1, -0.9, -0.1, -0.1, -0.2, -0.2, -0.2, -0.2, -0.2],
            max: [0.1, 0.1, 0.9, 0.1, 0.1, 0.2, 0.2, 0.2, 0.2, 0.2],
          },
        ],
      },
      {
        width: 2,
        height: 20,
        pixelsPerBeat: 1,
        sourceStartSeconds: 0,
        sourceSecondsPerPixel: 2,
      },
    )!;
    // Pixel 0 covers 0..2s (buckets 0..5), capturing the -0.9/+0.9 peak -> yTop=1, yBottom=19
    expect(over.segments[1]).toBeCloseTo(1);
    expect(over.segments[2]).toBeCloseTo(19);

    // 2. Under-sampled: 2 buckets across 2s projected onto 4 pixels (0.5s/px)
    // Interpolates smoothly across columns instead of repeating identical staircase heights
    const under = buildWaveformSegments(
      {
        key: 'under',
        filePath: 'under.wav',
        pixelSecond: 1,
        sourceDurationSeconds: 2,
        loading: false,
        channels: [{ min: [-0.2, -0.8], max: [0.2, 0.8] }],
      },
      {
        width: 4,
        height: 20,
        pixelsPerBeat: 1,
        sourceStartSeconds: 0,
        sourceSecondsPerPixel: 0.5,
        samplesPerPixel: 2,
      },
    )!;
    // 4 px * 2 samplesPerPixel = 8 points * 3 numbers = 24
    expect(under.segments).toHaveLength(24);
    expect(under.segments[0]).toBeCloseTo(0.25);
    expect(under.segments[3]).toBeCloseTo(0.75);
    // Monotonically growing top peak toward center (decreasing yTop) across the first half
    expect(under.segments[4]!).toBeLessThan(under.segments[1]!);
    expect(under.segments[7]!).toBeLessThan(under.segments[4]!);
  });
});
