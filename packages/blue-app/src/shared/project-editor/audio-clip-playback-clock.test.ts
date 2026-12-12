import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from '@blue/data';
import {
  mapClipOutputPhaseToSourceFrame,
  mapClipOutputPhaseToSourcePosition,
  mapClipOutputPhaseToSourceSeconds,
  resolveAudioClipTimeContext,
  resolveClipAudioReaderMode,
} from './audio-clip-playback-clock';

describe('resolveAudioClipTimeContext', () => {
  it('uses an enabled project tempo map directly', () => {
    const data = new BlueData();
    const tempoMap = data.getScore().getTimeContext().getTempoMap();
    tempoMap.setTempo(120);
    tempoMap.setEnabled(true);

    const resolved = resolveAudioClipTimeContext(data, 'clips');
    expect(resolved.getTempoMap().isEnabled()).toBe(true);
    expect(resolved.getTempoMap().getTempoAt(0)).toBe(120);
  });

  it('derives a clips tempo clock when the project tempo map is disabled and bpm != 60', () => {
    const data = new BlueData();
    data.getScore().getTimeContext().getTempoMap().setEnabled(false);
    data.getGlobalOrcSco().setGlobalSco('t 0 120');

    const resolved = resolveAudioClipTimeContext(data, 'clips');
    expect(resolved.getTempoMap().isEnabled()).toBe(true);
    expect(resolved.getTempoMap().getTempoAt(0)).toBe(120);
  });
});

describe('resolveClipAudioReaderMode', () => {
  it('distinguishes all four launcher reader modes and rejects conflicting inputs', () => {
    expect(
      resolveClipAudioReaderMode({
        excerpt: { mode: 'original', endSeconds: 2 },
        prepared: false,
      }),
    ).toBe('direct-excerpt');

    expect(
      resolveClipAudioReaderMode({
        excerpt: undefined,
        prepared: false,
      }),
    ).toBe('direct-legacy');

    expect(
      resolveClipAudioReaderMode({
        excerpt: { mode: 'sync', endSeconds: 2 },
        prepared: true,
      }),
    ).toBe('prepared-excerpt');

    expect(
      resolveClipAudioReaderMode({
        excerpt: { mode: 'original', endSeconds: 2 },
        reverse: true,
      }),
    ).toBe('prepared-excerpt');

    expect(
      resolveClipAudioReaderMode({
        excerpt: undefined,
        prepared: true,
      }),
    ).toBe('prepared-legacy');

    expect(
      resolveClipAudioReaderMode({
        excerpt: undefined,
        pitchRatio: 1.5,
      }),
    ).toBe('prepared-legacy');

    expect(
      resolveClipAudioReaderMode({
        excerpt: { mode: 'sync', endSeconds: 2 },
        prepared: false,
      }),
    ).toBeNull();

    expect(
      resolveClipAudioReaderMode({
        excerpt: undefined,
        prepared: false,
        reverse: true,
      }),
    ).toBeNull();

    expect(
      resolveClipAudioReaderMode({
        excerpt: undefined,
        pitchRatio: 0,
      }),
    ).toBeNull();
  });
});

