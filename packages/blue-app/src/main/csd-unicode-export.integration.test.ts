import { spawnSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { BrowserWindow } from 'electron';
import { AudioClip, BlueData, TrackLayerGroup } from '@blue/data';
import { decodeWavFile } from '@blue/data/test-support';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { expect, it, vi } from 'vite-plus/test';
import { preflightAudioLayout } from './audio-layout-preflight';
import { saveGeneratedCsdToDisk } from './csd-export';

vi.mock('electron', () => ({ dialog: {} }));

it.runIf(process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
  'opens an exported CSD in stock Csound with the unchanged Unicode recording',
  async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-unicode-export-'));
    const original = join(directory, 'media');
    const isolated = join(directory, 'export');
    const sourceName = 'Töm $1 Room.wav';
    await mkdir(original);
    await mkdir(isolated);
    const source = join(original, sourceName);
    try {
      const rate = 48000;
      const recording = Buffer.from(buildWavBytes(2, rate, 16, rate * 2));
      for (let frame = 0; frame < 2 * rate; frame++) {
        recording.writeInt16LE(
          Math.round(10000 * Math.sin((2 * Math.PI * 440 * frame) / rate)),
          44 + 4 * frame,
        );
        recording.writeInt16LE(
          Math.round(-4000 * Math.sin((2 * Math.PI * 660 * frame) / rate)),
          46 + 4 * frame,
        );
      }
      await writeFile(source, recording);
      const run = (csd: string, output: string) =>
        spawnSync('csound', ['-d', '-m0', '-W', '-f', '-o', output, csd], {
          cwd: isolated,
          encoding: 'utf8',
        });

      if (process.platform === 'win32') {
        const literal = source.replaceAll('\\', '/').replaceAll('$', '\\$');
        const probeName = join(isolated, 'literal-gen01.csd');
        await writeFile(
          probeName,
          `<CsoundSynthesizer>
<CsInstruments>
sr = ${rate}
ksmps = 64
nchnls = 1
0dbfs = 1
giTest ftgen 0, 0, 0, 1, "${literal}", 0, 0, 1
instr 1
 aSignal oscili 1, 440, giTest
 out aSignal
endin
</CsInstruments>
<CsScore>
i 1 0 .05
</CsScore>
</CsoundSynthesizer>
`,
        );
        const probe = run('literal-gen01.csd', 'literal-gen01.wav');
        console.info(`Stock Windows literal UTF-8 GEN01 exit ${probe.status}\n${probe.stderr}`);
        await rm(probeName);
        await rm(join(isolated, 'literal-gen01.wav'), { force: true });
      }

      const data = new BlueData();
      const props = data.getProjectProperties();
      props.diskSampleRate = String(rate);
      props.diskChannels = '2';
      props.diskUseZeroDbFS = true;
      props.diskZeroDbFS = '1';
      data.getMixer().setEnabled(false);
      data.getMixer().setPanningEnabled(false);
      const score = data.getScore();
      const tempo = score.getTimeContext().getTempoMap();
      tempo.setTempo(90);
      tempo.setEnabled(true);
      const group = new TrackLayerGroup();
      score.push(group);
      const track = group.newLayerAt(0);
      const clip = new AudioClip();
      clip.setAudioFile(source);
      clip.setAudioDuration(2);
      clip.editTiming(score.getTimeContext(), {
        kind: 'fitBeats',
        startSeconds: 0,
        endSeconds: 2,
        beats: 4,
      });
      track.push(clip);
      const file = join(isolated, 'exported.csd');
      await expect(
        saveGeneratedCsdToDisk({
          currentData: data,
          currentFilePath: join(directory, 'project.blue'),
          mainWindow: { webContents: {} as BrowserWindow['webContents'] },
          dialogApi: { showSaveDialog: vi.fn(async () => ({ canceled: false, filePath: file })) },
        }),
      ).resolves.toBe(file);
      expect(await readdir(isolated)).toEqual(['exported.csd']);
      expect(await readdir(original)).toEqual([sourceName]);
      const exported = await readFile(file, 'utf8');
      expect(exported).toContain(sourceName.replace('$', '\\$'));
      const output = run('exported.csd', 'render.wav');
      expect(output.status, output.stderr + output.stdout).toBe(0);
      const wav = decodeWavFile(join(isolated, 'render.wav'));
      expect(wav).toMatchObject({ sampleRate: rate, channels: 2, isFloat: true });
      expect(wav.samples.length / 2).toBeGreaterThanOrEqual(Math.floor((4 * 60 * rate) / 90));
      for (const [channel, hz, expectedLevel] of [
        [0, 440, 0.3],
        [1, 660, 0.12],
      ]) {
        let crossings = 0;
        let peak = 0;
        for (let frame = rate / 2; frame < (3 * rate) / 2; frame++) {
          const sample = wav.samples[2 * frame + channel]!;
          peak = Math.max(peak, Math.abs(sample));
          if (sample > 0 && wav.samples[2 * (frame - 1) + channel]! <= 0) crossings++;
        }
        expect(Math.abs(crossings - hz)).toBeLessThanOrEqual(2);
        expect(peak).toBeCloseTo(expectedLevel, 1);
      }
      if (process.platform === 'win32') {
        // UTF-8 interpreted as CP1252 can name a different existing file.
        await writeFile(join(original, 'TÃ¶m $1 Room.wav'), buildWavBytes(2, rate, 16, 2 * rate));
        const withSibling = run('exported.csd', 'with-sibling.wav');
        expect(withSibling.status, withSibling.stderr + withSibling.stdout).toBe(0);
        expect(
          Buffer.compare(
            Buffer.from(decodeWavFile(join(isolated, 'with-sibling.wav')).samples.buffer),
            Buffer.from(wav.samples.buffer),
          ),
        ).toBe(0);
      } else {
        const { manifest } = preflightAudioLayout(data, {
          projectDirectory: directory,
          isDiskRender: true,
        });
        if (!manifest) throw new Error('Expected verified audio layout');
        // An export made on Windows retains the UTF-8 original on other hosts.
        const portable = data.toDiskCSD(undefined, {
          ...manifest,
          windowsPlaybackPathBytes: new Map([[source, [...Buffer.from('C:/missing.wav')]]]),
        });
        await writeFile(join(isolated, 'portable.csd'), portable);
        const portability = run('portable.csd', 'portable.wav');
        expect(portability.status, portability.stderr + portability.stdout).toBe(0);
        expect(
          Buffer.compare(
            Buffer.from(decodeWavFile(join(isolated, 'portable.wav')).samples.buffer),
            Buffer.from(wav.samples.buffer),
          ),
        ).toBe(0);
      }
      expect(await readFile(source)).toEqual(recording);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  },
);
