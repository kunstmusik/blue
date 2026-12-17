import { execFile, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, win32 } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { BrowserWindow } from 'electron';
import {
  RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
  RUNTIME_SCORE_CLIPS_FEATURE,
  RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
  RUNTIME_SCORE_FEATURE,
  RUNTIME_SCORE_WIDE_PFIELDS_FEATURE,
} from '@blue/engine-client/capabilities';
import {
  AudioClip,
  BlueData,
  Channel,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { decodeWavBuffer, decodeWavFile } from '@blue/data/test-support';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { ClipPlaybackStatus } from '../shared/clip-playback';
import { mapClipOutputPhaseToSourcePosition } from '../shared/project-editor/audio-clip-playback-clock';
import {
  preflightAudioLayout,
  preflightBlueEngineScoreAudioLayout,
} from './audio-layout-preflight';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { ClipStretchPreparation, type ClipStretchLease } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { developmentEnginePath, EngineRuntimeService } from './engine-runtime';
import { ProjectSession } from './project-session';

vi.mock('electron', () => ({
  BrowserWindow: class {},
}));

vi.mock('./workbench-window-host', () => ({
  broadcastToWorkbenchWindows: () => {},
}));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const platform = process.platform;
const engine = process.env.BLUE_ENGINE_PATH || developmentEnginePath(root, platform, process.arch);
const retainedDirectory = process.env.BLUE_PREPARED_CLIP_PCM_ROOT;
const required = Boolean(retainedDirectory || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1');
const stockVersion = spawnSync('csound', ['--version'], { encoding: 'utf8' });
const hasCsound =
  stockVersion.status === 0 &&
  /Csound version 7\./i.test(stockVersion.stdout + stockVersion.stderr);
const runCsound = promisify(execFile);
const csoundLibraryPath = process.env.CSOUND_LIBRARY_PATH;
const service = new EngineRuntimeService({
  isPackaged: false,
  resourcesPath: root,
  repoRoot: root,
  getSettingsEnginePath: () => engine,
  getCsoundLibraryPath: () => csoundLibraryPath ?? '',
});

const nativeProbe =
  hasCsound && (required || existsSync(engine))
    ? await service.probe({ csoundLibraryPath })
    : undefined;

function requireAcousticRuntime() {
  expect(hasCsound, 'Stock Csound 7 CLI is unavailable.').toBe(true);
  if (!nativeProbe?.ok || !nativeProbe.report)
    throw new Error(nativeProbe?.message || `Blue Engine probe failed for ${engine}.`);
  return nativeProbe.report;
}

async function renderWithBlueEngine(
  directory: string,
  label: string,
  csd: string,
  output?: string,
) {
  const file = `${label}.csd`;
  await writeFile(join(directory, file), csd);
  const result = await service.executeCsound({
    kind: 'performance',
    operationId: label,
    args: ['-d', '-m0', ...(output ? ['-W', '-f', '-o', output] : ['-n']), file],
    cwd: directory,
  });
  expect(result, result.stderr || result.message).toMatchObject({
    state: 'completed',
    exitCode: 0,
  });
}

async function renderScore(data: BlueData, directory: string, label: string) {
  const options = { isDiskRender: true, projectDirectory: directory };
  const stock = preflightAudioLayout(data, options);
  const native = preflightBlueEngineScoreAudioLayout(data, options);
  for (const layout of [stock, native])
    expect(layout.success, JSON.stringify(layout.diagnostics)).toBe(true);

  const stockFile = `${label}.csd`;
  const stockWave = `${label}.wav`;
  const nativeWave = `${label}-native.wav`;
  await writeFile(join(directory, stockFile), data.toDiskCSD(undefined, stock.manifest));
  await Promise.all([
    runCsound('csound', ['-d', '-m0', '-W', '-f', '-o', stockWave, stockFile], { cwd: directory }),
    renderWithBlueEngine(
      directory,
      `${label}-native`,
      data.toDiskCSD(undefined, native.manifest),
      nativeWave,
    ),
  ]);
  return [stockWave, nativeWave].map((file) => decodeWavFile(join(directory, file)));
}

async function writeRecording(directory: string, source: string, wav: Uint8Array, rate: number) {
  const path = join(directory, source);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, wav);
  if (platform === 'win32') {
    // Opening UTF-8 bytes through the stock ANSI executable can select this existing file.
    const sibling = join(directory, Buffer.from(source).toString('latin1'));
    await mkdir(dirname(sibling), { recursive: true });
    await writeFile(sibling, buildWavBytes(2, rate, 16, rate));
  }
}

function fixtureWave(sampleRate: number, seconds: number, hz: readonly [number, number]) {
  const wav = buildWavBytes(2, sampleRate, 16, Math.round(sampleRate * (1 + seconds + 0.05)));
  const samples = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
  const start = sampleRate;
  const end = Math.round(sampleRate * (1 + seconds));
  for (let frame = 0; frame < (wav.byteLength - 44) / 4; frame++) {
    const t = (frame - start) / sampleRate;
    const active = frame >= start && frame < end;
    samples.setInt16(
      44 + 4 * frame,
      Math.round(
        32767 * (active ? 0.3 : 0.27) * Math.sin(2 * Math.PI * (active ? hz[0] : 1330) * t),
      ),
      true,
    );
    samples.setInt16(
      46 + 4 * frame,
      Math.round(
        32767 * (active ? -0.13 : 0.27) * Math.sin(2 * Math.PI * (active ? hz[1] : 1540) * t),
      ),
      true,
    );
  }
  return wav;
}

it.runIf(platform === 'win32' && (required || nativeProbe?.ok))(
  'opens an extended-path legacy recording in Score and the Clips reader',
  async () => {
    requireAcousticRuntime();
    const directory = await mkdtemp(join(tmpdir(), 'blue-wide-reader-'));
    try {
      const file = join(directory, 'wide.wav');
      await writeFile(file, fixtureWave(44100, 0.5, [220, 330]));
      const source = win32.toNamespacedPath(file);
      const data = new BlueData();
      data.getMixer().setEnabled(false);
      data.getMixer().setPanningEnabled(false);
      const properties = data.getProjectProperties();
      properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
      properties.zeroDbFS = properties.diskZeroDbFS = '1';
      properties.sampleRate = properties.diskSampleRate = '44100';
      properties.ksmps = properties.diskKsmps = '64';
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      const clip = new AudioClip();
      clip.setAudioFile(source);
      clip.setAudioDuration(0.5);
      clip.setSubjectiveDuration(TimeDuration.beats(0.5));
      track.push(clip);
      const scene = data.getClips().addScene();
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'wide',
        trackId: track.getUniqueId(),
        groupId: group.getUniqueId(),
        item: AudioClip.copyFrom(clip),
        mode: 'oneShot',
      });
      const score = await renderScore(data, directory, 'wide-score');
      for (const wav of score)
        expect(wav.samples.some((value) => Math.abs(value) > 0.02)).toBe(true);
      const prepared = await prepareProjectClips(
        data,
        [{ sceneId: scene.id, clipId: 'wide' }],
        directory,
      );
      if (!prepared.eligible) throw new Error(prepared.reason);
      const fields = prepared.clips[0]!.events[0]!.pfields;
      const filename = Buffer.from(fields.slice(12, -2)).toString('utf8');
      expect(filename.startsWith('//?/')).toBe(false);
      expect(await readFile(filename)).toEqual(await readFile(source));
      const launcher = prepared.startup.csdText
        .replace(/^blueClipVoice p1\r?\n/gm, '')
        .replace('f 0 z', 'i ' + fields.join(' '));
      await renderWithBlueEngine(directory, 'wide-clips', launcher, 'wide-clips.wav');
      const wav = decodeWavFile(join(directory, 'wide-clips.wav'));
      expect(wav.samples.some((value) => Math.abs(value) > 0.02)).toBe(true);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  },
);

