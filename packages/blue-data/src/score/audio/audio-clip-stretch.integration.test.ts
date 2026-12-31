import { spawnSync } from 'node:child_process';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../../blue-data';
import { prepareClipPlayback } from '../../clips/clip-playback';
import { prepareClipPlacement, previewClipPlacement } from '../../clips/scene-placement';
import { TimeDuration } from '../../time/time-duration';
import { TimePosition } from '../../time/time-position';
import { TrackLayerGroup } from '../track/track-layer-group';
import { AudioClip } from './audio-clip';
import { createAudioLayoutManifest } from './audio-layout';
import { AUDIO_CLIP_STRETCH_ORC, getAudioClipStretchBounds } from './audio-clip-stretch';

const csoundVersion = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const hasCsound7 =
  csoundVersion.status === 0 &&
  /Csound version 7\.[01]\b/.test(csoundVersion.stdout + csoundVersion.stderr);

it.runIf(process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
  'has the required stock Csound 7 CLI',
  () => {
    expect(hasCsound7, csoundVersion.stdout + csoundVersion.stderr).toBe(true);
  },
);

type Fixture = { fileName: string; sampleRate: number; channels: 1 | 2; frames: number };

function readPcmWav(bytes: Buffer, channels: 1 | 2 = 2): [Int16Array, Int16Array] {
  expect(bytes.toString('ascii', 0, 4)).toBe('RIFF');
  let cursor = 12;
  while (cursor + 8 <= bytes.length) {
    const length = bytes.readUInt32LE(cursor + 4);
    const chunk = bytes.toString('ascii', cursor, cursor + 4);
    if (chunk === 'fmt ') {
      expect(bytes.readUInt16LE(cursor + 10)).toBe(channels);
      expect(bytes.readUInt16LE(cursor + 22)).toBe(16);
    }
    if (chunk === 'data') {
      const frameBytes = channels * 2;
      const frames = length / frameBytes;
      const left = new Int16Array(frames);
      const right = new Int16Array(channels === 2 ? frames : 0);
      for (let i = 0; i < frames; i++) {
        left[i] = bytes.readInt16LE(cursor + 8 + i * frameBytes);
        if (channels === 2) right[i] = bytes.readInt16LE(cursor + 10 + i * frameBytes);
      }
      return [left, right];
    }
    cursor += 8 + length + (length % 2);
  }
  throw new Error('The Csound render did not contain a PCM data chunk.');
}

function measurePitch(samples: Int16Array, rate: number, from: number, to: number): number {
  const crossings: number[] = [];
  for (let i = Math.max(1, Math.ceil(from * rate)); i < Math.floor(to * rate); i++) {
    const previous = samples[i - 1]!;
    const current = samples[i]!;
    if (previous < 0 && current >= 0) crossings.push(i - current / (current - previous));
  }
  expect(crossings.length).toBeGreaterThan(10);
  return ((crossings.length - 1) * rate) / (crossings.at(-1)! - crossings[0]!);
}

function rms(samples: Int16Array, from: number, to: number): number {
  let sum = 0;
  for (let i = from; i < to; i++) sum += samples[i]! ** 2;
  return Math.sqrt(sum / (to - from));
}

function peak(samples: Int16Array, from: number, to: number): number {
  let maximum = 0;
  for (let i = from; i < to; i++) maximum = Math.max(maximum, Math.abs(samples[i]!));
  return maximum;
}

function maxStep(samples: Int16Array, from: number, to: number): number {
  let maximum = 0;
  for (let i = Math.max(1, from); i < to; i++) {
    maximum = Math.max(maximum, Math.abs(samples[i]! - samples[i - 1]!));
  }
  return maximum;
}

const coldOpcode = `
opcode BlueAudioClipCold, aa, iiiiiii
    iTable, iStart, iEnd, iRate, iChannels, iFull, iEntry xin
    aPosition line 0, iFull, (iEnd - iStart) / iRate
    aSig mincer aPosition, 1, 1, iTable, 1, 1024, 4
    xout aSig, aSig
endop`;

it('validates the independently rounded source-frame interval and bounded table size', () => {
  const source = {
    sourceInSeconds: 10.51 / 44100,
    sourceOutSeconds: 20.49 / 44100,
    sourceSampleRate: 44100,
    sourceFrames: 30,
    channels: 2,
  };
  expect(getAudioClipStretchBounds(source)).toEqual({
    sourceInFrame: 11,
    sourceOutFrame: 20,
    sampleCount: 18,
  });
  expect(() => getAudioClipStretchBounds({ ...source, sourceFrames: 19 })).toThrow(/within/);
  expect(() => getAudioClipStretchBounds({ ...source, sourceOutSeconds: 11.1 / 44100 })).toThrow(
    /nonempty/,
  );
  expect(() =>
    getAudioClipStretchBounds({
      ...source,
      sourceFrames: 2 ** 24,
      sourceOutSeconds: 2 ** 24 / 44100,
    }),
  ).toThrow(/shorter excerpt/);
});

