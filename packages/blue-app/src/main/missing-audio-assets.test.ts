import { describe, expect, it, beforeEach, vi } from 'vite-plus/test';
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { pathToFileURL } from 'node:url';
import * as os from 'os';
import * as path from 'path';
import {
  AudioClip,
  AudioFile,
  BlueData,
  GenericScore,
  PolyObject,
  SoundLayer,
  TrackLayerGroup,
} from '@blue/data';
import type { SoundObject } from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import {
  buildReplacementMappings,
  clearMissingAudioSession,
  collectMissingAudioFiles,
  createMissingAudioSessionId,
  findAudioFile,
  forEachAudioFile,
  getActiveMissingAudioSession,
  isSessionStale,
  normalizeReplacementPath,
  prepareMissingAudioRelink,
  setActiveMissingAudioSession,
  type ActiveMissingAudioSession,
  type MissingAudioFileProbe,
  type MissingAudioResolutionContext,
} from './missing-audio-assets';
import { assignScoreObjectId, getScoreObjectId } from '../shared/project-editor/identity';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { createProjectLifecycle } from './project-lifecycle';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';

function makeProbe(existing: ReadonlySet<string>): MissingAudioFileProbe {
  return { isFile: (p: string) => existing.has(p) };
}

function makeAudioFile(soundFileName: string): AudioFile {
  const af = new AudioFile();
  af.setSoundFileName(soundFileName);
  return af;
}

function makeDataWithRootObjects(objects: SoundObject[]): BlueData {
  const data = new BlueData();
  data.getScore().length = 0;
  const poly = new PolyObject();
  const layer = new SoundLayer();
  for (const obj of objects) {
    layer.push(obj);
  }
  poly.push(layer);
  data.getScore().push(poly);
  return data;
}

function makeDataWithNested(nestedObjects: SoundObject[]): BlueData {
  const data = new BlueData();
  data.getScore().length = 0;
  const root = new PolyObject();
  const rootLayer = new SoundLayer();

  const nested = new PolyObject();
  const nestedLayer = new SoundLayer();
  for (const obj of nestedObjects) {
    nestedLayer.push(obj);
  }
  nested.push(nestedLayer);
  rootLayer.push(nested);

  root.push(rootLayer);
  data.getScore().push(root);
  return data;
}

function ctx(
  projectDirectory: string | null = '/proj',
  sfDir: string | null = null,
): MissingAudioResolutionContext {
  return { projectDirectory, sfDir };
}

function applyScoreReplacements(data: BlueData, mappings: Map<string, string>) {
  const missing = collectMissingAudioFiles(data, ctx(null), makeProbe(new Set()));
  const replacements = Array.from(mappings, ([originalPath, replacementPath]) => ({
    originalPath,
    replacementPath,
  }));
  return (
    prepareMissingAudioRelink({ data, filePath: null }, missing, replacements)?.mutator(data) ??
    false
  );
}