it.skipIf(!required && !nativeProbe?.ok).each([44100, 48000])(
  'streams a four-minute processed Original excerpt with Score-equivalent loop and legato audio at %i Hz',
  async (outputRate) => {
    requireAcousticRuntime();
    const directory = await mkdtemp(join(tmpdir(), 'blue-test-clip-stream-'));
    const sourceRate = 44100;
    const seconds = 240;
    const source = join('Média', 'Série $ four minutes.wav');
    const frequencies = [440, 660] as const;
    try {
      await writeRecording(
        directory,
        source,
        fixtureWave(sourceRate, seconds, frequencies),
        sourceRate,
      );
      const data = new BlueData();
      const props = data.getProjectProperties();
      props.sampleRate = props.diskSampleRate = String(outputRate);
      props.ksmps = props.diskKsmps = '64';
      props.useZeroDbFS = props.diskUseZeroDbFS = true;
      const score = data.getScore();
      score.getTimeContext().getTempoMap().setTempo(120);
      score.getTimeContext().getTempoMap().setEnabled(true);
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      score.push(group);
      const mixer = data.getMixer();
      mixer.setEnabled(true);
      mixer.setPanningEnabled(true);
      const channel = new Channel();
      channel.setAssociation(track.getUniqueId());
      channel.setLevel(-3);
      mixer.getChannels().push(channel);

      const clip = new AudioClip();
      clip.setAudioFile(source);
      clip.setAudioDuration(1 + seconds + 0.05);
      clip.editTiming(score.getTimeContext(), {
        kind: 'excerpt',
        startSeconds: 1,
        endSeconds: 1 + seconds,
      });
      clip.setStartTime(TimePosition.beats(0));
      clip.setFadeIn(0.04);
      clip.setFadeOut(0.04);
      clip.setGainDb(-6);
      clip.setInvertPolarity(true);
      clip.setChannelMode('swap');
      track.push(clip);
      const scene = data.getClips().addScene();
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'long-original',
        trackId: track.getUniqueId(),
        groupId: group.getUniqueId(),
        item: AudioClip.copyFrom(clip),
        mode: 'loop',
      });
      const prepare = vi.fn();
      const retain = vi.fn();
      const prepared = await prepareProjectClips(
        data,
        [{ sceneId: scene.id, clipId: 'long-original' }],
        directory,
        {
          preparation: { prepare },
          scope: { signal: new AbortController().signal, retain },
        },
      );
      if (!prepared.eligible) throw new Error(prepared.reason);
      expect(prepare).toHaveBeenCalledTimes(0);
      expect(retain).toHaveBeenCalledTimes(0);
      const [cycle] = prepared.clips;
      expect(cycle).toMatchObject({ loop: true, audioReader: true, durationBeats: seconds * 2 });
      const fields = cycle!.events[0]!.pfields;
      expect(fields.slice(4, 7)).toEqual([1, 0, seconds]);
      expect(fields.slice(-2)).toEqual([4, expect.closeTo(-(10 ** (-6 / 20)), 12)]);
      expect(new TextDecoder().decode(Uint8Array.from(fields.slice(12, -2)))).toBe(
        join(directory, source).replaceAll('\\', '/'),
      );

      const captureFrames = 64 * 90;
      const captureSeconds = captureFrames / outputRate;
      const entries = [seconds - captureSeconds, 0];
      const launcherFiles = entries.map((_, index) => `launcher-${outputRate}-${index}.wav`);
      const launcherCsd = prepared.startup.csdText
        // The runtime registers this opcode for voice ownership and sends numeric p3 in seconds.
        .replace(/^blueClipVoice p1\r?\n/gm, '')
        .replace(
          '</CsInstruments>',
          `instr BlueTestCapture
Sfile = p4
aL, aR monitor
fout Sfile, 16, aL, aR
endin
</CsInstruments>`,
        )
        .replace(
          'f 0 z',
          [
            `i ${[fields[0], 0, captureSeconds, ...fields.slice(3)].join(' ')}`,
            `i ${[fields[0], captureSeconds, seconds, ...fields.slice(3)].join(' ')}`,
            ...launcherFiles.map(
              (file, index) =>
                `i"BlueTestCapture" ${index * captureSeconds} ${captureSeconds} "${file}"`,
            ),
          ].join('\n'),
        );
      await renderWithBlueEngine(directory, `launcher-${outputRate}`, launcherCsd);

      for (const [index, entry] of entries.entries()) {
        data.setRenderStartTime(entry * 2);
        data.setRenderEndTime((entry + captureSeconds) * 2);
        const label = `score-${outputRate}-${index}`;
        const scoreWaves = await renderScore(data, directory, label);
        const launcherWave = decodeWavFile(join(directory, launcherFiles[index]!));
        expect(launcherWave.samples).toHaveLength(captureFrames * 2);
        for (const scoreWave of scoreWaves) {
          let energy = 0;
          let residual = 0;
          for (const [sample, actual] of launcherWave.samples.entries()) {
            const expected = scoreWave.samples[sample]!;
            energy += expected ** 2;
            residual += (expected - actual) ** 2;
          }
          expect(energy).toBeGreaterThan(1);
          expect(Math.sqrt(residual / energy)).toBeLessThan(0.005);
        }
        if (entry === 0) {
          const frame = Math.round(outputRate * 0.0819);
          const time = frame / outputRate;
          const gain = 10 ** (-9 / 20);
          expect(launcherWave.samples[frame * 2]).toBeCloseTo(
            gain * 0.13 * Math.sin(2 * Math.PI * frequencies[1] * time),
            3,
          );
          expect(launcherWave.samples[frame * 2 + 1]).toBeCloseTo(
            -gain * 0.3 * Math.sin(2 * Math.PI * frequencies[0] * time),
            3,
          );
        }
      }
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  },
  20_000,
);