describe('mapClipOutputPhaseToSourceSeconds — Mode 1: Direct Original Bounded Excerpt', () => {
  it('rounds fileStartTime to the nearest source sample frame (p5) and maps across sample rates', () => {
    // 0.500005 * 48000 = 24000.24 -> rounds to 24000 -> p5 = 0.5
    const result = mapClipOutputPhaseToSourcePosition({
      phaseFrames: 0,
      cycleFrames: 44100,
      outputSampleRate: 44100,
      sourceSampleRate: 48000,
      sourceDuration: 4,
      fileStartTime: 0.500005,
      excerpt: { mode: 'original', endSeconds: 1.5 },
      prepared: false,
    });
    expect(result).toEqual({
      mode: 'direct-excerpt',
      seconds: 0.5,
      frame: 24000,
    });

    // Halfway through a 1-second 44.1 kHz output cycle: 0.5 + 22050 / 44100 = 1.0
    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: 22050,
        cycleFrames: 44100,
        outputSampleRate: 44100,
        sourceSampleRate: 48000,
        sourceDuration: 4,
        fileStartTime: 0.500005,
        excerpt: { mode: 'original', endSeconds: 1.5 },
        prepared: false,
      }),
    ).toBeCloseTo(1.0, 12);
  });

  it('ignores legacy looping flag and hides out-of-bounds or post-end positions', () => {
    const base = {
      cycleFrames: 48000,
      outputSampleRate: 48000,
      sourceSampleRate: 48000,
      sourceDuration: 4,
      fileStartTime: 1.0,
      excerpt: { mode: 'original' as const, endSeconds: 2.0 },
      looping: true,
      prepared: false,
    };

    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 47999 })).toBeCloseTo(
      1 + 47999 / 48000,
      12,
    );
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 48000 })).toBeNull();
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: -1 })).toBeNull();

    // Even if cycleFrames is omitted or exceeds excerpt end, hide at/beyond sourceOutSeconds.
    expect(
      mapClipOutputPhaseToSourceSeconds({
        ...base,
        cycleFrames: undefined,
        phaseFrames: 48000,
      }),
    ).toBeNull();
  });
});

describe('mapClipOutputPhaseToSourceSeconds — Mode 2: Direct Original Legacy Unbounded', () => {
  it('uses unrounded fileStartTime and wraps modulo sourceDuration when looping', () => {
    const start = 1.500005;
    const base = {
      outputSampleRate: 48000,
      sourceSampleRate: 48000,
      sourceDuration: 2.0,
      fileStartTime: start,
      looping: true,
      prepared: false,
    };

    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 0 })).toBeCloseTo(start, 12);
    // 1.500005 + 0.5 = 2.000005 -> wraps to 0.000005
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 24000 })).toBeCloseTo(
      0.000005,
      12,
    );
    // Exact boundary wrap: 1.5 + 0.5 = 2.0 -> 0
    expect(
      mapClipOutputPhaseToSourceSeconds({
        ...base,
        fileStartTime: 1.5,
        phaseFrames: 24000,
      }),
    ).toBe(0);
  });

  it('returns null at or after silent EOF when looping is false', () => {
    const base = {
      outputSampleRate: 48000,
      sourceSampleRate: 48000,
      sourceFrames: 96000, // 2.0 s derived from sourceFrames
      fileStartTime: 1.5,
      looping: false,
      prepared: false,
    };

    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 23999 })).toBeCloseTo(
      1.5 + 23999 / 48000,
      12,
    );
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 24000 })).toBeNull();
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 30000 })).toBeNull();
  });

  it('returns null when source duration and sourceFrames are both missing', () => {
    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: 0,
        outputSampleRate: 48000,
        sourceSampleRate: 48000,
        fileStartTime: 0,
        looping: true,
        prepared: false,
      }),
    ).toBeNull();
  });
});