describe.skipIf(!hasCsound7)('stock Csound 7 AudioClip stretch', () => {
  let directory: string;
  let fixtures: Fixture[];

  beforeAll(() => {
    const generator = resolve(
      import.meta.dirname,
      '../../../../../scripts/generate-audio-clip-sync-fixtures.mjs',
    );
    const run = spawnSync(process.execPath, [generator], { encoding: 'utf8' });
    expect(run.status, run.stderr).toBe(0);
    ({ directory, fixtures } = JSON.parse(run.stdout));
  });

  afterAll(() => {
    if (directory) rmSync(directory, { recursive: true, force: true });
  });

  function fixture(name: string, rate: number): Fixture {
    const result = fixtures.find((entry) => entry.fileName === `${name}-${rate}.wav`);
    if (!result) throw new Error(`Missing test fixture ${name} at ${rate} Hz.`);
    return result;
  }

  function render(
    name: string,
    source: Fixture,
    options: {
      outputRate: number;
      passSeconds: number;
      sourceRange?: [number, number];
      entrySeconds?: number;
      passes?: number;
      cold?: boolean;
      scheduleExactSamples?: boolean;
      blockGuard?: boolean;
    },
  ): [Int16Array, Int16Array] {
    const {
      outputRate,
      passSeconds,
      sourceRange = [0, source.frames],
      entrySeconds = 0,
      passes = 1,
      cold = false,
      scheduleExactSamples = false,
      blockGuard = false,
    } = options;
    const csd = join(directory, `${name}.csd`);
    const wav = join(directory, `${name}.wav`);
    // Csound's sample-accurate score insertion floors p2/p3*sr. Center the
    // already-selected frame's number interval to remove decimal roundoff.
    const eventTime = (seconds: number) =>
      scheduleExactSamples ? (Math.round(seconds * outputRate) + 0.25) / outputRate : seconds;
    const playable = passSeconds - entrySeconds;
    const score = Array.from(
      { length: passes },
      (_, index) => `i1 ${eventTime(index * playable)} ${eventTime(playable)}`,
    ).join('\n');
    const mediaPath = join(directory, source.fileName).split(sep).join('/');
    writeFileSync(
      csd,
      `<CsoundSynthesizer>
<CsInstruments>
sr = ${outputRate}
ksmps = 64
nchnls = 2
0dbfs = 1
${AUDIO_CLIP_STRETCH_ORC}
${cold ? coldOpcode : ''}
giSource BlueAudioClipTable "${mediaPath}", ${sourceRange[0]}, ${sourceRange[1]}, ${source.sampleRate}, ${source.channels}
instr 1
    aL, aR ${cold ? 'BlueAudioClipCold' : 'BlueAudioClipRead'} giSource, ${sourceRange[0]}, ${sourceRange[1]}, ${source.sampleRate}, ${source.channels}, ${passSeconds}, ${entrySeconds}${blockGuard ? ', ksmps / sr' : ''}
    outs aL, aR
endin
</CsInstruments>
<CsScore>
${score}
e
</CsScore>
</CsoundSynthesizer>`,
    );
    const args = ['-d', '-m0', '-W', '-s', '-o', wav, csd];
    if (scheduleExactSamples) args.unshift('--sample-accurate');
    const run = spawnSync('csound', args, { encoding: 'utf8' });
    expect(run.status, run.stdout + run.stderr).toBe(0);
    return readPcmWav(readFileSync(wav));
  }

  function renderDirectTrack(
    fixtureName: string,
    profile: 'standard' | 'disk' | 'launcher',
    panning: boolean,
    channels: 1 | 2,
    playback: 'native' | 'excerpt' | 'sync' | 'repitch' | 'reverse' | 'gain' = 'native',
    fadeOut = 0.05,
  ): [Int16Array, Int16Array] {
    const rate = 48000;
    const source = fixture(fixtureName, rate);
    const sourcePath = join(directory, source.fileName);
    const duration = source.frames / rate;
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    data.getMixer().setPanningEnabled(panning);
    data.getScore().getTimeContext().getTempoMap().setEnabled(false);
    data.getGlobalOrcSco().setGlobalSco('t 0 90');
    Object.assign(data.getProjectProperties(), {
      channels: String(channels),
      sampleRate: String(rate),
      ksmps: '64',
      useZeroDbFS: true,
      zeroDbFS: '1',
      useAudioOut: false,
      diskChannels: String(channels),
      diskSampleRate: String(rate),
      diskKsmps: '64',
      diskUseZeroDbFS: true,
      diskZeroDbFS: '1',
    });

    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    clip.setAudioFile(sourcePath);
    clip.setNumChannels(source.channels);
    clip.setAudioDuration(duration);
    clip.setSubjectiveDuration(TimeDuration.seconds(2));
    clip.setFadeIn(0.025);
    clip.setFadeOut(fadeOut);
    const context = data.getScore().getTimeContext();
    const range = { startSeconds: 0, endSeconds: duration };
    if (playback === 'sync' || playback === 'repitch') {
      clip.editTiming(context, { ...range, kind: 'fitBpm', bpm: 120, mode: playback });
    } else if (playback === 'excerpt') {
      clip.editTiming(context, { ...range, kind: 'excerpt' });
    } else if (playback === 'reverse') {
      clip.setReverse(true);
    } else if (playback === 'gain') {
      clip.setGainDb(6);
    }

    const layout = {
      ...createAudioLayoutManifest({
        [sourcePath]: {
          filePath: sourcePath,
          status: 'verified',
          channels: source.channels,
          sampleRate: rate,
          duration,
          frameCount: source.frames,
        },
      }),
      playbackPaths: new Map([[sourcePath, sourcePath.split(sep).join('/')]]),
    };
    const file = join(
      directory,
      `direct-${fixtureName}-${profile}-${panning}-${channels}-${playback}`,
    );
    const csd = `${file}.csd`;
    const wav = `${file}.wav`;
    let text: string;
    if (profile === 'launcher') {
      const scene = data.getClips().addScene();
      const clipId = 'clip-under-test';
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: clipId,
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        mode: 'loop',
        item: clip,
      });
      const prepared = prepareClipPlayback(data, [{ sceneId: scene.id, clipId }], {
        layoutManifest: layout,
      });
      if (!prepared.eligible) throw new Error(prepared.reason);
      const pfields = [...prepared.clips[0]!.events[0]!.pfields];
      pfields[2] = pfields[2]! - 0.5;
      // The host sends numeric p-fields in seconds and provides the binding opcode.
      text = prepared.startup.csdText
        .replace(/^blueClipVoice p1\r?\n/gm, '')
        .replace(/^t 0 90\r?\n/m, '')
        .replace('f 0 z', `i ${pfields.join(' ')}`);
    } else {
      track.push(clip);
      text =
        profile === 'standard' ? data.toCSD(undefined, layout) : data.toDiskCSD(undefined, layout);
    }
    if (playback === 'native') expect(text).toContain('diskin2');
    writeFileSync(csd, text);
    const run = spawnSync('csound', ['-d', '-m0', '-W', '-s', '-o', wav, csd], {
      encoding: 'utf8',
    });
    expect(run.status, run.stdout + run.stderr).toBe(0);
    return readPcmWav(readFileSync(wav), channels);
  }

  it('renders a sub-sample fade-out like a zero-length fade', () => {
    const [noFade] = renderDirectTrack('continuous-tone', 'disk', false, 1, 'excerpt', 0);
    const [subsample] = renderDirectTrack('continuous-tone', 'disk', false, 1, 'excerpt', 0.00001);
    expect(subsample.length).toBe(noFade.length);
    expect(subsample.every((sample, index) => sample === noFade[index])).toBe(true);
  });

  it.each([
    ['standard', false],
    ['standard', true],
    ['disk', false],
    ['disk', true],
  ] as const)(
    'routes unbounded Original audio in the %s CSD with panning=%s and no mixer',
    (profile, panning) => {
      const from = 4800;
      const to = 19200;
      const [monoLeft, monoRight] = renderDirectTrack('continuous-tone', profile, panning, 2);
      const [monoOutput] = renderDirectTrack('continuous-tone', profile, panning, 1);
      expect(rms(monoOutput, from, to)).toBeCloseTo((0.35 * 32767) / Math.SQRT2, 0);
      expect(rms(monoLeft, from, to) / rms(monoOutput, from, to)).toBeCloseTo(
        panning ? 1 / Math.SQRT2 : 1,
        3,
      );
      expect(rms(monoRight, from, to)).toBe(panning ? rms(monoLeft, from, to) : 0);

      const [oppositeLeft, oppositeRight] = renderDirectTrack(
        'opposite-stereo',
        profile,
        panning,
        2,
      );
      expect(rms(oppositeLeft, from, to)).toBeGreaterThan(7000);
      let polarityError = 0;
      for (let frame = from; frame < to; frame++) {
        polarityError = Math.max(
          polarityError,
          Math.abs(oppositeLeft[frame]! + oppositeRight[frame]!),
        );
      }
      expect(polarityError).toBeLessThanOrEqual(2);

      const [left, right] = renderDirectTrack('offset-stereo', profile, panning, 2);
      const [downmix] = renderDirectTrack('offset-stereo', profile, panning, 1);
      expect(measurePitch(left, 48000, 0.1, 0.4)).toBeCloseTo(220, 1);
      expect(measurePitch(right, 48000, 0.1, 0.4)).toBeCloseTo(330, 1);
      expect(rms(left, from, to) / rms(right, from, to)).toBeCloseTo(2, 3);
      let downmixError = 0;
      for (let frame = from; frame < to; frame++) {
        downmixError = Math.max(
          downmixError,
          Math.abs((left[frame]! + right[frame]!) / 2 - downmix[frame]!),
        );
      }
      expect(downmixError).toBeLessThanOrEqual(2);
    },
  );

  it.each(
    (['native', 'excerpt', 'sync', 'repitch', 'reverse', 'gain'] as const).flatMap((playback) =>
      (['standard', 'disk'] as const).map((profile) => ({ playback, profile })),
    ),
  )(
    'routes $playback mono left-only in a $profile CSD with no mixer or panning',
    ({ playback, profile }) => {
      const rate = 48000;
      const [left, right] = renderDirectTrack('continuous-tone', profile, false, 2, playback);
      expect(measurePitch(left, rate, 0.25, 0.75)).toBeCloseTo(
        playback === 'repitch' ? 330 : 440,
        0,
      );
      const leftPeak = peak(left, rate / 4, (3 * rate) / 4);
      expect(leftPeak).toBeGreaterThan(playback === 'gain' ? 20000 : 6000);
      expect(peak(right, 0, right.length)).toBe(0);
    },
  );

  it.each([false, true])(
    'renders the numeric launcher reader without the mixer (panning=%s)',
    (panning) => {
      const from = 4800;
      const to = 19200;
      const [left, right] = renderDirectTrack('continuous-tone', 'launcher', panning, 2);
      const amplitude = (0.35 * 32767) / Math.SQRT2;
      expect(rms(left, from, to)).toBeCloseTo(panning ? amplitude / Math.SQRT2 : amplitude, 0);
      expect(rms(right, from, to)).toBe(panning ? rms(left, from, to) : 0);

      const [asymmetricLeft, asymmetricRight] = renderDirectTrack(
        'offset-stereo',
        'launcher',
        panning,
        2,
      );
      expect(measurePitch(asymmetricLeft, 48000, 0.1, 0.4)).toBeCloseTo(220, 1);
      expect(measurePitch(asymmetricRight, 48000, 0.1, 0.4)).toBeCloseTo(330, 1);
      expect(rms(asymmetricLeft, from, to) / rms(asymmetricRight, from, to)).toBeCloseTo(2, 3);
    },
  );

  it.each([90, 150])('keeps the four-beat mono phrase at 440 Hz at %s BPM', (bpm) => {
    const rate = 48000;
    const passSeconds = (4 * 60) / bpm;
    const [left, right] = render(`phrase-${bpm}`, fixture('four-beat-phrase', 44100), {
      outputRate: rate,
      passSeconds,
    });
    expect(Math.abs(left.length / rate - passSeconds)).toBeLessThan(0.002);
    expect(right).toEqual(left);
    const measured = measurePitch(left, rate, 0.05, (60 / bpm) * 0.7);
    expect(Math.abs(1200 * Math.log2(measured / 440))).toBeLessThan(10);
    for (let beat = 0; beat < 4; beat++) {
      expect(
        peak(
          left,
          Math.round(((beat + 0.2) * rate * 60) / bpm),
          Math.round(((beat + 0.7) * rate * 60) / bpm),
        ),
      ).toBeGreaterThan(8000);
    }
  });

  it('plays the bounded stereo excerpt and its midpoint with the expected frequency pairs and level ratios', () => {
    const rate = 48000;
    const source = fixture('offset-stereo', 44100);
    const passSeconds = 8 / 3;
    const config = {
      outputRate: rate,
      passSeconds,
      sourceRange: [6 * 44100, 8 * 44100] as [number, number],
    };
    const full = render('offset', source, config);
    const entered = render('offset-midpoint', source, { ...config, entrySeconds: passSeconds / 2 });
    expect(full[0].length).toBe(128000);
    expect(entered[0].length).toBe(64000);
    for (const [pcm, from, to, expected] of [
      [full, 0.2, 1.1, [440, 660]],
      [full, 1.55, 2.5, [550, 770]],
      [entered, 0.2, 1.15, [550, 770]],
    ] as const) {
      for (const channel of [0, 1] as const) {
        expect(
          Math.abs(measurePitch(pcm[channel], rate, from, to) - expected[channel]!),
        ).toBeLessThan(1);
      }
      const ratios = pcm.map((samples) =>
        rms(samples, Math.round(from * rate), Math.round(to * rate)),
      );
      expect(Math.abs(20 * Math.log10(ratios[0]! / ratios[1]!) - 20 * Math.log10(2))).toBeLessThan(
        1,
      );
    }
  });

  it.each([
    ['correlated-stereo', 44100, 48000, 1],
    ['opposite-stereo', 48000, 44100, -1],
  ] as const)(
    'keeps the stereo relationship of %s with rate conversion',
    (name, rate, outputRate, polarity) => {
      const [left, right] = render(name, fixture(name, rate), { outputRate, passSeconds: 1.6 });
      let difference = 0;
      for (let i = 0; i < left.length; i++) {
        difference = Math.max(difference, Math.abs(left[i]! - polarity * right[i]!));
      }
      expect(difference).toBeLessThanOrEqual(1);
      expect(Math.abs(measurePitch(left, outputRate, 0.2, 1.45) - 440)).toBeLessThan(1);
    },
  );

  it('keeps drum attacks at the downbeat and around every mapped beat', () => {
    const rate = 48000;
    const [left] = render('drums', fixture('drum-attacks', rate), {
      outputRate: rate,
      passSeconds: 8 / 3,
    });
    expect(left[1]).toBeGreaterThan(2000);
    for (const attack of [0, 32000, 64000, 96000]) {
      expect(peak(left, Math.max(0, attack - 96), attack + 96)).toBeGreaterThan(12000);
    }
  });

  it.each([44100, 48000])('conditions 32 sustained seams at %s Hz and preserves RMS', (rate) => {
    const source = fixture('continuous-tone', rate);
    const nativeStep = Math.ceil(0.35 * 32767 * 2 * Math.sin((Math.PI * 440) / rate));
    const passSeconds = 8 / 3;
    const base = { outputRate: rate, passSeconds, scheduleExactSamples: true };
    const [cold] = render(`cold-${rate}`, source, { ...base, cold: true, passes: 2 });
    const first = Math.round(passSeconds * rate);
    const window = Math.round(0.002 * rate);
    expect(maxStep(cold, first - window, first + window)).toBeGreaterThan(2 * nativeStep);
    const [warm] = render(`seams-${rate}`, source, { ...base, passes: 33 });
    const rmsWindow = Math.round(0.0025 * rate);
    const steady = rms(warm, Math.round(0.1 * rate), Math.round(0.2 * rate));
    expect(Math.abs(warm.length / rate - 33 * passSeconds)).toBeLessThan(0.002);
    for (let pass = 1; pass <= 32; pass++) {
      const seam = Math.round(pass * passSeconds * rate);
      expect(maxStep(warm, seam - window, seam + window), `pass ${pass}`).toBeLessThanOrEqual(
        2 * nativeStep,
      );
      expect(rms(warm, seam - rmsWindow, seam + rmsWindow), `pass ${pass}`).toBeGreaterThanOrEqual(
        steady / 2,
      );
    }
  });
  it.each([44100, 48000])(
    'keeps 32 ordinary Score seams quiet at %s Hz without timing bias',
    (rate) => {
      const source = fixture('continuous-tone', rate);
      const nativeStep = Math.ceil(0.35 * 32767 * 2 * Math.sin((Math.PI * 440) / rate));
      const passSeconds = 8 / 3;
      const [warm] = render(`score-seams-${rate}`, source, {
        outputRate: rate,
        passSeconds,
        blockGuard: true,
        passes: 33,
      });
      const window = Math.round(0.002 * rate);
      const rmsWindow = Math.round(0.0025 * rate);
      const steady = rms(warm, Math.round(0.1 * rate), Math.round(0.2 * rate));
      expect(Math.abs(warm.length / rate - 33 * passSeconds)).toBeLessThan(0.002);
      for (let pass = 1; pass <= 32; pass++) {
        const seam = Math.round(pass * passSeconds * rate);
        expect(maxStep(warm, seam - window, seam + window), `pass ${pass}`).toBeLessThanOrEqual(
          2 * nativeStep,
        );
        expect(
          rms(warm, seam - rmsWindow, seam + rmsWindow),
          `pass ${pass}`,
        ).toBeGreaterThanOrEqual(steady / 2);
      }
    },
  );

  function twoToneScore() {
    const rate = 48000;
    const source = fixture('two-tone', rate);
    const file = join(directory, source.fileName);
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const score = data.getScore();
    const context = score.getTimeContext();
    context.getTempoMap().setEnabled(false);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    score.push(group);
    Object.assign(data.getProjectProperties(), {
      diskChannels: '2',
      diskSampleRate: String(rate),
      diskKsmps: '64',
      diskUseZeroDbFS: true,
      diskZeroDbFS: '1',
    });

    const clip = new AudioClip();
    clip.setAudioFile(file);
    clip.setAudioDuration(source.frames / rate);
    const layout = {
      ...createAudioLayoutManifest({
        [file]: {
          filePath: file,
          status: 'verified',
          channels: source.channels,
          sampleRate: rate,
          frameCount: source.frames,
        },
      }),
      playbackPaths: new Map([[file, file.split(sep).join('/')]]),
    };
    const renderScore = (name: string) => {
      const csd = join(directory, name + '.csd');
      const wav = join(directory, name + '.wav');
      writeFileSync(csd, data.toDiskCSD(undefined, layout));
      const run = spawnSync('csound', ['-d', '-m0', '-W', '-s', '-o', wav, csd], {
        encoding: 'utf8',
      });
      expect(run.status, run.stdout + run.stderr).toBe(0);
      return readPcmWav(readFileSync(wav))[0];
    };
    return { data, context, group, track, clip, rate, renderScore };
  }

  it.each([
    { clock: 'one section at 120 BPM', globalScore: 't 0 120', onset: 0 },
    { clock: '120 BPM after an empty section', globalScore: 's\nt 0 120', onset: 0 },
    {
      clock: '120 BPM after a section at 90 BPM',
      globalScore: 't 0 90\nf0 1.5\ns\nt 0 120',
      onset: 1,
    },
    {
      clock: 'default tempo after a section at 90 BPM',
      globalScore: 't 0 90\nf0 1.5\ns',
      onset: 1,
    },
  ])('plays the full Original excerpt with $clock', ({ globalScore, onset }) => {
    const { data, context, track, clip, rate, renderScore } = twoToneScore();
    clip.editTiming(context, { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
    track.push(clip);
    data.getGlobalOrcSco().setGlobalSco(globalScore);

    const output = renderScore('original-excerpt-tempo');
    expect(output.length).toBe((onset + 2) * rate);
    expect(peak(output, 0, onset * rate)).toBe(0);
    expect(measurePitch(output, rate, onset + 0.25, onset + 0.75)).toBeCloseTo(240, 0);
    expect(measurePitch(output, rate, onset + 1.25, onset + 1.75)).toBeCloseTo(720, 0);
  });

  it.each([
    // Round the entry (6,148.5) and the end (24,052.5) up independently at 48 kHz.
    { entry: 0.12809375, duration: 0.501, remaining: 17899 },
    { entry: 0.128, duration: 0.50109375, remaining: 17909 },
  ])(
    'silences the rounded Original tail before its neighbor at entry $entry',
    ({ entry, duration, remaining }) => {
      const { data, context, track, clip, renderScore } = twoToneScore();
      clip.editTiming(context, {
        kind: 'excerpt',
        startSeconds: 0.25,
        endSeconds: 0.25 + duration,
      });
      const next = AudioClip.copyFrom(clip);
      next.setStartTime(TimePosition.beats(duration));
      track.push(clip, next);
      data.setRenderStartTime(entry);
      const output = renderScore('original-entered-neighbors');
      const nextStart = 280 * 64;
      expect(Math.abs(output[remaining - 1]!)).toBeGreaterThan(1000);
      expect(peak(output, remaining, nextStart)).toBe(0);
      expect(peak(output, nextStart, nextStart + 64)).toBeGreaterThan(1000);
    },
  );

  it('renders the same reversed passage from either retained timeline edge', () => {
    const { context, track, clip, rate, renderScore } = twoToneScore();
    clip.setStartTime(TimePosition.beats(0.25));
    clip.editTiming(context, { kind: 'excerpt', startSeconds: 0.25, endSeconds: 1.75 });
    clip.setReverse(true);
    const left = AudioClip.copyFrom(clip);
    left.resizeLeft(context, 1);
    const right = AudioClip.copyFrom(clip);
    right.resizeRight(context, 1);
    track.push(left);
    expect(measurePitch(renderScore('reverse-left-edge'), rate, 1.2, 1.6)).toBeCloseTo(240, 0);
    track[0] = right;
    expect(measurePitch(renderScore('reverse-right-edge'), rate, 0.45, 0.85)).toBeCloseTo(720, 0);
    expect(left.getFileStartTime()).toBe(0.25);
    expect(left.getExcerpt()?.endSeconds).toBe(1);
    expect(right.getFileStartTime()).toBe(1);
    expect(right.getExcerpt()?.endSeconds).toBe(1.75);
  });

  it.each([1.5, 3])(
    'renders a %s beat placement in the original reversed audible order',
    (beats) => {
      const { data, context, group, track, clip, rate, renderScore } = twoToneScore();
      clip.editTiming(context, {
        kind: 'fitBeats',
        startSeconds: 0.25,
        endSeconds: 1.75,
        beats: 3,
      });
      clip.setReverse(true);
      const scene = data.getClips().addScene();
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'reverse',
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        mode: 'loop',
        item: clip,
      });
      const selection = { sceneId: scene.id, startBeat: 0, durationBeats: beats };
      const preview = previewClipPlacement(data, selection);
      expect(preview.blockers).toEqual([]);
      const prepared = prepareClipPlacement(data, selection);
      expect(prepared.preview).toEqual(preview);
      const copy = prepared.placements[0]?.item;
      expect(copy).toBeInstanceOf(AudioClip);
      if (!(copy instanceof AudioClip)) throw new Error('Missing placed audio');
      track.push(copy);
      const output = renderScore('reverse-placement-' + beats);
      expect(measurePitch(output, rate, 0.35, 0.9)).toBeCloseTo(720, 0);
      if (beats === 3) expect(measurePitch(output, rate, 1.85, 2.6)).toBeCloseTo(240, 0);
      expect(copy.getFileStartTime()).toBe(beats === 3 ? 0.25 : 1);
      expect(copy.getExcerpt()).toEqual({ mode: 'sync', endSeconds: 1.75, sourceBpm: 120 });
    },
  );

  it.each([
    { loop: true, reverse: true, tones: [720, 240, 720, 240] },
    { loop: false, reverse: true, tones: [720, 240] },
    { loop: true, reverse: false, tones: [480, 1440, 480, 1440] },
    { loop: false, reverse: false, tones: [480, 1440] },
  ])(
    'keeps native file traversal after a partial Original render begins ($loop loop, $reverse reverse)',
    ({ loop, reverse, tones }) => {
      const { data, context, track, clip, rate, renderScore } = twoToneScore();
      clip.setFileStartTime(0.25);
      clip.setLooping(context, loop);
      // Historical projects can have a longer gate than the available recording.
      clip.setSubjectiveDuration(TimeDuration.seconds(4.75));
      clip.setReverse(reverse);
      if (!reverse) clip.setTransposeSemitones(12);
      track.push(clip);
      data.setRenderStartTime(0.25);
      data.setRenderEndTime(4.75);
      const output = renderScore(`original-processing-${loop}-${reverse}`);
      for (const [index, frequency] of tones.entries()) {
        expect(measurePitch(output, rate, 0.15 + index, 0.4 + index)).toBeCloseTo(frequency, 0);
      }
      if (!loop) expect(peak(output, 1.6 * rate, 4.4 * rate)).toBe(0);
    },
  );

  function runCustom(
    name: string,
    source: Fixture,
    body: string,
    passSeconds: number,
  ): [Int16Array, Int16Array] {
    const csd = join(directory, `${name}.csd`);
    const wav = join(directory, `${name}.wav`);
    const mediaPath = join(directory, source.fileName).split(sep).join('/');
    writeFileSync(
      csd,
      `<CsoundSynthesizer>
<CsInstruments>
sr = ${source.sampleRate}
ksmps = 64
nchnls = 2
0dbfs = 1
${AUDIO_CLIP_STRETCH_ORC}
giSource BlueAudioClipTable "${mediaPath}", 0, ${source.frames}, ${source.sampleRate}, ${source.channels}
instr 1
${body}
endin
</CsInstruments>
<CsScore>
i1 0 ${passSeconds}
e
</CsScore>
</CsoundSynthesizer>`,
    );
    const run = spawnSync('csound', ['-d', '-m0', '-W', '-s', '-o', wav, csd], {
      encoding: 'utf8',
    });
    expect(run.status, run.stdout + run.stderr).toBe(0);
    return readPcmWav(readFileSync(wav));
  }

  it('keeps reversed Original Score PCM across repetition and a render starting after one pass', () => {
    const { data, context, track, clip, rate, renderScore } = twoToneScore();
    data.getMixer().setPanningEnabled(true);
    clip.setReverse(true);
    clip.setLooping(context, true);
    clip.setSubjectiveDuration(TimeDuration.seconds(4));
    track.push(clip);
    const [source] = readPcmWav(readFileSync(clip.getAudioFile()), 1);
    for (const startSeconds of [0, 2.375]) {
      data.setRenderStartTime(startSeconds);
      data.setRenderEndTime(4);
      const rendered = renderScore('reverse-original-pcm-' + startSeconds);
      const startFrame = Math.round(startSeconds * rate);
      const frames = rate * 4 - startFrame;
      expect(rendered.length).toBeGreaterThanOrEqual(frames);
      let error = 0;
      for (let frame = 0; frame < frames; frame++) {
        const sourceFrame = source.length - 1 - ((startFrame + frame) % source.length);
        const expected = source[sourceFrame]! * Math.SQRT1_2;
        error = Math.max(error, Math.abs(rendered[frame]! - expected));
      }
      expect(error, `Start at ${startSeconds} s`).toBeLessThanOrEqual(2);
    }
  });

  it.each([false, true])(
    'interpolates wrapped stereo PCM at half-frame positions after a full period (reverse %s)',
    (reverse) => {
      const source = { ...fixture('opposite-stereo', 48000), frames: 4 };
      const seconds = (2 * source.frames) / source.sampleRate;
      const entryFrames = 4 * source.frames - 1;
      const pcm = readPcmWav(readFileSync(join(directory, source.fileName)));
      const rendered = runCustom(
        `fractional-repeat-${reverse}`,
        source,
        `    aL, aR BlueAudioClipRepitchRead giSource, 0, ${source.frames}, ${source.sampleRate}, 2, ${seconds}, ${entryFrames / source.sampleRate}, 0, ${Number(reverse)}, 1
    outs aL, aR`,
        64 / source.sampleRate,
      );
      expect(rendered[0]).toHaveLength(64);
      for (let frame = 0; frame < rendered[0].length; frame++) {
        const travel = (entryFrames + frame) / 2;
        const position = reverse ? source.frames - 1 - travel : travel;
        const bounded = ((position % source.frames) + source.frames) % source.frames;
        const base = Math.floor(bounded);
        const next = (base + 1) % source.frames;
        for (const channel of [0, 1] as const) {
          const first = pcm[channel][base]!;
          const expected = first + (pcm[channel][next]! - first) * (bounded - base);
          expect(Math.abs(rendered[channel][frame]! - expected)).toBeLessThanOrEqual(1);
        }
      }
    },
  );

  it('clamps samples outside a source selection in the nested frame reader', () => {
    const source = { ...fixture('opposite-stereo', 48000), frames: 4 };
    const pcm = readPcmWav(readFileSync(join(directory, source.fileName)));
    const rendered = runCustom(
      'clamped-frame-reader',
      source,
      `    setksmps 1
    kFrame init -1.5
    aFrame upsamp kFrame
    aL, aR BlueAudioClipFrame aFrame, giSource, ${source.frames}, 2
    kFrame += 0.5
    outs aL, aR`,
      64 / source.sampleRate,
    );
    for (let frame = 0; frame < 12; frame++) {
      const bounded = Math.min(source.frames - 1, Math.max(0, frame / 2 - 1.5));
      const base = Math.floor(bounded);
      const next = Math.min(source.frames - 1, base + 1);
      for (const channel of [0, 1] as const) {
        const first = pcm[channel][base]!;
        const expected = first + (pcm[channel][next]! - first) * (bounded - base);
        expect(Math.abs(rendered[channel][frame]! - expected)).toBeLessThanOrEqual(1);
      }
    }
  });

  it('supports repitch, transpose/detune, gainDb, invertPolarity, reverse, and channelMode in stock Csound 7', () => {
    const rate = 48000;
    const tone = fixture('continuous-tone', rate);
    const drums = fixture('drum-attacks', rate);
    const stereo = fixture('opposite-stereo', rate);

    // 1. Repitch: 2s source stretched to 4s -> 0.5x rate -> 440 Hz becomes ~220 Hz.
    const [repitchL] = runCustom(
      'repitch-half',
      tone,
      `    aL, aR BlueAudioClipRepitchRead giSource, 0, ${tone.frames}, ${tone.sampleRate}, ${tone.channels}, 4, 0, ksmps / sr, 0
    outs aL, aR`,
      4,
    );
    expect(Math.abs(measurePitch(repitchL, rate, 0.2, 3.8) - 220)).toBeLessThan(2);

    // 2. Sync transpose +12 st (pitchRatio = 2): 440 Hz becomes ~880 Hz at 1.6s pass.
    const [pitchL] = runCustom(
      'sync-octave-up',
      tone,
      `    aL, aR BlueAudioClipRead giSource, 0, ${tone.frames}, ${tone.sampleRate}, ${tone.channels}, 1.6, 0, ksmps / sr, 2, 0
    outs aL, aR`,
      1.6,
    );
    expect(Math.abs(measurePitch(pitchL, rate, 0.2, 1.4) - 880)).toBeLessThan(8);

    // 3. Reverse: drum-attacks has strong attack near t=0 and decays; reversed puts strong energy near end.
    const [revL] = runCustom(
      'reverse-drums',
      drums,
      `    aL, aR BlueAudioClipRepitchRead giSource, 0, ${drums.frames}, ${drums.sampleRate}, ${drums.channels}, 2, 0, ksmps / sr, 1
    outs aL, aR`,
      2,
    );
    const tailPeak = peak(revL, Math.round(1.9 * rate), Math.round(1.999 * rate));
    const midSilence = peak(revL, Math.round(0.05 * rate), Math.round(0.2 * rate));
    expect(tailPeak).toBeGreaterThan(10000);
    expect(midSilence).toBeLessThan(tailPeak * 0.25);

    // 4. Gain (-6.02 dB ~= 0.5x) + Polarity invert + Channel mode (left-only on opposite-stereo).
    const [condBaseL] = runCustom(
      'cond-base',
      stereo,
      `    aL, aR BlueAudioClipRepitchRead giSource, 0, ${stereo.frames}, ${stereo.sampleRate}, ${stereo.channels}, 1, 0, ksmps / sr, 0
    outs aL, aR`,
      1,
    );
    const [condInvL, condInvR] = runCustom(
      'cond-inv-left',
      stereo,
      `    aL, aR BlueAudioClipRepitchRead giSource, 0, ${stereo.frames}, ${stereo.sampleRate}, ${stereo.channels}, 1, 0, ksmps / sr, 0
    aOutL, aOutR BlueAudioClipCondition aL, aR, ${stereo.channels}, 2, 0.5, 1
    outs aOutL, aOutR`,
      1,
    );
    // channelMode = 2 (left-only) makes L === R, inverted & halved relative to condBaseL.
    for (let i = 1000; i < 40000; i += 137) {
      expect(condInvL[i]).toBe(condInvR[i]);
      expect(Math.abs(condInvL[i]! + condBaseL[i]! * 0.5)).toBeLessThanOrEqual(2);
    }
  });
});