describe.skipIf(!required && !nativeProbe?.ok)(
  'real AudioClip dry preparation and Score playback',
  () => {
    it.each([
      [6000, 'short', 0.1, [440, 660], 64, 2],
      [32000, 'short', 0.1, [440, 660], 64, 2],
      [44100, 'short', 0.1, [440, 660], 64, 2],
      [44100, 'long', 0.15, [560, 880], 64, 2],
      [48000, 'short', 0.1, [440, 660], 64, 2],
      [48000, 'long', 0.15, [560, 880], 64, 2],
      [88200, 'short', 0.1, [440, 660], 64, 2],
      [96000, 'short', 0.1, [440, 660], 64, 2],
      [192000, 'short', 0.1, [440, 660], 64, 2],
      [768000, 'short', 0.1, [440, 660], 64, 2],
      [48000, 'mono', 0.12, [440, 660], 96, 1],
      [48000, 'quad', 0.128, [440, 660], 1536, 4],
    ] as const)(
      'prepares verified %i Hz %s dry PCM with the real engine worker',
      async (rate, label, period, hz, ksmps, outputChannels) => {
        requireAcousticRuntime();
        const directory = await mkdtemp(join(tmpdir(), 'blue-test-clip-pcm-'));
        const preparation = new ClipStretchPreparation({
          executeCsound: (request, hooks) => service.executeCsound(request, hooks),
        });
        const leases: ClipStretchLease[] = [];
        try {
          const sourceName = join(
            'Média',
            platform === 'win32'
              ? `Série ${label} $ excerpt.wav`
              : `Série "${label}" $ excerpt.wav`,
          );
          const source = join(directory, sourceName);
          await writeRecording(directory, sourceName, fixtureWave(rate, period * 2, hz), rate);
          const data = new BlueData();
          const props = data.getProjectProperties();
          props.sampleRate = props.diskSampleRate = String(rate);
          props.ksmps = props.diskKsmps = String(ksmps);
          props.channels = props.diskChannels = String(outputChannels);
          props.useZeroDbFS = props.diskUseZeroDbFS = true;
          data.getMixer().setEnabled(outputChannels === 1);
          if (outputChannels !== 2) data.getMixer().setPanningEnabled(false);
          const score = data.getScore();
          score.getTimeContext().getTempoMap().setTempo(120);
          score.getTimeContext().getTempoMap().setEnabled(true);
          const group = new TrackLayerGroup();
          const track = group.newLayerAt(0);
          score.push(group);
          if (outputChannels === 1) {
            const strip = new Channel();
            strip.setAssociation(track.getUniqueId());
            data.getMixer().getChannels().push(strip);
          }
          const clip = new AudioClip();
          clip.setName(label);
          clip.setAudioFile(source);
          clip.setAudioDuration(1 + period * 2 + 0.05);
          clip.editTiming(score.getTimeContext(), {
            kind: 'fitBpm',
            bpm: 60,
            startSeconds: 1,
            endSeconds: 1 + period * 2,
          });
          clip.setStartTime(TimePosition.beats(0));
          const scene = data.getClips().addScene();
          data.getClips().setCell(scene.id, {
            kind: 'clip',
            id: label,
            trackId: track.getUniqueId(),
            groupId: group.getUniqueId(),
            item: AudioClip.copyFrom(clip),
            mode: 'loop',
          });
          track.push(clip);
          const scoreLabel = `${label}-${rate}`;
          const privateRoot = join(directory, 'Private 部屋');
          await mkdir(privateRoot);
          vi.stubEnv('TMPDIR', privateRoot);
          vi.stubEnv('TEMP', privateRoot);
          vi.stubEnv('TMP', privateRoot);
          const clips = await prepareProjectClips(
            data,
            [{ sceneId: scene.id, clipId: label }],
            directory,
            {
              preparation,
              scope: {
                signal: new AbortController().signal,
                retain: (lease) => leases.push(lease),
              },
            },
          ).finally(() => vi.unstubAllEnvs());
          if (!clips.eligible) throw new Error(clips.reason);
          expect(leases).toHaveLength(1);
          const [lease] = leases as [ClipStretchLease];
          expect(dirname(dirname(lease.path))).toBe(privateRoot);
          expect(lease).toMatchObject({
            sampleRate: rate,
            frames: Math.round(rate * period),
            channels: 2,
          });
          const encoded = clips.clips[0]!.events[0]!.pfields;
          expect(encoded.slice(4, 7)).toEqual([0, 0, expect.closeTo(period, 10)]);
          expect(new TextDecoder().decode(Uint8Array.from(encoded.slice(12, -2)))).toBe(
            process.platform === 'win32' ? lease.path.replaceAll('\\', '/') : lease.path,
          );
          const dry = decodeWavFile(lease.path);
          expect(dry.samples.length).toBe(Math.round(rate * period) * 2);
          expect(dry.isFloat).toBe(true);

          const launcherLabel = `launcher-${label}-${rate}`;
          const launcherFile = `${launcherLabel}.wav`;
          const launcherCsd = clips.startup.csdText
            .replace(/^blueClipVoice p1\r?\n/gm, '')
            .replace('f 0 z', `i ${[encoded[0], 0, period, ...encoded.slice(3)].join(' ')}`);
          const [scoreWaves] = await Promise.all([
            renderScore(data, directory, scoreLabel),
            renderWithBlueEngine(directory, launcherLabel, launcherCsd, launcherFile),
          ]);

          const defaultLayout = outputChannels === 2;
          const outputFrames = Math.round(rate * period);
          // Include the excerpt's block-dependent closing ramp for the new layouts.
          const first = defaultLayout ? Math.round(rate * 0.02) : 0;
          const last = defaultLayout ? Math.round(rate * (period - 0.02)) : outputFrames;
          for (const disk of [...scoreWaves, decodeWavFile(join(directory, launcherFile))]) {
            expect(disk.channels).toBe(outputChannels);
            expect(disk.samples.length / outputChannels).toBeGreaterThanOrEqual(last);
            for (let channel = 0; channel < outputChannels; channel++) {
              let referenceEnergy = 0;
              let differenceEnergy = 0;
              for (let frame = first; frame < last; frame++) {
                const reference =
                  outputChannels === 1
                    ? (dry.samples[frame * 2]! + dry.samples[frame * 2 + 1]!) * 0.5
                    : channel < 2
                      ? dry.samples[frame * 2 + channel]!
                      : 0;
                referenceEnergy += reference ** 2;
                differenceEnergy +=
                  (disk.samples[frame * outputChannels + channel]! - reference) ** 2;
              }
              if (channel < 2) {
                expect(referenceEnergy).toBeGreaterThan(1);
                expect(Math.sqrt(differenceEnergy / referenceEnergy)).toBeLessThan(0.02);
              } else {
                expect(differenceEnergy).toBe(0);
              }
            }
          }
          if (retainedDirectory) {
            await mkdir(retainedDirectory, { recursive: true });
            await copyFile(source, join(retainedDirectory, `source-${label}-${rate}.wav`));
            await copyFile(lease.path, join(retainedDirectory, `${label}-${rate}.wav`));
            await copyFile(
              join(directory, `${scoreLabel}.wav`),
              join(retainedDirectory, `score-${label}-${rate}.wav`),
            );
          }
        } finally {
          for (const lease of leases) lease.release();
          await preparation.dispose();
          await rm(directory, { recursive: true, force: true });
        }
      },
    );
  },
);

