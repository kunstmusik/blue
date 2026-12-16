import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  AudioClip,
  BlueData,
  ScoreTrack,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  prepareClipPlacement,
} from '@blue/data';
import { buildAiffBytes, buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { decodeWavFile } from '@blue/data/test-support';
import {
  audioLayoutDiagnosticFromError,
  preflightAudioLayout,
  preflightBlueEngineScoreAudioLayout,
  type AudioLayoutPreflightDeps,
} from './audio-layout-preflight';

describe('audio-layout-preflight (T008, T054, T060, T064)', () => {
  let tmpDir: string;

  beforeEach(() => {
    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'preflight-test-'));
  });

  afterEach(() => {
    if (tmpDir && fs.existsSync(tmpDir)) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  function placeLoop(source: string, panning: boolean) {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(panning);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    clip.setAudioFile(source);
    clip.setFileStartTime(0.625);
    clip.setAudioDuration(4);
    clip.setSubjectiveDuration(TimeDuration.beats(3));
    const clips = data.getClips();
    const scene = clips.addScene();
    clips.setCell(scene.id, {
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
    return data;
  }

  it('skips preflight when Mixer panning is disabled', () => {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(false);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile('/does/not/exist.wav');
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const result = preflightAudioLayout(data);
    expect(result.success).toBe(true);
    expect(result.manifest).toBeNull();
    expect(result.diagnostics).toEqual([]);
  });

  it('allows four output channels for shared playback with panning disabled', () => {
    const data = new BlueData();
    data.getProjectProperties().channels = '4';
    data.getMixer().setPanningEnabled(false);
    const options = { clipAudioFiles: new Set<string>() };

    expect(preflightBlueEngineScoreAudioLayout(data, options)).toMatchObject({
      success: true,
      diagnostics: [],
    });

    data.getMixer().setPanningEnabled(true);
    expect(preflightBlueEngineScoreAudioLayout(data, options)).toMatchObject({
      success: false,
      diagnostics: [{ code: 'UNSUPPORTED_OUTPUT_CHANNELS', outputChannels: 4 }],
    });
    data.getMixer().setEnabled(false);
    expect(preflightBlueEngineScoreAudioLayout(data, options).success).toBe(true);
  });

  it('keeps the source layout check for four-channel projects', () => {
    const data = new BlueData();
    data.getProjectProperties().channels = '4';
    data.getMixer().setPanningEnabled(false);
    const source = 'source.wav';
    const file = path.join(tmpDir, source);
    const options = { projectDirectory: tmpDir, clipAudioFiles: new Set([source]) };

    fs.writeFileSync(file, buildWavBytes(2, 44100, 16, 128));
    const ready = preflightBlueEngineScoreAudioLayout(data, options);
    expect(ready.success).toBe(true);
    expect(ready.manifest?.observations.get(source)).toMatchObject({ channels: 2 });

    fs.writeFileSync(file, buildWavBytes(4, 44100, 16, 128));
    expect(preflightBlueEngineScoreAudioLayout(data, options)).toMatchObject({
      success: false,
      diagnostics: [{ code: 'UNSUPPORTED_SOURCE_CHANNELS', observedChannels: 4 }],
    });
  });

  it('checks intersecting bounded Score media without panning and ignores missing bins', () => {
    const data = placeLoop('original.wav', false);
    const group = data.getScore().find((entry) => entry instanceof TrackLayerGroup)!;
    const context = data.getScore().getTimeContext();
    const item = group[0]![0] as AudioClip;
    group[0]!.splice(1);
    item.setName('Steady four');
    item.setStartTime(TimePosition.beats(8));
    item.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 1, endSeconds: 3 });
    const file = path.join(tmpDir, 'original.wav');
    fs.writeFileSync(file, buildWavBytes(2, 44100, 16, 44100 * 4));
    const options = { projectDirectory: tmpDir };
    expect(
      preflightAudioLayout(data, options).manifest?.observations.get('original.wav'),
    ).toMatchObject({ frameCount: 176400, channels: 2, sampleRate: 44100 });
    expect(
      preflightAudioLayout(
        data,
        { ...options, inspectHeaders: false },
        {
          probe: {
            isFile() {
              throw new Error('observation attempted filesystem access');
            },
          },
        },
      ),
    ).toMatchObject({
      success: false,
      diagnostics: [{ message: expect.stringContaining('Steady four') }],
    });
    fs.writeFileSync(file, buildWavBytes(2, 44100, 16, 44100));
    expect(preflightAudioLayout(data, options).diagnostics[0]).toMatchObject({
      code: 'INVALID_AUDIO_CLIP_EXCERPT',
      message: expect.stringContaining('Steady four'),
    });
    data.setRenderStartTime(12);
    expect(preflightAudioLayout(data, options).success).toBe(true);
  });

  it.skipIf(process.platform === 'win32')(
    'probes the physical POSIX parent of a symlink for both authored spellings',
    () => {
      const media = path.join(tmpDir, 'physical');
      const child = path.join(media, 'child');
      fs.mkdirSync(child, { recursive: true });
      fs.symlinkSync(child, path.join(tmpDir, 'linked-child'));
      fs.writeFileSync(path.join(media, 'take.wav'), buildWavBytes(2, 48000, 16, 2 * 48000));
      fs.writeFileSync(path.join(tmpDir, 'take.wav'), 'truncated decoy');

      const data = placeLoop('take.wav', false);
      const score = data.getScore();
      const group = score.find((entry) => entry instanceof TrackLayerGroup)!;
      const clip = group[0]![0] as AudioClip;
      group[0]!.splice(1);
      clip.editTiming(score.getTimeContext(), {
        kind: 'fitBeats',
        startSeconds: 0,
        endSeconds: 2,
        beats: 4,
      });
      const relative = 'linked-child/../take.wav';
      const absolute = tmpDir + '/' + relative;
      for (const authored of [relative, absolute]) {
        clip.setAudioFile(authored);
        const result = preflightAudioLayout(data, { projectDirectory: tmpDir, isDiskRender: true });
        expect(result.success, JSON.stringify(result.diagnostics)).toBe(true);
        expect(result.manifest?.observations.get(authored)).toMatchObject({
          channels: 2,
          sampleRate: 48000,
          frameCount: 96000,
        });
        expect(result.manifest?.playbackPaths?.get(authored)).toBe(absolute);
        expect(data.toDiskCSD(undefined, result.manifest)).toContain(absolute);
      }
    },
  );

  it.each(['WAV', 'AIFF'] as const)(
    'seeks past large valid %s metadata and rejects an incomplete payload',
    (format) => {
      const wav = format === 'WAV';
      const rate = 48000;
      const frames = 96000;
      const extra = Buffer.alloc(8 + 72 * 1024);
      extra.write(wav ? 'JUNK' : 'ANNO', 0);
      if (wav) extra.writeUInt32LE(extra.length - 8, 4);
      else extra.writeUInt32BE(extra.length - 8, 4);
      let recording: Buffer;
      if (wav) {
        const source = Buffer.from(buildWavBytes(2, rate, 16, frames));
        recording = Buffer.concat([source.subarray(0, 36), extra, source.subarray(36)]);
        recording.writeUInt32LE(recording.length - 8, 4);
      } else {
        const source = buildAiffBytes(2, rate, 16, frames);
        const sound = Buffer.alloc(16 + frames * 4);
        sound.write('SSND', 0);
        sound.writeUInt32BE(sound.length - 8, 4);
        recording = Buffer.concat([source, extra, sound]);
        recording.writeUInt32BE(recording.length - 8, 4);
      }
      const name = wav ? 'padded.wav' : 'padded.aiff';
      const file = path.join(tmpDir, name);
      fs.writeFileSync(file, recording);
      const data = placeLoop(name, false);
      const group = data.getScore().find((entry) => entry instanceof TrackLayerGroup)!;
      const clip = group[0]![0] as AudioClip;
      group[0]!.splice(1);
      clip.editTiming(data.getScore().getTimeContext(), {
        kind: 'fitBeats',
        beats: 4,
        startSeconds: 0,
        endSeconds: 2,
      });
      expect(preflightAudioLayout(data, { projectDirectory: tmpDir })).toMatchObject({
        success: true,
      });
      const selected = {
        projectDirectory: tmpDir,
        clipAudioFiles: new Set([name]),
        boundedClipAudioFiles: new Set([name]),
      };
      expect(preflightAudioLayout(data, selected).manifest?.observations.get(name)).toMatchObject({
        status: 'verified',
        channels: 2,
        frameCount: frames,
        sampleRate: rate,
      });
      fs.truncateSync(file, recording.length - 2);
      expect(preflightAudioLayout(data, selected)).toMatchObject({ success: false });
      expect(preflightAudioLayout(data, { projectDirectory: tmpDir })).toMatchObject({
        success: false,
      });
    },
  );

  it('resolves a selected launcher sample in the media folder while dormant Score files stay unprobed', () => {
    const data = placeLoop('dormant.wav', false);
    const sfDir = path.join(tmpDir, 'samples');
    fs.mkdirSync(sfDir);
    const file = path.join(sfDir, 'hit.wav');
    fs.writeFileSync(file, buildWavBytes(2, 44100, 16, 44100));
    const layout = preflightAudioLayout(data, {
      projectDirectory: tmpDir,
      sfDir,
      clipAudioFiles: new Set(['hit.wav']),
    });
    expect(layout.success).toBe(true);
    expect([...layout.manifest!.observations.keys()]).toEqual(['hit.wav']);
    expect(layout.manifest!.observations.get('hit.wav')).toMatchObject({
      status: 'verified',
      channels: 2,
    });
    expect(layout.manifest!.playbackPaths?.get('hit.wav')).toBe(file.split(path.sep).join('/'));
  });

  it.each([false, true])('uses the native WAV for placed file URLs with panning %s', (panning) => {
    const wav = path.join(tmpDir, 'loop take.wav');
    const url = pathToFileURL(wav).href;
    expect(url).toContain('loop%20take.wav');
    fs.writeFileSync(wav, buildWavBytes(1, 48000, 16, 48000 * 4));

    function playbackNotes(data: BlueData) {
      const before = data.saveToString();
      const reads: string[] = [];
      const result = preflightAudioLayout(
        data,
        { isDiskRender: true, projectDirectory: tmpDir },
        {
          readFileBytes: (filePath) => {
            reads.push(filePath);
            return fs.readFileSync(filePath);
          },
        },
      );
      expect(result.diagnostics).toEqual([]);
      expect(reads).toEqual(panning ? [wav] : []);
      if (panning) {
        expect(
          result.manifest?.observations.get(url) ?? result.manifest?.observations.get(wav),
        ).toMatchObject({ channels: 1, status: 'verified' });
      }
      const csd = data.toDiskCSD(undefined, result.manifest);
      expect(data.saveToString()).toBe(before);
      const scoreFile = wav.replaceAll('\\', '/');
      return csd.split('\n').filter((line) => line.includes(`\t"${scoreFile}"\t`));
    }

    const control = playbackNotes(placeLoop(wav, panning));
    expect(control).toHaveLength(2);
    expect(control[0]).toMatch(/\t4\.0\t3\t.*\t0\.625\t0\t3\t0\t0\t0\t0\t1$/);
    expect(control[1]).toMatch(/\t7\.0\t1\t.*\t0\.625\t0\t1\t0\t0\t0\t0\t1$/);
    const saved = placeLoop(url, panning).saveToString();
    expect(saved).toContain(url);
    expect(playbackNotes(BlueData.loadFromString(saved))).toEqual(control);
  });

  const csound = process.env.BLUE_CSOUND_PATH || 'csound';
  const csoundError: NodeJS.ErrnoException | undefined = spawnSync(csound, ['--version']).error;
  const missingCsound = !process.env.BLUE_CSOUND_PATH && csoundError?.code === 'ENOENT';
  it.skipIf(missingCsound).each([false, true])(
    'plays a dollar sign filename for the whole loop and prefix in Csound with panning %s',
    (panning) => {
      const wav = path.join(tmpDir, 'Kick $Take.wav');
      const bytes = buildWavBytes(2, 8000, 16, 8000 * 4);
      bytes.fill(0x20, 44); // Constant 0x2020 in each PCM channel.
      fs.writeFileSync(wav, bytes);
      const output = path.join(tmpDir, 'render.wav');
      const csd = path.join(tmpDir, 'project.csd');
      for (const source of [wav, pathToFileURL(wav).href]) {
        const project = placeLoop(source, panning);
        project.getProjectProperties().diskSampleRate = '8000';
        const saved = project.saveToString();
        const reopened = BlueData.loadFromString(saved);
        const cell = reopened.getClips().scenes[0]!.cells[0]!;
        expect(
          cell.kind === 'clip' && cell.item instanceof AudioClip && cell.item.getAudioFile(),
        ).toBe(source);
        const layout = preflightAudioLayout(reopened, {
          projectDirectory: tmpDir,
          isDiskRender: true,
        });
        expect(layout.diagnostics).toEqual([]);
        fs.writeFileSync(csd, reopened.toDiskCSD(undefined, layout.manifest));
        const result = spawnSync(csound, ['-d', '-W', '-f', '-o', output, csd], {
          cwd: tmpDir,
          encoding: 'utf8',
          timeout: 15_000,
        });
        expect(result.status, result.stderr).toBe(0);
        const { samples, sampleRate, channels } = decodeWavFile(output);
        for (const time of [4.5, 7.5]) {
          expect(samples[time * sampleRate * channels]).toBeCloseTo(0x2020 / 32768, 3);
        }
        expect(reopened.saveToString()).toBe(saved);
      }
    },
  );

  it('diagnoses a decoded NUL in a playback URL before compiling with panning disabled', () => {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(false);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const clip = new AudioClip();
    const filePath = 'file:///C:/Audio/take%00.wav';
    clip.setAudioFile(filePath);
    track.push(clip);
    expect(preflightAudioLayout(data)).toMatchObject({
      success: false,
      diagnostics: [{ code: 'UNREADABLE_AUDIO_FILE', filePath }],
    });
  });

  it.skipIf(process.platform === 'win32').each([false, true])(
    'keeps distinct backslash and slash recordings separate with panning %s',
    (panning) => {
      const literal = path.join(tmpDir, 'Kick\\Room.wav');
      const nested = path.join(tmpDir, 'Kick', 'Room.wav');
      fs.mkdirSync(path.dirname(nested));
      fs.writeFileSync(literal, buildWavBytes(1, 48000, 16, 100));
      fs.writeFileSync(nested, buildWavBytes(2, 48000, 16, 100));
      const options = { projectDirectory: tmpDir, isDiskRender: true };
      for (const source of ['Kick\\Room.wav', pathToFileURL(literal).href]) {
        const data = BlueData.loadFromString(placeLoop(source, panning).saveToString());
        const saved = data.saveToString();
        const preflight = preflightAudioLayout(data, options);
        expect(preflight.success).toBe(true);
        if (panning) {
          expect(preflight.manifest?.observations.get(source)).toMatchObject({ channels: 1 });
        }
        let diagnostic;
        try {
          data.toDiskCSD(undefined, preflight.manifest);
        } catch (error) {
          diagnostic = audioLayoutDiagnosticFromError(error);
        }
        expect(diagnostic).toMatchObject({
          code: 'UNREADABLE_AUDIO_FILE',
          filePath: source,
          message: expect.stringMatching(/literal backslash.*relink/i),
        });
        expect(data.saveToString()).toBe(saved);
      }

      const control = placeLoop('Kick/Room.wav', panning);
      const preflight = preflightAudioLayout(control, options);
      expect(preflight.success).toBe(true);
      if (panning) {
        expect(preflight.manifest?.observations.get('Kick/Room.wav')).toMatchObject({
          channels: 2,
        });
      }
      const scoreFile = panning ? nested : 'Kick/Room.wav';
      const notes = control.toDiskCSD(undefined, preflight.manifest).split('\n');
      expect(notes.filter((line) => line.includes('\t"' + scoreFile + '"\t'))).toHaveLength(2);
    },
  );

  it.skipIf(process.platform === 'win32').each([
    ['\r', false],
    ['\r', true],
    ['\n', false],
    ['\n', true],
  ] as const)('escapes a line break in the WAV name %j with panning %s', (lineBreak, panning) => {
    const wav = path.join(tmpDir, 'Line' + lineBreak + 'Break.wav');
    fs.writeFileSync(wav, buildWavBytes(1, 48000, 16, 100));
    const pfield = '\t"' + wav.replaceAll('\r', '\\r').replaceAll('\n', '\\n') + '"\t';
    for (const source of [panning ? path.basename(wav) : wav, pathToFileURL(wav).href]) {
      const data = BlueData.loadFromString(placeLoop(source, panning).saveToString());
      const saved = data.saveToString();
      const preflight = preflightAudioLayout(data, {
        projectDirectory: tmpDir,
        isDiskRender: true,
      });
      expect(preflight.success).toBe(true);
      if (panning) {
        expect(preflight.manifest?.observations.get(source)).toMatchObject({ channels: 1 });
      }
      const notes = data
        .toDiskCSD(undefined, preflight.manifest)
        .split('\n')
        .filter((line) => line.includes(pfield));
      expect(notes).toHaveLength(2);
      expect(notes[0]).toContain(pfield + '0.625\t0\t3\t');
      expect(notes[1]).toContain(pfield + '0.625\t0\t1\t');
      expect(data.saveToString()).toBe(saved);
    }
  });

  it('makes actual file header authoritative over cached AudioClip.numChannels', () => {
    const monoPath = path.join(tmpDir, 'real-mono.wav');
    fs.writeFileSync(monoPath, buildWavBytes(1, 44100, 16, 100));

    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile(monoPath);
    // Cached as stereo (2), but actual header is mono (1)
    clip.setNumChannels(2);
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const result = preflightAudioLayout(data);
    expect(result.success).toBe(true);
    expect(result.diagnostics).toHaveLength(0);

    const obs = result.manifest?.observations.get(monoPath);
    expect(obs).toBeDefined();
    expect(obs?.channels).toBe(1); // Authoritative real header wins!
    expect(obs?.status).toBe('verified');
  });

  it.skipIf(process.platform === 'win32')(
    'does not select a project shadow of an absolute WAV',
    () => {
      const wav = path.join(tmpDir, 'take.wav');
      const projectDirectory = path.join(tmpDir, 'project');
      const shadow = path.join(projectDirectory, wav);
      fs.mkdirSync(path.dirname(shadow), { recursive: true });
      fs.writeFileSync(wav, buildWavBytes(1, 48000, 16, 100));
      fs.writeFileSync(shadow, buildWavBytes(2, 48000, 16, 100));

      const data = placeLoop(wav, true);
      const result = preflightAudioLayout(data, { projectDirectory });
      expect(result.success).toBe(true);
      expect(result.manifest?.observations.get(wav)?.channels).toBe(1);
      expect(result.manifest?.playbackPaths?.get(wav)).toBe(wav);
      expect(data.toDiskCSD(undefined, result.manifest)).not.toContain(shadow);
    },
  );

  it('resolves a Windows drive-rooted file on the project drive before probing it', () => {
    const source = '\\Audio\\take.wav';
    const projectDirectory = 'D:\\project';
    const intended = 'D:\\Audio\\take.wav';
    const oldJoinedPath = path.join(projectDirectory, source);
    const data = placeLoop(source, true);
    const result = preflightAudioLayout(
      data,
      { projectDirectory },
      {
        platform: 'win32',
        probe: { isFile: (candidate) => candidate === intended || candidate === oldJoinedPath },
        readFileBytes: (candidate) => buildWavBytes(candidate === intended ? 1 : 2, 48000, 16, 100),
      },
    );
    expect(result.success).toBe(true);
    expect(result.manifest?.observations.get(source)?.channels).toBe(1);
    expect(result.manifest?.playbackPaths?.get(source)).toBe('D:/Audio/take.wav');
  });

  it('deduplicates multiple clips referencing the same unique file', () => {
    const stereoPath = path.join(tmpDir, 'stereo.wav');
    fs.writeFileSync(stereoPath, buildWavBytes(2, 44100, 16, 100));

    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip1 = new AudioClip();
    clip1.setAudioFile(stereoPath);
    const clip2 = new AudioClip();
    clip2.setAudioFile(stereoPath);
    track.push(clip1, clip2);
    group.push(track);
    data.getScore().push(group);

    let readCount = 0;
    const deps: AudioLayoutPreflightDeps = {
      readFileBytes: (filePath) => {
        readCount += 1;
        return fs.readFileSync(filePath);
      },
    };

    const result = preflightAudioLayout(data, undefined, deps);
    expect(result.success).toBe(true);
    expect(readCount).toBe(1); // Deduplicated: only read once!
  });

  it('deduplicates relative, absolute, and symlink aliases while preserving manifest keys', () => {
    const targetPath = path.join(tmpDir, 'target.wav');
    const relativePath = path.relative(process.cwd(), targetPath);
    const symlinkPath = path.join(tmpDir, 'alias.wav');
    fs.writeFileSync(targetPath, buildWavBytes(1, 44100, 16, 100));

    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);
    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    for (const filePath of [targetPath, relativePath, symlinkPath]) {
      const clip = new AudioClip();
      clip.setAudioFile(filePath);
      track.push(clip);
    }
    group.push(track);
    data.getScore().push(group);

    let readCount = 0;
    const readPaths: string[] = [];
    const deps: AudioLayoutPreflightDeps = {
      probe: { isFile: () => true },
      realpath: () => targetPath,
      readFileBytes: (filePath) => {
        readCount += 1;
        readPaths.push(filePath);
        return fs.readFileSync(targetPath);
      },
    };

    const result = preflightAudioLayout(data, undefined, deps);

    expect(result.success).toBe(true);
    expect(readCount).toBe(1);
    expect(readPaths).toEqual([targetPath]);
    for (const filePath of [targetPath, relativePath, symlinkPath]) {
      expect(result.manifest?.observations.get(filePath)).toMatchObject({
        filePath,
        channels: 1,
        status: 'verified',
      });
    }
  });

  it('reports MISSING_AUDIO_LAYOUT when audio file does not exist', () => {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile('/missing/path/audio.wav');
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const result = preflightAudioLayout(data);
    expect(result.success).toBe(false);
    expect(result.diagnostics).toHaveLength(1);
    expect(result.diagnostics[0].code).toBe('MISSING_AUDIO_LAYOUT');
    expect(result.diagnostics[0].filePath).toBe('/missing/path/audio.wav');
  });

  it('reports UNREADABLE_AUDIO_FILE when reading fails', () => {
    const dummyPath = path.join(tmpDir, 'unreadable.wav');
    fs.writeFileSync(dummyPath, Buffer.from('bad'));

    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile(dummyPath);
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const deps: AudioLayoutPreflightDeps = {
      readFileBytes: () => {
        const err = new Error('EACCES: permission denied');
        (err as any).code = 'EACCES';
        throw err;
      },
    };

    const result = preflightAudioLayout(data, undefined, deps);
    expect(result.success).toBe(false);
    expect(result.diagnostics[0].code).toBe('UNREADABLE_AUDIO_FILE');
    expect(result.diagnostics[0].filePath).toBe(dummyPath);
  });

  it('reports UNSUPPORTED_SOURCE_CHANNELS when file has > 2 channels', () => {
    const multiPath = path.join(tmpDir, 'surround.wav');
    fs.writeFileSync(multiPath, buildWavBytes(4, 44100, 16, 100));

    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile(multiPath);
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const result = preflightAudioLayout(data);
    expect(result.success).toBe(false);
    expect(result.diagnostics[0].code).toBe('UNSUPPORTED_SOURCE_CHANNELS');
    expect(result.diagnostics[0].observedChannels).toBe(4);
  });

  it('reports UNSUPPORTED_OUTPUT_CHANNELS when project nchnls > 2', () => {
    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);
    data.getProjectProperties().channels = '6';

    const result = preflightAudioLayout(data);
    expect(result.success).toBe(false);
    expect(result.diagnostics[0].code).toBe('UNSUPPORTED_OUTPUT_CHANNELS');
    expect(result.diagnostics[0].outputChannels).toBe(6);
  });

  it.each([false, true])('embeds synthetic Windows paths with panning %s', (panning) => {
    const winPath = 'C:\\Projects\\Audio\\clip.wav';
    const data = new BlueData();
    data.getMixer().setPanningEnabled(panning);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile(winPath);
    clip.setSubjectiveDuration(TimeDuration.beats(1));
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const deps: AudioLayoutPreflightDeps = {
      platform: 'win32',
      probe: {
        isFile: (p) => p === winPath,
      },
      readFileBytes: (p) => {
        if (p === winPath) return buildWavBytes(1, 44100, 16, 100);
        throw new Error('File not found');
      },
    };

    const result = preflightAudioLayout(data, undefined, deps);
    expect(result.success).toBe(true);
    if (panning) expect(result.manifest?.observations.get(winPath)?.channels).toBe(1);
    expect(data.toDiskCSD(undefined, result.manifest)).toContain('"C:/Projects/Audio/clip.wav"');
  });

  it.each([preflightAudioLayout, preflightBlueEngineScoreAudioLayout])(
    'resolves a Windows legacy reader even when Score does not inspect its header',
    (preflight) => {
      const source = 'C:\\Projects\\' + 'room\\'.repeat(52) + 'take.wav';
      const bytes = [...Buffer.from('C:/Projects/room/take.wav')];
      const resolvePath = vi.fn(() => new Map([[source, bytes]]));
      const readFileBytes = vi.fn();
      const result = preflight(
        placeLoop(source, false),
        {},
        {
          platform: 'win32',
          probe: { isFile: (file) => file === source },
          readFileBytes,
          resolveWindowsAudioPaths: resolvePath,
          resolveWindowsUtf8AudioPaths: resolvePath,
        },
      );
      expect(result.success).toBe(true);
      expect(resolvePath).toHaveBeenCalledExactlyOnceWith([source], 1023);
      expect(result.manifest?.windowsPlaybackPathBytes?.get(source)).toEqual(bytes);
      expect(result.manifest?.playbackPaths?.get(source)).toBe(source.replaceAll('\\', '/'));
      expect(readFileBytes).not.toHaveBeenCalled();
    },
  );

  it('retains the original Unicode filename and rejects missing lossless Windows representations', () => {
    const source = path.win32.join('C:\\Projects', 'Töm $1 Room.wav');
    const data = placeLoop(source, false);
    const score = data.getScore();
    const track = score.find((entry) => entry instanceof TrackLayerGroup)![0]!;
    const clip = track[0] as AudioClip;
    clip.setName('Original room');
    clip.editTiming(score.getTimeContext(), {
      kind: 'fitBeats',
      startSeconds: 0,
      endSeconds: 2,
      beats: 4,
    });
    const bytes = [...Buffer.from('C:/Projects/Töm $1 Room.wav', 'latin1')];
    const resolveWindowsAudioPaths = vi.fn(
      () => new Map<string, readonly number[] | null>([[source, bytes]]),
    );
    const deps: AudioLayoutPreflightDeps = {
      platform: 'win32',
      probe: { isFile: (candidate) => candidate === source },
      readFileBytes: () => buildWavBytes(1, 44100, 16, 44100 * 3),
      resolveWindowsAudioPaths,
    };
    const result = preflightAudioLayout(data, { isDiskRender: true }, deps);
    expect(result.success).toBe(true);
    expect(resolveWindowsAudioPaths).toHaveBeenCalledExactlyOnceWith([source], 511);
    expect(result.manifest?.windowsPlaybackPathBytes?.get(source)).toEqual(bytes);
    const exported = data.toDiskCSD(undefined, result.manifest);
    expect(exported).toContain('C:/Projects/Töm \\$1 Room.wav');
    expect(exported).toContain('SPlatform getcfg 6');
    expect(exported).toContain(bytes.join(','));
    resolveWindowsAudioPaths.mockReturnValue(new Map([[source, null]]));
    expect(preflightAudioLayout(data, { isDiskRender: true }, deps)).toMatchObject({
      success: false,
      diagnostics: [
        expect.objectContaining({
          code: 'UNREADABLE_AUDIO_FILE',
          filePath: source,
          message: expect.stringMatching(/Original room.*lossless.*relink/i),
        }),
      ],
    });

    resolveWindowsAudioPaths.mockClear();
    const realtime = preflightBlueEngineScoreAudioLayout(data, undefined, deps);
    const diskRender = preflightBlueEngineScoreAudioLayout(data, { isDiskRender: true }, deps);
    expect(realtime.success).toBe(true);
    expect(diskRender).toEqual(realtime);
    expect(resolveWindowsAudioPaths).not.toHaveBeenCalled();
    expect(diskRender.manifest?.playbackPaths?.get(source)).toBe('C:/Projects/Töm $1 Room.wav');
    expect(diskRender.manifest?.windowsPlaybackPathBytes).toBeUndefined();
    for (const csd of [
      data.toRealtimePlaybackCSD(undefined, false, realtime.manifest).csdText,
      data.toDiskCSD(undefined, diskRender.manifest),
    ]) {
      expect(csd).toContain('C:/Projects/Töm \\$1 Room.wav');
      expect(csd).not.toContain('BlueAudioClipSourcePath');
    }
  });

  it.each([
    ['sync', 'GEN01', 4, 'é'],
    ['original', 'diskin2', 8, 'é'],
    ['original', 'diskin2', 4, 'a'],
  ] as const)(
    'checks the Blue Engine UTF-8 filename limit for %s',
    (mode, reader, directories, character) => {
      const source = path.win32.join(
        'C:\\Projects',
        ...Array.from({ length: directories }, () => character.repeat(70)),
        'room.wav',
      );
      const data = placeLoop(source, false);
      const score = data.getScore();
      const track = score.find((entry) => entry instanceof TrackLayerGroup)![0]!;
      const clip = track[0] as AudioClip;
      clip.editTiming(score.getTimeContext(), {
        kind: 'fitBeats',
        startSeconds: 0,
        endSeconds: 2,
        beats: 4,
      });
      clip.editTiming(score.getTimeContext(), { kind: 'mode', mode });
      const limit = mode === 'sync' ? 511 : 1023;
      const aliasBytes = [...Buffer.from('C:/Projects/ROOM~1.WAV')];
      const resolveWindowsAudioPaths = vi.fn();
      const resolveWindowsUtf8AudioPaths = vi.fn(() => new Map([[source, aliasBytes]]));
      const deps = {
        platform: 'win32',
        probe: { isFile: (candidate: string) => candidate === source },
        readFileBytes: () => buildWavBytes(1, 44100, 16, 44100 * 3),
        resolveWindowsAudioPaths,
        resolveWindowsUtf8AudioPaths,
      } satisfies AudioLayoutPreflightDeps;
      const result = preflightBlueEngineScoreAudioLayout(data, undefined, deps);
      expect(result.success).toBe(true);
      expect(result.manifest?.windowsPlaybackPathBytes?.get(source)).toEqual(aliasBytes);
      expect(result.manifest?.playbackPaths?.get(source)).toBe(source.replaceAll('\\', '/'));
      expect(data.toRealtimePlaybackCSD(undefined, false, result.manifest).csdText).toContain(
        aliasBytes.join(','),
      );
      expect(resolveWindowsUtf8AudioPaths).toHaveBeenCalledExactlyOnceWith([source], limit);

      resolveWindowsUtf8AudioPaths.mockReturnValue(new Map());
      expect(preflightBlueEngineScoreAudioLayout(data, undefined, deps)).toMatchObject({
        success: false,
        diagnostics: [
          expect.objectContaining({
            filePath: source,
            message: expect.stringContaining(`the Csound ${reader} limit (${limit} bytes)`),
          }),
        ],
      });
      expect(resolveWindowsAudioPaths).not.toHaveBeenCalled();
    },
  );

  it('does not probe an unbounded processed file outside the Score window with panning enabled', () => {
    const data = placeLoop('not-present.wav', true);
    const track = data.getScore().find((entry) => entry instanceof TrackLayerGroup)![0]!;
    for (const item of track) if (item instanceof AudioClip) item.setReverse(true);
    data.setRenderEndTime(4);
    const probe = vi.fn(() => false);
    expect(
      preflightAudioLayout(data, { isDiskRender: true }, { probe: { isFile: probe } }).success,
    ).toBe(true);
    expect(probe).not.toHaveBeenCalled();
  });

  it('budgets only audible table bounds and deduplicates identical reader allocations', () => {
    const source = path.posix.join('/media', 'recording.wav');
    const data = placeLoop(source, false);
    const track = data.getScore().find((entry) => entry instanceof TrackLayerGroup)![0]!;
    track.splice(1);
    const first = track[0] as AudioClip;
    const context = data.getScore().getTimeContext();
    first.setName('First use');
    first.setReverse(true);
    first.setLooping(context, false);
    first.setFileStartTime(0.5);
    first.setSubjectiveDuration(TimeDuration.seconds(1));
    const second = AudioClip.copyFrom(first);
    second.setName('Second use');
    second.setStartTime(TimePosition.beats(8));
    track.push(second);
    const deps: AudioLayoutPreflightDeps = {
      platform: 'linux',
      probe: { isFile: (candidate) => candidate === source },
      readFileBytes: () => buildWavBytes(1, 44100, 16, 44100 * 3),
      availableMemory: 44100 * 8,
    };
    const options = { isDiskRender: true };
    const result = preflightAudioLayout(data, options, deps);
    expect(result.success).toBe(true);
    expect(data.toDiskCSD(undefined, result.manifest)).toMatch(
      /giBlueClipSource0 BlueAudioClipTable .*, 66150, 110250, 44100, 1/,
    );

    second.setFileStartTime(0.75);
    expect(preflightAudioLayout(data, options, deps)).toMatchObject({
      success: false,
      diagnostics: [
        expect.objectContaining({ message: expect.stringMatching(/Second use.*memory/) }),
      ],
    });

    second.setLooping(context, true);
    // A looping legacy reader needs the whole source, even when the timeline gate is one second.
    data.setRenderStartTime(8);
    expect(preflightAudioLayout(data, options, deps).success).toBe(false);
    second.setReverse(false);
    second.editTiming(context, { kind: 'excerpt', startSeconds: 0, endSeconds: 2 });
    expect(preflightAudioLayout(data, options, deps).success).toBe(true);
  });

  it('rejects an intersecting synced Posix path beyond stock GEN01 capacity', () => {
    const source = path.posix.join(
      '/media',
      ...Array.from({ length: 4 }, () => 'é'.repeat(70)),
      'room.wav',
    );
    const data = placeLoop(source, false);
    const score = data.getScore();
    const track = score.find((entry) => entry instanceof TrackLayerGroup)![0]!;
    const clip = track[0] as AudioClip;
    clip.setName('Long source');
    clip.editTiming(score.getTimeContext(), {
      kind: 'fitBeats',
      startSeconds: 0,
      endSeconds: 2,
      beats: 4,
    });
    const deps: AudioLayoutPreflightDeps = {
      platform: 'linux',
      probe: { isFile: (candidate) => candidate === source },
      readFileBytes: () => buildWavBytes(1, 44100, 16, 44100 * 3),
    };
    const result = preflightAudioLayout(data, { isDiskRender: true }, deps);
    expect(result).toMatchObject({
      success: false,
      diagnostics: [
        expect.objectContaining({
          filePath: source,
          message: expect.stringMatching(/Long source.*GEN01.*shorter/i),
        }),
      ],
    });
    expect(() => data.toDiskCSD(undefined, result.manifest)).toThrow(/Long source.*shorter/i);
    clip.editTiming(score.getTimeContext(), { kind: 'mode', mode: 'original' });
    expect(preflightAudioLayout(data, { isDiskRender: true }, deps).success).toBe(true);
    clip.setTransposeSemitones(2);
    expect(preflightAudioLayout(data, { isDiskRender: true }, deps)).toMatchObject({
      success: false,
      diagnostics: [
        expect.objectContaining({ message: expect.stringMatching(/Long source.*GEN01/) }),
      ],
    });
    clip.setTransposeSemitones(1);
    clip.setDetuneCents(-100);
    expect(preflightAudioLayout(data, { isDiskRender: true }, deps).success).toBe(true);
  });
});
