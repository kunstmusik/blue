import { spawnSync } from 'node:child_process';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../../blue-data';
import { prepareClipPlayback } from '../../clips/clip-playback';
import { TimeDuration } from '../../time/time-duration';
import { TrackLayerGroup } from '../track/track-layer-group';
import { AudioClip } from './audio-clip';
import { createAudioLayoutManifest } from './audio-layout';
import { AUDIO_CLIP_STRETCH_ORC, getAudioClipStretchBounds } from './audio-clip-stretch';

const csoundVersion = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const hasCsound7 =
  csoundVersion.status === 0 &&
  /Csound version 7\.0/.test(csoundVersion.stdout + csoundVersion.stderr);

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

  function renderOriginal(
    fixtureName: string,
    profile: 'standard' | 'disk' | 'launcher',
    panning: boolean,
    channels: 1 | 2,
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
    clip.setFadeOut(0.05);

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
    const file = join(directory, `original-${fixtureName}-${profile}-${panning}-${channels}`);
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
    expect(text).toContain('diskin2');
    writeFileSync(csd, text);
    const run = spawnSync('csound', ['-d', '-m0', '-W', '-s', '-o', wav, csd], {
      encoding: 'utf8',
    });
    expect(run.status, run.stdout + run.stderr).toBe(0);
    return readPcmWav(readFileSync(wav), channels);
  }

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
      const [monoLeft, monoRight] = renderOriginal('continuous-tone', profile, panning, 2);
      const [monoOutput] = renderOriginal('continuous-tone', profile, panning, 1);
      expect(rms(monoOutput, from, to)).toBeCloseTo((0.35 * 32767) / Math.SQRT2, 0);
      expect(rms(monoLeft, from, to) / rms(monoOutput, from, to)).toBeCloseTo(
        panning ? 1 / Math.SQRT2 : 1,
        3,
      );
      expect(rms(monoRight, from, to)).toBe(panning ? rms(monoLeft, from, to) : 0);

      const [oppositeLeft, oppositeRight] = renderOriginal('opposite-stereo', profile, panning, 2);
      expect(rms(oppositeLeft, from, to)).toBeGreaterThan(7000);
      let polarityError = 0;
      for (let frame = from; frame < to; frame++) {
        polarityError = Math.max(
          polarityError,
          Math.abs(oppositeLeft[frame]! + oppositeRight[frame]!),
        );
      }
      expect(polarityError).toBeLessThanOrEqual(2);

      const [left, right] = renderOriginal('offset-stereo', profile, panning, 2);
      const [downmix] = renderOriginal('offset-stereo', profile, panning, 1);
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

  it.each([false, true])(
    'renders the numeric launcher reader without the mixer (panning=%s)',
    (panning) => {
      const from = 4800;
      const to = 19200;
      const [left, right] = renderOriginal('continuous-tone', 'launcher', panning, 2);
      const amplitude = (0.35 * 32767) / Math.SQRT2;
      expect(rms(left, from, to)).toBeCloseTo(panning ? amplitude / Math.SQRT2 : amplitude, 0);
      expect(rms(right, from, to)).toBe(panning ? rms(left, from, to) : 0);

      const [asymmetricLeft, asymmetricRight] = renderOriginal(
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
});
