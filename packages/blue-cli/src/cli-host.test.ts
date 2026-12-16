import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync, spawnSync } from 'node:child_process';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import * as scoreHost from '@blue/score-host';
import {
  BlueData,
  GenericScore,
  TuningProcessor,
  Element,
  AudioClip,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  prepareClipPlacement,
  External,
  JavaScriptObject,
  ObjectBuilder,
  SoundLayer,
} from '@blue/data';
import {
  buildAiffBytes,
  buildExtensibleWavBytes,
} from '../../blue-data/src/test-support/audio-fixtures';
import { prepareCliAudioLayout } from './audio-layout';
import { readBoundedAudioHeader } from './bounded-audio-header';

const binary = path.resolve('dist/blue-cli.cjs');
const directories: string[] = [];
function fixture(data = new BlueData()) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-cli-host-'));
  directories.push(directory);
  const project = path.join(directory, 'project.blue');
  const output = path.join(directory, 'project.csd');
  fs.writeFileSync(project, data.saveToString());
  return { directory, project, output };
}
afterEach(() => {
  for (const directory of directories.splice(0)) fs.rmSync(directory, { recursive: true });
});
// CLI startup on the shared Windows runner can exceed the default test timeout.
const cliTestTimeout = process.platform === 'win32' ? 20_000 : undefined;
describe('CLI host preparation', { timeout: cliTestTimeout }, () => {
  it('passes the decoded native path for a legacy file URL to the Windows reader', () => {
    const data = new BlueData();
    const { directory, output } = fixture(data);
    data.getMixer().setPanningEnabled(false);
    const sample = path.join(directory, 'Töm Room.wav');
    const filename = pathToFileURL(sample).href;
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    clip.setAudioFile(filename);
    track.push(clip);

    const platform = Object.getOwnPropertyDescriptor(process, 'platform')!;
    const bytes = [...Buffer.from('C:/Recordings/Take.wav')];
    const resolve = vi
      .spyOn(scoreHost, 'resolveStockWindowsAudioPaths')
      .mockImplementation((paths) => {
        expect([...paths]).toEqual([sample]);
        return new Map([[sample, bytes]]);
      });
    try {
      Object.defineProperty(process, 'platform', { ...platform, value: 'win32' });
      const layout = prepareCliAudioLayout(data, directory, 'disk', output);
      expect(layout?.windowsPlaybackPathBytes?.get(filename)).toEqual(bytes);
      expect(layout?.observations.has(filename)).toBe(false);
    } finally {
      Object.defineProperty(process, 'platform', platform);
      resolve.mockRestore();
    }
  });

  it('prepares an extensible WAV excerpt when native realpath fails', () => {
    const data = new BlueData();
    const { directory, output } = fixture(data);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const filename = 'extensible.wav';
    const clip = new AudioClip();
    clip.setAudioFile(filename);
    clip.setAudioDuration(1);
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'excerpt',
      startSeconds: 0.25,
      endSeconds: 0.75,
    });
    track.push(clip);
    const original = path.join(directory, filename);
    fs.writeFileSync(original, buildExtensibleWavBytes(2, 44100, 24, 44100));

    const realpath = vi.spyOn(fs.realpathSync, 'native').mockImplementation(() => {
      throw Object.assign(new Error('Path lookup failed'), { code: 'ENAMETOOLONG' });
    });
    try {
      const layout = prepareCliAudioLayout(data, directory, 'disk', output);
      expect(realpath).toHaveBeenCalled();
      expect(layout?.observations.get(filename)).toMatchObject({
        channels: 2,
        status: 'verified',
        sampleRate: 44100,
        frameCount: 44100,
      });
      expect(() => prepareCliAudioLayout(data, directory, 'disk', original)).toThrow(
        'The CSD output must be a different file from the original recording.',
      );
      fs.writeFileSync(original, buildExtensibleWavBytes(6, 44100, 24, 44100));
      expect(() => prepareCliAudioLayout(data, directory, 'disk', output)).toThrow(
        'Unsupported audio channel count',
      );
    } finally {
      realpath.mockRestore();
    }
  });

  it('rejects duplicate WAV data and AIFF SSND chunks after a complete first payload', () => {
    const { directory } = fixture();
    const wav = Buffer.from(buildExtensibleWavBytes(2, 96000, 16, 2));
    const duplicateWav = Buffer.concat([wav, wav.subarray(60)]);
    duplicateWav.writeUInt32LE(duplicateWav.length - 8, 4);
    const aiff = Buffer.from(buildAiffBytes(1, 48000, 16, 2));
    const ssnd = Buffer.alloc(20);
    ssnd.write('SSND');
    ssnd.writeUInt32BE(12, 4);
    const duplicateAiff = Buffer.concat([aiff, ssnd, ssnd]);
    duplicateAiff.writeUInt32BE(duplicateAiff.length - 8, 4);
    for (const [name, bytes] of [
      ['duplicate.wav', duplicateWav],
      ['duplicate.aiff', duplicateAiff],
    ] as const) {
      const source = path.join(directory, name);
      fs.writeFileSync(source, bytes);
      expect(() => readBoundedAudioHeader(source)).toThrow('Duplicate audio sample chunk.');
    }
  });

  it('observes an out-of-range bounded mono clip for Track panning', () => {
    const data = new BlueData();
    const { directory, output } = fixture(data);
    data.getMixer().setPanningEnabled(true);
    data.getProjectProperties().diskAlwaysRenderEntireProject = false;
    data.setRenderEndTime(1);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    const filename = 'mono-outside-window.wav';
    clip.setAudioFile(filename);
    clip.setAudioDuration(1);
    clip.setStartTime(TimePosition.beats(4));
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'excerpt',
      startSeconds: 0,
      endSeconds: 0.5,
    });
    track.push(clip);
    writeClipSample(path.join(directory, filename));

    const layout = prepareCliAudioLayout(data, directory, 'disk', output);
    expect(layout?.observations.get(filename)).toMatchObject({ channels: 1, status: 'verified' });
    fs.unlinkSync(path.join(directory, filename));
    expect(prepareCliAudioLayout(data, directory, 'disk', output)?.observations.has(filename)).toBe(
      false,
    );
  });
  it('resolves Scala scale references and preserves output when a scale disappears', () => {
    const { directory, project, output } = fixture();
    const scale = path.join(directory, 'scale.scl');
    fs.writeFileSync(scale, 'Test scale\n2\n3/2\n2\n');
    const data = new BlueData();
    const score = new GenericScore();
    score.setScoreText('i1 0 1 8.01');
    score
      .getNoteProcessorChain()
      .addProcessor(
        TuningProcessor.loadFromXML(
          Element.parse(
            '<noteProcessor type="TuningProcessor"><scale>' +
              scale +
              '</scale><baseFrequency>440</baseFrequency></noteProcessor>',
          ),
        ),
      );
    (data.getScore()[0]![0]! as SoundLayer).push(score);
    fs.writeFileSync(project, data.saveToString());
    execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output]);
    expect(fs.readFileSync(output, 'utf8')).toMatch(/i1\s+0\.0\s+4\s+660/);
    fs.unlinkSync(scale);
    fs.writeFileSync(output, 'previous output');
    const result = spawnSync(process.execPath, [binary, 'compile', '-p', project, '-o', output], {
      encoding: 'utf8',
    });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('Cannot resolve tuning scale');
    expect(fs.readFileSync(output, 'utf8')).toBe('previous output');
  });

  describe.each([1, 2])('%s-channel audio', (channels) => {
    function audioFixture({ useFileUrl = false, panning = true, spaceEncoding = '%20' } = {}) {
      const { directory, project, output } = fixture();
      const sample = path.join(directory, useFileUrl ? 'sample with space.wav' : 'sample.wav');
      const reference = useFileUrl
        ? pathToFileURL(sample).href.replace('sample%20', 'sample' + spaceEncoding)
        : path.basename(sample);
      const data = new BlueData();
      data.getMixer().setPanningEnabled(panning);
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      const clip = new AudioClip();
      clip.setAudioFile(reference);
      clip.setSubjectiveDuration(TimeDuration.beats(1));
      track.push(clip);
      data.getScore().length = 0;
      data.getScore().push(group);
      fs.writeFileSync(project, data.saveToString());
      writeClipSample(sample, { channels });
      return { project, output, sample, reference };
    }

    it.each([
      ['disk', []],
      ['realtime', ['--realtime']],
      ['Blue Live', ['--bluelive']],
    ] as const)('compiles in %s mode', (_mode, args) => {
      const { project, output } = audioFixture();
      execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output, ...args]);
      expect(fs.readFileSync(output, 'utf8')).toContain('<CsoundSynthesizer>');
    });

    it.each([true, false])('compiles an encoded file URL with panning %s', (panning) => {
      const { project, output, sample, reference } = audioFixture({ useFileUrl: true, panning });
      const source = fs.readFileSync(project, 'utf8');
      expect(reference).toContain('%20');
      if (!panning) fs.unlinkSync(sample);

      execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output]);

      const score = fs.readFileSync(output, 'utf8').split('<CsScore>')[1];
      expect(score).toContain('"' + sample.replaceAll('\\', '/') + '"');
      expect(score).not.toContain(reference);
      expect(fs.readFileSync(project, 'utf8')).toBe(source);
    });

    it.each(['%2F', '%00'])(
      'rejects a file URL containing %s with panning off',
      (spaceEncoding) => {
        const { project, output, reference } = audioFixture({
          useFileUrl: true,
          panning: false,
          spaceEncoding,
        });
        const source = fs.readFileSync(project, 'utf8');
        fs.writeFileSync(output, 'previous output');

        const result = spawnSync(
          process.execPath,
          [binary, 'compile', '-p', project, '-o', output],
          {
            encoding: 'utf8',
            timeout: process.platform === 'win32' ? 15_000 : undefined,
          },
        );
        expect(result.status).toBe(1);
        expect(result.stderr).toContain('Cannot resolve audio file URL ' + reference);
        expect(fs.readFileSync(output, 'utf8')).toBe('previous output');
        expect(fs.readFileSync(project, 'utf8')).toBe(source);
      },
    );

    it('rejects a missing source without replacing output', () => {
      const { project, output, sample } = audioFixture();
      fs.unlinkSync(sample);
      fs.writeFileSync(output, 'previous output');
      const result = spawnSync(process.execPath, [binary, 'compile', '-p', project, '-o', output], {
        encoding: 'utf8',
      });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('Cannot inspect audio file');
      expect(fs.readFileSync(output, 'utf8')).toBe('previous output');
    });
  });

  function placedAudioFixture(relativePath: string, panning: boolean, useFileUrl: boolean) {
    const { directory, project, output } = fixture();
    const sample = path.join(directory, relativePath);
    const reference = useFileUrl ? pathToFileURL(sample).href : relativePath;
    const data = new BlueData();
    data.getMixer().setPanningEnabled(panning);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    clip.setAudioFile(reference);
    clip.setAudioDuration(4);
    clip.setFileStartTime(0.625);
    clip.setSubjectiveDuration(TimeDuration.beats(3));
    const scene = data.getClips().addScene();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'wav-clip',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: clip,
    });
    const { preview, placements } = prepareClipPlacement(data, {
      sceneId: scene.id,
      startBeat: 4,
      durationBeats: 4,
    });
    expect(preview.blockers).toEqual([]);
    expect(placements).toHaveLength(2);
    for (const { item } of placements) track.push(item);
    const source = data.saveToString();
    fs.writeFileSync(project, source);
    return { directory, project, output, sample, source };
  }

  function writeClipSample(filePath: string, { channels = 1, frames = 1, amplitude = 0 } = {}) {
    const sampleRate = 44100;
    const frameBytes = channels * 2;
    const wav = Buffer.alloc(44 + frames * frameBytes);
    wav.write('RIFF');
    wav.writeUInt32LE(wav.length - 8, 4);
    wav.write('WAVEfmt ', 8);
    wav.writeUInt32LE(16, 16);
    wav.writeUInt16LE(1, 20);
    wav.writeUInt16LE(channels, 22);
    wav.writeUInt32LE(sampleRate, 24);
    wav.writeUInt32LE(sampleRate * frameBytes, 28);
    wav.writeUInt16LE(frameBytes, 32);
    wav.writeUInt16LE(16, 34);
    wav.write('data', 36);
    wav.writeUInt32LE(frames * frameBytes, 40);
    for (let sample = 0; sample < frames * channels; sample++)
      wav.writeInt16LE(sample % 20 < 10 ? amplitude : -amplitude, 44 + sample * 2);
    fs.mkdirSync(path.dirname(filePath), { recursive: true });
    fs.writeFileSync(filePath, wav);
  }

  function expectPlacementNotes(output: string, scoreFile: string) {
    const notes = fs
      .readFileSync(output, 'utf8')
      .split('\n')
      .map((line) => line.split('\t'));
    const file = '"' + scoreFile + '"';
    expect(notes.filter((fields) => fields[3] === file).map((fields) => fields.slice(1))).toEqual([
      ['4.0', '3', file, '0.625', '0', '3', '0', '0', '0', '0', '1'],
      ['7.0', '1', file, '0.625', '0', '1', '0', '0', '0', '0', '1'],
    ]);
  }

  it.each([true, false])('writes native path separators with panning %s', (panning) => {
    const filename = path.join('Kick', 'Room.wav');
    const { project, output, sample, source } = placedAudioFixture(filename, panning, false);
    writeClipSample(sample, { frames: 44100 * 4, amplitude: 5000 });

    execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output]);

    expectPlacementNotes(output, (panning ? sample : filename).replaceAll('\\', '/'));
    expect(fs.readFileSync(project, 'utf8')).toBe(source);
  });

  describe.skipIf(process.platform === 'win32').each([true, false])(
    'placed POSIX filenames with panning %s',
    (panning) => {
      it.each([true, false])('rejects a literal backslash (file URL %s)', (useFileUrl) => {
        const { directory, project, output, sample, source } = placedAudioFixture(
          'Kick\\Room.wav',
          panning,
          useFileUrl,
        );
        writeClipSample(sample, { frames: 44100 * 4, amplitude: 9000 });
        writeClipSample(path.join(directory, 'Kick', 'Room.wav'), {
          frames: 44100 * 4,
          amplitude: 5000,
        });
        fs.writeFileSync(output, 'previous output');

        const result = spawnSync(
          process.execPath,
          [binary, 'compile', '-p', project, '-o', output],
          {
            encoding: 'utf8',
          },
        );

        expect(result.status).toBe(1);
        expect(result.stderr).toMatch(/backslash/i);
        expect(result.stderr).toMatch(/rename.*relink/i);
        expect(fs.readFileSync(output, 'utf8')).toBe('previous output');
        expect(fs.readFileSync(project, 'utf8')).toBe(source);
      });

      it.each([true, false])('escapes CR and LF (file URL %s)', (useFileUrl) => {
        for (const filename of ['Kick\rRoom.wav', 'Kick\nRoom.wav']) {
          const { project, output, sample, source } = placedAudioFixture(
            filename,
            panning,
            useFileUrl,
          );
          writeClipSample(sample, {
            frames: 44100 * 4,
            amplitude: filename.includes('\r') ? 13000 : 16000,
          });

          execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output]);

          const playback = panning || useFileUrl ? sample : filename;
          expectPlacementNotes(output, playback.replaceAll('\r', '\\r').replaceAll('\n', '\\n'));
          expect(fs.readFileSync(project, 'utf8')).toBe(source);
        }
      });
    },
  );

  it('shares on-load JavaScript state with score generation', () => {
    const data = new BlueData();
    const init = new JavaScriptObject();
    init.setOnLoadProcessable(true);
    init.setJavaScriptCode('var sharedFrequency = 523;');
    const muted = new SoundLayer();
    muted.setMuted(true);
    muted.push(init);
    data.getScore()[0]!.push(muted);
    const score = new JavaScriptObject();
    score.setJavaScriptCode('score = "i1 0 1 " + sharedFrequency;');
    (data.getScore()[0]![0]! as SoundLayer).push(score);
    const { project, output } = fixture(data);
    execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output], {
      timeout: process.platform === 'win32' ? 15_000 : undefined,
    });
    expect(fs.readFileSync(output, 'utf8')).toMatch(/i1\s+0\.0\s+4\s+523/);
  });

  it.each(['External', 'ObjectBuilder'])(
    'runs %s commands in the project directory and fails on errors',
    (type) => {
      const data = new BlueData();
      const object = type === 'External' ? new External() : new ObjectBuilder();
      const callOperator = process.platform === 'win32' ? '& ' : '';
      const command = `${callOperator}"${process.execPath}" generator.cjs $infile $outfile`;
      object.setCommandLine(command);
      if (object instanceof External) object.setText('source');
      else {
        object.setLanguageType('EXTERNAL');
        object.setCode('source');
      }
      (data.getScore()[0]![0]! as SoundLayer).push(object);
      const { directory, project, output } = fixture(data);
      fs.writeFileSync(
        path.join(directory, 'generator.cjs'),
        "const fs=require('fs'); if(fs.readFileSync(process.argv[2],'utf8')!=='source')process.exit(2); fs.writeFileSync(process.argv[3], 'i1 0 1 440');",
      );
      execFileSync(process.execPath, [binary, 'compile', '-p', project, '-o', output]);
      expect(fs.readFileSync(output, 'utf8')).toMatch(/i1\s+0/);
      fs.writeFileSync(path.join(directory, 'generator.cjs'), 'process.exit(2)');
      fs.writeFileSync(output, 'previous output');
      const result = spawnSync(process.execPath, [binary, 'compile', '-p', project, '-o', output], {
        encoding: 'utf8',
      });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('External score generation failed');
      expect(fs.readFileSync(output, 'utf8')).toBe('previous output');
    },
    30_000,
  );

  it('protects the project from direct, symbolic-link and hard-link output aliases', () => {
    const { project, directory } = fixture();
    const source = fs.readFileSync(project, 'utf8');
    const hard = path.join(directory, 'hard.csd');
    const symbolic = path.join(directory, 'symbolic.csd');
    fs.linkSync(project, hard);
    fs.symlinkSync(project, symbolic);
    for (const output of [project, hard, symbolic]) {
      const result = spawnSync(process.execPath, [binary, 'compile', '-p', project, '-o', output], {
        encoding: 'utf8',
      });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('different file');
      expect(fs.readFileSync(project, 'utf8')).toBe(source);
    }
  });
});