it.skipIf(!required && !nativeProbe?.ok)(
  'matches the prepared legacy reader offset, wrap, and silent EOF to bounded source frames',
  async () => {
    requireAcousticRuntime();
    const directory = await mkdtemp(join(tmpdir(), 'blue-prepared-legacy-feedback-'));
    const preparation = new ClipStretchPreparation({
      executeCsound: (request, hooks) => service.executeCsound(request, hooks),
    });
    const leases: ClipStretchLease[] = [];
    try {
      const sourceSampleRate = 44100;
      const outputSampleRate = 48000;
      const sourceFrames = 44101;
      const source = buildWavBytes(2, sourceSampleRate, 16, sourceFrames);
      const samples = new DataView(source.buffer, source.byteOffset, source.byteLength);
      const amplitudeAt = (frame: number) => (5000 + frame / 4) / 32768;
      for (let frame = 0; frame < sourceFrames; frame++) {
        const sample = Math.round(amplitudeAt(frame) * 32768);
        samples.setInt16(44 + frame * 4, sample, true);
        samples.setInt16(46 + frame * 4, -sample, true);
      }
      await writeFile(join(directory, 'legacy.wav'), source);

      const data = new BlueData();
      const props = data.getProjectProperties();
      props.sampleRate = String(outputSampleRate);
      props.ksmps = '64';
      props.useZeroDbFS = true;
      data.getMixer().setEnabled(false);
      const score = data.getScore();
      const context = score.getTimeContext();
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      score.push(group);
      const scene = data.getClips().addScene();
      for (const looping of [false, true]) {
        const clip = new AudioClip();
        clip.setAudioFile('legacy.wav');
        clip.setAudioDuration(sourceFrames / sourceSampleRate);
        clip.setStartTime(TimePosition.beats(0));
        clip.setFileStartTime(0.25);
        clip.setReverse(true);
        clip.setLooping(context, looping);
        clip.setSubjectiveDuration(TimeDuration.seconds(1.25));
        const clipId = looping ? 'looped' : 'one-shot';
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: clipId,
          groupId: group.getUniqueId(),
          trackId: track.getUniqueId(),
          item: clip,
          mode: 'oneShot',
        });
        const prepared = await prepareProjectClips(
          data,
          [{ sceneId: scene.id, clipId }],
          directory,
          {
            preparation,
            scope: { signal: new AbortController().signal, retain: (lease) => leases.push(lease) },
          },
        );
        if (!prepared.eligible) throw new Error(prepared.reason);
        const derivative = leases.at(-1)!;
        expect(derivative.frames).toBe(48001);
        const fields = prepared.clips[0]!.events[0]!.pfields;
        const csd = prepared.startup.csdText
          .replace(/^blueClipVoice p1\r?\n/gm, '')
          .replace('f 0 z', `i ${[fields[0], 0, 1.25, ...fields.slice(3)].join(' ')}`);
        await renderWithBlueEngine(directory, clipId, csd, `${clipId}.wav`);
        const output = decodeWavFile(join(directory, `${clipId}.wav`));
        const dry = decodeWavFile(derivative.path);
        expect(dry.samples[0]).toBeCloseTo(amplitudeAt(sourceFrames - 1), 4);
        const sourceAt = (phaseFrames: number) =>
          mapClipOutputPhaseToSourcePosition({
            phaseFrames,
            outputSampleRate,
            sourceSampleRate,
            sourceFrames,
            preparedOutputFrames: derivative.frames,
            fileStartTime: 0.25,
            looping,
            reverse: true,
            prepared: true,
          });
        expect(output.samples[128 * 2]).toBeCloseTo(amplitudeAt(sourceAt(128)!.frame), 4);
        const eof = derivative.frames - 12000;
        if (looping) {
          expect(sourceAt(eof)?.frame).toBe(sourceFrames - 1);
          expect(output.samples[(eof + 128) * 2]).toBeCloseTo(
            amplitudeAt(sourceAt(eof + 128)!.frame),
            4,
          );
        } else {
          expect(sourceAt(eof)).toBeNull();
          expect(output.samples[(eof + 128) * 2]).toBe(0);
        }
      }
    } finally {
      for (const lease of leases) lease.release();
      await preparation.dispose();
      await rm(directory, { recursive: true, force: true });
    }
  },
);