describe('mapClipOutputPhaseToSourceSeconds — Mode 3: Prepared Bounded Excerpt', () => {
  it('maps proportionally using preparedOutputFrames onto sample-rounded [sourceInFrame, sourceOutFrame] forward', () => {
    // Source excerpt [0.25, 1.25) at 48 kHz -> frames [12000, 60000), length 48000 frames.
    // Stretched to 1.5 s at 44.1 kHz -> preparedOutputFrames = 66150 (different from cycleFrames = 66152).
    const base = {
      cycleFrames: 66152,
      preparedOutputFrames: 66150,
      outputSampleRate: 44100,
      sourceSampleRate: 48000,
      sourceFrames: 96000,
      fileStartTime: 0.25,
      excerpt: { mode: 'sync' as const, endSeconds: 1.25, sourceBpm: 120 },
      looping: true, // Ignored for bounded excerpts
      prepared: true,
    };

    expect(mapClipOutputPhaseToSourcePosition({ ...base, phaseFrames: 0 })).toEqual({
      mode: 'prepared-excerpt',
      seconds: 0.25,
      frame: 12000,
    });

    // Halfway through preparedOutputFrames: 12000 + 0.5 * 48000 = 36000 (0.75 s)
    expect(mapClipOutputPhaseToSourcePosition({ ...base, phaseFrames: 33075 })).toEqual({
      mode: 'prepared-excerpt',
      seconds: 0.75,
      frame: 36000,
    });

    // At or past preparedOutputFrames (silent EOF even if < cycleFrames): hidden
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 66150 })).toBeNull();
    expect(mapClipOutputPhaseToSourceSeconds({ ...base, phaseFrames: 66151 })).toBeNull();
  });

  it('falls back to cycleFrames when preparedOutputFrames is omitted', () => {
    const frame = mapClipOutputPhaseToSourceFrame({
      phaseFrames: 1000,
      cycleFrames: 4000,
      outputSampleRate: 44100,
      sourceSampleRate: 48000,
      sourceDuration: 2,
      fileStartTime: 0.5, // frame 24000
      excerpt: { mode: 'repitch', endSeconds: 1.5 }, // frame 72000
      prepared: true,
    });
    // 24000 + (1000 / 4000) * 48000 = 36000
    expect(frame).toBe(36000);
  });

  it('starts reverse at last frame (sourceOutFrame - 1) and clamps at sourceInFrame', () => {
    // [12000, 60000) at 48 kHz; prepared length 48000 frames (1:1)
    const oneToOne = {
      cycleFrames: 48000,
      preparedOutputFrames: 48000,
      outputSampleRate: 48000,
      sourceSampleRate: 48000,
      sourceFrames: 96000,
      fileStartTime: 0.25,
      excerpt: { mode: 'original' as const, endSeconds: 1.25 },
      reverse: true,
      prepared: true,
    };

    expect(mapClipOutputPhaseToSourceFrame({ ...oneToOne, phaseFrames: 0 })).toBe(59999);
    expect(mapClipOutputPhaseToSourceSeconds({ ...oneToOne, phaseFrames: 0 })).toBeCloseTo(
      59999 / 48000,
      12,
    );
    expect(mapClipOutputPhaseToSourceFrame({ ...oneToOne, phaseFrames: 24000 })).toBe(35999);
    expect(mapClipOutputPhaseToSourceFrame({ ...oneToOne, phaseFrames: 47999 })).toBe(12000);

    // 2x stretched reverse: preparedOutputFrames = 96000; last output frame clamps cleanly to sourceInFrame
    const stretched = { ...oneToOne, cycleFrames: 96000, preparedOutputFrames: 96000 };
    expect(mapClipOutputPhaseToSourceFrame({ ...stretched, phaseFrames: 0 })).toBe(59999);
    expect(mapClipOutputPhaseToSourceFrame({ ...stretched, phaseFrames: 95999 })).toBe(12000);

    // Single-frame excerpt [100, 101) at 100 Hz
    expect(
      mapClipOutputPhaseToSourceFrame({
        phaseFrames: 5,
        cycleFrames: 10,
        preparedOutputFrames: 10,
        outputSampleRate: 100,
        sourceSampleRate: 100,
        sourceFrames: 200,
        fileStartTime: 1.0,
        excerpt: { mode: 'sync', endSeconds: 1.01 },
        reverse: true,
        prepared: true,
      }),
    ).toBe(100);
  });

  it('returns null when excerpt bounds exceed sourceFrames or output length is invalid', () => {
    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: 0,
        cycleFrames: 1000,
        outputSampleRate: 48000,
        sourceSampleRate: 48000,
        sourceFrames: 48000,
        fileStartTime: 0.5,
        excerpt: { mode: 'sync', endSeconds: 1.1 },
        prepared: true,
      }),
    ).toBeNull();

    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: 0,
        outputSampleRate: 48000,
        sourceSampleRate: 48000,
        sourceFrames: 96000,
        fileStartTime: 0.25,
        excerpt: { mode: 'sync', endSeconds: 1.0 },
        prepared: true,
      }),
    ).toBeNull();
  });
});

