import { existsSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { AudioClip, BlueData, TrackLayerGroup } from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { createProjectEditorSnapshot } from '../shared/project-editor';
import { AudioClipMediaEdits } from './audio-clip-media-edits';
import { AudioFileAccess } from './audio-file-access';
import { preflightAudioLayout } from './audio-layout-preflight';
import { clipMediaBasePath } from './clip-media-paths';
import { prepareProjectClips } from './clip-playback';
import { clipsHistory } from './clips-history-test-support';
import { createDeferred } from './project-history-test-support';
import { createProjectLifecycle } from './project-lifecycle';

const directories: string[] = [];
afterEach(() => {
  for (const directory of directories.splice(0))
    rmSync(directory, { recursive: true, force: true });
});

function temporaryDirectory() {
  const directory = mkdtempSync(path.join(tmpdir(), 'blue-audio-clip-media-'));
  directories.push(directory);
  return directory;
}

const sampleRate = 8000;
function recording(
  directory: string,
  name: string,
  seconds: number,
  samples?: (wav: Buffer) => void,
) {
  const file = path.join(directory, name);
  const wav = Buffer.from(buildWavBytes(2, sampleRate, 16, seconds * sampleRate));
  samples?.(wav);
  writeFileSync(file, wav);
  return file;
}

function fixture(owner: 'score' | 'clip', managed = false, start = 0.5) {
  const directory = temporaryDirectory();
  const original = recording(directory, 'original.wav', 4);
  const project = clipsHistory();
  const filePath = path.join(directory, 'session.blue');
  project.session.replace(project.data, filePath, { documentId: project.documentId });
  project.data.getProjectProperties().copyToMediaFileOnImport = managed;
  const item = new AudioClip();
  item.setName('Passage');
  item.setAudioFile('original.wav');
  item.setNumChannels(2);
  item.setAudioDuration(4);
  item.setLooping(null, false);
  const time = project.data.getScore().getTimeContext();
  item.editTiming(time, { kind: 'fitBpm', bpm: 128, startSeconds: start, endSeconds: 3.5 });
  const scene = project.data.getClips().addScene();
  const clips =
    owner === 'clip'
      ? {
          sceneId: scene.id,
          clipId: 'audio-clip-test',
          groupId: project.track().rootGroupId,
          trackId: project.track().trackId,
        }
      : undefined;
  if (clips) {
    project.data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: clips.clipId,
      groupId: clips.groupId,
      trackId: clips.trackId,
      mode: 'loop',
      item,
    });
  } else {
    project.group[0].push(item);
  }
  const selectionId =
    clips?.clipId ??
    createProjectEditorSnapshot(project.data, filePath).score?.layerGroups[0]?.layers[0]?.items[0]
      ?.editorTarget.selectionId;
  if (!selectionId) throw new Error('No AudioClip test ID');
  project.history.markClean();

  const active = () => {
    const data = project.session.read().data!;
    if (clips) {
      const cell = data.getClips().getCell(clips.sceneId, clips.groupId, clips.trackId);
      return cell?.kind === 'clip' ? (cell.item as AudioClip) : null;
    }
    return (data.getScore()[0] as TrackLayerGroup)[0][0] as AudioClip;
  };

  const readProject = () => project.session.read();
  const audio = new AudioFileAccess(readProject);
  const commit = vi.fn<ConstructorParameters<typeof AudioClipMediaEdits>[0]['commit']>(
    async (patch, label, isCurrent) => {
      const current = readProject();
      const result = await project.history.commitGuarded(
        project.context.nextCommitRequest(project.documentId, current.revision, label, [patch]),
        {
          expectedDocumentId: project.documentId,
          expectedRevision: current.revision,
          expectedStateId: current.stateId!,
          authorizeBeforeCommit: () =>
            isCurrent()
              ? { ok: true }
              : { ok: false, code: 'CONFLICT', reason: 'The clip changed.' },
        },
      );
      return result.status === 'committed' ? result.receipt! : null;
    },
  );
  const service = new AudioClipMediaEdits({
    readProject,
    measurePeak: (...args) => audio.measureExcerptPeak(...args),
    commit,
  });
  const context = {
    owner: {},
    isOwnerCurrent: () => true,
    pickFile: vi.fn<(directory?: string) => Promise<string | null>>(),
  };
  const edit = (kind: 'relink' | 'normalize', requestId = kind as string) => {
    const { sessionId, revision, documentId } = readProject();
    return service.edit(
      { kind, requestId, sessionId, revision, documentId, clips, selectionId },
      context,
    );
  };
  const saved = () => project.history.read()?.savedStateId === project.history.read()?.stateId;
  const reopen = (copy = BlueData.loadFromString(readProject().data!.saveToString())) => {
    if (clips) {
      const cell = copy.getClips().getCell(clips.sceneId, clips.groupId, clips.trackId);
      if (cell?.kind !== 'clip') throw new Error('Missing restored clip');
      expect(cell.id).toBe(clips.clipId);
      expect(cell.mode).toBe('loop');
      return cell.item as AudioClip;
    }
    return (copy.getScore()[0] as TrackLayerGroup)[0][0] as AudioClip;
  };

  return { ...project, active, saved, reopen, directory, original, context, service, commit, edit };
}

