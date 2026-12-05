import { existsSync } from 'node:fs';
import { copyFile, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { AudioClip, BlueData, TimePosition, TrackLayerGroup } from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { decodeWavFile } from '@blue/data/test-support';
import { describe, expect, it } from 'vite-plus/test';
import { preflightAudioLayout } from './audio-layout-preflight';
import { prepareProjectClips } from './clip-playback';
import { ClipStretchPreparation, type ClipStretchLease } from './clip-stretch-preparation';
import { EngineRuntimeService } from './engine-runtime';

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const platform = process.platform;
const name = process.platform === 'win32' ? 'blue-engine.exe' : 'blue-engine';
const engine =
  process.env.BLUE_ENGINE_PATH ||
  join(root, 'native', 'blue-engine', 'dist', `${platform}-${process.arch}`, name);
const retainedDirectory = process.env.BLUE_PREPARED_CLIP_PCM_ROOT;
const required = Boolean(retainedDirectory || process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1');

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

describe.skipIf(!required && !existsSync(engine))(
  'real AudioClip dry preparation and Score playback',
  () => {
    it.each([
      [44100, 'short', 0.1, [440, 660]],
      [44100, 'long', 0.15, [560, 880]],
      [48000, 'short', 0.1, [440, 660]],
      [48000, 'long', 0.15, [560, 880]],
    ] as const)(
      'prepares verified %i Hz %s dry PCM with the real engine worker',
      async (rate, label, period, hz) => {
        const directory = await mkdtemp(join(tmpdir(), 'blue-test-clip-pcm-'));
        const service = new EngineRuntimeService({
          isPackaged: false,
          resourcesPath: root,
          repoRoot: root,
          getSettingsEnginePath: () => engine,
          getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
        });
        const probe = await service.probe();
        if (!probe.ok) {
          await rm(directory, { recursive: true, force: true });
          if (required) throw new Error(probe.message);
          return;
        }
        const preparation = new ClipStretchPreparation({
          executeCsound: (request, hooks) => service.executeCsound(request, hooks),
        });
        const leases: ClipStretchLease[] = [];
        try {
          const source = join(
            directory,
            `Série "${label}" $ excerpt.wav`.replaceAll(
              process.platform === 'win32' ? '"' : '\0',
              '',
            ),
          );
          await writeFile(source, fixtureWave(rate, period * 2, hz));
          const data = new BlueData();
          const props = data.getProjectProperties();
          props.sampleRate = props.diskSampleRate = String(rate);
          props.ksmps = props.diskKsmps = '64';
          props.useZeroDbFS = props.diskUseZeroDbFS = true;
          data.getMixer().setEnabled(false);
          const score = data.getScore();
          score.getTimeContext().getTempoMap().setTempo(120);
          score.getTimeContext().getTempoMap().setEnabled(true);
          const group = new TrackLayerGroup();
          const track = group.newLayerAt(0);
          score.push(group);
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
          const { manifest } = preflightAudioLayout(data, {
            isDiskRender: true,
            projectDirectory: directory,
          });
          const csd = data.toDiskCSD(undefined, manifest);
          const scoreFile = join(directory, `${label}-${rate}.csd`);
          const rendered = join(directory, `${label}-${rate}.wav`);
          await writeFile(scoreFile, csd);
          const [clips, performance] = await Promise.all([
            prepareProjectClips(data, [{ sceneId: scene.id, clipId: label }], directory, {
              preparation,
              scope: {
                signal: new AbortController().signal,
                retain: (lease) => leases.push(lease),
              },
            }),
            service.executeCsound({
              kind: 'performance',
              operationId: `score-${label}-${rate}`,
              args: ['-d', '-m0', '-W', '-f', '-o', rendered, scoreFile],
              cwd: directory,
            }),
          ]);
          if (!clips.eligible) throw new Error(clips.reason);
          expect(leases).toHaveLength(1);
          const [lease] = leases as [ClipStretchLease];
          expect(lease).toMatchObject({
            sampleRate: rate,
            frames: Math.round(rate * period),
            channels: 2,
          });
          const encoded = clips.clips[0]!.events[0]!.pfields;
          expect(encoded.slice(4, 7)).toEqual([0, 0, expect.closeTo(period, 10)]);
          expect(new TextDecoder().decode(Uint8Array.from(encoded.slice(12)))).toBe(
            process.platform === 'win32' ? lease.path.replaceAll('\\', '/') : lease.path,
          );
          const dry = decodeWavFile(lease.path);
          expect(dry.samples.length).toBe(Math.round(rate * period) * 2);
          expect(dry.isFloat).toBe(true);

          expect(performance, performance.stderr).toMatchObject({
            state: 'completed',
            exitCode: 0,
          });
          const disk = decodeWavFile(rendered);
          const first = Math.round(rate * 0.02);
          const last = Math.round(rate * (period - 0.02));
          for (let channel = 0; channel < 2; channel++) {
            let referenceEnergy = 0;
            let differenceEnergy = 0;
            for (let frame = first; frame < last; frame++) {
              const index = frame * 2 + channel;
              referenceEnergy += dry.samples[index]! ** 2;
              differenceEnergy += (disk.samples[index]! - dry.samples[index]!) ** 2;
            }
            expect(referenceEnergy).toBeGreaterThan(1);
            expect(Math.sqrt(differenceEnergy / referenceEnergy)).toBeLessThan(0.02);
          }
          if (retainedDirectory) {
            await mkdir(retainedDirectory, { recursive: true });
            await copyFile(source, join(retainedDirectory, `source-${label}-${rate}.wav`));
            await copyFile(lease.path, join(retainedDirectory, `${label}-${rate}.wav`));
            await copyFile(rendered, join(retainedDirectory, `score-${label}-${rate}.wav`));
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
