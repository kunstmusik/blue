import { spawnSync } from 'node:child_process';
import { link, mkdir, mkdtemp, readdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  AudioClip,
  BlueData,
  Channel,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
} from '@blue/data';
import { afterEach, expect, it } from 'vite-plus/test';
import {
  buildAiffBytes,
  buildExtensibleWavBytes,
  buildWavBytes,
} from '../../blue-data/src/test-support/audio-fixtures';
import { decodeWavFile } from '../../blue-data/src/test-support/csd-render-fixtures';
import { prepareCliAudioLayout } from './audio-layout';

const cli = resolve('dist/blue-cli.cjs');
const rate = 48000;
const frames = 2 * rate;
const wavName = 'Töm $1 Room.wav';
const aiffName = 'Second take.aiff';
const binName = 'unavailable-bin-recording.wav';
const directories: string[] = [];

afterEach(async () => {
  await Promise.all(
    directories.splice(0).map((path) => rm(path, { recursive: true, force: true })),
  );
});

function wave(tones: readonly [number, number], extensible: boolean): Buffer {
  const width = extensible ? 3 : 2;
  const headerAndSamples = Buffer.from(
    extensible ? buildExtensibleWavBytes(2, rate, 24, frames) : buildWavBytes(2, rate, 16, frames),
  );
  const samples = headerAndSamples.length - frames * 2 * width;
  const scale = extensible ? 256 : 1;
  const padding = Buffer.alloc(8 + 0x12000);
  padding.write('JUNK');
  padding.writeUInt32LE(padding.length - 8, 4);
  for (let frame = 0; frame < frames; frame++) {
    const offset = samples + 2 * width * frame;
    headerAndSamples.writeIntLE(
      Math.round(10000 * scale * Math.sin((2 * Math.PI * tones[0] * frame) / rate)),
      offset,
      width,
    );
    headerAndSamples.writeIntLE(
      Math.round(-4700 * scale * Math.sin((2 * Math.PI * tones[1] * frame) / rate)),
      offset + width,
      width,
    );
  }
  const recording = Buffer.concat([
    headerAndSamples.subarray(0, 12),
    padding,
    headerAndSamples.subarray(12),
  ]);
  recording.writeUInt32LE(recording.length - 8, 4);
  return recording;
}

function aiff(tones: readonly [number, number]): Buffer {
  const base = Buffer.from(buildAiffBytes(2, rate, 16, frames));
  // A large standard application chunk can be skipped by the audio reader.
  const application = Buffer.alloc(8 + 0x13000);
  application.write('APPL');
  application.writeUInt32BE(application.length - 8, 4);
  application.write('BLUE', 8);
  const sound = Buffer.alloc(16 + 4 * frames);
  sound.write('SSND');
  sound.writeUInt32BE(sound.length - 8, 4);
  for (let frame = 0; frame < frames; frame++) {
    sound.writeInt16BE(
      Math.round(9000 * Math.sin((2 * Math.PI * tones[0] * frame) / rate)),
      16 + 4 * frame,
    );
    sound.writeInt16BE(
      Math.round(-4100 * Math.sin((2 * Math.PI * tones[1] * frame) / rate)),
      18 + 4 * frame,
    );
  }
  const recording = Buffer.concat([base.subarray(0, 12), application, base.subarray(12), sound]);
  recording.writeUInt32BE(recording.length - 8, 4);
  return recording;
}

