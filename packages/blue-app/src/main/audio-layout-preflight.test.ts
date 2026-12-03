import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';
import {
  AudioClip,
  BlueData,
  ScoreTrack,
  TimeDuration,
  TrackLayerGroup,
  prepareClipPlacement,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { preflightAudioLayout, type AudioLayoutPreflightDeps } from './audio-layout-preflight';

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

  it.each([false, true])('uses the native WAV for placed file URLs with panning %s', (panning) => {
    const wav = path.join(tmpDir, 'loop take.wav');
    const url = pathToFileURL(wav).href;
    expect(url).toContain('loop%20take.wav');
    fs.writeFileSync(wav, buildWavBytes(1, 48000, 16, 48000 * 4));

    function place(source: string) {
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

    const control = playbackNotes(place(wav));
    expect(control).toHaveLength(2);
    expect(control[0]).toMatch(/\t4\.0\t3\t.*\t0\.625\t0\t3\t0\t0\t0\t0\t1$/);
    expect(control[1]).toMatch(/\t7\.0\t1\t.*\t0\.625\t0\t1\t0\t0\t0\t0\t1$/);
    const saved = place(url).saveToString();
    expect(saved).toContain(url);
    expect(playbackNotes(BlueData.loadFromString(saved))).toEqual(control);
  });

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

  it('supports synthetic Windows paths without crashing or mangling', () => {
    const winPath = 'C:\\Projects\\Audio\\clip.wav';
    const data = new BlueData();
    data.getMixer().setPanningEnabled(true);

    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    const clip = new AudioClip();
    clip.setAudioFile(winPath);
    track.push(clip);
    group.push(track);
    data.getScore().push(group);

    const deps: AudioLayoutPreflightDeps = {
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
    expect(result.manifest?.observations.get(winPath)?.channels).toBe(1);
  });
});