describe('mapClipOutputPhaseToSourceSeconds — Mode 4: Prepared Legacy Full-File', () => {
  it('applies fileStartTime and wrap/EOF in forward mode for pitch != 1 legacy clips', () => {
    const base = {
      outputSampleRate: 48000,
      sourceSampleRate: 48000,
      sourceDuration: 2.0,
      preparedOutputFrames: 96000,
      cycleFrames: 192000, // 4-second clip cycling a 2-second file
      fileStartTime: 1.25,
      pitchRatio: 1.5,
      prepared: true,
    };

    // Looping wraps across multiple repetitions (phaseFrames > preparedOutputFrames is still valid!)
    expect(mapClipOutputPhaseToSourcePosition({ ...base, looping: true, phaseFrames: 0 })).toEqual({
      mode: 'prepared-legacy',
      seconds: 1.25,
      frame: 60000,
    });
    // 1.25 + 1.0 = 2.25 -> wraps to 0.25
    expect(
      mapClipOutputPhaseToSourceSeconds({ ...base, looping: true, phaseFrames: 48000 }),
    ).toBeCloseTo(0.25, 12);
    // 1.25 + 3.0 = 4.25 -> wraps to 0.25 even with phaseFrames > preparedOutputFrames
    expect(
      mapClipOutputPhaseToSourceSeconds({ ...base, looping: true, phaseFrames: 144000 }),
    ).toBeCloseTo(0.25, 12);

    // Non-looping hits silent EOF at sourceDuration
    expect(
      mapClipOutputPhaseToSourceSeconds({ ...base, looping: false, phaseFrames: 35999 }),
    ).toBeCloseTo(1.25 + 35999 / 48000, 12);
    expect(
      mapClipOutputPhaseToSourceSeconds({ ...base, looping: false, phaseFrames: 36000 }),
    ).toBeNull();
  });

  it('applies the derivative offset and wrap/EOF, and mirrors from the last source frame', () => {
    const base = {
      outputSampleRate: 44100,
      sourceSampleRate: 48000,
      sourceDuration: 2.0,
      preparedOutputFrames: 88200,
      fileStartTime: 0.5,
      reverse: true,
      prepared: true,
    };

    expect(mapClipOutputPhaseToSourceFrame({ ...base, looping: false, phaseFrames: 0 })).toBe(
      71999,
    );
    expect(mapClipOutputPhaseToSourceFrame({ ...base, looping: false, phaseFrames: 44100 })).toBe(
      23999,
    );
    expect(
      mapClipOutputPhaseToSourceSeconds({ ...base, looping: false, phaseFrames: 66150 }),
    ).toBeNull();
    expect(mapClipOutputPhaseToSourceFrame({ ...base, looping: true, phaseFrames: 66150 })).toBe(
      95999,
    );
    expect(mapClipOutputPhaseToSourceFrame({ ...base, looping: true, phaseFrames: 77175 })).toBe(
      83999,
    );
  });

  it('uses the actual rounded derivative length even when source and output rates differ', () => {
    const base = {
      outputSampleRate: 48000,
      sourceSampleRate: 44100,
      sourceFrames: 44101,
      preparedOutputFrames: 48001,
      fileStartTime: 0.25,
      reverse: true,
      prepared: true,
    };
    expect(mapClipOutputPhaseToSourceFrame({ ...base, phaseFrames: 36000 })).toBeCloseTo(0, 6);
    expect(mapClipOutputPhaseToSourceFrame({ ...base, phaseFrames: 36001 })).toBeNull();
    expect(mapClipOutputPhaseToSourceFrame({ ...base, phaseFrames: 36001, looping: true })).toBe(
      44100,
    );
    expect(mapClipOutputPhaseToSourceFrame({ ...base, phaseFrames: 0, fileStartTime: 0 })).toBe(
      44100,
    );
  });

  it('handles fractional interpolated phaseFrames and rejects non-finite inputs', () => {
    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: 22050.5,
        cycleFrames: 44100,
        outputSampleRate: 44100,
        sourceSampleRate: 48000,
        sourceDuration: 2,
        preparedOutputFrames: 88200,
        fileStartTime: 0,
        looping: false,
        reverse: true,
        prepared: true,
      }),
    ).toBeCloseTo(95999 / 48000 - 22050.5 / 44100, 12);

    expect(
      mapClipOutputPhaseToSourceSeconds({
        phaseFrames: Number.NaN,
        outputSampleRate: 44100,
        sourceSampleRate: 48000,
        sourceDuration: 2,
        fileStartTime: 0,
        prepared: false,
      }),
    ).toBeNull();
  });
});