async function fixture(panning: boolean, extensible = false) {
  const directory = await mkdtemp(join(tmpdir(), 'blue-cli-audio-'));
  directories.push(directory);
  const outputDirectory = join(directory, 'export');
  await mkdir(outputDirectory);
  const wav = wave([440, 660], extensible);
  const original = aiff([330, 550]);
  await writeFile(join(directory, wavName), wav);
  await writeFile(join(directory, aiffName), original);

  const data = new BlueData();
  const properties = data.getProjectProperties();
  properties.sampleRate = String(rate);
  properties.diskSampleRate = String(rate);
  properties.useZeroDbFS = true;
  properties.diskUseZeroDbFS = true;
  properties.useAudioOut = false;
  const score = data.getScore();
  const time = score.getTimeContext();
  time.getTempoMap().setEnabled(true);
  time.getTempoMap().setTempo(90);
  const group = new TrackLayerGroup();
  score.push(group);
  const track = group.newLayerAt(0);
  track.setName('Recorded passages');
  const mixer = data.getMixer();
  mixer.setEnabled(panning);
  mixer.setPanningEnabled(panning);
  const channel = new Channel();
  channel.setName(track.getName());
  channel.setAssociation(track.getUniqueId());
  channel.setOutChannel('Master');
  mixer.getChannels().push(channel);

  for (const [file, start] of [
    [wavName, 0],
    [aiffName, 3],
  ] as const) {
    const clip = new AudioClip();
    clip.setName(file);
    clip.setAudioFile(file);
    clip.setAudioDuration(2);
    clip.setStartTime(TimePosition.beats(start));
    const range = { startSeconds: 0.25, endSeconds: 1.25 };
    clip.editTiming(
      time,
      start === 0 ? { kind: 'fitBpm', bpm: 120, ...range } : { kind: 'excerpt', ...range },
    );
    track.push(clip);
  }
  const dormant = new AudioClip();
  dormant.setAudioFile(binName);
  dormant.setAudioDuration(2);
  dormant.editTiming(time, { kind: 'excerpt', startSeconds: 0, endSeconds: 1 });
  data.getClips().setCell(data.getClips().addScene().id, {
    kind: 'clip',
    id: 'dormant-audio',
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'oneShot',
    item: dormant,
  });
  const project = join(directory, 'project.blue');
  const output = join(outputDirectory, 'score.csd');
  await writeFile(project, data.saveToString());
  return { directory, outputDirectory, project, output, wav, original };
}

function compile(project: string, output: string, realtime: boolean) {
  return spawnSync(
    process.execPath,
    [cli, 'compile', '-p', project, '-o', output, ...(realtime ? ['--realtime'] : [])],
    { encoding: 'utf8', timeout: 25_000 },
  );
}

function render(cwd: string, output: string) {
  const run = spawnSync('csound', ['-d', '-m0', '-W', '-f', '-o', output, 'score.csd'], {
    cwd,
    encoding: 'utf8',
    timeout: 25_000,
  });
  expect(run.status, run.error?.message ?? run.stderr + run.stdout).toBe(0);
  return decodeWavFile(join(cwd, output));
}

function expectTone(samples: Float64Array, startFrame: number, channel: number, frequency: number) {
  let crossings = 0;
  let peak = 0;
  for (let frame = startFrame; frame < startFrame + rate / 2; frame++) {
    const index = 2 * frame + channel;
    const current = samples[index]!;
    peak = Math.max(peak, Math.abs(current));
    if (current > 0 && samples[index - 2]! <= 0) crossings++;
  }
  expect(Math.abs(crossings - frequency / 2)).toBeLessThanOrEqual(2);
  expect(peak).toBeGreaterThan(0.06);
}