describe('AudioClip media edits', () => {
  it.each([
    { owner: 'score', managed: true },
    { owner: 'clip', managed: true },
    { owner: 'score', managed: false },
    { owner: 'clip', managed: false },
  ] as const)(
    'reopens and plays the $owner relink after moving the project (managed $managed)',
    async ({ owner, managed }) => {
      const f = fixture(owner, managed);
      const lifecycle = createProjectLifecycle({ session: f.session, history: f.history });
      const write = (data: BlueData, file: string) => writeFileSync(file, data.saveToString());
      if (managed) {
        const alias = path.join(
          path.dirname(f.directory),
          path.basename(f.directory).toUpperCase(),
        );
        if (existsSync(alias)) {
          expect(await lifecycle.saveAs(path.join(alias, 'session.blue'), write)).toBe(true);
        }
      }
      const from = temporaryDirectory();
      const short = recording(from, 'short.wav', 1);
      const valid = recording(from, 'new.wav', 5);
      const excerpt = f.active()!.getExcerpt();
      f.context.pickFile.mockResolvedValueOnce(short).mockResolvedValueOnce(valid);

      expect(await f.edit('relink')).toEqual({
        status: 'error',
        message: expect.stringContaining('selected passage 0.5–3.5 s'),
      });
      expect(f.commit).not.toHaveBeenCalled();
      expect(f.active()!.getAudioFile()).toBe('original.wav');
      expect(f.active()!.getExcerpt()).toEqual(excerpt);
      expect(f.saved()).toBe(true);

      expect(await f.edit('relink')).toMatchObject({ status: 'settled' });
      expect(f.commit).toHaveBeenCalledWith(
        expect.anything(),
        'Replace Audio Clip File',
        expect.anything(),
      );
      const expectedFile = managed ? path.join('media', 'new.wav') : valid;
      expect(f.reopen().getAudioFile()).toBe(expectedFile);
      expect(f.reopen().getFileStartTime()).toBe(0.5);
      expect(f.reopen().getExcerpt()).toEqual(excerpt);
      expect(f.saved()).toBe(false);
      expect((await f.undo()).status).toBe('committed');
      expect(f.active()!.getAudioFile()).toBe('original.wav');
      expect(f.saved()).toBe(true);
      if (managed) {
        expect(readFileSync(path.join(f.directory, expectedFile))).toEqual(readFileSync(valid));
      }
      expect((await f.redo()).status).toBe('committed');
      expect(f.active()!.getAudioFile()).toBe(expectedFile);
      expect(f.active()!.getExcerpt()).toEqual(excerpt);
      expect(f.saved()).toBe(false);

      const current = f.session.read();
      expect(await lifecycle.save(write)).toBe(true);
      expect(f.saved()).toBe(true);
      const movedDirectory = path.join(temporaryDirectory(), 'moved project');
      renameSync(f.directory, movedDirectory);
      const movedProject = path.join(movedDirectory, path.basename(current.filePath!));
      await lifecycle.open(() => ({
        data: BlueData.loadFromString(readFileSync(movedProject, 'utf8')),
        filePath: movedProject,
      }));
      const session = f.session.read();
      const reopened = session.data!;
      const clip = f.reopen(reopened);
      expect(clip.getAudioFile()).toBe(expectedFile);
      expect(clip.getExcerpt()).toEqual(excerpt);
      const expectedPath = managed ? path.join(movedDirectory, expectedFile) : valid;
      expect(readFileSync(expectedPath)).toEqual(readFileSync(valid));

      if (owner === 'score') {
        const preflight = preflightAudioLayout(reopened, {
          projectDirectory: path.dirname(session.filePath!),
        });
        expect(preflight.success, JSON.stringify(preflight.diagnostics)).toBe(true);
        expect(path.normalize(preflight.manifest!.playbackPaths!.get(expectedFile)!)).toBe(
          expectedPath,
        );
      } else {
        const prepare = vi.fn().mockResolvedValue({
          path: path.join(movedDirectory, 'prepared.wav'),
          sampleRate: 44100,
          channels: 2,
          frames: 3 * 44100,
          release: vi.fn(),
        });
        const selection = [
          { sceneId: reopened.getClips().scenes[0]!.id, clipId: 'audio-clip-test' },
        ];
        const playback = await prepareProjectClips(
          reopened,
          selection,
          path.dirname(clipMediaBasePath(session)!),
          {
            preparation: { prepare },
            scope: { signal: new AbortController().signal, retain: vi.fn() },
          },
        );
        if (!playback.eligible) throw new Error(playback.reason);
        expect(prepare).toHaveBeenCalledWith(
          expect.objectContaining({
            sourcePath: expectedPath,
            sourceInSeconds: 0.5,
            sourceOutSeconds: 3.5,
          }),
          expect.any(AbortSignal),
        );
        expect(playback.clips).toHaveLength(1);
      }
    },
  );

  it('rejects a replacement whose EOF is before the source start', async () => {
    const f = fixture('score', true, 1.25);
    const short = recording(temporaryDirectory(), 'before-start.wav', 1);
    f.context.pickFile.mockResolvedValue(short);
    expect(await f.edit('relink')).toMatchObject({
      status: 'error',
      message: expect.stringContaining('before-start.wav'),
    });
    expect(f.commit).not.toHaveBeenCalled();
    expect(existsSync(path.join(f.directory, 'media'))).toBe(false);
    expect(f.active()!.getFileStartTime()).toBe(1.25);
  });

  it.each(['score', 'clip'] as const)('lets only the newest %s picker publish', async (owner) => {
    const f = fixture(owner, true);
    const directory = temporaryDirectory();
    const older = recording(directory, 'older.wav', 4);
    const newer = recording(directory, 'newer.wav', 4);
    const earlier = createDeferred<string>();
    f.context.pickFile.mockReturnValueOnce(earlier.promise).mockResolvedValueOnce(newer);
    const stale = f.edit('relink', 'older');
    expect(await f.edit('relink', 'newer')).toMatchObject({ status: 'settled' });
    earlier.resolve(older);
    expect(await stale).toMatchObject({ status: 'stale' });
    expect(f.commit).toHaveBeenCalledTimes(1);
    expect(f.active()!.getAudioFile()).toBe(path.join('media', 'newer.wav'));
    expect(existsSync(path.join(f.directory, 'media', 'older.wav'))).toBe(false);
  });

  it.each(['Undo', 'switch project', 'select another clip', 'close window'] as const)(
    'drops an in-flight picker after %s',
    async (event) => {
      const f = fixture('clip', true);
      const nextFile = recording(temporaryDirectory(), 'unadopted.wav', 4);
      const request = createDeferred<string>();
      const initial = f.active()!.getExcerpt();
      expect(
        (
          await f.commit(
            {
              score: {
                type: 'updateTypeSpecificEditor',
                target: {
                  selectionId: 'audio-clip-test',
                  selectedObjectType: 'AudioClip',
                  editorObjectType: 'AudioClip',
                  ownerKind: 'clips',
                  displayContext: 'clips',
                  clips: {
                    sceneId: f.data.getClips().scenes[0]!.id,
                    groupId: f.track().rootGroupId,
                    trackId: f.track().trackId,
                    clipId: 'audio-clip-test',
                  },
                  supportsTimeBehavior: false,
                  supportsRepeatPoint: false,
                  supportsNoteProcessorChain: false,
                },
                patch: { gainDb: -2 },
              },
            },
            'Edit Audio Clip Gain',
            () => true,
          )
        )?.changed,
      ).toBe(true);
      f.commit.mockClear();
      f.context.pickFile.mockReturnValue(request.promise);
      const pending = f.edit('relink', 'waiting');
      if (event === 'Undo') expect((await f.undo()).status).toBe('committed');
      if (event === 'switch project') f.session.replace(new BlueData(), null);
      if (event === 'select another clip') {
        await f.service.edit({ kind: 'cancel', requestId: 'waiting' }, f.context);
      }
      if (event === 'close window') f.context.isOwnerCurrent = () => false;
      request.resolve(nextFile);
      expect(await pending).toMatchObject({ status: 'stale' });
      expect(f.commit).not.toHaveBeenCalled();
      expect(existsSync(path.join(f.directory, 'media'))).toBe(false);
      if (event !== 'switch project') expect(f.active()!.getExcerpt()).toEqual(initial);
      if (event === 'Undo') expect((await f.redo()).status).toBe('committed');
    },
  );

  it('cleans up a new managed copy that is superseded at the history boundary', async () => {
    const f = fixture('score', true);
    const source = recording(temporaryDirectory(), 'discarded.wav', 4);
    const reachedCommit = createDeferred<void>();
    const leaveCommit = createDeferred<void>();
    f.context.pickFile.mockResolvedValue(source);
    f.commit.mockImplementationOnce(async () => {
      reachedCommit.resolve();
      await leaveCommit.promise;
      return null;
    });
    const pending = f.edit('relink', 'waiting');
    await reachedCommit.promise;
    const copy = path.join(f.directory, 'media', 'discarded.wav');
    expect(existsSync(copy)).toBe(true);
    await f.service.edit({ kind: 'cancel', requestId: 'waiting' }, f.context);
    leaveCommit.resolve();
    expect(await pending).toMatchObject({ status: 'stale' });
    expect(existsSync(copy)).toBe(false);
    expect(f.saved()).toBe(true);
  });

  it.each(['score', 'clip'] as const)(
    'normalizes exact selected %s frames of the current recording and restores gain reversibly',
    async (owner) => {
      const start = 1.23456;
      const f = fixture(owner, false, start);
      const set = (wav: Buffer, frame: number, channel: number, value: number) =>
        wav.writeInt16LE(value, 44 + frame * 4 + channel * 2);
      const first = Math.ceil(start * sampleRate);
      recording(f.directory, 'original.wav', 4, (wav) => {
        set(wav, first - 1, 0, 32767);
        set(wav, first, 0, 4096);
        set(wav, first + 1, 1, -8192);
        set(wav, 3.5 * sampleRate, 1, 32767);
      });

      expect(await f.edit('normalize')).toMatchObject({ status: 'settled' });
      expect(f.commit).toHaveBeenCalledWith(
        expect.anything(),
        'Normalize Audio Clip Gain',
        expect.anything(),
      );
      expect(f.reopen().getGainDb()).toBe(12.04);
      expect((await f.undo()).status).toBe('committed');
      expect(f.active()!.getGainDb()).toBe(0);
      expect(f.saved()).toBe(true);
      expect((await f.redo()).status).toBe('committed');
      expect(f.active()!.getGainDb()).toBe(12.04);
      recording(f.directory, 'original.wav', 4);
      expect(await f.edit('normalize')).toEqual({
        status: 'error',
        message: expect.stringContaining('silent'),
      });
      expect(f.commit).toHaveBeenCalledTimes(1);
      expect(f.active()!.getGainDb()).toBe(12.04);
    },
  );
});
