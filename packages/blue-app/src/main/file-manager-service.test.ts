import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { AudioClip, Element, TimeBase, TimeDuration } from '@blue/data';
import {
  buildAifcBytes,
  buildAiffBytes,
  buildWavBytes,
} from '@blue/data/test-support/audio-fixtures';
import type { AudioClipImportRequest } from '../shared/file-manager';
import { createProjectEditorSnapshot } from '../shared/project-editor';
import { clipsHistory } from './clips-history-test-support';
import { clipMediaBasePath, prepareProjectForSave } from './clip-media-paths';
import { AudioFileAccess } from './audio-file-access';
import { createDeferred } from './project-history-test-support';
import {
  commitAudioFileDrop,
  AudioClipDropGrants,
  importAudioClip,
  getFileManagerRoots,
  listFileManagerDirectory,
  normalizeFileManagerHostIdentity,
  validateFileManagerDirectory,
  type AudioFileDropCommitContext,
  type AudioClipImportContext,
} from './file-manager-service';

let tempDirs: string[] = [];

function makeTempDir(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-file-manager-'));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  for (const dir of tempDirs) {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  tempDirs = [];
});

describe('direct audio import into Clips', () => {
  function fixture(copy = false) {
    const project = clipsHistory();
    const directory = makeTempDir();
    const filePath = path.join(directory, 'project.blue');
    project.session.replace(project.data, filePath, { documentId: project.documentId });
    project.data.getProjectProperties().copyToMediaFileOnImport = copy;
    const scene = project.data.getClips().addScene();
    createProjectEditorSnapshot(project.data, filePath);
    const readProject = () => project.session.read();
    const commit = vi.fn<AudioClipImportContext['commit']>(async (patch, label, isCurrent) => {
      const state = readProject();
      const result = await project.history.commitGuarded(
        project.context.nextCommitRequest(project.documentId, state.revision, label, [patch]),
        {
          expectedDocumentId: project.documentId,
          expectedRevision: state.revision,
          expectedStateId: state.stateId!,
          authorizeBeforeCommit: () =>
            isCurrent()
              ? { ok: true }
              : {
                  ok: false,
                  code: 'CONFLICT',
                  reason: 'Target changed',
                },
        },
      );
      return result.status === 'committed' ? result.receipt! : null;
    });
    const context: AudioClipImportContext = {
      consumeNativeDrop: () => true,
      readProject,
      isOwnerCurrent: () => true,
      pickAudioFile: vi.fn(async () => null),
      authorizeListedFile: vi.fn(() => true),
      commit,
    };
    const request = (
      source: AudioClipImportRequest['source'],
      expected: AudioClipImportRequest['expected'] = { kind: 'keep' },
    ): AudioClipImportRequest => ({
      documentId: project.documentId,
      sceneId: scene.id,
      track: project.track(),
      expected,
      source,
    });
    const cell = () =>
      project.data
        .getClips()
        .getCell(scene.id, project.track().rootGroupId, project.track().trackId);
    return {
      ...project,
      scene,
      directory,
      filePath,
      readProject,
      call: commit,
      context,
      request,
      cell,
    };
  }

  function recording(name: string, bytes: Uint8Array = buildWavBytes(2, 48000, 16, 4800)) {
    const file = path.join(makeTempDir(), name);
    fs.writeFileSync(file, bytes);
    return file;
  }

  function monoAiff(headerBytes = buildAiffBytes(1, 44100, 16, 4410)): Uint8Array {
    const header = Buffer.from(headerBytes);
    const samples = Buffer.alloc(16 + 4410 * 2);
    samples.write('SSND');
    samples.writeUInt32BE(samples.length - 8, 4);
    header.writeUInt32BE(header.length + samples.length - 8, 4);
    return Buffer.concat([header, samples]);
  }

  it.each(['keep', 'stop', 'clip'] as const)(
    'imports verified audio over %s in one undoable edit',
    async (kind) => {
      const setup = fixture(kind !== 'keep');
      const { track, scene, data, context, request, cell, history } = setup;
      const original = { groupId: track().rootGroupId, trackId: track().trackId };
      if (kind === 'stop') data.getClips().setCell(scene.id, { ...original, kind });
      if (kind === 'clip') {
        const former = new AudioClip();
        former.setAudioFile('previous.wav');
        former.setAudioDuration(1);
        former.setSubjectiveDuration(TimeDuration.beats(1));
        data
          .getClips()
          .setCell(scene.id, { ...original, kind, id: 'original', mode: 'loop', item: former });
      }
      history.markClean();
      const before = data.saveToString();
      const source = kind === 'stop' ? recording('room.aiff', monoAiff()) : recording('room.wav');
      const expected = kind === 'clip' ? ({ kind, clipId: 'original' } as const) : { kind };
      const result = await importAudioClip(
        request({ kind: 'file-manager', path: source }, expected),
        context,
      );
      expect(result.status).toBe('created');
      if (result.status !== 'created') throw new Error(JSON.stringify(result));
      const created = cell();
      expect(created).toMatchObject({ kind: 'clip', id: result.clipId, mode: 'oneShot' });
      if (created?.kind !== 'clip' || !(created.item instanceof AudioClip))
        throw new Error('Missing audio clip');
      expect(created.item.getName()).toBe(path.basename(source));
      expect(created.item.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(0);
      expect(created.item.getExcerpt()).toEqual({ mode: 'original', endSeconds: 0.1 });
      expect(created.item.getNumChannels()).toBe(kind === 'stop' ? 1 : 2);
      expect(created.item.isLooping()).toBe(false);
      const adoptedPath = path.resolve(setup.directory, created.item.getAudioFile());
      expect(adoptedPath).toBe(
        kind === 'keep' ? source : path.join(setup.directory, 'media', path.basename(source)),
      );
      expect(setup.group[0]).toHaveLength(0);
      expect(history.read().undoLabel).toBe(
        kind === 'clip' ? 'Replace Audio Clip' : 'Import Audio Clip',
      );
      expect(history.isDirty()).toBe(true);
      expect((await setup.undo()).status).toBe('committed');
      expect(data.saveToString()).toBe(before);
      expect(history.isDirty()).toBe(false);
      expect(fs.existsSync(adoptedPath)).toBe(true);
      expect((await setup.redo()).status).toBe('committed');
      expect(cell()).toMatchObject({ id: result.clipId });
      if (kind === 'clip') {
        const bin = createProjectEditorSnapshot(data, setup.filePath).clips?.scenes[0]?.cells[0];
        if (bin?.kind !== 'clip') throw new Error('No audio editor target');
        expect(
          await setup.commit({
            score: {
              type: 'editAudioClipTiming',
              target: bin.editorTarget,
              edit: {
                kind: 'excerpt',
                startSeconds: 0.01,
                endSeconds: 0.08,
              },
            },
          }),
        ).toMatchObject({ status: 'committed' });
        const edited = cell();
        if (edited?.kind !== 'clip' || !(edited.item instanceof AudioClip))
          throw new Error('Missing edited clip');
        expect(edited.item.getFileStartTime()).toBe(0.01);
        expect(fs.readFileSync(adoptedPath)).toEqual(fs.readFileSync(source));
        expect((await setup.undo()).status).toBe('committed');
        expect((await setup.undo()).status).toBe('committed');
        expect(data.saveToString()).toBe(before);
        expect(fs.existsSync(adoptedPath)).toBe(true);
      }
    },
  );

  it('expires a native drop even in the same window and project', () => {
    const grants = new AudioClipDropGrants();
    const frame = {};
    const source = recording('expired.wav');
    const clock = vi.spyOn(performance, 'now');
    try {
      clock.mockReturnValue(100);
      grants.record(frame, 1, source);
      clock.mockReturnValue(30101);
      expect(grants.consume(frame, 1, source)).toBe(false);
    } finally {
      clock.mockRestore();
    }
  });

  it('requires a fresh native drop from the importing frame and project', async () => {
    const grants = new AudioClipDropGrants();
    const { context, request, call } = fixture(true);
    const frame = {};
    const source = recording('drop.wav');
    const drop = () => importAudioClip(request({ kind: 'external-os', path: source }), context);
    context.consumeNativeDrop = (file) => grants.consume(frame, 1, file);
    expect((await drop()).status).toBe('rejected');
    grants.record({}, 1, source);
    expect((await drop()).status).toBe('rejected');
    grants.record(frame, 2, source);
    expect((await drop()).status).toBe('rejected');
    grants.record(frame, 1, recording('other.wav'));
    expect((await drop()).status).toBe('rejected');
    expect(call).not.toHaveBeenCalled();
    grants.record(frame, 1, source);
    expect((await drop()).status).toBe('created');
    expect(grants.consume(frame, 1, source)).toBe(false);
  });

  it('imports a listed AIFC recording and reports the actual probe limit for listed CAF', async () => {
    const { context, readProject, request, call } = fixture();
    const files = new AudioFileAccess(readProject);
    const fileManager = {};
    const aifc = recording('take.aifc', monoAiff(buildAifcBytes(1, 44100, 16, 4410)));
    const caf = recording('take.caf', Buffer.from('caff\x00\x01\x00\x00'));
    context.authorizeListedFile = (file) => files.authorizeListedCsoundFile(fileManager, file);
    const drop = (path: string) =>
      importAudioClip(request({ kind: 'file-manager', path }), context);
    await expect(drop(aifc)).resolves.toMatchObject({
      status: 'rejected',
      message: 'Choose an audio file listed in File Manager.',
    });
    await files.listDirectory(fileManager, { path: path.dirname(aifc) });
    await files.listDirectory(fileManager, { path: path.dirname(caf) });
    await expect(drop(caf)).resolves.toMatchObject({
      status: 'rejected',
      message: 'Choose a readable mono or stereo WAV or AIFF recording with audio samples.',
    });
    expect(call).not.toHaveBeenCalled();
    await expect(drop(aifc)).resolves.toMatchObject({ status: 'created' });
    expect(call).toHaveBeenCalledOnce();
    expect(await files.readPlayerBytes(aifc)).toBeNull();
  });

  it('rejects invalid input, missing samples, multiple channels and cancelled or stale owners before copying', async () => {
    const { filePath, directory, request, context, call, scene, data, track, session } =
      fixture(true);
    const good = recording('good.wav');
    expect(
      (await importAudioClip({ ...request({ kind: 'picker' }), sceneId: [] }, context)).status,
    ).toBe('rejected');
    expect((await importAudioClip(request({ kind: 'picker' }), context)).status).toBe('cancelled');
    const invalidSources = [
      recording('misnamed.wav', Uint8Array.of(1, 2, 3)),
      recording('truncated.wav', buildWavBytes(2, 48000, 16, 4800).subarray(0, 44)),
      recording('no-samples.aif', buildAiffBytes(1, 44100, 16, 4410)),
      recording('surround.wav', buildWavBytes(3, 48000, 16, 100)),
      makeTempDir(),
    ];
    for (const path of invalidSources) {
      expect((await importAudioClip(request({ kind: 'external-os', path }), context)).status).toBe(
        'rejected',
      );
    }
    context.pickAudioFile = async () => {
      data.getClips().setCell(scene.id, {
        kind: 'stop',
        groupId: track().rootGroupId,
        trackId: track().trackId,
      });
      return good;
    };
    expect((await importAudioClip(request({ kind: 'picker' }), context)).status).toBe('stale');
    context.pickAudioFile = async () => {
      session.publishPath(path.join(directory, 'after-save-as.blue'));
      return good;
    };
    expect(
      (await importAudioClip(request({ kind: 'picker' }, { kind: 'stop' }), context)).status,
    ).toBe('stale');
    session.publishPath(filePath);
    let windowOpen = true;
    context.isOwnerCurrent = () => windowOpen;
    context.pickAudioFile = async () => {
      windowOpen = false;
      return good;
    };
    expect(
      (await importAudioClip(request({ kind: 'picker' }, { kind: 'stop' }), context)).status,
    ).toBe('stale');
    expect(call).not.toHaveBeenCalled();
    expect(fs.readdirSync(directory)).toEqual([]);
  });

  it('supersedes an older picker when the same bin starts a new import', async () => {
    const { context, request, call, cell } = fixture(true);
    const earlier = createDeferred<string>();
    const later = createDeferred<string>();
    const older = recording('older.wav');
    const newer = recording('newer.wav');
    context.pickAudioFile = vi
      .fn()
      .mockReturnValueOnce(earlier.promise)
      .mockReturnValueOnce(later.promise);
    const first = importAudioClip(request({ kind: 'picker' }), context);
    const second = importAudioClip(request({ kind: 'picker' }), context);

    earlier.resolve(older);
    expect(await first).toMatchObject({ status: 'stale' });
    expect(call).not.toHaveBeenCalled();
    expect(cell()).toBeUndefined();
    later.resolve(newer);
    expect(await second).toMatchObject({ status: 'created' });
    expect(call).toHaveBeenCalledOnce();
    const imported = cell();
    expect(imported?.kind === 'clip' && imported.item.getName()).toBe('newer.wav');
  });

  it('serializes copy rollback with a competing Score import of the same recording', async () => {
    const { context, request, directory, readProject, track } = fixture(true);
    const source = recording('shared.wav');
    const copy = path.join(directory, 'media', 'shared.wav');
    let releaseFirst!: () => void;
    const firstMayFinish = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    let signalFirstEntered!: () => void;
    const firstEntered = new Promise<void>((resolve) => {
      signalFirstEntered = resolve;
    });
    context.commit = async () => {
      expect(fs.existsSync(copy)).toBe(true);
      signalFirstEntered();
      await firstMayFinish;
      return null;
    };
    const first = importAudioClip(request({ kind: 'external-os', path: source }), context);
    await firstEntered;
    const current = readProject();
    const publish = vi.fn(async () => ({
      changed: true,
      revision: 1,
      sessionId: current.sessionId,
    }));
    const competing = commitAudioFileDrop(
      { sourceKind: 'file-manager', sourcePath: source, startBeats: 1, track: track() },
      {
        isOwnerCurrent: () => true,
        consumeNativeDrop: () => false,
        authorizeListedFile: () => true,
        getCurrentProject: () => ({
          sessionId: current.sessionId,
          revision: current.revision,
          projectDirectory: directory,
          copyToMediaFileOnImport: true,
        }),
        commitProjectDocumentPatch: publish,
      },
    );
    expect(publish).not.toHaveBeenCalled();
    releaseFirst();
    expect((await first).status).toBe('stale');
    expect((await competing).status).toBe('created');
    expect(fs.existsSync(copy)).toBe(true);
    expect(fs.readdirSync(path.dirname(copy))).toEqual(['shared.wav']);
  });

  it('stores a managed copy from the current project directory after Save As using the original Clips anchor', async () => {
    const { cell, context, request, directory, session, readProject, data } = fixture(true);
    const newDir = makeTempDir();
    const newProject = path.join(newDir, 'new.blue');
    const oldMedia = path.join(directory, 'media');
    fs.mkdirSync(oldMedia);
    fs.writeFileSync(path.join(oldMedia, 'same.wav'), 'different original project recording');
    session.publishPath(newProject);
    expect(
      (
        await importAudioClip(
          request({ kind: 'external-os', path: recording('same.wav') }),
          context,
        )
      ).status,
    ).toBe('created');
    const imported = cell();
    if (imported?.kind !== 'clip' || !(imported.item instanceof AudioClip))
      throw new Error('Missing AudioClip');
    expect(path.resolve(directory, imported.item.getAudioFile())).toBe(
      path.join(newDir, 'media', 'same.wav'),
    );
    const saved = prepareProjectForSave(data, clipMediaBasePath(readProject()), newProject);
    expect(saved.saveToString()).toContain(path.join('media', 'same.wav'));
    expect(fs.readFileSync(path.join(oldMedia, 'same.wav'), 'utf8')).toBe(
      'different original project recording',
    );
  });
});

function makeListingFixture(): string {
  const root = makeTempDir();
  fs.mkdirSync(path.join(root, 'nested'));
  fs.writeFileSync(path.join(root, 'b-file.wav'), 'b');
  fs.writeFileSync(path.join(root, 'A-file.txt'), 'a');
  fs.writeFileSync(path.join(root, '.hidden.wav'), 'h');
  fs.writeFileSync(path.join(root, 'café sound.aif'), 'c');
  return root;
}

describe('getFileManagerRoots', () => {
  it('composes platform root, home, and valid favorites in order', async () => {
    const home = makeTempDir();
    const favorite = makeTempDir();
    const roots = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [favorite],
    });

    expect(roots.map((root) => root.kind)).toEqual(['static', 'static', 'favorite']);
    expect(roots[0]).toMatchObject({
      path: '/',
      kind: 'static',
      available: true,
      isDirectory: true,
    });
    expect(roots[1]).toMatchObject({ path: home, kind: 'static' });
    expect(roots[2]).toMatchObject({ path: favorite, kind: 'favorite' });
    expect(new Set(roots.map((root) => root.id)).size).toBe(3);
  });

  it('omits missing and non-directory favorites without failing', async () => {
    const home = makeTempDir();
    const notADirectory = path.join(home, 'file.txt');
    fs.writeFileSync(notADirectory, 'x');
    const roots = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [path.join(home, 'missing'), notADirectory, ''],
    });

    expect(roots).toHaveLength(2);
    expect(roots.every((root) => root.kind === 'static')).toBe(true);
  });

  it('omits relative favorite paths instead of resolving them against the process directory', async () => {
    const home = makeTempDir();
    const roots = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => ['relative-favorite'],
    });

    expect(roots).toHaveLength(2);
    expect(roots.every((root) => root.kind === 'static')).toBe(true);
  });

  it('drops a favorite that duplicates a static root identity', async () => {
    const home = makeTempDir();
    const roots = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [home],
    });

    expect(roots).toHaveLength(2);
    expect(roots.every((root) => root.kind === 'static')).toBe(true);
  });

  it('dedupes favorites that resolve to the same real path', async () => {
    const home = makeTempDir();
    const favorite = makeTempDir();
    const link = path.join(home, 'favorite-link');
    fs.symlinkSync(favorite, link);
    const roots = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [favorite, link],
    });

    const favoriteRoots = roots.filter((root) => root.kind === 'favorite');
    expect(favoriteRoots).toHaveLength(1);
  });

  it('keeps omitting a missing favorite across reloads while the stored list retains it', async () => {
    const home = makeTempDir();
    const favorite = makeTempDir();
    fs.rmSync(favorite, { recursive: true });
    // The stored preference still names the removed directory, as it would
    // after an app restart before the next successful favorite write.
    const stored = [path.join(home, 'missing-favorite')];
    const deps = {
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => stored,
    };

    const first = await getFileManagerRoots(deps);
    const second = await getFileManagerRoots(deps);
    expect(first.every((root) => root.kind === 'static')).toBe(true);
    expect(second.every((root) => root.kind === 'static')).toBe(true);
    expect(stored).toHaveLength(1);
  });

  it('serves default labels (Root, Home, plain favorite path) and custom labels when provided', async () => {
    const home = makeTempDir();
    const favorite = makeTempDir();
    const rootsDefault = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [favorite],
    });

    expect(rootsDefault[0].label).toBe('Root');
    expect(rootsDefault[1].label).toBe('Home');
    expect(rootsDefault[2].label).toBe(favorite);

    const rootsCustom = await getFileManagerRoots({
      platform: 'darwin',
      homeDirectory: home,
      loadFavoritePaths: () => [favorite],
      loadRootLabels: () => ({
        '/': 'System Root',
        [home]: 'My User Directory',
        [favorite]: 'Samples Library',
      }),
    });

    expect(rootsCustom[0].label).toBe('System Root');
    expect(rootsCustom[1].label).toBe('My User Directory');
    expect(rootsCustom[2].label).toBe('Samples Library');
  });
});