it.runIf(process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1').each([
  { realtime: false, panning: false, extensible: false },
  { realtime: false, panning: true, extensible: false },
  { realtime: true, panning: false, extensible: false },
  { realtime: true, panning: true, extensible: false },
  { realtime: false, panning: true, extensible: true },
])(
  'renders built CLI exports with realtime $realtime, panning $panning and extensible WAV $extensible',
  async ({ realtime, panning, extensible }) => {
    const files = await fixture(panning, extensible);
    const compiled = compile(files.project, files.output, realtime);
    expect(compiled.status, compiled.error?.message ?? compiled.stderr + compiled.stdout).toBe(0);
    expect(await readdir(files.outputDirectory)).toEqual(['score.csd']);
    const csd = await readFile(files.output, 'utf8');
    expect(csd).toMatch(new RegExp(`ksmps\\s*=\\s*${realtime ? 64 : 1}\\b`));
    expect(csd).not.toContain(binName);

    const result = render(files.outputDirectory, 'render.wav');
    expect(result).toMatchObject({ sampleRate: rate, channels: 2, isFloat: true });
    expect(result.samples.length).toBeGreaterThanOrEqual(6 * rate);
    expectTone(result.samples, rate / 4, 0, 440);
    expectTone(result.samples, rate / 4, 1, 660);
    expectTone(result.samples, (9 * rate) / 4, 0, 330);
    expectTone(result.samples, (9 * rate) / 4, 1, 550);
    const gap = result.samples.subarray(3 * rate, (18 * rate) / 5);
    expect(gap.every((sample) => Math.abs(sample) < 1e-6)).toBe(true);

    if (process.platform === 'win32') {
      await writeFile(
        join(files.directory, 'TÃ¶m $1 Room.wav'),
        buildWavBytes(2, rate, 16, frames),
      );
      const withDecoy = render(files.outputDirectory, 'decoy-check.wav');
      expect(Buffer.from(withDecoy.samples.buffer).equals(Buffer.from(result.samples.buffer))).toBe(
        true,
      );
    }
    expect((await readFile(join(files.directory, wavName))).equals(files.wav)).toBe(true);
    expect((await readFile(join(files.directory, aiffName))).equals(files.original)).toBe(true);
  },
  35_000,
);

it.runIf(process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1').each([false, true])(
  'renders left-only mono with mixer and panning off (realtime=%s)',
  async (realtime) => {
    const files = await fixture(false);
    const name = 'Töm mono recording.wav';
    const sample = join(files.directory, name);
    const pcm = Buffer.from(buildWavBytes(1, rate, 16, frames));
    for (let frame = 0; frame < frames; frame++) {
      const pitch = frame < rate ? 440 : 660;
      pcm.writeInt16LE(
        Math.round(10000 * Math.sin((2 * Math.PI * pitch * frame) / rate)),
        44 + 2 * frame,
      );
    }
    await writeFile(sample, pcm);

    const data = BlueData.loadFromString(await readFile(files.project, 'utf8'));
    const score = data.getScore();
    const track = score.find((entry) => entry instanceof TrackLayerGroup)![0]!;
    track.splice(0, track.length);
    const variants = ['native', 'sync', 'repitch', 'reverse'] as const;
    for (const [index, mode] of variants.entries()) {
      const clip = new AudioClip();
      clip.setName(mode);
      clip.setAudioFile(mode === 'native' ? pathToFileURL(sample).href : name);
      clip.setAudioDuration(2);
      clip.setStartTime(TimePosition.beats(6 * index));
      clip.setSubjectiveDuration(TimeDuration.seconds(2));
      if (mode === 'sync' || mode === 'repitch') {
        clip.editTiming(score.getTimeContext(), {
          kind: 'fitBpm',
          bpm: 120,
          mode,
          startSeconds: 0,
          endSeconds: 2,
        });
      }
      if (mode === 'reverse') clip.setReverse(true);
      track.push(clip);
    }
    await writeFile(files.project, data.saveToString());

    const compiled = compile(files.project, files.output, realtime);
    expect(compiled.status, compiled.error?.message ?? compiled.stderr + compiled.stdout).toBe(0);
    const result = render(files.outputDirectory, 'mono-direct.wav');
    expect(result).toMatchObject({ sampleRate: rate, channels: 2, isFloat: true });
    expect(result.samples.length).toBeGreaterThanOrEqual(28 * rate);
    for (const [index, pitch] of [440, 440, 330, 660].entries()) {
      expectTone(result.samples, (4 * index + 0.25) * rate, 0, pitch);
    }
    expect(result.samples.every((sample, index) => index % 2 === 0 || sample === 0)).toBe(true);
  },
  35_000,
);

