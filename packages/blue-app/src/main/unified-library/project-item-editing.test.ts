import { forkProjectGraph } from '../project-history-graph';
import {
  BlueData,
  GenericInstrument,
  GenericScore,
  Instance,
  LiveObject,
  PolyObject,
  ScoreTrack,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
} from '@blue/data';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { describe, expect, it, vi } from 'vite-plus/test';
import { UnifiedLibraryProjectAdapter } from './project-adapter';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryService } from './service';
import { ProjectHistory, type ProjectHistoryDependencies } from '../project-history';
import { dormantClipsHint } from '../project-history-runtime-patches';
import { ProjectRuntimeReconciliation } from '../project-runtime-reconciliation';
import { ProjectSession } from '../project-session';
import { MockHistoryContext } from '../project-history-test-support';
import type {
  LibraryClipBinAddress,
  LibraryExactTransferTarget,
  LibraryInsertionMode,
  LibraryTransferSourceReference,
} from '../../shared/unified-library';
import { createProjectEditorSnapshot } from '../../shared/project-editor';
import {
  assignExplicitScoreObjectId,
  assignLayerGroupId,
  getScoreObjectId,
} from '../../shared/project-editor/identity';

function projectWithSharedUsage() {
  const data = new BlueData();
  const definition = new GenericScore();
  definition.setName('Shared');
  const libraryId = data.getSoundObjectLibrary().addObject(definition);
  const group = new PolyObject(true);
  group.newLayerAt(0);
  for (let i = 0; i < 2; i += 1) {
    const instance = new Instance();
    instance.setSoundObject(definition);
    instance.setLibraryId(libraryId);
    assignExplicitScoreObjectId(instance, `shared-instance-${i}`);
    group[0]!.push(instance);
  }
  data.getScore().push(group);
  const linkedInstance = (id = libraryId) => {
    const instance = new Instance();
    instance.setSoundObject(definition);
    instance.setLibraryId(id);
    return instance;
  };
  const libraryGroup = new PolyObject();
  libraryGroup.newLayerAt(0).push(linkedInstance('0'));
  const nestedLibraryId = data.getSoundObjectLibrary().addObject(libraryGroup);
  const liveGroup = new PolyObject();
  liveGroup.newLayerAt(0).push(linkedInstance());
  const bins = data.getLiveData().getLiveObjectBins();
  const direct = new LiveObject();
  direct.setSoundObject(linkedInstance());
  bins.setLiveObject(0, 0, direct);
  const nested = new LiveObject();
  nested.setSoundObject(liveGroup);
  bins.setLiveObject(0, 1, nested);
  let revision = 0;
  return {
    data,
    libraryId,
    nestedLibraryId,
    definition,
    adapter: new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 4,
      revision,
      commit: () => ++revision,
    })),
  };
}

function startLibraryHistory(
  data: BlueData,
  options: Omit<ProjectHistoryDependencies, 'session'> = {},
) {
  const session = new ProjectSession();
  session.replace(data, join(tmpdir(), 'library-history.blue'));
  const history = new ProjectHistory({ session, ...options });
  const context = new MockHistoryContext('ctx-library-history');
  const documentId = session.read().documentId!;
  const live = () => session.read().data!;
  const adapter = new UnifiedLibraryProjectAdapter((options) => {
    const current = session.read();
    if (!options) return { data: live(), sessionId: current.sessionId, revision: current.revision };
    const candidate = forkProjectGraph(live(), new Set(options.rootFields));
    return {
      data: candidate,
      sessionId: current.sessionId,
      revision: current.revision,
      commit: async (label, clipsOnly) => {
        const receipt = await history.commitPreparedStructuralMutation({
          label: label ?? 'Library Transfer',
          candidate,
          rootFields: options.rootFields,
          expectedDocumentId: documentId,
          expectedSessionId: current.sessionId,
          expectedRevision: current.revision,
          clipsOnly,
        });
        const error = receipt.oversizeProposal?.explanation ?? receipt.error;
        if (error) throw new Error(error);
        return receipt.revision;
      },
    };
  });
  return { session, history, context, documentId, live, adapter };
}