describe('listFileManagerDirectory', () => {
  it('normalizes host identities explicitly at the platform boundary', () => {
    const windowsPath = String.raw`C:\Users\RunnerAdmin\AppData\Local\Temp\Sample`;
    expect(normalizeFileManagerHostIdentity(windowsPath, 'win32')).toBe(
      'c:/users/runneradmin/appdata/local/temp/sample',
    );
    expect(normalizeFileManagerHostIdentity('/tmp/Sample', 'darwin')).toBe('/tmp/Sample');
  });

  it('lists visible direct children in deterministic order and omits dot entries', async () => {
    const root = makeListingFixture();
    const result = await listFileManagerDirectory({ path: root });

    expect(result.status).toBe('ok');
    if (result.status !== 'ok') return;
    expect(result.snapshot.children.map((child) => child.name)).toEqual([
      'A-file.txt',
      'b-file.wav',
      'café sound.aif',
      'nested',
    ]);
    expect(result.snapshot.directoryPath).toBe(root);
    expect(result.snapshot.loadedAt).toBeGreaterThan(0);
  });

  it('reports kinds, expandability, parent paths, and symlinks', async () => {
    const root = makeListingFixture();
    const linkTarget = makeTempDir();
    const linkPath = path.join(root, 'dir-link');
    fs.symlinkSync(linkTarget, linkPath);

    const result = await listFileManagerDirectory({ path: root });
    expect(result.status).toBe('ok');
    if (result.status !== 'ok') return;
    const children = new Map(result.snapshot.children.map((child) => [child.name, child]));

    expect(children.get('nested')).toMatchObject({
      kind: 'directory',
      canExpand: true,
      isSymlink: false,
      parentPath: root,
    });
    expect(children.get('A-file.txt')).toMatchObject({ kind: 'file', canExpand: false });
    const expectedLinkIdentity = normalizeFileManagerHostIdentity(
      await fs.promises.realpath(linkPath),
      process.platform,
    );
    expect(children.get('dir-link')).toMatchObject({
      id: expectedLinkIdentity,
      kind: 'directory',
      canExpand: true,
      isSymlink: true,
    });
  });

  it('omits an unreadable child with a directory-level diagnostic', async () => {
    const root = makeTempDir();
    fs.writeFileSync(path.join(root, 'visible.wav'), 'x');
    fs.symlinkSync(path.join(root, 'missing-target.wav'), path.join(root, 'dangling.wav'));

    const result = await listFileManagerDirectory({ path: root });
    expect(result.status).toBe('ok');
    if (result.status !== 'ok') return;
    expect(result.snapshot.children.map((child) => child.name)).toEqual(['visible.wav']);
    expect(result.snapshot.diagnostic).toBe('1 entry was unreadable and omitted.');
  });

  it('returns typed errors for missing paths, files, and invalid input', async () => {
    const root = makeListingFixture();
    const missing = await listFileManagerDirectory({ path: path.join(root, 'nope') });
    expect(missing).toMatchObject({ status: 'error', code: 'not-found' });

    const notDir = await listFileManagerDirectory({ path: path.join(root, 'A-file.txt') });
    expect(notDir).toMatchObject({ status: 'error', code: 'not-directory' });

    const relative = await listFileManagerDirectory({ path: 'relative/path' });
    expect(relative).toMatchObject({ status: 'error', code: 'not-found' });

    const empty = await listFileManagerDirectory({ path: '' });
    expect(empty).toMatchObject({ status: 'error', code: 'not-found' });
  });

  it('maps a permission failure while reading a directory to permission-denied', async () => {
    const root = makeTempDir();
    const permissionError = Object.assign(new Error('access denied'), { code: 'EACCES' });
    const readdir = vi.spyOn(fs.promises, 'readdir').mockRejectedValueOnce(permissionError);
    try {
      const result = await listFileManagerDirectory({ path: root });
      expect(result).toMatchObject({ status: 'error', code: 'permission-denied' });
    } finally {
      readdir.mockRestore();
    }
  });

  it('handles a 1,000-entry directory exactly once per entry with stable ordering', async () => {
    const root = makeTempDir();
    for (let i = 0; i < 1000; i++) {
      const padded = String(i).padStart(4, '0');
      if (i % 10 === 0) {
        fs.mkdirSync(path.join(root, `dir-${padded}`));
      } else if (i % 10 === 1) {
        fs.writeFileSync(path.join(root, `.hidden-${padded}`), 'x');
      } else {
        fs.writeFileSync(path.join(root, `file-${padded}.wav`), 'x');
      }
    }

    const first = await listFileManagerDirectory({ path: root });
    const second = await listFileManagerDirectory({ path: root });
    expect(first.status).toBe('ok');
    expect(second.status).toBe('ok');
    if (first.status !== 'ok' || second.status !== 'ok') return;

    expect(first.snapshot.children).toHaveLength(900);
    expect(first.snapshot.children.some((child) => child.name.startsWith('.'))).toBe(false);
    expect(first.snapshot.children.map((child) => child.name)).toEqual(
      second.snapshot.children.map((child) => child.name),
    );
    const names = first.snapshot.children.map((child) => child.name);
    const sorted = [...names].sort((a, b) => {
      const la = a.toLowerCase();
      const lb = b.toLowerCase();
      if (la !== lb) return la < lb ? -1 : 1;
      return a < b ? -1 : 1;
    });
    expect(names).toEqual(sorted);
  }, 30_000);
});

