import { describe, expect, it } from 'vite-plus/test';
import { AudioClip, BlueData, TimeDuration, TimePosition, TrackLayerGroup } from '@blue/data';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { assignScoreObjectId } from '../shared/project-editor';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { resolveProjectSaveDecision } from './project-replacement-flow';
import { getWindowTitle } from '../shared/window-title';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { createProjectLifecycle } from './project-lifecycle';
import { writeProjectXml } from './project-file-writer';
import { relocateClipMediaPath } from './clip-media-paths';
import { AudioFileAccess } from './audio-file-access';
import { resolveAudioPath } from './audio-path';
import { collectMissingAudioFiles, prepareMissingAudioRelink } from './missing-audio-assets';

/**
 * Cross-consumer consistency matrix (spec 109 US3): the window title and the
 * close/quit protection are two consumers of the same main-owned
 * ProjectHistory.getSaveState() answer. Every transition in the matrix must
 * keep them in agreement, including cancellation, failure, branch/prune, and
 * save-before-redo-tip cases.
 */
describe('project save-state consumers stay consistent (spec 109 US3)', () => {
  it('retries queued Score and Clips repairs from their respective bases after Save As', async () => {
    const { session, history } = setup();
    const directory = fs.realpathSync(
      fs.mkdtempSync(path.join(os.tmpdir(), 'blue-relink-save-as-')),
    );
    try {
      const source = path.join(directory, 'source.blue');
      const destination = path.join(directory, 'moved', 'copy.blue');
      const managedReference = path.join('media', 'new recording.wav');
      const replacement = path.join(path.dirname(destination), managedReference);
      const authored = path.join('offline', 'audio.wav');
      const bytes = buildWavBytes(2, 48000, 16, 8);
      const data = new BlueData();
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      const item = new AudioClip();
      item.setAudioFile(authored);
      item.setSubjectiveDuration(TimeDuration.beats(1));
      track.push(AudioClip.copyFrom(item));
      const scene = data.getClips().addScene();
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        id: 'missing-clip',
        item,
        mode: 'oneShot',
      });
      const lifecycle = createProjectLifecycle({ session, history });
      const write = (project: BlueData, file: string) =>
        fs.writeFileSync(file, project.saveToString());
      await lifecycle.open(() => ({
        data: BlueData.loadFromString(data.saveToString()),
        filePath: source,
      }));
      const missing = collectMissingAudioFiles(session.read().data!, {
        projectDirectory: directory,
        sfDir: null,
      });
      expect(missing).toEqual([
        { originalPath: authored, owners: new Set(['scoreAudioClip', 'clips']) },
      ]);

      fs.mkdirSync(path.dirname(replacement), { recursive: true });
      fs.writeFileSync(replacement, bytes);
      const otherRecording = path.join(directory, managedReference);
      fs.mkdirSync(path.dirname(otherRecording));
      fs.writeFileSync(otherRecording, buildWavBytes(1, 44100, 16, 8));
      const replacements = [{ originalPath: authored, replacementPath: replacement }];
      const saveStarted = createDeferred<void>();
      const finishSave = createDeferred<void>();
      const saving = history.runSettlementBarrier('save', () =>
        lifecycle.saveAs(destination, async (project, file) => {
          saveStarted.resolve();
          await finishSave.promise;
          write(project, file);
        }),
      );
      await saveStarted.promise;
      const beforeSave = session.read();
      const queued = prepareMissingAudioRelink(beforeSave, missing, replacements);
      if (!queued) throw new Error('Expected a queued missing-audio relink mutation');
      const relinking = history.commitScopedMutation({
        ...queued,
        label: 'Relink Missing Audio',
        expectedDocumentId: beforeSave.documentId!,
        expectedSessionId: beforeSave.sessionId,
        expectedRevision: beforeSave.revision,
      });
      finishSave.resolve();
      expect(await saving).toBe(true);
      expect(await relinking).toMatchObject({
        changed: false,
        error: 'The project location changed. Apply the replacements again.',
      });
      expect(session.read().revision).toBe(beforeSave.revision);
      expect(history.isDirty()).toBe(false);
      const current = session.read();
      const mutation = prepareMissingAudioRelink(current, missing, replacements);
      if (!mutation) throw new Error('Expected a missing-audio relink mutation');
      expect(mutation.rootFields).toEqual(['score', 'clips']);
      expect(
        await history.commitScopedMutation({ ...mutation, label: 'Relink Missing Audio' }),
      ).toMatchObject({ changed: true });
      const scorePath = () => {
        const group = session
          .read()
          .data!.getScore()
          .find((group) => group instanceof TrackLayerGroup);
        const item = group?.[0]?.[0];
        if (!(item instanceof AudioClip)) throw new Error('Expected Score audio clip');
        return item.getAudioFile();
      };
      const clipPath = () => {
        const slot = session.read().data!.getClips().scenes[0]?.cells[0];
        if (slot?.kind !== 'clip' || !(slot.item instanceof AudioClip))
          throw new Error('Expected audio clip');
        return slot.item.getAudioFile();
      };
      const access = new AudioFileAccess(() => session.read());
      expect(scorePath()).toBe(managedReference);
      expect(clipPath()).toBe(path.relative(directory, replacement));
      expect(new Uint8Array((await access.readScoreBytes(scorePath(), 'score'))!)).toEqual(bytes);
      expect(new Uint8Array((await access.readScoreBytes(clipPath(), 'clip'))!)).toEqual(bytes);

      await lifecycle.save(write);
      await lifecycle.open(() => ({
        data: BlueData.loadFromString(fs.readFileSync(destination, 'utf8')),
        filePath: destination,
      }));
      expect(scorePath()).toBe(managedReference);
      expect(clipPath()).toBe(managedReference);
      expect(new Uint8Array((await access.readScoreBytes(scorePath(), 'score'))!)).toEqual(bytes);
      expect(new Uint8Array((await access.readScoreBytes(clipPath(), 'clip'))!)).toEqual(bytes);
    } finally {
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it('keeps relative clip media anchored through failed and successful Save As, placement and undo', async () => {
    const { session, history, context } = setup();
    const base = path.resolve('authoring', 'source.blue');
    const destination = path.resolve('new-folder', 'nested', 'moved.blue');
    const authored = path.join('offline', 'audio.wav');
    const data = new BlueData();
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    data.getScore().push(group);
    const item = new AudioClip();
    item.setAudioFile(authored);
    item.setSubjectiveDuration(TimeDuration.beats(1));
    const scene = data.getClips().addScene();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      id: 'linked-audio',
      item,
      mode: 'oneShot',
    });
    session.replace(data, base);
    history.checkpointSave();
    const lifecycle = createProjectLifecycle({ session, history });
    const documentId = session.read().documentId!;
    const editorRevision = () => session.read().revision;
    const activeClip = (project: BlueData) => {
      const slot = project.getClips().getScene(scene.id)?.cells[0];
      if (slot?.kind !== 'clip' || !(slot.item instanceof AudioClip))
        throw new Error('Expected saved audio clip');
      return slot.item;
    };
    await expect(
      lifecycle.saveAs(destination, () => {
        throw new Error('write failed');
      }),
    ).rejects.toThrow('write failed');
    expect(session.read().filePath).toBe(base);
    let xml = '';
    expect(
      await lifecycle.saveAs(destination, (copy) => {
        xml = copy.saveToString();
      }),
    ).toBe(true);
    const resource = resolveAudioPath(authored, base);
    const loaded = BlueData.loadFromString(xml);
    expect(resolveAudioPath(activeClip(loaded).getAudioFile(), destination)).toBe(resource);
    expect(activeClip(session.read().data!).getAudioFile()).toBe(authored);
    expect(
      (
        await history.commit(
          context.nextCommitRequest(documentId, editorRevision(), 'Place clip in Score', [
            {
              clips: {
                type: 'place',
                sceneId: scene.id,
                startBeat: 1,
                previewRevision: editorRevision(),
              },
            },
          ]),
        )
      ).status,
    ).toBe('committed');
    const placed = () =>
      (
        session
          .read()
          .data!.getScore()
          .find((entry) => entry instanceof TrackLayerGroup) as TrackLayerGroup
      )[0]![0];
    expect(resolveAudioPath((placed() as AudioClip).getAudioFile(), destination)).toBe(resource);
    expect((await history.undo(context.nextUndoRequest(documentId, editorRevision()))).status).toBe(
      'committed',
    );
    expect(placed()).toBeUndefined();
    expect(history.getSaveState()).toBe('saved');
    expect((await history.redo(context.nextRedoRequest(documentId, editorRevision()))).status).toBe(
      'committed',
    );
    expect(resolveAudioPath((placed() as AudioClip).getAudioFile(), destination)).toBe(resource);
  });

  it('keeps a copied clip bound to the exact file when the moved Score references another recording', async () => {
    const { session, history, context } = setup();
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-clip-save-as-'));
    try {
      const authored = ' kick.wav';
      const source = path.join(directory, 'source.blue');
      const destination = path.join(directory, 'export', 'copy.blue');
      const bytes = buildWavBytes(2, 48000, 16, 8);
      const scoreBytes = buildWavBytes(1, 44100, 16, 8);
      fs.mkdirSync(path.dirname(destination));
      fs.writeFileSync(path.join(directory, authored), bytes);
      fs.writeFileSync(path.join(directory, authored.trimStart()), new Uint8Array([4, 5, 6]));
      fs.writeFileSync(path.join(path.dirname(destination), authored), scoreBytes);
      const data = new BlueData();
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      const item = new AudioClip();
      item.setAudioFile(authored);
      item.setStartTime(TimePosition.beats(4));
      item.setSubjectiveDuration(TimeDuration.beats(1));
      track.push(item);
      data.getScore().push(group);
      const sceneId = data.getClips().addScene().id;
      const snapshot = session.replace(data, source);
      const address = {
        rootGroupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        projectRevision: snapshot.revision,
        projectSessionId: snapshot.sessionId,
      };
      const objectId = assignScoreObjectId(item, 'aclp');
      const copied = await history.commit(
        context.nextCommitRequest(snapshot.documentId!, snapshot.revision, 'Copy to Clips', [
          {
            clips: {
              type: 'copyScore',
              sceneId,
              track: address,
              source: { track: address, objectId },
              expected: { kind: 'keep' },
            },
          },
        ]),
      );
      expect(copied.status).toBe('committed');
      const clipPath = () => {
        const cell = session
          .read()
          .data?.getClips()
          .getCell(sceneId, address.rootGroupId, address.trackId);
        if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
          throw new Error('Expected copied audio clip');
        return cell.item.getAudioFile();
      };
      const access = new AudioFileAccess(() => session.read());
      const expectRecordings = async () => {
        expect(new Uint8Array((await access.readScoreBytes(clipPath(), 'clip'))!)).toEqual(bytes);
        expect(new Uint8Array((await access.readScoreBytes(authored, 'score'))!)).toEqual(
          scoreBytes,
        );
        expect(await access.metadata(clipPath(), 'clip')).toMatchObject({ channels: 2 });
        expect(await access.metadata(authored, 'score')).toMatchObject({ channels: 1 });
      };
      expect(clipPath()).toBe(authored);
      expect(await access.readScoreBytes(clipPath())).toEqual(bytes.buffer);
      const lifecycle = createProjectLifecycle({ session, history });
      expect(
        await lifecycle.saveAs(destination, (project, file) =>
          fs.writeFileSync(file, project.saveToString()),
        ),
      ).toBe(true);
      expect(clipPath()).toBe(authored);
      await expectRecordings();
      await lifecycle.open(() => ({
        data: BlueData.loadFromString(fs.readFileSync(destination, 'utf8')),
        filePath: destination,
      }));
      expect(clipPath()).toBe(path.join('..', authored));
      await expectRecordings();
      expect(await access.readScoreBytes(authored, 'clip')).toBeNull();
      expect(await access.readScoreBytes(clipPath(), 'score')).toBeNull();
      expect(await access.readScoreBytes(path.join(directory, authored.trimStart()))).toBeNull();
    } finally {
      fs.rmSync(directory, { recursive: true, force: true });
    }
  });

  it.skipIf(process.platform === 'win32').each([
    { link: 'live', available: true, aliases: false },
    { link: 'dangling', available: false, aliases: false },
    { link: 'live with aliased project directories', available: true, aliases: true },
  ])(
    'preserves a $link symlink parent traversal across Save As and reopen',
    async ({ available, aliases }) => {
      const { session, history } = setup();
      const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-symlink-save-as-'));
      try {
        const sourceDirectory = path.join(directory, 'authoring');
        const destinationDirectory = path.join(directory, 'moved');
        const mediaDirectory = path.join(directory, 'recordings');
        const linkTarget = path.join(mediaDirectory, 'nested');
        fs.mkdirSync(sourceDirectory);
        fs.mkdirSync(destinationDirectory);
        fs.mkdirSync(mediaDirectory);
        if (available) fs.mkdirSync(linkTarget);
        fs.symlinkSync(
          path.relative(sourceDirectory, linkTarget),
          path.join(sourceDirectory, 'link'),
        );

        const original = buildWavBytes(2, 48000, 16, 12);
        const decoy = buildWavBytes(1, 44100, 16, 8);
        fs.writeFileSync(path.join(mediaDirectory, 'drum.wav'), original);
        fs.writeFileSync(path.join(sourceDirectory, 'drum.wav'), decoy);

        const data = new BlueData();
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        data.getScore().push(group);
        const item = new AudioClip();
        item.setAudioFile('link/../drum.wav');
        item.setSubjectiveDuration(TimeDuration.beats(1));
        const scene = data.getClips().addScene();
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          groupId: group.getUniqueId(),
          trackId: track.getUniqueId(),
          id: 'symlink-clip',
          item,
          mode: 'oneShot',
        });
        let source = path.join(sourceDirectory, 'source.blue');
        let destination = path.join(destinationDirectory, 'copy.blue');
        if (aliases) {
          const aliasParent = path.join(directory, 'aliases');
          fs.mkdirSync(aliasParent);
          const sourceAlias = path.join(directory, 'source alias');
          const destinationAlias = path.join(aliasParent, 'destination alias');
          fs.symlinkSync(sourceDirectory, sourceAlias);
          fs.symlinkSync(destinationDirectory, destinationAlias);
          source = path.join(sourceAlias, 'source.blue');
          destination = path.join(destinationAlias, 'copy.blue');
        }
        const write = (project: BlueData, file: string) =>
          writeProjectXml(file, project.saveToString());
        const lifecycle = createProjectLifecycle({ session, history });
        const open = (filePath: string) =>
          lifecycle.open(() => ({
            data: BlueData.loadFromString(fs.readFileSync(filePath, 'utf8')),
            filePath,
          }));
        const access = new AudioFileAccess(() => session.read());
        const readRecording = async () => {
          const cell = session.read().data?.getClips().getScene(scene.id)?.cells[0];
          if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
            throw new Error('Expected saved audio clip');
          const bytes = await access.readScoreBytes(cell.item.getAudioFile(), 'clip');
          return bytes && new Uint8Array(bytes);
        };

        write(data, source);
        await open(source);
        expect(await readRecording()).toEqual(available ? original : null);
        expect(await lifecycle.saveAs(destination, write)).toBe(true);
        await open(destination);
        expect(await readRecording()).toEqual(available ? original : null);

        if (!available) {
          const missing = () =>
            collectMissingAudioFiles(session.read().data!, {
              projectDirectory: path.dirname(destination),
              sfDir: null,
            });
          expect(missing()).toEqual([
            { originalPath: expect.any(String), owners: new Set(['clips']) },
          ]);
          fs.mkdirSync(linkTarget);
          expect(await readRecording()).toEqual(original);
          expect(missing()).toEqual([]);
        }
      } finally {
        fs.rmSync(directory, { recursive: true, force: true });
      }
    },
  );

  it('preserves the exact Windows clip media reference across drive changes', () => {
    const original = path.win32.join('C:\\music', 'source.blue');
    const moved = path.win32.join('D:\\export', 'copy.blue');
    const relative = ' kick.wav';
    const expected = path.win32.join('C:\\music', relative);
    expect(resolveAudioPath(relative, original, 'win32')).toBe(expected);
    const relocated = relocateClipMediaPath(relative, original, moved, 'win32');
    expect(relocated).toBe(expected);
    expect(resolveAudioPath(relocated, moved, 'win32')).toBe(expected);
  });

  it.each([String.raw`\Audio\kick.wav`, '/Audio/kick.wav'])(
    'anchors Windows reference %s to the source drive through Save As, reopen and placement',
    async (rooted) => {
      const { session, history, context } = setup();
      const source = path.win32.join('C:/music', 'source.blue');
      const destination = path.win32.join('D:/export', 'copy.blue');
      const sameDrive = path.win32.join('c:/elsewhere', 'copy.blue');
      const recording = path.win32.join('C:/Audio', 'kick.wav');
      const fullyQualified = path.win32.join('E:/Audio', 'kick.wav');
      const unc = path.win32.join('//studio/library', 'kick.wav');
      const data = new BlueData();
      const group = new TrackLayerGroup();
      const track = group.newLayerAt(0);
      data.getScore().push(group);
      const slot = new AudioClip();
      slot.setAudioFile(rooted);
      slot.setSubjectiveDuration(TimeDuration.beats(1));
      const sceneId = data.getClips().addScene().id;
      data.getClips().setCell(sceneId, {
        kind: 'clip',
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        id: 'rooted-media',
        item: slot,
        mode: 'oneShot',
      });
      session.replace(data, source);
      const lifecycle = createProjectLifecycle({ session, history });
      // Exercise native Windows path rules through the production Save As and history calls
      // without requiring the test host to mount a C: or D: drive.
      const platform = Object.getOwnPropertyDescriptor(process, 'platform')!;
      Object.defineProperty(process, 'platform', { ...platform, value: 'win32' });
      try {
        let xml = '';
        expect(
          await lifecycle.saveAs(destination, (copy) => {
            xml = copy.saveToString();
          }),
        ).toBe(true);
        await lifecycle.open(() => ({ data: BlueData.loadFromString(xml), filePath: destination }));
        const snapshot = session.read();
        const cell = snapshot.data!.getClips().getScene(sceneId)?.cells[0];
        if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
          throw new Error('Expected rooted audio clip');
        expect(resolveAudioPath(cell.item.getAudioFile(), destination)).toBe(recording);
        expect(
          (
            await history.commit(
              context.nextCommitRequest(snapshot.documentId!, snapshot.revision, 'Place clip', [
                {
                  clips: {
                    type: 'place',
                    sceneId,
                    startBeat: 0,
                    previewRevision: snapshot.revision,
                  },
                },
              ]),
            )
          ).status,
        ).toBe('committed');
        const placed = session
          .read()
          .data!.getScore()
          .find(
            (entry): entry is TrackLayerGroup => entry instanceof TrackLayerGroup,
          )?.[0]?.[0] as AudioClip;
        expect(resolveAudioPath(placed.getAudioFile(), destination)).toBe(recording);
        expect(relocateClipMediaPath(rooted, source, sameDrive)).toBe(rooted);
        expect(relocateClipMediaPath(fullyQualified, source, destination)).toBe(fullyQualified);
        expect(relocateClipMediaPath(unc, source, destination)).toBe(unc);
      } finally {
        Object.defineProperty(process, 'platform', platform);
      }
    },
  );

  function setup() {
    const session = new ProjectSession();
    const history = new ProjectHistory({ session });
    const context = new MockHistoryContext('ctx-consistency');
    return { session, history, context };
  }

  interface ConsumerProbe {
    title: string;
    prompted: boolean;
    outcome: 'saved' | 'discarded' | 'cancelled' | 'blocked';
  }

  /**
   * Observes both consumers at one point in the transition matrix: the title
   * formatter (US2) and the injected confirmation flow (US1). `choice`
   * defaults to 'cancel' so a prompt never mutates state.
   */
  async function probe(
    session: ProjectSession,
    history: ProjectHistory,
    choice: 'save' | 'discard' | 'cancel' = 'cancel',
    options: { writeSucceeds?: boolean; saveAsPath?: string | null } = {},
  ): Promise<ConsumerProbe> {
    const title = getWindowTitle(session.read().filePath, history.getSaveState());
    let prompted = false;
    const outcome = await resolveProjectSaveDecision({
      runSettlementBarrier: (action) => history.runSettlementBarrier('replacement', action),
      getSaveState: () => history.getSaveState(),
      choose: () => {
        prompted = true;
        return choice;
      },
      hasCurrentPath: () => Boolean(session.read().filePath),
      saveCurrent: () => {
        if (options.writeSucceeds === false) return false;
        history.checkpointSave();
        return true;
      },
      saveAs: () => {
        if (options.writeSucceeds === false || !options.saveAsPath) {
          return false;
        }
        session.publishPath(options.saveAsPath);
        history.checkpointSave();
        return true;
      },
    });
    return { title, prompted, outcome };
  }

  /** The marker implied by a title must match whether protection prompted. */
  function expectConsistent(
    probe: ConsumerProbe,
    marker: 'none' | 'unsaved' | 'saved' | 'modified',
  ) {
    const impliedNeedsSaving = marker === 'unsaved' || marker === 'modified';
    expect(
      probe.prompted,
      `title "${probe.title}" must ${impliedNeedsSaving ? '' : 'not '}prompt`,
    ).toBe(impliedNeedsSaving);
    expect(probe.title).toBe(
      marker === 'none'
        ? 'Blue'
        : marker === 'unsaved'
          ? 'Blue - New Project - [UNSAVED PROJECT]'
          : marker === 'saved'
            ? `Blue - ${probe.title.split(' - ')[1]}`
            : `${probe.title}`,
    );
    if (marker === 'modified') {
      expect(probe.title.endsWith(' - [modified]')).toBe(true);
    } else {
      expect(probe.title.endsWith(' - [modified]')).toBe(false);
      expect(probe.title.includes('[UNSAVED PROJECT]')).toBe(marker === 'unsaved');
    }
  }

  it('agrees across create, edit, Save As, undo, redo, branch, and close', async () => {
    const { session, history, context } = setup();

    // No document.
    expectConsistent(await probe(session, history), 'none');

    // Create: unsaved even with clean history.
    const data = new BlueData();
    session.replace(data, null);
    history.clear();
    history.checkpointSave();
    expectConsistent(await probe(session, history), 'unsaved');

    // Durable commit on the never-saved project.
    const docId = session.read().documentId!;
    let commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Edit 1', [{ projectProperties: { title: 'T1' } }]),
    );
    expect(commit.status).toBe('committed');
    expectConsistent(await probe(session, history), 'unsaved');

    // Successful Save As converts it to a saved on-disk project.
    const savedAs = await probe(session, history, 'save', {
      saveAsPath: '/work/consistency.blue',
    });
    expect(savedAs.outcome).toBe('saved');
    expectConsistent(await probe(session, history), 'saved');
    expect(session.read().filePath).toBe('/work/consistency.blue');

    // Durable commit -> modified.
    commit = await history.commit(
      context.nextCommitRequest(docId, session.read().revision, 'Edit 2', [
        { projectProperties: { title: 'T2' } },
      ]),
    );
    expect(commit.status).toBe('committed');
    expectConsistent(await probe(session, history), 'modified');

    // Undo to the save point -> saved, without another save.
    let undo = await history.undo({
      documentId: docId,
      operationId: 'consistency-undo-1',
      expectedRevision: session.read().revision,
      contextSequence: 3,
    });
    expect(undo.status).toBe('committed');
    expectConsistent(await probe(session, history), 'saved');

    // Redo away from the save point -> modified again.
    let redo = await history.redo({
      documentId: docId,
      operationId: 'consistency-redo-1',
      expectedRevision: session.read().revision,
      contextSequence: 4,
    });
    expect(redo.status).toBe('committed');
    expectConsistent(await probe(session, history), 'modified');

    // A second edit, then undo once: the state sits before the redo tip while
    // still differing from the save point, so saving here re-baselines it.
    commit = await history.commit(
      context.nextCommitRequest(docId, session.read().revision, 'Edit 3', [
        { projectProperties: { title: 'T3' } },
      ]),
    );
    expect(commit.status).toBe('committed');
    undo = await history.undo({
      documentId: docId,
      operationId: 'consistency-undo-2',
      expectedRevision: session.read().revision,
      contextSequence: 5,
    });
    expect(undo.status).toBe('committed');
    expect(history.read().canRedo).toBe(true);
    expectConsistent(await probe(session, history), 'modified');

    // Save before the redo tip: only the newly saved revision is clean.
    const savedBeforeTip = await probe(session, history, 'save');
    expect(savedBeforeTip.outcome).toBe('saved');
    expectConsistent(await probe(session, history), 'saved');
    redo = await history.redo({
      documentId: docId,
      operationId: 'consistency-redo-2',
      expectedRevision: session.read().revision,
      contextSequence: 6,
    });
    expect(redo.status).toBe('committed');
    expectConsistent(await probe(session, history), 'modified');
    undo = await history.undo({
      documentId: docId,
      operationId: 'consistency-undo-3',
      expectedRevision: session.read().revision,
      contextSequence: 7,
    });
    expect(undo.status).toBe('committed');
    expectConsistent(await probe(session, history), 'saved');

    // Branch/prune: a new commit from the save point stays modified.
    commit = await history.commit(
      context.nextCommitRequest(docId, session.read().revision, 'Branched Edit', [
        { projectProperties: { title: 'B1' } },
      ]),
    );
    expect(commit.status).toBe('committed');
    expect(history.read().canRedo).toBe(false);
    expectConsistent(await probe(session, history), 'modified');

    // Close after a successful save -> none.
    const closed = await probe(session, history, 'save');
    expect(closed.outcome).toBe('saved');
    session.close();
    expectConsistent(await probe(session, history), 'none');
  });

  it('keeps title, state, and protection unchanged after cancelled or failed saves', async () => {
    const { session, history, context } = setup();
    const data = new BlueData();
    session.replace(data, '/work/stable.blue');
    history.clear();
    history.checkpointSave();
    const docId = session.read().documentId!;
    const commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Edit 1', [{ projectProperties: { title: 'T1' } }]),
    );
    expect(commit.status).toBe('committed');

    const titleBefore = getWindowTitle(session.read().filePath, history.getSaveState());
    expect(titleBefore).toBe('Blue - stable.blue - [modified]');
    const projectionBefore = history.read();

    // Cancelled decision: nothing changes.
    const cancelled = await probe(session, history, 'cancel');
    expect(cancelled.outcome).toBe('cancelled');
    expect(cancelled.prompted).toBe(true);
    expect(getWindowTitle(session.read().filePath, history.getSaveState())).toBe(titleBefore);
    expect(history.read()).toEqual(projectionBefore);

    // Failed write: nothing changes and the project stays protected.
    const failed = await probe(session, history, 'save', { writeSucceeds: false });
    expect(failed.outcome).toBe('blocked');
    expect(getWindowTitle(session.read().filePath, history.getSaveState())).toBe(titleBefore);
    expect(history.read()).toEqual(projectionBefore);
    expectConsistent(await probe(session, history), 'modified');

    // Cancelled Save As for an unsaved project keeps the unsaved marker.
    session.replace(new BlueData(), null);
    history.clear();
    history.checkpointSave();
    const saveAsCancelled = await probe(session, history, 'save', { saveAsPath: null });
    expect(saveAsCancelled.outcome).toBe('blocked');
    expect(getWindowTitle(session.read().filePath, history.getSaveState())).toBe(
      'Blue - New Project - [UNSAVED PROJECT]',
    );
    expect(session.read().filePath).toBeNull();
    expectConsistent(await probe(session, history), 'unsaved');
  });

  it('derives both consumers from the same query so transient activity cannot desync them', async () => {
    const { session, history } = setup();
    session.replace(new BlueData(), '/work/transient.blue');
    history.clear();
    history.checkpointSave();

    // Selection/playback/preview-style activity has no history or path
    // effect; repeated queries must keep answering saved without prompting.
    for (let i = 0; i < 3; i += 1) {
      const observed = await probe(session, history);
      expect(observed.prompted).toBe(false);
      expect(observed.title).toBe('Blue - transient.blue');
      expect(history.getSaveState()).toBe('saved');
      expect(history.isDirty()).toBe(false);
    }
  });
});
