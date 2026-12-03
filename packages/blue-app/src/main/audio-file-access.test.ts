import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import {
  AudioClip,
  AudioFile,
  BlueData,
  FrozenSoundObject,
  PolyObject,
  ScoreTrack,
  TrackLayerGroup,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { AudioFileAccess, resolveAudioPath } from './audio-file-access';
import { ProjectSession } from './project-session';

const dirs: string[] = [];
function setup() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-audio-access-'));
  dirs.push(dir);
  const file = path.join(dir, 'One clip.wav');
  const text = path.join(dir, 'notes.txt');
  fs.writeFileSync(file, 'sample bytes');
  fs.writeFileSync(text, 'notes');
  const session = new ProjectSession();
  const access = new AudioFileAccess(() => session.read());
  return { dir, file, text, session, access };
}
afterEach(() => {
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe('main-owned audio reads', () => {
  it('reads currently referenced assets until edit, Save As or project replacement', async () => {
    const { dir, file, text, session, access } = setup();
    const data = new BlueData();
    const audio = new AudioFile();
    audio.setSoundFileName(path.basename(file));
    (data.getScore()[0] as PolyObject).addSoundObject(0, audio);
    session.replace(data, path.join(dir, 'project.blue'));
    expect(await access.readScoreBytes(pathToFileURL(file).href)).not.toBeNull();
    expect(await access.readPlayerBytes(file)).toBeNull();
    expect(await access.readScoreBytes(text)).toBeNull();
    session.publishPath(path.join(dir, 'sub', 'moved.blue'));
    expect(await access.readScoreBytes(file)).toBeNull();
    audio.setSoundFileName(pathToFileURL(file).href);
    session.recordMutation({ changed: true });
    expect(await access.readScoreBytes(file)).not.toBeNull();
    audio.setSoundFileName(text);
    session.recordMutation({ changed: true });
    expect(await access.readScoreBytes(text)).toBeNull();
    expect(await access.readScoreBytes(file)).toBeNull();
    session.close();
    expect(await access.readScoreBytes(file)).toBeNull();
  });

  it('continues to load track clips and extensionless frozen audio, including OS-drop metadata before insertion', async () => {
    const { dir, file, session, access } = setup();
    const bytes = buildWavBytes(2, 44100, 16, 8);
    fs.writeFileSync(file, bytes);
    expect(await access.metadata(file)).toMatchObject({ channels: 2 });
    expect(await access.readScoreBytes(file)).toBeNull();
    const frozenFile = path.join(dir, 'frozen audio');
    fs.writeFileSync(frozenFile, bytes);
    const data = new BlueData();
    const frozen = new FrozenSoundObject();
    frozen.setFrozenWaveFileName(frozenFile);
    (data.getScore()[0] as PolyObject).addSoundObject(0, frozen);
    const clip = new AudioClip();
    clip.setAudioFile(file);
    const track = new ScoreTrack();
    track.push(clip);
    const tracks = new TrackLayerGroup();
    tracks.push(track);
    data.getScore().push(tracks);
    session.replace(data);
    for (const name of [file, frozenFile]) {
      expect(new Uint8Array((await access.readScoreBytes(name))!)).toEqual(bytes);
    }
  });

  it('grants only a supported file listed for the requesting File Manager', async () => {
    const { dir, file, text, access } = setup();
    const owner = {};
    expect(access.authorizeListedFile(owner, file)).toBe(false);
    await access.listDirectory(owner, { path: dir });
    expect(access.authorizeListedFile({}, file)).toBe(false);
    expect(access.authorizeListedFile(owner, text)).toBe(false);
    expect(access.authorizeListedFile(owner, file)).toBe(true);
    expect(await access.readPlayerBytes(file)).not.toBeNull();
  });

  it('keeps native picker grants when the same path becomes a score reference', async () => {
    const { dir, access, session } = setup();
    const file = path.join(dir, 'sample');
    // The picker also supports browser-decodable formats outside the WAV/AIFF header parser.
    const fixture = Buffer.from('OggS');
    fs.writeFileSync(file, fixture);
    expect(access.authorizeSelectedFile(file)).toBe(true);
    const data = new BlueData();
    const audio = new AudioFile();
    audio.setSoundFileName(file);
    (data.getScore()[0] as PolyObject).addSoundObject(0, audio);
    session.replace(data);
    expect(new Uint8Array((await access.readScoreBytes(file))!)).toEqual(new Uint8Array(fixture));
  });

  it.skipIf(process.platform === 'win32')(
    'refuses a listed symlink retargeted after enumeration',
    async () => {
      const { dir, file, text, access } = setup();
      const alias = path.join(dir, 'alias.wav');
      fs.symlinkSync(file, alias);
      const owner = {};
      await access.listDirectory(owner, { path: dir });
      fs.unlinkSync(alias);
      fs.symlinkSync(text, alias);
      expect(access.authorizeListedFile(owner, alias)).toBe(false);
    },
  );

  it('decodes Windows drive and UNC URLs using native Windows path rules', () => {
    expect(resolveAudioPath('file:///C:/My%20Music/a.wav', null, 'win32')).toBe(
      path.win32.join('C:/', 'My Music', 'a.wav'),
    );
    expect(resolveAudioPath('file://server/share/a.wav', null, 'win32')).toBe(
      path.win32.join('//server/share', 'a.wav'),
    );
    expect(resolveAudioPath('file:///bad%2Fseparator.wav', null, 'win32')).toBeNull();
  });
});