describe('real Clips runtime feedback acoustic sync (T017)', () => {
  function markerFixtureWave(
    sampleRate: number,
    totalSeconds: number,
    markersSec: readonly number[],
  ) {
    const totalFrames = Math.round(sampleRate * totalSeconds);
    const wav = buildWavBytes(2, sampleRate, 16, totalFrames);
    const view = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
    for (const markerSec of markersSec) {
      const center = Math.round(markerSec * sampleRate);
      for (let offset = 0; offset < 4; offset += 1) {
        const frame = center + offset;
        if (frame < 0 || frame >= totalFrames) continue;
        const val = Math.round(32767 * 0.9);
        view.setInt16(44 + frame * 4, val, true);
        view.setInt16(46 + frame * 4, val, true);
      }
    }
    return wav;
  }

  function detectMarkerFrames(
    samples: Float64Array,
    channels: number,
    sampleRate: number,
    minGapSeconds = 0.08,
  ): number[] {
    const peaks: number[] = [];
    const minGap = Math.round(sampleRate * minGapSeconds);
    const frameCount = Math.floor(samples.length / channels);
    for (let frame = 0; frame < frameCount; frame += 1) {
      const amp = Math.abs(samples[frame * channels] ?? 0);
      if (amp >= 0.3) {
        if (peaks.length === 0 || frame - peaks.at(-1)! >= minGap) {
          peaks.push(frame);
        }
      }
    }
    return peaks;
  }

  function circularPhaseDistance(a: number, b: number, cycle: number): number {
    const diff = Math.abs((((a - b) % cycle) + cycle) % cycle);
    return Math.min(diff, cycle - diff);
  }

  it.skipIf(!required && !nativeProbe?.ok)(
    'aligns reported 0x35 phases and AudioClip source positions with acoustic markers within 64 frames at 44,100 and 48,000 Hz across launch modes, loop lengths, edits, and prepared excerpts (T017)',
    async (context) => {
      const report = requireAcousticRuntime();
      // Offline reader cases above only require Csound. This case also publishes
      // filenames as wide p-fields and reads the realtime Clips feedback stream.
      const missing = [
        RUNTIME_SCORE_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
        RUNTIME_SCORE_CLIPS_FEATURE,
        RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
        RUNTIME_SCORE_WIDE_PFIELDS_FEATURE,
      ].filter((feature) => !report.engine.features.includes(feature));
      if (report.csound.runtimeScoreHost !== 'available')
        missing.push('runtimeScoreHost=available');
      if (missing.length) {
        const reason =
          'Rebuild Blue Engine with the Csound 7 SDK or set BLUE_ENGINE_PATH. ' +
          engine +
          ' lacks ' +
          missing.join(', ');
        if (required) throw new Error(reason);
        context.skip(reason);
      }

      for (const outputRate of [44100, 48000] as const) {
        const sourceRate = outputRate === 48000 ? 44100 : 48000;
        const directory = await mkdtemp(join(tmpdir(), `blue-clip-feedback-sync-${outputRate}-`));
        const preparation = new ClipStretchPreparation({
          executeCsound: (request, hooks) => service.executeCsound(request, hooks),
        });
        const bridge = new EngineBridge(
          new BrowserWindow(),
          engine,
          undefined,
          undefined,
          'realtime',
          service,
        );
        try {
          const sourceName = 'markers.wav';
          const sourceMarkers = {
            direct1BarInitial: 0.7, // inside [0.5, 0.9] -> +0.2s (midpoint of 0.4s cycle)
            direct1BarEdited: 1.1, // inside [1.0, 1.4] -> +0.1s (quarter of 0.4s cycle)
            prepared1Bar: 1.7, // inside [1.5, 2.3] (0.8s @ 300 BPM -> 0.4s @ 600 BPM) -> +0.2s in source = 1/4 of cycle
            direct4Bar: 2.8, // inside [2.4, 4.0] (1.6s @ 600 BPM) -> +0.4s in 1.6s cycle (1/4 of cycle)
          };
          await writeFile(
            join(directory, sourceName),
            markerFixtureWave(sourceRate, 4.5, Object.values(sourceMarkers)),
          );
          const renderedWav = join(directory, `rendered-${outputRate}.wav`);

          const data = new BlueData();
          const props = data.getProjectProperties();
          props.sampleRate = props.diskSampleRate = String(outputRate);
          props.ksmps = props.diskKsmps = '64';
          props.useZeroDbFS = props.diskUseZeroDbFS = true;
          const score = data.getScore();
          const tempoMap = score.getTimeContext().getTempoMap();
          tempoMap.setTempo(600); // 1 beat = 0.1s -> 1 bar (4 beats) = 0.4s, 4 bars (16 beats) = 1.6s
          tempoMap.setEnabled(true);
          const group = new TrackLayerGroup();
          const track = group.newLayerAt(0);
          score.push(group);

          const clips = data.getClips();
          clips.launchQuantization = 'None';
          clips.launchMode = 'triggerFromStart';
          const sceneDirect1 = clips.addScene();
          const scenePrepared = clips.addScene();
          const sceneDirect4 = clips.addScene();
          const addr = { groupId: group.getUniqueId(), trackId: track.getUniqueId() };

          const clip1 = new AudioClip();
          clip1.setName('Direct1Bar');
          clip1.setAudioFile(sourceName);
          clip1.setAudioDuration(4.5);
          clip1.editTiming(score.getTimeContext(), {
            kind: 'excerpt',
            startSeconds: 0.5,
            endSeconds: 0.9,
          });
          clips.setCell(sceneDirect1.id, {
            ...addr,
            kind: 'clip',
            id: 'direct-1bar',
            mode: 'loop',
            item: clip1,
          });

          const clipPrepared = new AudioClip();
          clipPrepared.setName('PreparedRepitch1Bar');
          clipPrepared.setAudioFile(sourceName);
          clipPrepared.setAudioDuration(4.5);
          clipPrepared.editTiming(score.getTimeContext(), {
            kind: 'fitBpm',
            mode: 'repitch',
            bpm: 300,
            startSeconds: 1.5,
            endSeconds: 2.3,
          });
          clips.setCell(scenePrepared.id, {
            ...addr,
            kind: 'clip',
            id: 'prepared-1bar',
            mode: 'loop',
            item: clipPrepared,
          });

          const clip4 = new AudioClip();
          clip4.setName('Direct4Bar');
          clip4.setAudioFile(sourceName);
          clip4.setAudioDuration(4.5);
          clip4.editTiming(score.getTimeContext(), {
            kind: 'excerpt',
            startSeconds: 2.4,
            endSeconds: 4.0,
          });
          clips.setCell(sceneDirect4.id, {
            ...addr,
            kind: 'clip',
            id: 'direct-4bar',
            mode: 'loop',
            item: clip4,
          });

          const session = new ProjectSession();
          const initialSnap = session.replace(data, join(directory, 'sync.blue'));
          const documentId = initialSnap.documentId!;
          const snapshots: ClipPlaybackStatus[] = [];

          const controller = new ClipPlaybackController({
            read: () => session.read(),
            prepare: async (project, selection, compiled, scope) => {
              const result = await prepareProjectClips(project, selection, directory, {
                compiled,
                preparation,
                scope,
              });
              if (!result.eligible) return result;
              if (!compiled) {
                const recorder = `
chn_k "testRecorderStop", 1
chn_k "testRecorderFrames", 2
instr 99
  kFrames init 0
  aL, aR monitor
  fout ${JSON.stringify(renderedWav.replaceAll('\\', '/'))}, 14, aL, aR
  kFrames += ksmps
  if chnget:k("testRecorderStop") == 1 then
    chnset kFrames, "testRecorderFrames"
    turnoff
  endif
endin
alwayson 99
`;
                return {
                  ...result,
                  startup: {
                    ...result.startup,
                    csdText: result.startup.csdText.replace(
                      '</CsInstruments>',
                      `${recorder}</CsInstruments>`,
                    ),
                  },
                };
              }
              return result;
            },
            start: async (
              prepared,
              candidate,
              docId,
              isCurrent,
              onClipsStatus,
              onClipsReadersClosed,
            ) => {
              const res = await bridge.playCSD(
                prepared.startup.csdText,
                prepared.startup.parameters,
                undefined,
                directory,
                ['-+rtaudio=null', '-odac', '-d', '-m0'],
                undefined,
                undefined,
                {
                  candidate,
                  startBeat: 0,
                  loop: null,
                  documentId: docId,
                  sampleRate: outputRate,
                  isCurrent,
                  onClipsStatus,
                  onClipsReadersClosed,
                },
              );
              if (!res.ok) {
                throw new Error(res.runtimeFallbackReason ?? res.errorMessage ?? 'playCSD failed');
              }
            },
            publish: async (candidate, isCurrent) => {
              const res = await bridge.publishClipRevision(candidate, isCurrent);
              if (!res.ok) throw new Error(res.message);
            },
            stop: async () => {
              await bridge.stopEngine();
            },
            notify: (status) => {
              snapshots.push(structuredClone(status));
            },
          });

          // 1) Launch direct 1-bar loop (triggerFromStart) and observe at least one full cycle.
          expect(
            await controller.command({
              documentId,
              sessionId: session.read().sessionId,
              revision: session.read().revision,
              type: 'launch-clip',
              sceneId: sceneDirect1.id,
              clipId: 'direct-1bar',
            }),
          ).toEqual({ ok: true });

          await vi.waitFor(
            () => {
              const latest = snapshots.at(-1);
              expect(latest?.timing?.mode).toBe('precise');
              expect(latest?.timing?.observationFrame).toBeGreaterThan(
                Math.round(outputRate * 0.45),
              );
            },
            { timeout: 6000 },
          );
          const direct1Rev = snapshots.at(-1)!.instances![0]!.audibleRevision!;

          // 2) Mid-loop edit on 1-bar direct excerpt -> observe audibleRevision transition at wrap.
          clip1.editTiming(score.getTimeContext(), {
            kind: 'excerpt',
            startSeconds: 1.0,
            endSeconds: 1.4,
          });
          session.recordMutation({ changed: true });
          controller.onProjectEdit(['clips']);
          await vi.waitFor(
            () => {
              const postEdit = snapshots.find(
                (s) =>
                  s.timing?.mode === 'precise' &&
                  s.instances?.[0]?.clipId === 'direct-1bar' &&
                  s.instances[0].audibleRevision !== direct1Rev &&
                  s.instances[0].audioSource?.excerptStartSeconds === 1.0,
              );
              expect(postEdit).toBeDefined();
            },
            { timeout: 6000 },
          );
          const direct1EditedSnap = snapshots
            .filter(
              (s) =>
                s.timing?.mode === 'precise' &&
                s.instances?.[0]?.clipId === 'direct-1bar' &&
                s.instances[0].audibleRevision !== direct1Rev,
            )
            .at(-1)!;
          const direct1EditFrame = direct1EditedSnap.timing!.observationFrame;
          await vi.waitFor(
            () =>
              expect(snapshots.at(-1)?.timing?.observationFrame).toBeGreaterThan(
                direct1EditFrame + Math.round(outputRate * 0.45),
              ),
            { timeout: 6000 },
          );

          // 3) Switch launchMode to legatoFromClip and launch prepared repitch excerpt (rate-converted).
          clips.launchMode = 'legatoFromClip';
          const prepLaunchRev = session.recordMutation({ changed: true });
          expect(
            await controller.command({
              documentId,
              sessionId: prepLaunchRev.sessionId,
              revision: prepLaunchRev.revision,
              type: 'launch-clip',
              sceneId: scenePrepared.id,
              clipId: 'prepared-1bar',
            }),
          ).toEqual({ ok: true });
          await vi.waitFor(
            () => {
              const prepSnap = snapshots
                .filter(
                  (s) =>
                    s.timing?.mode === 'precise' && s.instances?.[0]?.clipId === 'prepared-1bar',
                )
                .at(-1);
              expect(prepSnap?.instances?.[0]?.audioSource?.readerMode).toBe('prepared-excerpt');
              expect(prepSnap?.timing?.observationFrame).toBeGreaterThan(
                direct1EditFrame + Math.round(outputRate * 0.9),
              );
            },
            { timeout: 6000 },
          );

          // 4) Switch launchMode to legatoFromProject and launch 4-bar direct loop.
          clips.launchMode = 'legatoFromProject';
          const fourBarLaunchRev = session.recordMutation({ changed: true });
          const before4BarFrame = snapshots.at(-1)!.timing!.observationFrame;
          expect(
            await controller.command({
              documentId,
              sessionId: fourBarLaunchRev.sessionId,
              revision: fourBarLaunchRev.revision,
              type: 'launch-clip',
              sceneId: sceneDirect4.id,
              clipId: 'direct-4bar',
            }),
          ).toEqual({ ok: true });
          const endObservationFrame = await vi.waitFor(
            () => {
              const snap4 = snapshots
                .filter(
                  (s) => s.timing?.mode === 'precise' && s.instances?.[0]?.clipId === 'direct-4bar',
                )
                .at(-1);
              expect(snap4?.timing?.observationFrame).toBeGreaterThan(
                before4BarFrame + Math.round(outputRate * 1.75),
              );
              return snap4!.timing!.observationFrame;
            },
            { timeout: 6000 },
          );

          // Close the stock recorder independently of the engine's Stop handshake.
          expect(await bridge.setChannel('testRecorderStop', 1)).toMatchObject({ ok: true });
          const recording = await vi.waitFor(
            async () => {
              const frames = await bridge.getChannel('testRecorderFrames');
              expect(frames, 'Recorder reached its final block').toBeGreaterThanOrEqual(
                endObservationFrame,
              );
              const bytes = await readFile(renderedWav);
              expect(bytes.readUInt32LE(4) + 8, 'Finalized RIFF length').toBe(bytes.length);
              const wav = decodeWavBuffer(bytes);
              expect(wav.sampleRate).toBe(outputRate);
              expect(wav.channels).toBe(2);
              expect(wav.samples.length / wav.channels).toBe(frames);
              return { bytes, wav };
            },
            { timeout: 3000 },
          );

          if (outputRate === 44100) {
            // A forced child exit cannot finalize a Csound file. The recorded PCM must already exist.
            const running = bridge.getActiveSession();
            expect(running?.getChildProcess()?.kill('SIGKILL')).toBe(true);
            await running!.awaitExit();
          } else {
            await bridge.stopEngine();
          }
          controller.reset();

          expect((await readFile(renderedWav)).equals(recording.bytes)).toBe(true);
          const rendered = recording.wav;
          const peaks = detectMarkerFrames(rendered.samples, rendered.channels, outputRate);
          expect(peaks.length).toBeGreaterThanOrEqual(4);

          const checkPhaseAgreement = (
            label: string,
            predicate: (s: ClipPlaybackStatus) => boolean,
            expectedSourceSec: number,
          ) => {
            const matches = snapshots.filter(
              (s) => s.timing && s.timing.observationFrame <= endObservationFrame && predicate(s),
            );
            expect(matches.length, `Missing precise feedback for ${label}`).toBeGreaterThan(0);
            const snap = matches.at(-1)!;
            const inst = snap.instances![0]!;
            const obsFrame = snap.timing!.observationFrame;
            const cycle = inst.cycleFrames!;
            const audio = inst.audioSource!;
            const expectedRatio =
              (expectedSourceSec - audio.fileStartTime) /
              (audio.excerptEndSeconds! - audio.fileStartTime);
            const expectedMarkerPhase = Math.round(expectedRatio * cycle);

            // Locate the most recent rendered marker peak within [obsFrame - cycle, obsFrame].
            const matchingPeak = peaks
              .filter((p) => p <= obsFrame && p >= Math.max(0, obsFrame - cycle))
              .at(-1);
            expect(
              matchingPeak,
              `Expected acoustic marker for ${label} within [${Math.max(0, obsFrame - cycle)}, ${obsFrame}]; peaks=${JSON.stringify(peaks)}`,
            ).toBeDefined();

            const delta = obsFrame - matchingPeak!;
            const reportedPhaseAtPeak = (((inst.phaseFrames! - delta) % cycle) + cycle) % cycle;
            expect(
              circularPhaseDistance(reportedPhaseAtPeak, expectedMarkerPhase, cycle),
              `${label} phase distance at ${outputRate}Hz`,
            ).toBeLessThanOrEqual(64);

            const mapped = mapClipOutputPhaseToSourcePosition({
              phaseFrames: expectedMarkerPhase,
              cycleFrames: cycle,
              preparedOutputFrames: audio.preparedOutputFrames,
              outputSampleRate: outputRate,
              sourceSampleRate: audio.sourceSampleRate,
              sourceFrames: audio.sourceFrames,
              fileStartTime: audio.fileStartTime,
              excerpt: {
                mode: audio.readerMode === 'prepared-excerpt' ? 'repitch' : 'original',
                endSeconds: audio.excerptEndSeconds!,
              },
              reverse: audio.reverse,
              prepared: audio.readerMode === 'prepared-excerpt',
            });
            expect(mapped).not.toBeNull();
            expect(
              Math.abs(mapped!.seconds - expectedSourceSec) * sourceRate,
              `${label} source-position mapping at ${outputRate}Hz`,
            ).toBeLessThanOrEqual(64);
          };

          checkPhaseAgreement(
            'direct-1bar-initial',
            (s) =>
              s.timing?.mode === 'precise' &&
              s.instances?.[0]?.clipId === 'direct-1bar' &&
              s.instances[0].audibleRevision === direct1Rev &&
              s.timing.observationFrame >= Math.round(outputRate * 0.4),
            sourceMarkers.direct1BarInitial,
          );
          checkPhaseAgreement(
            'direct-1bar-edited',
            (s) =>
              s.timing?.mode === 'precise' &&
              s.instances?.[0]?.clipId === 'direct-1bar' &&
              s.instances[0].audibleRevision !== direct1Rev &&
              s.timing.observationFrame >= direct1EditFrame + Math.round(outputRate * 0.4),
            sourceMarkers.direct1BarEdited,
          );
          checkPhaseAgreement(
            'prepared-1bar-repitch',
            (s) =>
              s.timing?.mode === 'precise' &&
              s.instances?.[0]?.clipId === 'prepared-1bar' &&
              s.timing.observationFrame >= direct1EditFrame + Math.round(outputRate * 0.85),
            sourceMarkers.prepared1Bar,
          );
          checkPhaseAgreement(
            'direct-4bar-legato',
            (s) =>
              s.timing?.mode === 'precise' &&
              s.instances?.[0]?.clipId === 'direct-4bar' &&
              s.timing.observationFrame >= before4BarFrame + Math.round(outputRate * 1.75),
            sourceMarkers.direct4Bar,
          );
        } finally {
          await bridge.dispose();
          await preparation.dispose();
          await rm(directory, { recursive: true, force: true });
        }
      }
    },
    30000,
  );
});