it.each([
  { name: wavName, realtime: true, panning: true, damage: 'truncated' },
  { name: aiffName, realtime: false, panning: false, damage: 'invalid' },
])(
  'preserves existing output after $damage source media',
  async ({ name, realtime, panning, damage }) => {
    const files = await fixture(panning);
    const bad =
      damage === 'truncated' ? files.wav.subarray(0, -4) : Buffer.from('invalid AIFF data');
    await writeFile(join(files.directory, name), bad);
    const previous = Buffer.from('existing Csound document\n');
    await writeFile(files.output, previous);

    const compiled = compile(files.project, files.output, realtime);
    expect(compiled.status, compiled.error?.message ?? compiled.stderr + compiled.stdout).toBe(1);
    expect(compiled.stderr).toContain(name);
    expect(await readFile(files.output)).toEqual(previous);
    expect(await readdir(files.outputDirectory)).toEqual(['score.csd']);
  },
  35_000,
);

it('checks every bounded use of a shared recording before writing the CSD', async () => {
  const files = await fixture(false);
  const data = BlueData.loadFromString(await readFile(files.project, 'utf8'));
  const score = data.getScore();
  const group = score.find((entry) => entry instanceof TrackLayerGroup)!;
  const first = group[0]![0];
  if (!(first instanceof AudioClip)) throw new Error('Missing first recording');
  const second = AudioClip.copyFrom(first);
  second.setName('Later excerpt');
  second.setStartTime(TimePosition.beats(5));
  second.setAudioDuration(3);
  second.editTiming(score.getTimeContext(), {
    kind: 'excerpt',
    startSeconds: 1.5,
    endSeconds: 2.5,
  });
  group[0]!.push(second);
  await writeFile(files.project, data.saveToString());
  await writeFile(files.output, 'previous output');
  const result = compile(files.project, files.output, false);
  expect(result.status, result.error?.message ?? result.stderr + result.stdout).toBe(1);
  expect(result.stderr).toMatch(/Later excerpt.*within the verified recording/);
  expect(await readFile(files.output, 'utf8')).toBe('previous output');
}, 35_000);

it('exports an unbounded Original table reader against the original Unicode file', async () => {
  const files = await fixture(false);
  const data = BlueData.loadFromString(await readFile(files.project, 'utf8'));
  const track = data.getScore().find((entry) => entry instanceof TrackLayerGroup)![0]!;
  const clip = new AudioClip();
  clip.setName('Legacy reversed recording');
  clip.setAudioFile(wavName);
  clip.setAudioDuration(2);
  const sourceOffsetFrames = rate / 4 + 1;
  clip.setFileStartTime(sourceOffsetFrames / rate);
  clip.setLooping(data.getScore().getTimeContext(), true);
  clip.setSubjectiveDuration(TimeDuration.beats(6));
  clip.setReverse(true);
  track.splice(0, track.length, clip);
  await writeFile(files.project, data.saveToString());
  const compiled = compile(files.project, files.output, false);
  expect(compiled.status, compiled.error?.message ?? compiled.stderr + compiled.stdout).toBe(0);
  expect(await readFile(files.output, 'utf8')).toMatch(
    /giBlueClipSource0 BlueAudioClipTable .*, 0, 96000, 48000, 2/,
  );
  if (process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1') {
    const result = render(files.outputDirectory, 'legacy-reverse.wav');
    const source = decodeWavFile(join(files.directory, wavName));
    expect(result).toMatchObject({ sampleRate: rate, channels: 2, isFloat: true });
    expect(result.samples.length).toBeGreaterThanOrEqual(4 * frames);
    const reverseStart = frames - 1 - sourceOffsetFrames;
    for (let pass = 0; pass < 2; pass++) {
      let maxError = 0;
      for (let frame = 0; frame < frames; frame++) {
        const sourceFrame = (reverseStart + frames - frame) % frames;
        for (let channel = 0; channel < 2; channel++) {
          const sample = result.samples[2 * (pass * frames + frame) + channel]!;
          const expected = source.samples[2 * sourceFrame + channel]! / 32768;
          maxError = Math.max(maxError, Math.abs(sample - expected));
        }
      }
      expect(maxError, `maximum stereo PCM error on traversal ${pass + 1}`).toBeLessThan(1e-6);
    }
  }

  const second = AudioClip.copyFrom(clip);
  second.setName('Different table');
  second.setStartTime(TimePosition.beats(7));
  second.setLooping(data.getScore().getTimeContext(), false);
  second.setSubjectiveDuration(TimeDuration.beats(1));
  track.push(second);
  expect(() =>
    prepareCliAudioLayout(data, files.directory, 'disk', files.output, 2 * frames * 8),
  ).toThrow(/Different table.*memory/);
}, 35_000);