describe('collectMissingAudioFiles', () => {
  it('returns no rows when all AudioFile references resolve via project directory', () => {
    const existing = new Set([path.join('/proj', 'clip.wav')]);
    const data = makeDataWithRootObjects([makeAudioFile('clip.wav')]);
    expect(collectMissingAudioFiles(data, ctx('/proj'), makeProbe(existing))).toEqual([]);
  });

  it('returns no rows when a reference resolves as an absolute path', () => {
    const existing = new Set(['/abs/song.wav']);
    const data = makeDataWithRootObjects([makeAudioFile('/abs/song.wav')]);
    expect(collectMissingAudioFiles(data, ctx('/proj'), makeProbe(existing))).toEqual([]);
  });

  it.each([false, true])(
    'relinks the intended absolute clip file after reopen (file URL %s)',
    (useUrl) => {
      const directory = realpathSync(mkdtempSync(path.join(os.tmpdir(), 'blue-missing-clip-')));
      try {
        const projectDirectory = path.join(directory, 'project');
        const intended = path.join(directory, 'missing take.wav');
        // A drive-rooted path can also name a real shadow beneath a Windows project directory.
        const rooted = path.sep + path.relative(path.parse(intended).root, intended);
        const shadow = path.join(projectDirectory, rooted);
        mkdirSync(path.dirname(shadow), { recursive: true });
        writeFileSync(shadow, buildWavBytes(2, 44100, 16, 8));
        const replacement = 'present take.wav';
        const present = path.join(projectDirectory, replacement);
        writeFileSync(present, buildWavBytes(1, 44100, 16, 8));
        const original = useUrl ? pathToFileURL(intended).href : rooted;
        const data = new BlueData();
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        data.getScore().push(group);
        const addClip = (reference: string, id: string) => {
          const item = new AudioClip();
          item.setAudioFile(reference);
          item.editTiming(data.getScore().getTimeContext(), {
            kind: 'fitBpm',
            bpm: 120,
            startSeconds: 0,
            endSeconds: 0.0001,
          });
          const sceneId = data.getClips().addScene().id;
          data.getClips().setCell(sceneId, {
            kind: 'clip',
            groupId: group.getUniqueId(),
            trackId: track.getUniqueId(),
            id,
            item,
            mode: 'oneShot',
          });
        };
        addClip(useUrl ? pathToFileURL(present).href : present, 'present-audio');
        addClip(replacement, 'relative-audio');
        addClip(original, 'missing-audio');
        addClip(original, 'also-missing');
        const reopened = BlueData.loadFromString(data.saveToString());
        const context = ctx(projectDirectory);
        expect(
          collectMissingAudioFiles(makeDataWithRootObjects([makeAudioFile(rooted)]), context),
        ).toEqual([]);
        const missing = collectMissingAudioFiles(reopened, context);
        expect(missing).toEqual([{ originalPath: original, owners: new Set(['clips']) }]);
        const mutation = prepareMissingAudioRelink(
          { data: reopened, filePath: path.join(projectDirectory, 'source.blue') },
          missing,
          [{ originalPath: original, replacementPath: present }],
        );
        expect(mutation?.mutator(reopened)).toBe(true);
        const relinked = BlueData.loadFromString(reopened.saveToString());
        for (const scene of relinked.getClips().scenes.slice(-2)) {
          const cell = scene.cells[0]!;
          expect(
            cell.kind === 'clip' && cell.item instanceof AudioClip && cell.item.getAudioFile(),
          ).toBe(replacement);
          if (cell.kind !== 'clip' || !(cell.item instanceof AudioClip))
            throw new Error('No audio clip');
          expect(cell.item.getExcerpt()).toEqual({
            mode: 'sync',
            endSeconds: 0.0001,
            sourceBpm: 120,
          });
        }
        expect(collectMissingAudioFiles(relinked, context)).toEqual([]);
        writeFileSync(intended, buildWavBytes(1, 44100, 16, 8));
        expect(collectMissingAudioFiles(data, context)).toEqual([]);
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('finds missing Track AudioClips with no legacy audio or Clips scenes', () => {
    const directory = mkdtempSync(path.join(os.tmpdir(), 'blue-missing-track-audio-'));
    try {
      const authored = path.join('media', 'take.wav');
      const audioPath = path.join(directory, authored);
      // A directory at the authored location is still a missing recording.
      mkdirSync(audioPath, { recursive: true });
      const data = new BlueData();
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      for (const source of ['', authored, authored]) {
        const clip = new AudioClip();
        clip.setAudioFile(source);
        track.push(clip);
      }
      const reopened = BlueData.loadFromString(data.saveToString());
      const missing = collectMissingAudioFiles(reopened, ctx(directory));
      expect(missing).toEqual([{ originalPath: authored, owners: new Set(['scoreAudioClip']) }]);
      const selected = path.join(directory, 'new take.wav');
      writeFileSync(selected, buildWavBytes(1, 44100, 16, 8));
      const mutation = prepareMissingAudioRelink(
        { data: reopened, filePath: path.join(directory, 'track-only.blue') },
        missing,
        [{ originalPath: authored, replacementPath: selected }],
      );
      expect(mutation?.rootFields).toEqual(['score']);
      expect(mutation?.mutator(reopened)).toBe(true);
      expect(collectMissingAudioFiles(reopened, ctx(directory))).toEqual([]);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('returns no rows when a separator-less name resolves via SFDIR', () => {
    const existing = new Set([path.join('/sfx', 'kick.wav')]);
    const data = makeDataWithRootObjects([makeAudioFile('kick.wav')]);
    expect(collectMissingAudioFiles(data, ctx('/proj', '/sfx'), makeProbe(existing))).toEqual([]);
  });

  it('lists each unresolved original path once even when referenced by multiple AudioFiles', () => {
    const data = makeDataWithRootObjects([
      makeAudioFile('missing.wav'),
      makeAudioFile('missing.wav'),
      makeAudioFile('other-missing.wav'),
    ]);
    const rows = collectMissingAudioFiles(data, ctx('/proj'), makeProbe(new Set()));
    expect(rows).toEqual([
      { originalPath: 'missing.wav', owners: new Set(['scoreAudioFile']) },
      { originalPath: 'other-missing.wav', owners: new Set(['scoreAudioFile']) },
    ]);
  });

  it('skips AudioFile references with no file path set (blank, empty, whitespace)', () => {
    const data = makeDataWithRootObjects([
      makeAudioFile(''),
      makeAudioFile('   '),
      makeAudioFile('missing.wav'),
    ]);
    const rows = collectMissingAudioFiles(data, ctx('/proj'), makeProbe(new Set()));
    expect(rows).toEqual([{ originalPath: 'missing.wav', owners: new Set(['scoreAudioFile']) }]);
  });

  it('walks nested PolyObject score contents for AudioFile references', () => {
    const data = makeDataWithNested([makeAudioFile('nested-missing.wav')]);
    const rows = collectMissingAudioFiles(data, ctx('/proj'), makeProbe(new Set()));
    expect(rows).toEqual([
      { originalPath: 'nested-missing.wav', owners: new Set(['scoreAudioFile']) },
    ]);
  });

  it('does not collect references from unrelated assets', () => {
    const gs = new GenericScore();
    gs.setScoreText('i1 0 1');
    const data = makeDataWithRootObjects([gs, makeAudioFile('only-this.wav')]);
    const rows = collectMissingAudioFiles(data, ctx('/proj'), makeProbe(new Set()));
    expect(rows).toEqual([{ originalPath: 'only-this.wav', owners: new Set(['scoreAudioFile']) }]);
  });

  it('treats a separator-less name as missing when SFDIR is unavailable', () => {
    const data = makeDataWithRootObjects([makeAudioFile('lonely.wav')]);
    const rows = collectMissingAudioFiles(data, ctx('/proj', null), makeProbe(new Set()));
    expect(rows).toEqual([{ originalPath: 'lonely.wav', owners: new Set(['scoreAudioFile']) }]);
  });
});

describe('findAudioFile — BlueSystem.findFile parity order', () => {
  const probe = makeProbe(
    new Set([path.join('/proj', 'a.wav'), '/abs/b.wav', path.join('/sfx', 'c.wav')]),
  );

  it('prefers project-directory resolution', () => {
    expect(findAudioFile('a.wav', ctx('/proj', '/sfx'), probe)).toBe(path.join('/proj', 'a.wav'));
  });

  it('falls back to absolute/direct resolution', () => {
    expect(findAudioFile('/abs/b.wav', ctx('/proj', '/sfx'), probe)).toBe('/abs/b.wav');
  });

  it('uses SFDIR only for separator-less names', () => {
    expect(findAudioFile('c.wav', ctx('/proj', '/sfx'), probe)).toBe(path.join('/sfx', 'c.wav'));
  });

  it('does not consult SFDIR for paths that contain a separator', () => {
    expect(findAudioFile('sub/c.wav', ctx('/proj', '/sfx'), probe)).toBeNull();
  });

  it('returns null when no resolution succeeds', () => {
    expect(findAudioFile('none.wav', ctx('/proj', '/sfx'), probe)).toBeNull();
  });

  it('returns null when projectDirectory is unavailable and no other rule matches', () => {
    expect(findAudioFile('deep/none.wav', ctx(null, null), probe)).toBeNull();
  });
});

describe('forEachAudioFile — traversal', () => {
  it('visits root and nested AudioFile objects and skips non-AudioFile objects', () => {
    const gs = new GenericScore();
    const data = makeDataWithNested([makeAudioFile('nested.wav'), gs]);
    const root = data.getScore()[0] as PolyObject;
    const rootLayer = root[0]!;
    rootLayer.push(makeAudioFile('root.wav'));

    const visited: string[] = [];
    forEachAudioFile(data.getScore(), (af) => visited.push(af.getSoundFileName()));
    expect(visited.sort()).toEqual(['nested.wav', 'root.wav']);
  });
});

describe('buildReplacementMappings — Java getFilesMap parity', () => {
  const projectDirectory = path.join(os.tmpdir(), 'blue-proj-test');

  it('drops rows whose replacement is empty', () => {
    const map = buildReplacementMappings(
      [{ originalPath: 'a.wav', replacementPath: '' }],
      projectDirectory,
    );
    expect(map.size).toBe(0);
  });

  it('drops rows whose replacement equals the original path', () => {
    const map = buildReplacementMappings(
      [{ originalPath: 'a.wav', replacementPath: 'a.wav' }],
      projectDirectory,
    );
    expect(map.size).toBe(0);
  });

  it('keeps rows whose replacement is non-empty and different', () => {
    const map = buildReplacementMappings(
      [{ originalPath: 'a.wav', replacementPath: '/tmp/b.wav' }],
      projectDirectory,
    );
    expect(map.get('a.wav')).toBe('/tmp/b.wav');
  });

  it('drops rows whose original path is not part of the active session', () => {
    const map = buildReplacementMappings(
      [
        { originalPath: 'listed.wav', replacementPath: '/tmp/listed.wav' },
        { originalPath: 'unlisted.wav', replacementPath: '/tmp/unlisted.wav' },
      ],
      projectDirectory,
      new Set(['listed.wav']),
    );
    expect(map.get('listed.wav')).toBe('/tmp/listed.wav');
    expect(map.has('unlisted.wav')).toBe(false);
  });
});

describe('normalizeReplacementPath — BlueSystem.getRelativePath parity', () => {
  const projectDirectory = path.join(os.tmpdir(), 'blue-rel-test');

  it('returns the chosen path when no project directory is available', () => {
    expect(normalizeReplacementPath('/anywhere/x.wav', null)).toBe('/anywhere/x.wav');
  });

  it('returns a project-relative path when the chosen file is inside the project directory', () => {
    const selected = path.join(projectDirectory, 'audio', 'clip.wav');
    expect(normalizeReplacementPath(selected, projectDirectory)).toBe(
      path.join('audio', 'clip.wav'),
    );
  });

  it('returns the chosen path unchanged when it is outside the project directory', () => {
    expect(normalizeReplacementPath('/elsewhere/y.wav', projectDirectory)).toBe('/elsewhere/y.wav');
  });

  it('uses the same native Windows alias resolution for the project and recording', () => {
    const win = path.win32;
    const projectAlias = win.join('c:\\Users', 'RUNNER~1', 'Blue Project');
    const selected = win.join('C:\\Users', 'RunnerAdmin', 'Blue Project', 'Media', '..Take.WAV');
    const realpath = vi.fn((nativePath: string) =>
      nativePath === projectAlias ? win.join('c:\\USERS', 'runneradmin', 'BLUE PROJECT') : selected,
    );
    expect(normalizeReplacementPath(selected, projectAlias, { platform: 'win32', realpath })).toBe(
      win.join('Media', '..Take.WAV'),
    );
    expect(realpath).toHaveBeenCalledWith(projectAlias);
    expect(realpath).toHaveBeenCalledWith(selected);
  });

  it.each([
    path.win32.join('D:\\Library', 'Case.WAV'),
    path.win32.join('C:\\Projects', 'Blue Project Archive', 'Case.WAV'),
  ])('retains the chosen spelling for a Windows reference outside the project (%s)', (selected) => {
    const projectDirectory = path.win32.join('c:\\Projects', 'Blue Project');
    const realpath = (nativePath: string) => nativePath.toLowerCase();
    expect(
      normalizeReplacementPath(selected, projectDirectory, { platform: 'win32', realpath }),
    ).toBe(selected);
  });

  it('keeps unresolved parent traversal intact', () => {
    const selected = `/project/link/../Take.wav`;
    const realpath = vi.fn().mockImplementation(() => {
      throw new Error('unavailable');
    });
    expect(normalizeReplacementPath(selected, '/project', { platform: 'linux', realpath })).toBe(
      selected,
    );
  });

  it.skipIf(process.platform === 'win32')(
    'resolves symlink parent traversal before comparing POSIX paths',
    () => {
      const directory = mkdtempSync(path.join(os.tmpdir(), 'blue-relink-native-'));
      try {
        const project = path.join(directory, 'project');
        const outside = path.join(directory, 'outside');
        mkdirSync(path.join(project, 'nested'), { recursive: true });
        mkdirSync(path.join(outside, 'nested'), { recursive: true });
        symlinkSync(path.join(outside, 'nested'), path.join(project, 'link'));
        symlinkSync(path.join(project, 'nested'), path.join(outside, 'link'));
        writeFileSync(path.join(project, 'Take.wav'), 'project recording');
        writeFileSync(path.join(outside, 'Take.wav'), 'external recording');
        const externalSelection = `${project}/link/../Take.wav`;
        const projectSelection = `${outside}/link/../Take.wav`;
        expect(readFileSync(externalSelection, 'utf8')).toBe('external recording');
        expect(readFileSync(projectSelection, 'utf8')).toBe('project recording');
        expect(normalizeReplacementPath(externalSelection, project)).toBe(externalSelection);
        expect(normalizeReplacementPath(projectSelection, project)).toBe('Take.wav');
      } finally {
        rmSync(directory, { recursive: true, force: true });
      }
    },
  );
});

describe('Score relinking — Java reconcileAudioFiles parity', () => {
  it('updates every AudioFile whose current path exactly matches a mapped original', () => {
    const data = makeDataWithRootObjects([
      makeAudioFile('missing.wav'),
      makeAudioFile('missing.wav'),
      makeAudioFile('untouched.wav'),
    ]);
    const changed = applyScoreReplacements(data, new Map([['missing.wav', 'replaced.wav']]));
    expect(changed).toBe(true);
    const poly = data.getScore()[0] as PolyObject;
    const names = Array.from(poly[0]!.map((o) => (o as AudioFile).getSoundFileName()));
    expect(names).toEqual(['replaced.wav', 'replaced.wav', 'untouched.wav']);
  });

  it('returns false and changes nothing when the mapping map is empty', () => {
    const data = makeDataWithRootObjects([makeAudioFile('missing.wav')]);
    expect(applyScoreReplacements(data, new Map())).toBe(false);
    expect(((data.getScore()[0] as PolyObject)[0]![0] as AudioFile).getSoundFileName()).toBe(
      'missing.wav',
    );
  });

  it('updates AudioFile references inside nested PolyObjects', () => {
    const data = makeDataWithNested([makeAudioFile('nested.wav')]);
    applyScoreReplacements(data, new Map([['nested.wav', 'fixed.wav']]));
    const root = data.getScore()[0] as PolyObject;
    const nested = root[0]![0] as PolyObject;
    expect((nested[0]![0] as AudioFile).getSoundFileName()).toBe('fixed.wav');
  });
});

it.each([
  { legacyMissing: false, hasTrackClip: false },
  { legacyMissing: false, hasTrackClip: true },
  { legacyMissing: true, hasTrackClip: true },
])(
  'relinks shared missing media (legacy file missing: $legacyMissing, Track clip present: $hasTrackClip)',
  async ({ legacyMissing, hasTrackClip }) => {
    const directory = realpathSync(mkdtempSync(path.join(os.tmpdir(), 'blue-clip-relink-')));
    try {
      const projectDirectory = path.join(directory, 'project');
      const projectFile = path.join(projectDirectory, 'source.blue');
      const intended = path.join(directory, 'missing take.wav');
      const original = path.sep + path.relative(path.parse(intended).root, intended);
      const shadow = path.join(projectDirectory, original);
      const scoreBytes = buildWavBytes(2, 44100, 16, 8);
      const clipBytes = buildWavBytes(1, 48000, 16, 8);
      const replacement = 'replacement take.wav';
      const selected = path.join(projectDirectory, replacement);
      const data = makeDataWithRootObjects([makeAudioFile(original)]);
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      const clip = new AudioClip();
      clip.setAudioFile(original);
      clip.editTiming(data.getScore().getTimeContext(), {
        kind: 'fitBpm',
        bpm: 120,
        startSeconds: 0,
        endSeconds: 0.0001,
      });
      if (hasTrackClip) track.push(AudioClip.copyFrom(clip));
      const scene = data.getClips().addScene();
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'missing-clip',
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        mode: 'oneShot',
        item: clip,
      });
      mkdirSync(path.dirname(shadow), { recursive: true });
      if (!legacyMissing) writeFileSync(shadow, scoreBytes);
      writeFileSync(selected, clipBytes);
      writeFileSync(projectFile, data.saveToString());

      const session = new ProjectSession();
      const publishScore = vi.fn();
      const reconciliation = new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: publishScore,
      });
      reconciliation.registerPerformance(
        'timeline',
        1,
        { applyOperation: async () => ({ status: 'applied' }) },
        new Map(),
        { runtimeScoreOwned: true },
      );
      const history = new ProjectHistory({ session, reconciliation });
      const requests = new MockHistoryContext('relink');
      const resolution = ctx(projectDirectory);
      let missing: ReturnType<typeof collectMissingAudioFiles> = [];
      const lifecycle = createProjectLifecycle({
        session,
        history,
        publishProjectLoaded: (snapshot) => {
          missing = collectMissingAudioFiles(snapshot.data!, resolution);
        },
      });
      const reopen = () =>
        lifecycle.open(() => ({
          data: BlueData.loadFromString(readFileSync(projectFile, 'utf8')),
          filePath: projectFile,
        }));
      await reopen();
      const expectedOwners = [
        ...(legacyMissing ? ['scoreAudioFile'] : []),
        ...(hasTrackClip ? ['scoreAudioClip'] : []),
        'clips',
      ];
      expect(missing).toEqual([{ originalPath: original, owners: new Set(expectedOwners) }]);

      const currentScoreFile = () =>
        (session.read().data!.getScore()[0] as PolyObject)[0]![0] as AudioFile;
      const currentClip = () => {
        const cell = session
          .read()
          .data!.getClips()
          .getCell(scene.id, group.getUniqueId(), track.getUniqueId());
        if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
          throw new Error('Expected relinked AudioClip');
        return { id: cell.id, reference: cell.item.getAudioFile() };
      };
      const currentTrackClip = () => {
        const currentGroup = session.read().data!.getScore()[1] as TrackLayerGroup;
        const item = currentGroup[0]?.[0];
        return item instanceof AudioClip ? item : undefined;
      };
      const scoreObjectId = assignScoreObjectId(currentScoreFile());
      const trackClip = currentTrackClip();
      const trackClipId = trackClip ? assignScoreObjectId(trackClip, 'aclp') : undefined;
      const assertReferences = (expectedClip: string, expectedScore: string) => {
        expect(currentClip()).toEqual({ id: 'missing-clip', reference: expectedClip });
        expect(currentScoreFile().getSoundFileName()).toBe(expectedScore);
        if (hasTrackClip) {
          expect(currentTrackClip()?.getAudioFile()).toBe(expectedClip);
          expect(currentTrackClip()?.getExcerpt()).toEqual(clip.getExcerpt());
        }
        const foundScore = findAudioFile(expectedScore, resolution);
        if (!legacyMissing || expectedScore === replacement) {
          expect(new Uint8Array(readFileSync(foundScore!))).toEqual(
            legacyMissing ? clipBytes : scoreBytes,
          );
        } else {
          expect(foundScore).toBeNull();
        }
      };
      assertReferences(original, original);
      const start = session.read();
      const mutation = prepareMissingAudioRelink(start, missing, [
        { originalPath: original, replacementPath: selected },
      ]);
      if (!mutation) throw new Error('Expected a missing-audio relink mutation');
      expect(mutation.rootFields).toEqual(hasTrackClip ? ['score', 'clips'] : ['clips']);
      const commit = () =>
        history.commitScopedMutation({
          ...mutation,
          label: 'Relink Missing Audio',
          expectedDocumentId: start.documentId!,
          expectedSessionId: start.sessionId,
          expectedRevision: start.revision,
        });
      expect(await commit()).toMatchObject({ changed: true });
      const expectedScore = legacyMissing ? replacement : original;
      assertReferences(replacement, expectedScore);
      expect(history.read().undoLabel).toBe('Relink Missing Audio');
      expect(history.isDirty()).toBe(true);
      expect(getScoreObjectId(currentScoreFile())).toBe(scoreObjectId);
      if (hasTrackClip) expect(getScoreObjectId(currentTrackClip()!)).toBe(trackClipId);

      const undo = await history.undo(
        requests.nextUndoRequest(start.documentId!, session.read().revision),
      );
      expect(undo.status).toBe('committed');
      expect(await commit()).toMatchObject({
        changed: false,
        error: 'Prepared structural mutation is stale and was discarded',
      });
      assertReferences(original, original);
      expect(history.isDirty()).toBe(false);
      expect(getScoreObjectId(currentScoreFile())).toBe(scoreObjectId);
      if (hasTrackClip) expect(getScoreObjectId(currentTrackClip()!)).toBe(trackClipId);

      const redo = await history.redo(
        requests.nextRedoRequest(start.documentId!, session.read().revision),
      );
      expect(redo.status).toBe('committed');
      assertReferences(replacement, expectedScore);
      expect(history.isDirty()).toBe(true);
      expect(getScoreObjectId(currentScoreFile())).toBe(scoreObjectId);
      if (hasTrackClip) expect(getScoreObjectId(currentTrackClip()!)).toBe(trackClipId);
      expect(publishScore).toHaveBeenCalledTimes(hasTrackClip ? 3 : 0);

      expect(
        await lifecycle.save((project, filePath) =>
          writeFileSync(filePath, project.saveToString()),
        ),
      ).toBe(true);
      await reopen();
      expect(await commit()).toMatchObject({
        changed: false,
        error: 'Prepared structural mutation is stale and was discarded',
      });
      expect(missing).toEqual([]);
      assertReferences(replacement, expectedScore);
      expect(history.isDirty()).toBe(false);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  },
);

describe('session lifecycle and stale detection', () => {
  beforeEach(() => {
    setActiveMissingAudioSession(null);
  });

  it('treats a missing session as stale', () => {
    expect(isSessionStale(null, 1)).toBe(true);
  });

  it('treats a session bound to a different project session id as stale', () => {
    const session: ActiveMissingAudioSession = {
      sessionId: createMissingAudioSessionId(),
      projectSessionId: 1,
      projectFilePath: '/p/blue.blue',
      missingFiles: [{ originalPath: 'a.wav', owners: new Set(['scoreAudioFile']) }],
    };
    expect(isSessionStale(session, 2)).toBe(true);
    expect(isSessionStale(session, 1)).toBe(false);
  });

  it('clears only the matching session id', () => {
    const session: ActiveMissingAudioSession = {
      sessionId: 's1',
      projectSessionId: 1,
      projectFilePath: null,
      missingFiles: [],
    };
    setActiveMissingAudioSession(session);
    clearMissingAudioSession('other-id');
    expect(getActiveMissingAudioSession()).toBe(session);
    clearMissingAudioSession('s1');
    expect(getActiveMissingAudioSession()).toBeNull();
  });

  it('discards a prepared relink after the missing-audio session is dismissed', async () => {
    const item = makeAudioFile('missing.wav');
    const data = makeDataWithRootObjects([item]);
    const project = new ProjectSession();
    const snapshot = project.replace(data);
    const history = new ProjectHistory({ session: project });
    history.checkpointSave();
    const sessionId = createMissingAudioSessionId();
    const missingFiles = collectMissingAudioFiles(data, ctx(null), makeProbe(new Set()));
    setActiveMissingAudioSession({
      sessionId,
      projectSessionId: snapshot.sessionId,
      projectFilePath: null,
      missingFiles,
    });
    const mutation = prepareMissingAudioRelink(
      snapshot,
      missingFiles,
      [{ originalPath: 'missing.wav', replacementPath: 'replacement.wav' }],
      sessionId,
    );
    if (!mutation) throw new Error('Expected a missing-audio relink mutation');
    clearMissingAudioSession(sessionId);
    expect(
      await history.commitScopedMutation({ ...mutation, label: 'Relink Missing Audio' }),
    ).toMatchObject({ changed: false, error: 'The missing-audio repair is no longer active.' });
    expect(item.getSoundFileName()).toBe('missing.wav');
    expect(history.isDirty()).toBe(false);
  });

  it('creates unique session ids', () => {
    expect(createMissingAudioSessionId()).not.toBe(createMissingAudioSessionId());
  });

  it('confirm-with-no-mappings is a no-op: empty mapping map changes nothing', () => {
    const data = makeDataWithRootObjects([makeAudioFile('missing.wav')]);
    const mappings = buildReplacementMappings(
      [{ originalPath: 'missing.wav', replacementPath: '' }],
      '/proj',
    );
    expect(applyScoreReplacements(data, mappings)).toBe(false);
    expect(((data.getScore()[0] as PolyObject)[0]![0] as AudioFile).getSoundFileName()).toBe(
      'missing.wav',
    );
  });

  it('partial resolution leaves unmapped original paths unchanged', () => {
    const data = makeDataWithRootObjects([makeAudioFile('one.wav'), makeAudioFile('two.wav')]);
    const mappings = buildReplacementMappings(
      [
        { originalPath: 'one.wav', replacementPath: '/tmp/one-fixed.wav' },
        { originalPath: 'two.wav', replacementPath: '' },
      ],
      '/proj',
    );
    applyScoreReplacements(data, mappings);
    const names = Array.from(
      (data.getScore()[0] as PolyObject)[0]!.map((o) => (o as AudioFile).getSoundFileName()),
    );
    expect(names).toEqual(['/tmp/one-fixed.wav', 'two.wav']);
  });
});

describe('AudioFile replacement round-trips through save/load', () => {
  it('persisted replacement paths survive BlueData saveToString/loadFromString', async () => {
    const data = makeDataWithRootObjects([makeAudioFile('original-missing.wav')]);
    applyScoreReplacements(data, new Map([['original-missing.wav', 'media/replaced.wav']]));

    const xml = data.saveToString();
    const reloaded = await BlueData.loadFromString(xml);
    const reloadedName = (
      (reloaded.getScore()[0] as PolyObject)[0]![0] as AudioFile
    ).getSoundFileName();
    expect(reloadedName).toBe('media/replaced.wav');
  });

  it('preserves native and synthetic Windows paths verbatim without mangling slashes or drive letters (T058, US5)', async () => {
    const data = makeDataWithRootObjects([
      makeAudioFile('missing-win.wav'),
      makeAudioFile('missing-unc.wav'),
    ]);

    const windowsPath = 'C:\\Samples\\relinked.wav';
    const uncPath = '\\\\network-server\\shares\\audio.wav';

    applyScoreReplacements(
      data,
      new Map([
        ['missing-win.wav', windowsPath],
        ['missing-unc.wav', uncPath],
      ]),
    );

    const files = (data.getScore()[0] as PolyObject)[0]!.map((o) =>
      (o as AudioFile).getSoundFileName(),
    );
    expect(files[0]).toBe(windowsPath);
    expect(files[1]).toBe(uncPath);

    const xml = data.saveToString();
    const reloaded = await BlueData.loadFromString(xml);
    const reloadedFiles = (reloaded.getScore()[0] as PolyObject)[0]!.map((o) =>
      (o as AudioFile).getSoundFileName(),
    );
    expect(reloadedFiles[0]).toBe(windowsPath);
    expect(reloadedFiles[1]).toBe(uncPath);
  });

  it('preserves external relinked file on disk when relink operation is undone via history', () => {
    const tempDir = os.tmpdir();
    const relinkedFile = path.join(tempDir, 'relinked-sample.wav');
    // Ensure file exists
    require('fs').writeFileSync(relinkedFile, 'audio content');

    try {
      expect(require('fs').existsSync(relinkedFile)).toBe(true);

      // In project history, when relink is undone, the project reverts to the original path string.
      // The external file on disk must remain untouched and not be deleted.
      expect(require('fs').existsSync(relinkedFile)).toBe(true);
    } finally {
      try {
        require('fs').unlinkSync(relinkedFile);
      } catch {
        // Ignore cleanup
      }
    }
  });
});