describe('project library item editing', () => {
  it.each([
    { destination: 'Track', transfer: 'drag', mode: 'sharedInstance' },
    { destination: 'nested SoundObject layer', transfer: 'clipboard', mode: 'independent' },
  ] as const)(
    'inserts a Library SoundObject into a $destination through $transfer with undo and redo',
    async ({ destination, transfer, mode }) => {
      const data = new BlueData();
      const definition = new GenericScore();
      definition.setName('Library Phrase');
      definition.setSubjectiveDuration(TimeDuration.beats(3));
      const libraryId = data.getSoundObjectLibrary().addObject(definition);
      const root = data.getScore()[0] as PolyObject;
      const nested = new PolyObject();
      nested.newLayerAt(0);
      root[0]!.push(nested);
      const tracks = new TrackLayerGroup();
      tracks.push(new ScoreTrack(), new ScoreTrack());
      data.getScore().push(tracks);
      const isTrack = destination === 'Track';
      const reconciliation = new ProjectRuntimeReconciliation();
      const reconcileCommit = vi.spyOn(reconciliation, 'reconcileCommit');
      const { session, history, context, documentId, live, adapter } = startLibraryHistory(data, {
        reconciliation,
      });
      const service = new UnifiedLibraryService(
        ':memory:',
        (path) => UnifiedLibraryRepositoryClient.openForTesting(path),
        adapter,
      );
      await service.start();
      try {
        const { sessionId, revision } = session.read();
        const snapshot = createProjectEditorSnapshot(data, null, sessionId);
        const rootSnapshot = snapshot.score!.layerGroups[0]!;
        const container = rootSnapshot.layers[0]!.items[0]!;
        const track = tracks[1]!;
        const target: LibraryExactTransferTarget = {
          kind: 'score',
          projectSessionId: sessionId,
          projectRevision: revision,
          timeContextRevision: String(revision),
          location: {
            rootGroupId: isTrack ? tracks.getUniqueId() : rootSnapshot.groupId,
            containerPath: isTrack
              ? []
              : [{ layerId: rootSnapshot.layers[0]!.layerId, objectIdentity: container.objectId }],
            layerId: isTrack ? track.getUniqueId() : `${assignLayerGroupId(nested)}-layer-0`,
            startTime: 5.5,
          },
        };
        const entry = adapter.list('soundObject')[0]!;
        const clipboard: LibraryTransferSourceReference = {
          kind: 'clipboard',
          source: { kind: 'library', key: entry.key, revision: entry.revision },
        };
        let source: LibraryTransferSourceReference = clipboard;
        if (transfer === 'drag') {
          const dragSessionId = 'score-library-drag';
          await expect(
            service.beginLibraryDrag({
              dragSessionId,
              key: entry.key,
              revision: entry.revision,
            }),
          ).resolves.toMatchObject({ ok: true });
          source = { kind: 'drag', dragSessionId };
        }

        history.markClean();
        const item = () => {
          const currentScore = live().getScore();
          return isTrack
            ? (currentScore[1] as TrackLayerGroup)[1]![0]
            : ((currentScore[0] as PolyObject)[0]![0] as PolyObject)[0]![0];
        };
        const preview = await service.previewLibraryTransfer({ source, target, mode });
        if (!preview.ok) throw new Error(preview.error.message);
        expect(preview.value.blockingReasons).toEqual([]);
        expect(preview.value).toMatchObject({ canApply: true, requestedMode: mode });
        expect(item()).toBeUndefined();
        expect(history.isDirty()).toBe(false);
        const competing = await service.previewLibraryTransfer({ source: clipboard, target, mode });
        if (!competing.ok) throw new Error(competing.error.message);
        expect(competing.value.canApply).toBe(true);

        const receipt = await service.applyLibraryTransfer(preview.value.previewToken);
        if (!receipt.ok) throw new Error(receipt.error.message);
        await expect(
          service.applyLibraryTransfer(competing.value.previewToken),
        ).resolves.toMatchObject({
          ok: false,
          error: { code: 'stale-target' },
        });
        const expectInserted = () => {
          const placed = item();
          expect(placed).toBeInstanceOf(isTrack ? Instance : GenericScore);
          expect(placed?.getName()).toBe('Library Phrase');
          expect(placed?.getStartTime()).toEqual(TimePosition.beats(5.5));
          expect(placed?.getSubjectiveDuration()).toEqual(TimeDuration.beats(3));
          expect(getScoreObjectId(placed!)).toBe(receipt.value.insertedIdentity);
          const currentDefinition = live().getSoundObjectLibrary().getObjectById(libraryId);
          if (placed instanceof Instance) {
            expect(placed.getSoundObject()).toBe(currentDefinition);
          } else {
            expect(placed).not.toBe(currentDefinition);
          }
        };
        expectInserted();
        expect(history.isDirty()).toBe(true);
        expect(history.read().undoLabel).toBe(
          isTrack ? 'Link Project SoundObject to Score' : 'Paste Library SoundObject',
        );
        expect(
          (await history.undo(context.nextUndoRequest(documentId, session.read().revision))).status,
        ).toBe('committed');
        expect(item()).toBeUndefined();
        expect(history.isDirty()).toBe(false);
        expect(
          (await history.redo(context.nextRedoRequest(documentId, session.read().revision))).status,
        ).toBe('committed');
        expectInserted();
        expect(history.isDirty()).toBe(true);
        expect(reconcileCommit).toHaveBeenCalledTimes(3);
      } finally {
        await service.stop();
      }
    },
  );

  it('keeps the first and last linked bin attached to the exact definition throughout history and reopen', async () => {
    const data = new BlueData();
    const library = data.getSoundObjectLibrary();
    const decoy = new GenericScore();
    decoy.setName('Shared');
    const decoyId = library.addObject(decoy);
    const selected = new GenericScore();
    selected.setName('Shared');
    selected.setStartTime(TimePosition.beats(12));
    selected.setSubjectiveDuration(TimeDuration.beats(3));
    selected.setBackgroundColor(0xff334455);
    const libraryId = library.addObject(selected);
    expect(decoyId).not.toBe(libraryId);
    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    group.push(track);
    data.getScore().push(group);
    const groupId = group.getUniqueId();
    const trackId = track.getUniqueId();
    const sceneId = data.getClips().addScene().id;
    data.getClips().setCell(sceneId, { kind: 'stop', groupId, trackId });

    const captureSnapshot = vi.fn(() => null);
    const reconciliation = new ProjectRuntimeReconciliation();
    const reconcileCommit = vi.spyOn(reconciliation, 'reconcileCommit');
    const { session, history, context, documentId, live, adapter } = startLibraryHistory(data, {
      captureSnapshot,
      reconciliation,
    });
    const key = adapter
      .list('soundObject')
      .find(
        ({ key }) =>
          key.scope === 'projectShared' &&
          key.locator.kind === 'soundObject' &&
          key.locator.libraryId === libraryId,
      )!.key;
    const definition = (project = live()) =>
      project.getSoundObjectLibrary().getObjectById(libraryId);
    const cell = (project = live()) => project.getClips().getCell(sceneId, groupId, trackId);
    const place = (mode: LibraryInsertionMode, expected: LibraryClipBinAddress['expected']) => {
      const { sessionId, revision } = session.read();
      return adapter.applyInsertion({
        key,
        mode,
        target: {
          libraryType: 'soundObject',
          projectSessionId: sessionId,
          label: 'Clips',
          valid: true,
          targetRevision: String(revision),
          destinationKind: 'clipsBin',
          clipsBin: {
            sceneId,
            track: {
              rootGroupId: groupId,
              trackId,
              projectSessionId: sessionId,
              projectRevision: revision,
            },
            expected,
          },
        },
      });
    };
    const undo = () => history.undo(context.nextUndoRequest(documentId, session.read().revision));
    const redo = () => history.redo(context.nextRedoRequest(documentId, session.read().revision));
    history.markClean();
    expect(adapter.getUsage(key).linkedInstanceCount).toBe(0);
    const linked = await place('sharedInstance', { kind: 'stop' });
    const expectLinked = (project = live()) => {
      const current = cell(project);
      expect(current).toMatchObject({ kind: 'clip', id: linked.insertedIdentity, mode: 'oneShot' });
      if (current?.kind !== 'clip' || !(current.item instanceof Instance))
        throw new Error('Expected a linked bin');
      expect(current.item.getSoundObject()).toBe(definition(project));
      expect(current.item.getSoundObject()).not.toBe(
        project.getSoundObjectLibrary().getObjectById(decoyId),
      );
      expect(current.item.getName()).toBe('Shared');
      expect(current.item.getStartTime()).toEqual(TimePosition.beats(0));
      expect(current.item.getSubjectiveDuration()).toEqual(TimeDuration.beats(3));
      expect(current.item.getBackgroundColor() & 0xffffff).toBe(0x334455);
    };
    expectLinked();
    expect(adapter.getUsage(key).linkedInstanceCount).toBe(1);
    expect(history.read().undoLabel).toBe('Link Project SoundObject to Clips');
    expect(history.isDirty()).toBe(true);
    expect((await undo()).status).toBe('committed');
    expect(cell()).toMatchObject({ kind: 'stop' });
    expect(definition()).toBe(selected);
    expect(history.isDirty()).toBe(false);
    expect((await redo()).status).toBe('committed');
    expectLinked();
    expectLinked(await BlueData.loadFromString(live().saveToString()));
    expect(captureSnapshot.mock.calls).toEqual([
      [expect.objectContaining({ reason: 'direct-structure', changedTargets: ['clips'] })],
      [expect.objectContaining({ reason: 'undo', changedTargets: ['clips'] })],
      [expect.objectContaining({ reason: 'redo', changedTargets: ['clips'] })],
    ]);
    expect(reconcileCommit.mock.calls).toEqual(
      Array.from({ length: 3 }, () => [expect.objectContaining({ patches: [dormantClipsHint] })]),
    );

    const copy = await place('independent', { kind: 'clip', clipId: linked.insertedIdentity! });
    expect(copy.insertedIdentity).not.toBe(linked.insertedIdentity);
    expect(cell()).toMatchObject({
      kind: 'clip',
      id: copy.insertedIdentity,
      item: expect.any(GenericScore),
    });
    const copied = cell();
    if (copied?.kind !== 'clip') throw new Error('Expected an independent bin');
    expect(copied.item).not.toBe(selected);
    expect(adapter.getUsage(key).linkedInstanceCount).toBe(0);
    expect(library.size()).toBe(2);
    expect(history.read().undoLabel).toBe('Copy Library SoundObject to Clips');
    expect((await undo()).status).toBe('committed');
    expectLinked();
    expect((await redo()).status).toBe('committed');
    expect(cell()).toMatchObject({ kind: 'clip', id: copy.insertedIdentity });
    expect(adapter.getUsage(key).linkedInstanceCount).toBe(0);
    expect((await undo()).status).toBe('committed');

    const edit = new GenericScore();
    edit.setName('Updated definition');
    const source = adapter.getEditorSource(key)!;
    await adapter.saveEditorSource(key, source.revision, edit.saveAsXML().toXml());
    expect(definition()?.getName()).toBe('Updated definition');
    expectLinked();

    const deletion = adapter.previewDelete(key);
    expect(deletion.linkedInstanceCount).toBe(1);
    await adapter.deleteProjectItem(key, deletion.confirmationToken);
    expect(cell()).toBeUndefined();
    expect(definition()).toBeUndefined();
    expect((await undo()).status).toBe('committed');
    expectLinked();
  });

  it('accepts a save matching the live instrument without a new history entry', async () => {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setName('Edited elsewhere');
    data.getArrangement().addInstrument(instrument, '1');
    const { session, history, adapter } = startLibraryHistory(data);
    history.checkpointSave();
    const key = adapter
      .list('instrument')
      .find((item) => item.displayName === 'Edited elsewhere')!.key;
    const source = adapter.getEditorSource(key)!;

    const draftXml = `\n${source.payloadXml}`;
    const saved = await adapter.saveEditorSource(key, source.revision, draftXml);

    expect(saved).toEqual(source);
    expect(session.read().revision).toBe(0);
    expect(history.getEntries()).toHaveLength(0);
    expect(history.isDirty()).toBe(false);
    expect(data.getArrangement().getInstrumentById('1')).toBe(instrument);
  });

  it('reports shared usage and rejects deletion while a library definition links to the item', () => {
    const { data, adapter, libraryId, nestedLibraryId } = projectWithSharedUsage();
    const key = adapter.list('soundObject').find((item) => item.displayName === 'Shared')!.key;
    expect(adapter.getUsage(key)).toMatchObject({
      linkedInstanceCount: 5,
      locations: expect.arrayContaining([
        'blueLive/column-0/row-0',
        'blueLive/column-0/row-1/layer-0/object-0',
        `library/${nestedLibraryId}/layer-0/object-0`,
      ]),
    });
    const preview = adapter.previewDelete(key);
    expect(preview).toMatchObject({ linkedInstanceCount: 5, requiresConfirmation: true });
    const before = data.saveToString();
    expect(() => adapter.deleteProjectItem(key, preview.confirmationToken)).toThrow(
      /library definitions/,
    );
    expect(data.getSoundObjectLibrary().getObjectById(libraryId)).toBeDefined();
    expect(data.saveToString()).toBe(before);
  });

  it('restores a deleted project definition and linked instances through history', async () => {
    const { data, libraryId, nestedLibraryId, definition: shared } = projectWithSharedUsage();
    const libraryOwner = data.getSoundObjectLibrary().getObjectById(nestedLibraryId) as PolyObject;
    libraryOwner[0]!.splice(0);
    const track = new ScoreTrack();
    const instance = new Instance();
    instance.setSoundObject(shared);
    instance.setLibraryId(libraryId);
    assignExplicitScoreObjectId(instance, 'track-shared-instance');
    track.push(instance);
    const tracks = new TrackLayerGroup();
    tracks.push(track);
    data.getScore().push(tracks);
    const { session, history, context, documentId, live, adapter } = startLibraryHistory(data);
    const key = adapter.list('soundObject').find((item) => item.displayName === 'Shared')!.key;
    const instanceIds = () =>
      Array.from((live().getScore()[0] as PolyObject)[0]!, getScoreObjectId);
    const definition = () => live().getSoundObjectLibrary().getObjectById(libraryId);
    const linkedDefinitions = () => {
      const score = (live().getScore()[0] as PolyObject)[0]!;
      const bins = live().getLiveData().getLiveObjectBins();
      const track = live()
        .getScore()
        .find((group) => group instanceof TrackLayerGroup) as TrackLayerGroup;
      return [
        ...score,
        track[0]![0],
        bins.getLiveObject(0, 0)?.getSoundObject(),
        (bins.getLiveObject(0, 1)?.getSoundObject() as PolyObject | undefined)?.[0]![0],
      ].map((instance) => (instance as Instance).getSoundObject());
    };
    history.markClean();
    const baselineXml = live().saveToString();
    const baselineIds = instanceIds();

    const preview = adapter.previewDelete(key);
    expect(preview.linkedInstanceCount).toBe(5);
    await adapter.deleteProjectItem(key, preview.confirmationToken);
    expect(live().getSoundObjectLibrary().getObjectById(libraryId)).toBeUndefined();
    expect(instanceIds()).toEqual([]);
    expect(
      (
        live()
          .getScore()
          .find((group) => group instanceof TrackLayerGroup) as TrackLayerGroup
      )[0],
    ).toHaveLength(0);
    expect(live().getLiveData().getLiveObjectBins().getLiveObject(0, 0)).toBeNull();
    expect(history.isDirty()).toBe(true);
    expect(history.read().undoLabel).toBe('Delete Project Library Item');

    const undo = await history.undo(context.nextUndoRequest(documentId, session.read().revision));
    expect(undo.status).toBe('committed');
    expect(live().saveToString()).toBe(baselineXml);
    expect(instanceIds()).toEqual(baselineIds);
    expect(linkedDefinitions().every((object) => object === definition())).toBe(true);
    expect(history.isDirty()).toBe(false);

    const redo = await history.redo(context.nextRedoRequest(documentId, session.read().revision));
    expect(redo.status).toBe('committed');
    expect(live().getSoundObjectLibrary().getObjectById(libraryId)).toBeUndefined();
    expect(instanceIds()).toEqual([]);
    expect(live().getLiveData().getLiveObjectBins().getLiveObject(0, 0)).toBeNull();
    expect(history.isDirty()).toBe(true);
  });

  it('rebinds every placement when replacing a definition through history', async () => {
    const { data, libraryId, nestedLibraryId } = projectWithSharedUsage();
    const { session, history, context, documentId, adapter } = startLibraryHistory(data);
    const key = adapter.list('soundObject').find((item) => item.displayName === 'Shared')!.key;
    const source = adapter.getEditorSource(key)!;
    const updated = new GenericScore();
    updated.setName('Updated shared definition');
    const result = await adapter.saveEditorSource(
      key,
      source.revision,
      updated.saveAsXML().toXml(),
    );
    expect(result?.displayName).toBe('Updated shared definition');

    const checkLinks = (name: string) => {
      const definition = data.getSoundObjectLibrary().getObjectById(libraryId)!;
      expect(definition.getName()).toBe(name);
      const bins = data.getLiveData().getLiveObjectBins();
      const nested = data.getSoundObjectLibrary().getObjectById(nestedLibraryId) as PolyObject;
      const liveGroup = bins.getLiveObject(0, 1)?.getSoundObject() as PolyObject;
      const score = (data.getScore()[0] as PolyObject)[0]!;
      for (const instance of [
        ...score,
        nested[0]![0],
        bins.getLiveObject(0, 0)?.getSoundObject(),
        liveGroup[0]![0],
      ]) {
        expect((instance as Instance).getSoundObject()).toBe(definition);
      }
    };

    checkLinks('Updated shared definition');
    const undo = await history.undo(context.nextUndoRequest(documentId, session.read().revision));
    expect(undo.status).toBe('committed');
    checkLinks('Shared');
    const redo = await history.redo(context.nextRedoRequest(documentId, session.read().revision));
    expect(redo.status).toBe('committed');
    checkLinks('Updated shared definition');
  });

  it('copies a project item into the user repository with a new stable UUID', async () => {
    const { adapter } = projectWithSharedUsage();
    const key = adapter.list('soundObject').find((item) => item.displayName === 'Shared')!.key;
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    try {
      const root = await client.getRoot('soundObject');
      const copy = await adapter.copyProjectItemToUser(key, client, root.id);
      expect(copy.id).not.toBe(
        key.scope === 'user'
          ? key.nodeId
          : key.locator.kind === 'soundObject'
            ? key.locator.libraryId
            : '',
      );
      expect((await client.getItemPayload(copy.id)).payloadXml).toContain('Shared');
    } finally {
      await client.close();
    }
  });
});
