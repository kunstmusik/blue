import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import {
  AudioClip,
  AudioFile,
  BlueData,
  FrozenSoundObject,
  PolyObject,
  ScoreTrack,
  TimeDuration,
  TrackLayerGroup,
} from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { AudioFileAccess } from './audio-file-access';
import { resolveAudioPath } from './audio-path';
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
  vi.restoreAllMocks();
  for (const dir of dirs.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe('main-owned audio reads', () => {
  it('authorizes the exact file owned by an offline Clips slot and follows the document revision', async () => {
    const { dir, access, session } = setup();
    const file = path.join(dir, ' kick.wav');
    const otherFile = path.join(dir, 'kick.wav');
    const bytes = buildWavBytes(2, 48000, 16, 8);
    fs.writeFileSync(file, bytes);
    fs.writeFileSync(otherFile, buildWavBytes(1, 44100, 16, 8));
    const data = new BlueData();
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const row = data.getClips().addScene();
    const item = new AudioClip();
    item.setAudioFile(path.basename(file));
    item.setSubjectiveDuration(TimeDuration.beats(1));
    data.getClips().setCell(row.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      id: 'dormant-audio',
      mode: 'oneShot',
      item,
    });
    session.replace(data, path.join(dir, 'a.blue'));
    expect(await access.readScoreBytes(file)).toEqual(bytes.buffer);
    expect(await access.readScoreBytes(path.basename(file))).toEqual(bytes.buffer);
    expect(await access.readScoreBytes(otherFile)).toBeNull();
    expect(await access.metadata(path.basename(file))).toMatchObject({ channels: 2 });
    expect(await access.readPlayerBytes(file)).toBeNull();
    session.publishPath(path.join(dir, 'new', 'b.blue'));
    expect(await access.readScoreBytes(file)).toEqual(bytes.buffer);
    expect(await access.readScoreBytes(path.basename(file))).toEqual(bytes.buffer);
    expect(await access.readScoreBytes(otherFile)).toBeNull();
    data.getClips().clearCell(row.id, group.getUniqueId(), track.getUniqueId());
    session.recordMutation({ changed: true });
    expect(await access.readScoreBytes(file)).toBeNull();
  });
  it('identifies the actual Score and Clips media after Save As with the same filename', async () => {
    const { dir, access, session } = setup();
    const newer = path.join(dir, 'new');
    fs.mkdirSync(newer);
    const name = 'same.wav';
    const clipsBytes = buildWavBytes(2, 48000, 16, 32);
    const scoreBytes = buildWavBytes(1, 44100, 16, 64);
    fs.writeFileSync(path.join(dir, name), clipsBytes);
    fs.writeFileSync(path.join(newer, name), scoreBytes);
    const data = new BlueData();
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const source = new AudioClip();
    source.setAudioFile(name);
    source.setSubjectiveDuration(TimeDuration.beats(1));
    track.push(source);
    const row = data.getClips().addScene();
    data.getClips().setCell(row.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      id: 'same',
      mode: 'oneShot',
      item: AudioClip.copyFrom(source),
    });
    session.replace(data, path.join(dir, 'a.blue'));
    session.publishPath(path.join(newer, 'b.blue'));
    const clipPath = fs.realpathSync.native(path.join(dir, name));
    const stat = fs.promises.stat.bind(fs.promises);
    const unchangedFacts = await stat(clipPath, { bigint: true });
    vi.spyOn(fs.promises, 'stat').mockImplementation(((...args: Parameters<typeof stat>) =>
      args[0] === clipPath && args[1]?.bigint
        ? Promise.resolve(unchangedFacts)
        : stat(...args)) as typeof stat);
    const metadata = await Promise.all([
      access.metadata(name, 'score'),
      access.metadata(name, 'clip'),
    ]);
    expect(metadata[0]).toMatchObject({ channels: 1, mediaIdentity: expect.any(String) });
    expect(metadata[1]).toMatchObject({ channels: 2, mediaIdentity: expect.any(String) });
    expect(metadata[0]?.mediaIdentity).not.toBe(metadata[1]?.mediaIdentity);
    expect(await access.readScoreBytes(name, 'score')).toEqual(scoreBytes.buffer);
    expect(await access.readScoreBytes(name, 'clip', metadata[1]?.mediaIdentity)).toEqual(
      clipsBytes.buffer,
    );
    expect(await access.readScoreBytes(name, 'score', metadata[1]?.mediaIdentity)).toBeNull();
    // The returned payload must still match the authorized header even if the file is unchanged.
    vi.spyOn(fs.promises, 'readFile').mockResolvedValueOnce(Buffer.from(scoreBytes));
    expect(await access.readScoreBytes(name, 'clip', metadata[1]?.mediaIdentity)).toBeNull();

    expect(clipsBytes.byteLength).toBe(scoreBytes.byteLength);
    fs.writeFileSync(clipPath, scoreBytes);
    expect(await fs.promises.stat(clipPath, { bigint: true })).toBe(unchangedFacts);
    expect(await access.readScoreBytes(name, 'clip', metadata[1]?.mediaIdentity)).toBeNull();
    const replacement = await access.metadata(name, 'clip');
    expect(replacement?.channels).toBe(1);
    expect(replacement?.mediaIdentity).not.toBe(metadata[1]?.mediaIdentity);
    expect(await access.readScoreBytes(name, 'clip', replacement?.mediaIdentity)).toEqual(
      scoreBytes.buffer,
    );

    // The file can also change after the async read has already obtained the old bytes.
    const changedSamples = Buffer.from(scoreBytes);
    changedSamples.writeInt16LE(1200, changedSamples.length - 2);
    const readFile = fs.promises.readFile.bind(fs.promises);
    vi.mocked(fs.promises.readFile).mockImplementationOnce(async (...args) => {
      const previousBytes = await readFile(...args);
      fs.writeFileSync(clipPath, changedSamples);
      return previousBytes;
    });
    expect(await access.readScoreBytes(name, 'clip', replacement?.mediaIdentity)).toBeNull();
  });

  it.skipIf(process.platform === 'win32')(
    'authorizes physical Score and Clips media after symlink parent traversal',
    async () => {
      const { dir, access, session } = setup();
      const media = path.join(dir, 'media');
      fs.mkdirSync(path.join(media, 'nested'), { recursive: true });
      fs.symlinkSync(path.join(media, 'nested'), path.join(dir, 'alias'), 'dir');
      const original = path.join(media, 'take.wav');
      const decoy = path.join(dir, 'take.wav');
      const originalBytes = buildWavBytes(2, 48000, 16, 12);
      fs.writeFileSync(original, originalBytes);
      fs.writeFileSync(decoy, buildWavBytes(1, 48000, 16, 24));
      const authored = 'alias/../take.wav';
      const absolute = dir + '/' + authored;
      expect(fs.realpathSync.native(absolute)).toBe(fs.realpathSync.native(original));

      const data = new BlueData();
      const group = new TrackLayerGroup();
      data.getScore().push(group);
      const track = group.newLayerAt(0);
      const clip = new AudioClip();
      clip.setAudioFile(authored);
      clip.setSubjectiveDuration(TimeDuration.beats(1));
      track.push(clip);
      data.getClips().setCell(data.getClips().addScene().id, {
        kind: 'clip',
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        id: 'linked-audio',
        mode: 'oneShot',
        item: AudioClip.copyFrom(clip),
      });
      session.replace(data, path.join(dir, 'project.blue'));

      for (const owner of ['score', 'clip'] as const) {
        const metadata = await access.metadata(authored, owner);
        expect(metadata).toMatchObject({ channels: 2, mediaIdentity: expect.any(String) });
        for (const spelling of [authored, absolute, original]) {
          expect(await access.metadata(spelling, owner)).toEqual(metadata);
          expect(await access.readScoreBytes(spelling, owner, metadata?.mediaIdentity)).toEqual(
            originalBytes.buffer,
          );
        }
        expect(await access.metadata(decoy, owner)).toBeNull();
        expect(await access.readScoreBytes(decoy, owner)).toBeNull();
      }
    },
  );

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
    expect(await access.authorizeListedFile(owner, file)).toBe(false);
    await access.listDirectory(owner, { path: dir });
    expect(await access.authorizeListedFile({}, file)).toBe(false);
    expect(await access.authorizeListedFile(owner, text)).toBe(false);
    expect(await access.authorizeListedFile(owner, file)).toBe(true);
    expect(await access.readPlayerBytes(file)).not.toBeNull();
  });

  it('authorizes listed Csound sources without granting File Player access', async () => {
    const { dir, file: wave, text, access } = setup();
    const owner = {};
    const file = path.join(dir, 'sample.aifc');
    fs.writeFileSync(file, 'sample');
    expect(access.authorizeListedCsoundFile(owner, file)).toBe(false);
    await access.listDirectory(owner, { path: dir });
    expect(access.authorizeListedCsoundFile({}, file)).toBe(false);
    expect(access.authorizeListedCsoundFile(owner, text)).toBe(false);
    expect(access.authorizeListedCsoundFile(owner, file)).toBe(true);
    expect(access.authorizeListedCsoundFile(owner, wave)).toBe(true);
    expect(await access.authorizeListedFile(owner, file)).toBe(false);
    expect(await access.readPlayerBytes(file)).toBeNull();
    expect(await access.readPlayerBytes(wave)).toBeNull();
  });

  it('restores a referenced extensionless Ogg waveform without granting player access', async () => {
    const { dir, session } = setup();
    // A 20 ms silent mono stream generated with ffmpeg's anullsrc and libopus.
    const bytes = Buffer.from(
      'T2dnUwACAAAAAAAAAAAuZ5AcAAAAAOOvOAABE09wdXNIZWFkAQE4AYC7AAAAAABPZ2dTAAAAAAAAAAAAAC5nkBwBAAAAhbF2dQEuT3B1c1RhZ3MGAAAAZmZtcGVnAQAAABQAAABlbmNvZGVyPUxhdmMgbGlib3B1c09nZ1MABPgEAAAAAAAALmeQHAIAAABpomQXAgMD+P/++P/+',
      'base64',
    );
    const file = path.join(dir, 'sample');
    fs.writeFileSync(file, bytes);
    const data = new BlueData();
    const audio = new AudioFile();
    audio.setSoundFileName(path.basename(file));
    (data.getScore()[0] as PolyObject).addSoundObject(0, audio);
    session.replace(data, path.join(dir, 'song.blue'));
    const restored = new AudioFileAccess(() => session.read());
    expect(await restored.readScoreBytes(file)).toEqual(Uint8Array.from(bytes).buffer);
    expect(await restored.readPlayerBytes(file)).toBeNull();
    fs.writeFileSync(file, 'OggS');
    expect(await restored.readScoreBytes(file)).toBeNull();
    fs.writeFileSync(file, bytes);
    session.close();
    expect(await restored.readScoreBytes(file)).toBeNull();
  });

  it.skipIf(process.platform === 'win32')(
    'checks the audio header before granting a listed alias to an extensionless target',
    async () => {
      const { dir, text, access } = setup();
      const owner = {};
      const file = path.join(dir, 'sample');
      const alias = path.join(dir, 'sample.wav');
      const textAlias = path.join(dir, 'notes.wav');
      const bytes = buildWavBytes(1, 44100, 16, 8);
      fs.writeFileSync(file, bytes);
      fs.symlinkSync(file, alias);
      fs.symlinkSync(text, textAlias);
      await access.listDirectory(owner, { path: dir });
      expect(await access.authorizeListedFile(owner, textAlias)).toBe(false);
      expect(await access.readPlayerBytes(textAlias)).toBeNull();
      expect(await access.authorizeListedFile(owner, alias)).toBe(true);
      expect(await access.readPlayerBytes(alias)).toEqual(bytes.buffer);
    },
  );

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
      expect(await access.authorizeListedFile(owner, alias)).toBe(false);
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