describe('validateFileManagerDirectory', () => {
  it('accepts a directory and returns the normalized absolute path', async () => {
    const dir = makeTempDir();
    const result = await validateFileManagerDirectory({ path: path.join(dir, '.') });
    expect(result.ok).toBe(true);
    expect(result.normalizedPath).toBe(path.resolve(dir));
  });

  it('rejects files and missing paths with a recoverable message', async () => {
    const root = makeTempDir();
    const file = path.join(root, 'file.txt');
    fs.writeFileSync(file, 'x');

    expect(await validateFileManagerDirectory({ path: file })).toMatchObject({ ok: false });
    expect(await validateFileManagerDirectory({ path: path.join(root, 'gone') })).toMatchObject({
      ok: false,
    });
    expect(await validateFileManagerDirectory({ path: '' })).toMatchObject({ ok: false });
    expect(await validateFileManagerDirectory({ path: 'relative/path' })).toMatchObject({
      ok: false,
    });
  });
});

describe('commitAudioFileDrop', () => {
  const track = {
    rootGroupId: 'root',
    trackId: 'track-1',
    projectSessionId: 1,
    projectRevision: 1,
  };

  function makeContext(
    overrides: Partial<
      AudioFileDropCommitContext['getCurrentProject'] extends () => infer P ? P : never
    > = {},
  ) {
    const projectDirectory = makeTempDir();
    const commitProjectDocumentPatch = vi.fn().mockResolvedValue({
      revision: 2,
      sessionId: 1,
      changed: true,
    });
    const project = {
      sessionId: 1,
      revision: 1,
      projectDirectory,
      copyToMediaFileOnImport: false,
      mediaFolder: undefined as string | undefined,
      ...overrides,
    };
    const context: AudioFileDropCommitContext = {
      isOwnerCurrent: () => true,
      consumeNativeDrop: () => true,
      authorizeListedFile: () => true,
      getCurrentProject: () => project,
      commitProjectDocumentPatch,
    };
    return { context, commitProjectDocumentPatch, project };
  }

  function makeSource(
    name: string,
    contents: string | Uint8Array = 'not-a-real-audio-header',
  ): string {
    const dir = makeTempDir();
    const source = path.join(dir, name);
    fs.writeFileSync(source, contents);
    return source;
  }

  it('creates one clip through the canonical patch path without copying', async () => {
    const source = makeSource('clip.wav');
    const { context, commitProjectDocumentPatch, project } = makeContext();

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 2 },
      context,
    );

    expect(result).toMatchObject({
      status: 'created',
      objectName: 'clip.wav',
      storedPath: source,
      copiedToMedia: false,
      receipt: { revision: 2, changed: true },
    });
    expect(commitProjectDocumentPatch).toHaveBeenCalledOnce();
    const patch = commitProjectDocumentPatch.mock.calls[0]![0] as {
      score: {
        type: string;
        item: { objectType: string; name: string; serializedXml: string };
        startBeats: number;
      };
    };
    expect(patch.score.type).toBe('addTrackItem');
    expect(patch.score.item.objectType).toBe('AudioClip');
    expect(patch.score.item.name).toBe('clip.wav');
    expect(patch.score.item.serializedXml).toContain('<audioClip');
    expect(patch.score.startBeats).toBe(2);
    expect(project.projectDirectory && fs.readdirSync(project.projectDirectory)).toEqual([]);
  });

  it('stores imported audio duration using Java-compatible TIME units', async () => {
    const source = makeSource('clip.wav', buildWavBytes(2, 44100, 16, 44100));
    const { context, commitProjectDocumentPatch } = makeContext();

    await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 0 },
      context,
    );

    const patch = commitProjectDocumentPatch.mock.calls[0]![0] as {
      score: { item: { serializedXml: string } };
    };
    const clip = AudioClip.loadFromXML(Element.parse(patch.score.item.serializedXml));
    expect(clip.getAudioDuration()).toBeCloseTo(1, 5);
    expect(clip.getSubjectiveDuration().getTimeBase()).toBe(TimeBase.TIME);
    expect(clip.getSubjectiveDuration().toTotalSecondsValue()).toBeCloseTo(1, 5);
  });

  it('copies into the configured media folder when import copying is enabled', async () => {
    const source = makeSource('clip.wav');
    const { context, commitProjectDocumentPatch, project } = makeContext({
      copyToMediaFileOnImport: true,
    });

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'external-os', track, startBeats: 0 },
      context,
    );

    expect(result).toMatchObject({ status: 'created', copiedToMedia: true });
    const copy = path.join(project.projectDirectory!, 'media', 'clip.wav');
    expect(fs.existsSync(copy)).toBe(true);
    expect((result as { storedPath: string }).storedPath).toBe(path.join('media', 'clip.wav'));
    expect(commitProjectDocumentPatch).toHaveBeenCalledOnce();
  });

  it('requires a matching, single-use native grant before a Score drop accesses files', async () => {
    const source = makeSource('clip.wav');
    const grants = new AudioClipDropGrants();
    const frame = {};
    const { context, commitProjectDocumentPatch, project } = makeContext({
      copyToMediaFileOnImport: true,
    });
    const authorization = {
      isOwnerCurrent: () => true,
      authorizeListedFile: () => false,
      consumeNativeDrop: (file: string) => grants.consume(frame, track.projectSessionId, file),
    };
    const request = {
      sourcePath: source,
      sourceKind: 'external-os' as const,
      track,
      startBeats: 0,
    };
    const drop = () => commitAudioFileDrop(request, { ...context, ...authorization });

    await expect(drop()).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
    grants.record({}, track.projectSessionId, source);
    await expect(drop()).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
    grants.record(frame, track.projectSessionId + 1, source);
    await expect(drop()).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
    await expect(
      commitAudioFileDrop(
        { ...request, sourceKind: 'file-manager' },
        { ...context, ...authorization },
      ),
    ).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
    expect(commitProjectDocumentPatch).not.toHaveBeenCalled();
    expect(fs.readdirSync(project.projectDirectory!)).toEqual([]);

    grants.record(frame, track.projectSessionId, source);
    await expect(drop()).resolves.toMatchObject({ status: 'created', copiedToMedia: true });
    await expect(drop()).resolves.toMatchObject({ status: 'rejected', code: 'untrusted-source' });
    expect(commitProjectDocumentPatch).toHaveBeenCalledOnce();
  });

  it('rejects a stale project fence without copying or committing', async () => {
    const source = makeSource('clip.wav');
    const { context, commitProjectDocumentPatch, project } = makeContext({
      copyToMediaFileOnImport: true,
      revision: 5,
    });

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 1 },
      context,
    );

    expect(result).toMatchObject({ status: 'rejected', code: 'stale-project' });
    expect(commitProjectDocumentPatch).not.toHaveBeenCalled();
    expect(fs.readdirSync(project.projectDirectory!)).toEqual([]);
  });

  it('rejects directories, missing files, and unsupported extensions', async () => {
    const directory = makeTempDir();
    const textFile = makeSource('notes.txt');
    const { context, commitProjectDocumentPatch } = makeContext();

    const directoryDrop = await commitAudioFileDrop(
      { sourcePath: directory, sourceKind: 'file-manager', track, startBeats: 0 },
      context,
    );
    expect(directoryDrop).toMatchObject({ status: 'rejected', code: 'not-a-file' });

    const missingDrop = await commitAudioFileDrop(
      {
        sourcePath: path.join(directory, 'gone.wav'),
        sourceKind: 'file-manager',
        track,
        startBeats: 0,
      },
      context,
    );
    expect(missingDrop).toMatchObject({ status: 'rejected', code: 'not-a-file' });

    const extensionDrop = await commitAudioFileDrop(
      { sourcePath: textFile, sourceKind: 'external-os', track, startBeats: 0 },
      context,
    );
    expect(extensionDrop).toMatchObject({ status: 'rejected', code: 'unsupported-extension' });
    expect(commitProjectDocumentPatch).not.toHaveBeenCalled();
  });

  it('rejects with no project open', async () => {
    const source = makeSource('clip.wav');
    const context: AudioFileDropCommitContext = {
      isOwnerCurrent: () => true,
      consumeNativeDrop: () => false,
      authorizeListedFile: () => false,
      getCurrentProject: () => null,
      commitProjectDocumentPatch: vi.fn(),
    };

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 0 },
      context,
    );
    expect(result).toMatchObject({ status: 'rejected', code: 'no-project' });
  });

  it('reports a failed media copy without committing', async () => {
    const source = makeSource('clip.wav');
    const { context, commitProjectDocumentPatch, project } = makeContext({
      copyToMediaFileOnImport: true,
      // Points the media folder at a file so directory creation fails.
      mediaFolder: 'blocked.txt',
    });
    fs.writeFileSync(path.join(project.projectDirectory!, 'blocked.txt'), 'x');

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 0 },
      context,
    );

    expect(result).toMatchObject({ status: 'rejected', code: 'copy-failed' });
    expect(commitProjectDocumentPatch).not.toHaveBeenCalled();
  });

  it('cleans up only its own new media copy when the canonical commit rejects', async () => {
    const source = makeSource('clip.wav');
    const { context, commitProjectDocumentPatch, project } = makeContext({
      copyToMediaFileOnImport: true,
    });
    commitProjectDocumentPatch.mockResolvedValue({ revision: 1, sessionId: 1, changed: false });

    const result = await commitAudioFileDrop(
      { sourcePath: source, sourceKind: 'file-manager', track, startBeats: 0 },
      context,
    );

    expect(result).toMatchObject({ status: 'rejected', code: 'invalid-location' });
    const mediaDir = path.join(project.projectDirectory!, 'media');
    expect(fs.existsSync(path.join(mediaDir, 'clip.wav'))).toBe(false);
    // The media folder itself may remain, but no orphaned copy does.
    expect(fs.readdirSync(mediaDir)).toEqual([]);
  });
});