it.skipIf(process.platform === 'win32')(
  'applies the GEN01 path bound to Original processing without replacing an existing export',
  async () => {
    const files = await fixture(false);
    const mediaDir = join(files.directory, ...Array.from({ length: 3 }, () => 'a'.repeat(180)));
    await mkdir(mediaDir, { recursive: true });
    const source = join(mediaDir, 'room.wav');
    await writeFile(source, files.wav);
    const data = BlueData.loadFromString(await readFile(files.project, 'utf8'));
    const track = data.getScore().find((entry) => entry instanceof TrackLayerGroup)![0]!;
    const clip = new AudioClip();
    clip.setName('Oversized table path');
    clip.setAudioFile(source);
    clip.setAudioDuration(2);
    clip.setSubjectiveDuration(TimeDuration.beats(2));
    clip.setTransposeSemitones(3);
    track.splice(0, track.length, clip);
    await writeFile(files.project, data.saveToString());
    await writeFile(files.output, 'previous export');
    const compiled = compile(files.project, files.output, false);
    expect(compiled.status, compiled.stderr + compiled.stdout).toBe(1);
    expect(compiled.stderr).toMatch(/Oversized table path.*shorter path.*GEN01/);
    expect(await readFile(files.output, 'utf8')).toBe('previous export');
  },
  35_000,
);

it('refuses a CSD output that aliases an original bounded recording', async () => {
  const files = await fixture(false);
  const original = join(files.directory, wavName);
  await link(original, files.output);
  const result = compile(files.project, files.output, true);
  expect(result.status, result.error?.message ?? result.stderr + result.stdout).toBe(1);
  expect(result.stderr).toMatch(/CSD output must be a different file from the original recording/);
  expect(await readFile(files.output)).toEqual(files.wav);
  expect(await readFile(original)).toEqual(files.wav);
}, 35_000);

it.skipIf(process.platform === 'win32')(
  'resolves a bounded POSIX absolute path through a symlink before traversing its parent',
  async () => {
    const files = await fixture(false);
    const physical = join(files.directory, 'physical');
    const child = join(physical, 'child');
    await mkdir(child, { recursive: true });
    await symlink(child, join(files.directory, 'linked-child'));
    await writeFile(join(physical, wavName), files.wav);
    const decoy = files.wav.subarray(0, -4);
    await writeFile(join(files.directory, wavName), decoy);

    const data = BlueData.loadFromString(await readFile(files.project, 'utf8'));
    const track = data.getScore().find((entry) => entry instanceof TrackLayerGroup)![0]!;
    const clip = track[0];
    if (!(clip instanceof AudioClip)) throw new Error('Missing original recording');
    const relative = 'linked-child/../' + wavName;
    const absolute = files.directory + '/' + relative;
    for (const authored of [absolute, relative]) {
      clip.setAudioFile(authored);
      await writeFile(files.project, data.saveToString());
      const compiled = compile(files.project, files.output, false);
      expect(compiled.status, compiled.error?.message ?? compiled.stderr + compiled.stdout).toBe(0);
      expect(await readFile(files.output, 'utf8')).toContain(absolute.replace('$', '\\$'));
    }
    expect(await readFile(join(files.directory, wavName))).toEqual(decoy);
    expect((await readFile(join(physical, wavName))).equals(files.wav)).toBe(true);
    if (process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1') {
      const result = render(files.outputDirectory, 'physical.wav');
      expectTone(result.samples, rate / 4, 0, 440);
      expectTone(result.samples, rate / 4, 1, 660);
    }
  },
  35_000,
);
