import {
  BlueData,
  GenericInstrument,
  GenericScore,
  Instance,
  PolyObject,
  ScoreTrack,
  TrackLayerGroup,
} from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import { rmSync } from 'node:fs';
import { createDeferred } from '../project-history-test-support';
import { referencedTuningProcessor } from '../tuning-scale-test-support';
import type {
  LibraryClipBinAddress,
  LibraryTransferSourceReference,
} from '../../shared/unified-library';
import { createProjectEditorSnapshot } from '../../shared/project-editor';
import { UnifiedLibraryProjectAdapter } from './project-adapter';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { UnifiedLibraryService } from './service';
import { createUnifiedLibraryTestDirectory, writeFixtureFile } from './test-helpers';

async function clipsTransferFixture(
  configureDefinition?: (definition: GenericScore) => void,
  settleProjectEdits?: () => Promise<boolean>,
) {
  const data = new BlueData();
  const definition = new GenericScore();
  definition.setName('Phrase');
  configureDefinition?.(definition);
  data.getSoundObjectLibrary().addObject(definition);
  const group = new TrackLayerGroup();
  const track = new ScoreTrack();
  group.push(track);
  data.getScore().push(group);
  const groupId = group.getUniqueId();
  const trackId = track.getUniqueId();
  const sceneId = data.getClips().addScene().id;
  const projectSessionId = 7;
  let projectRevision = 0;
  const adapter = new UnifiedLibraryProjectAdapter(() => ({
    data,
    sessionId: projectSessionId,
    revision: projectRevision,
    commit: () => ++projectRevision,
  }));
  let client!: UnifiedLibraryRepositoryClient;
  const service = new UnifiedLibraryService(
    ':memory:',
    (path) => {
      client = UnifiedLibraryRepositoryClient.openForTesting(path);
      return client;
    },
    adapter,
    { settleProjectEdits },
  );
  await service.start();
  const projectEntry = adapter.list('soundObject')[0]!;
  const projectSource: LibraryTransferSourceReference = {
    kind: 'clipboard',
    source: { kind: 'library', key: projectEntry.key, revision: projectEntry.revision },
  };
  return {
    data,
    definition,
    adapter,
    projectEntry,
    projectSource,
    service,
    client,
    sceneId,
    groupId,
    trackId,
    revision: () => projectRevision,
    address: () => ({ projectSessionId, projectRevision }),
    cell: () => data.getClips().getCell(sceneId, groupId, trackId),
    target: (expected: LibraryClipBinAddress['expected'] = { kind: 'keep' }) => ({
      kind: 'clipsBin' as const,
      projectSessionId,
      projectRevision,
      sceneId,
      track: { rootGroupId: groupId, trackId, projectSessionId, projectRevision },
      expected,
    }),
    async createUserSource(unresolvedExternal: string[] = []) {
      const phrase = new GenericScore();
      phrase.setName('Phrase');
      const node = await client.createItem({
        libraryType: 'soundObject',
        parentId: (await client.getRoot('soundObject')).id,
        displayName: 'Phrase',
        payload: {
          embeddedName: 'Phrase',
          objectType: 'blue.soundObject.GenericScore',
          supportStatus: 'supported',
          supportReasonCode: null,
          supportMessage: null,
          payloadXml: phrase.saveAsXML().toXml(),
          rawHash: 'phrase',
          canonicalContentHash: 'phrase',
          serializerRevision: null,
          preview: {},
          dependencies: { itemOwned: [], unresolvedExternal },
          metadataRevision: 1,
        },
      });
      return {
        kind: 'clipboard' as const,
        source: {
          kind: 'userNode' as const,
          libraryType: 'soundObject' as const,
          nodeId: node.id,
          revision: node.revision,
        },
      };
    },
  };
}

describe('Library transfers to Clips', () => {
  it('defaults by the resolved source and applies one consumed drag or clipboard preview', async () => {
    const fixture = await clipsTransferFixture();
    const { data, definition, projectEntry, projectSource, service, cell, target } = fixture;
    try {
      const userSource = await fixture.createUserSource();
      const userPreview = await service.previewLibraryTransfer({
        source: userSource,
        target: target(),
      });
      expect(userPreview).toMatchObject({
        ok: true,
        value: { canApply: true, requestedMode: 'independent' },
      });
      if (!userPreview.ok) throw new Error(userPreview.error.message);
      const copied = await service.applyLibraryTransfer(userPreview.value.previewToken);
      expect(copied).toMatchObject({ ok: true, value: { projectRevision: 1 } });
      if (!copied.ok || !copied.value.insertedIdentity)
        throw new Error('Expected an inserted clip');
      expect(cell()).toMatchObject({ kind: 'clip', item: expect.any(GenericScore) });

      const dragSessionId = 'project-definition-drag';
      const started = await service.beginLibraryDrag({
        dragSessionId,
        key: projectEntry.key,
        revision: projectEntry.revision,
      });
      expect(started.ok).toBe(true);
      const pending = service.previewLibraryTransfer({
        source: { kind: 'drag', dragSessionId },
        target: target({ kind: 'clip', clipId: copied.value.insertedIdentity }),
      });
      service.cancelLibraryDrag(dragSessionId);
      const linkPreview = await pending;
      expect(linkPreview).toMatchObject({
        ok: true,
        value: { canApply: true, requestedMode: 'sharedInstance' },
      });
      if (!linkPreview.ok) throw new Error(linkPreview.error.message);
      const linked = await service.applyLibraryTransfer(linkPreview.value.previewToken);
      expect(linked).toMatchObject({ ok: true, value: { projectRevision: 2 } });
      if (!linked.ok || !linked.value.insertedIdentity) throw new Error('Expected a linked clip');
      const linkedCell = cell();
      if (linkedCell?.kind !== 'clip' || !(linkedCell.item instanceof Instance))
        throw new Error('Expected an Instance');
      expect(linkedCell.item.getSoundObject()).toBe(definition);
      await expect(
        service.applyLibraryTransfer(linkPreview.value.previewToken),
      ).resolves.toMatchObject({
        ok: false,
        error: { code: 'preview-expired' },
      });
      expect(cell()).toBe(linkedCell);
      expect(data.getSoundObjectLibrary().size()).toBe(1);

      const independent = await service.previewLibraryTransfer({
        source: projectSource,
        target: target({ kind: 'clip', clipId: linked.value.insertedIdentity }),
        mode: 'independent',
      });
      expect(independent).toMatchObject({
        ok: true,
        value: { canApply: true, requestedMode: 'independent' },
      });
      if (!independent.ok) throw new Error(independent.error.message);
      const receipts = await Promise.all([
        service.applyLibraryTransfer(independent.value.previewToken),
        service.applyLibraryTransfer(independent.value.previewToken),
      ]);
      expect(receipts.filter((receipt) => receipt.ok)).toHaveLength(1);
      const independentCell = cell();
      if (independentCell?.kind !== 'clip') throw new Error('Expected an independent clip');
      expect(independentCell.item).toBeInstanceOf(GenericScore);
      expect(independentCell.item).not.toBe(definition);
      expect(fixture.revision()).toBe(3);
    } finally {
      await service.stop();
    }
  });

  it('rechecks obsolete sources and changed occupants and rejects incompatible previews before any write', async () => {
    const fixture = await clipsTransferFixture();
    const {
      adapter,
      client,
      data,
      projectSource,
      service,
      cell,
      target,
      sceneId,
      groupId,
      trackId,
    } = fixture;
    try {
      const userSource = await fixture.createUserSource();
      const assertBlocked = async (
        source: LibraryTransferSourceReference,
        reason: RegExp,
        mode?: 'sharedInstance',
      ) => {
        const preview = await service.previewLibraryTransfer({ source, target: target(), mode });
        expect(preview).toMatchObject({
          ok: true,
          value: { canApply: false, blockingReasons: [expect.stringMatching(reason)] },
        });
        if (!preview.ok) throw new Error(preview.error.message);
        await expect(
          service.applyLibraryTransfer(preview.value.previewToken),
        ).resolves.toMatchObject({ ok: false });
      };
      await assertBlocked(userSource, /current Project SoundObjects/i, 'sharedInstance');
      await assertBlocked(
        await fixture.createUserSource(['foreign.scl']),
        /external dependencies/i,
      );
      data.getArrangement().addInstrument(new GenericInstrument(), '1');
      const instrument = adapter.list('instrument')[0]!;
      await expect(
        service.previewLibraryTransfer({
          source: {
            kind: 'clipboard',
            source: { kind: 'library', key: instrument.key, revision: instrument.revision },
          },
          target: target(),
        }),
      ).resolves.toMatchObject({ ok: false, error: { code: 'unsupported' } });
      const folder = await client.createFolder({
        libraryType: 'soundObject',
        parentId: (await client.getRoot('soundObject')).id,
        displayName: 'Phrase Folder',
      });
      await expect(
        service.previewLibraryTransfer({
          source: {
            kind: 'clipboard',
            source: {
              kind: 'userNode',
              libraryType: 'soundObject',
              nodeId: folder.id,
              revision: folder.revision,
            },
          },
          target: target(),
        }),
      ).resolves.toMatchObject({
        ok: false,
        error: { message: expect.stringMatching(/folders can only be pasted/i) },
      });
      const preview = await service.previewLibraryTransfer({
        source: userSource,
        target: target(),
      });
      if (!preview.ok) throw new Error(preview.error.message);
      await client.renameNode(userSource.source.nodeId, userSource.source.revision, 'Renamed');
      await expect(service.applyLibraryTransfer(preview.value.previewToken)).resolves.toMatchObject(
        {
          ok: false,
          error: { code: 'source-changed' },
        },
      );
      const orphaned = await service.previewLibraryTransfer({
        source: projectSource,
        target: target(),
      });
      if (!orphaned.ok) throw new Error(orphaned.error.message);
      data.getClips().setCell(sceneId, { kind: 'stop', groupId, trackId });
      await expect(
        service.applyLibraryTransfer(orphaned.value.previewToken),
      ).resolves.toMatchObject({
        ok: false,
        error: { code: 'stale-target', message: expect.stringMatching(/bin changed/i) },
      });
      expect(cell()).toMatchObject({ kind: 'stop' });
      expect(fixture.revision()).toBe(0);
    } finally {
      await service.stop();
    }
  });

  it('rejects a foreign or removed definition and its detached Cut buffer', async () => {
    const { data, projectEntry, projectSource, service, cell, target, revision } =
      await clipsTransferFixture();
    try {
      const { key } = projectEntry;
      if (key.scope !== 'projectShared') throw new Error('Expected a project definition');
      await expect(
        service.previewLibraryTransfer({
          source: {
            kind: 'clipboard',
            source: {
              kind: 'library',
              key: { ...key, projectSessionId: 8 },
              revision: projectEntry.revision,
            },
          },
          target: target(),
        }),
      ).resolves.toMatchObject({
        ok: false,
        error: { message: expect.stringMatching(/project session/i) },
      });

      const decoy = new GenericScore();
      decoy.setName('Phrase');
      const decoyId = data.getSoundObjectLibrary().addObject(decoy);
      const confirmation = service.previewProjectLibraryDelete(key);
      if (!confirmation.ok) throw new Error(confirmation.error.message);
      const cut = await service.cutLibraryToClipboard({
        source: { kind: 'library', key, revision: projectEntry.revision },
        confirmationToken: confirmation.value.confirmationToken,
      });
      if (!cut.ok) throw new Error(cut.error.message);
      await expect(
        service.previewLibraryTransfer({ source: projectSource, target: target() }),
      ).resolves.toMatchObject({
        ok: false,
        error: { message: expect.stringMatching(/source not found/i) },
      });
      await expect(
        service.previewLibraryTransfer({
          source: { kind: 'clipboard', source: cut.value.clipboard.source },
          target: target(),
        }),
      ).resolves.toMatchObject({
        ok: true,
        value: { canApply: false, blockingReasons: [expect.stringMatching(/cut definition/i)] },
      });
      expect(data.getSoundObjectLibrary().getObjectById(decoyId)).toBe(decoy);
      expect(cell()).toBeUndefined();
      expect(revision()).toBe(1);
    } finally {
      await service.stop();
    }
  });

  it('rechecks a Scala file after pending edits settle without materializing the linked definition', async () => {
    const files = createUnifiedLibraryTestDirectory('blue-clip-library-tuning-');
    const scalaPath = writeFixtureFile(
      files.directory,
      'three.scl',
      '! synthetic fixture\nThree degrees\n3\n700.0\n3/2\n2\n',
    );
    const processor = referencedTuningProcessor(scalaPath);
    const settlement = createDeferred<boolean>();
    const fixture = await clipsTransferFixture(
      (definition) => definition.getNoteProcessorChain().addProcessor(processor),
      () => settlement.promise,
    );
    const { projectSource, service, cell, target } = fixture;
    try {
      const preview = await service.previewLibraryTransfer({
        source: projectSource,
        target: target(),
      });
      expect(preview).toMatchObject({ ok: true, value: { canApply: true } });
      if (!preview.ok) throw new Error(preview.error.message);
      expect(processor.getScaleReference()?.filename).toBe(scalaPath);
      const applied = service.applyLibraryTransfer(preview.value.previewToken);
      rmSync(scalaPath);
      settlement.resolve(true);
      await expect(applied).resolves.toMatchObject({
        ok: false,
        error: { code: 'dependency-conflict', message: expect.stringContaining('three.scl') },
      });
      expect(cell()).toBeUndefined();
      expect(fixture.revision()).toBe(0);
    } finally {
      await service.stop();
      files.cleanup();
    }
  });

  it('pastes an independent User Library item on a Track and drops it on a SoundObject layer', async () => {
    const { data, service, address, createUserSource } = await clipsTransferFixture();
    try {
      const clipboard = await createUserSource();
      const dragSessionId = 'user-sound-object';
      for (const index of [1, 0]) {
        const snapshot = createProjectEditorSnapshot(data, null, address().projectSessionId);
        const group = snapshot.score!.layerGroups[index]!;
        if (index === 0) {
          const { nodeId, revision, libraryType } = clipboard.source;
          await service.beginLibraryDrag({
            dragSessionId,
            key: { scope: 'user', nodeId, libraryType },
            revision,
          });
        }
        const preview = await service.previewLibraryTransfer({
          source: index === 1 ? clipboard : { kind: 'drag', dragSessionId },
          target: {
            kind: 'score',
            ...address(),
            location: {
              rootGroupId: group.groupId,
              layerId: group.layers[0]!.layerId,
              containerPath: [],
              startTime: 3.5,
            },
            timeContextRevision: String(address().projectRevision),
          },
        });
        if (!preview.ok) throw new Error(preview.error.message);
        expect(preview.value.canApply).toBe(true);
        expect(preview.value.allowedModes).toEqual(['independent']);
        const result = await service.applyLibraryTransfer(preview.value.previewToken);
        if (!result.ok) throw new Error(result.error.message);
        const inserted = (data.getScore()[index] as TrackLayerGroup | PolyObject)[0]![0]!;
        expect(inserted).toBeInstanceOf(GenericScore);
        expect(inserted.getName()).toBe('Phrase');
        expect(inserted.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(3.5);
      }
    } finally {
      await service.stop();
    }
  });

  it('retains the existing independent defaults for Score and Blue Live', async () => {
    const { data, projectSource, service, address } = await clipsTransferFixture();
    try {
      const group = data.getScore()[0];
      if (!(group instanceof PolyObject)) throw new Error('Expected the default Score group');
      const snapshot = createProjectEditorSnapshot(data, null, address().projectSessionId);
      const root = snapshot.score!.layerGroups[0]!;
      const score = await service.previewLibraryTransfer({
        source: projectSource,
        target: {
          kind: 'score',
          ...address(),
          location: {
            rootGroupId: root.groupId,
            layerId: root.layers[0]!.layerId,
            containerPath: [],
            startTime: 2,
          },
          timeContextRevision: String(address().projectRevision),
        },
      });
      expect(score).toMatchObject({
        ok: true,
        value: { canApply: true, requestedMode: 'independent' },
      });
      if (!score.ok) throw new Error(score.error.message);
      await expect(service.applyLibraryTransfer(score.value.previewToken)).resolves.toMatchObject({
        ok: true,
      });
      expect(group[0][0]).toBeInstanceOf(GenericScore);

      const live = await service.previewLibraryTransfer({
        source: projectSource,
        target: {
          kind: 'blueLive',
          ...address(),
          liveCell: { column: 0, row: 0, expectedLiveObjectId: null },
        },
      });
      expect(live).toMatchObject({
        ok: true,
        value: { canApply: true, requestedMode: 'independent' },
      });
      if (!live.ok) throw new Error(live.error.message);
      await expect(service.applyLibraryTransfer(live.value.previewToken)).resolves.toMatchObject({
        ok: true,
      });
      expect(
        data.getLiveData().getLiveObjectBins().getLiveObject(0, 0)?.getSoundObject(),
      ).toBeInstanceOf(GenericScore);
    } finally {
      await service.stop();
    }
  });
});

describe('Library drag transfer lifecycle', () => {
  it('captures one timeline SoundObject into the shared typed buffer for user-library Paste', async () => {
    const data = new BlueData();
    const rootGroup = data.getScore()[0];
    if (!(rootGroup instanceof PolyObject)) throw new Error('Expected the default PolyObject root');
    const soundObject = new GenericScore();
    soundObject.setName('Copied From Timeline');
    rootGroup[0]!.push(soundObject);
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 9, revision: 2 }));
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(
      ':memory:',
      (path) => {
        client = UnifiedLibraryRepositoryClient.openForTesting(path);
        return client;
      },
      adapter,
    );
    await service.start();
    try {
      const captured = await service.captureScoreSoundObjectClipboard({
        projectSessionId: 9,
        projectRevision: 2,
        location: {
          rootGroupIndex: 0,
          containerPath: [],
          layerIndex: 0,
          objectIndex: 0,
        },
      });
      expect(captured).toMatchObject({
        ok: true,
        value: {
          operation: 'copy',
          source: { kind: 'buffer', libraryType: 'soundObject' },
        },
      });
      if (!captured.ok) throw new Error(captured.error.message);

      const userRoot = await client!.getRoot('soundObject');
      await expect(
        service.copyLibraryTransferToUser(
          { kind: 'clipboard', source: captured.value.source },
          userRoot.id,
        ),
      ).resolves.toMatchObject({
        ok: true,
        value: { affectedNodes: [{ displayName: 'Copied From Timeline' }] },
      });
    } finally {
      await service.stop();
    }
  });

  it('cuts a user folder immediately and pastes reusable deep copies from a detached buffer', async () => {
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(':memory:', (path) => {
      client = UnifiedLibraryRepositoryClient.openForTesting(path);
      return client;
    });
    await service.start();
    try {
      const root = await client!.getRoot('instrument');
      const folder = await client!.createFolder({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: 'Cut Folder',
      });
      const nested = await client!.createFolder({
        libraryType: 'instrument',
        parentId: folder.id,
        displayName: 'Nested',
      });
      const instrument = new GenericInstrument();
      instrument.setName('Nested Lead');
      await client!.createItem({
        libraryType: 'instrument',
        parentId: nested.id,
        displayName: 'Nested Lead',
        payload: {
          embeddedName: 'Nested Lead',
          objectType: 'blue.orchestra.GenericInstrument',
          supportStatus: 'supported',
          supportReasonCode: null,
          supportMessage: null,
          payloadXml: instrument.saveAsXML().toXml(),
          rawHash: 'nested-raw',
          canonicalContentHash: 'nested-canonical',
          serializerRevision: null,
          preview: {},
          dependencies: { itemOwned: [], unresolvedExternal: [] },
          metadataRevision: 1,
        },
      });

      const prepared = await service.prepareLibraryMutation({
        type: 'deleteNode',
        nodeId: folder.id,
        expectedRevision: folder.revision,
      });
      expect(prepared).toMatchObject({ ok: true, value: { affectedCount: 3 } });
      if (!prepared.ok) throw new Error(prepared.error.message);
      const cut = await service.cutLibraryToClipboard({
        source: {
          kind: 'userNode',
          libraryType: 'instrument',
          nodeId: folder.id,
          revision: folder.revision,
        },
        confirmationToken: prepared.value.confirmationToken,
      });
      expect(cut).toMatchObject({
        ok: true,
        value: {
          clipboard: {
            operation: 'cut',
            source: { kind: 'buffer', libraryType: 'instrument' },
          },
        },
      });
      if (!cut.ok) throw new Error(cut.error.message);
      await expect(client!.getNode(folder.id)).rejects.toThrow(/not found/i);

      const reference = { kind: 'clipboard' as const, source: cut.value.clipboard.source };
      await expect(service.copyLibraryTransferToUser(reference, root.id)).resolves.toMatchObject({
        ok: true,
      });
      await expect(service.copyLibraryTransferToUser(reference, root.id)).resolves.toMatchObject({
        ok: true,
      });
      const pastedFolders = (await client!.listChildren(root.id)).filter(
        (node) => node.displayName === 'Cut Folder',
      );
      expect(pastedFolders).toHaveLength(2);
      for (const pastedFolder of pastedFolders) {
        const nestedCopy = (await client!.listChildren(pastedFolder.id))[0]!;
        const itemCopy = (await client!.listChildren(nestedCopy.id))[0]!;
        expect({
          nestedName: nestedCopy.displayName,
          itemName: itemCopy.displayName,
          payload: (await client!.getItemPayload(itemCopy.id)).payloadXml,
        }).toMatchObject({
          nestedName: 'Nested',
          itemName: 'Nested Lead',
          payload: expect.stringContaining('Nested Lead'),
        });
      }
    } finally {
      await service.stop();
    }
  });

  it('cuts a project item immediately and pastes it from the same detached typed buffer', async () => {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setName('Project Cut');
    data.getArrangement().addInstrument(instrument, '1');
    let projectRevision = 0;
    const projectAdapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 15,
      revision: projectRevision,
      commit: () => ++projectRevision,
    }));
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(
      ':memory:',
      (path) => {
        client = UnifiedLibraryRepositoryClient.openForTesting(path);
        return client;
      },
      projectAdapter,
    );
    await service.start();
    try {
      const source = projectAdapter.list('instrument')[0]!;
      const opened = await service.openLibraryItemEditor(source.key, false);
      expect(opened).toMatchObject({ ok: true });
      if (!opened.ok) throw new Error(opened.error.message);
      service.patchLibraryEditorSession({
        sessionId: opened.value.sessionId,
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Protected Project Draft' },
          },
        },
      });
      const preview = service.previewProjectLibraryDelete(source.key);
      expect(preview).toMatchObject({ ok: true });
      if (!preview.ok) throw new Error(preview.error.message);
      await expect(
        service.cutLibraryToClipboard({
          source: { kind: 'library', key: source.key, revision: source.revision },
          confirmationToken: preview.value.confirmationToken,
        }),
      ).resolves.toMatchObject({ ok: false, error: { code: 'validation-failed' } });
      expect(data.getArrangement().size()).toBe(1);
      await service.revertLibraryEditorSession(opened.value.sessionId);
      const confirmedPreview = service.previewProjectLibraryDelete(source.key);
      if (!confirmedPreview.ok) throw new Error(confirmedPreview.error.message);
      const cut = await service.cutLibraryToClipboard({
        source: { kind: 'library', key: source.key, revision: source.revision },
        confirmationToken: confirmedPreview.value.confirmationToken,
      });
      expect(cut).toMatchObject({
        ok: true,
        value: {
          clipboard: { source: { kind: 'buffer', libraryType: 'instrument' } },
          closedEditorSessionIds: [opened.value.sessionId],
        },
      });
      if (!cut.ok) throw new Error(cut.error.message);
      expect(data.getArrangement().size()).toBe(0);

      const root = await client!.getRoot('instrument');
      await expect(
        service.copyLibraryTransferToUser(
          { kind: 'clipboard', source: cut.value.clipboard.source },
          root.id,
        ),
      ).resolves.toMatchObject({
        ok: true,
        value: { affectedNodes: [{ displayName: 'Project Cut' }] },
      });
      expect(data.getArrangement().size()).toBe(0);
    } finally {
      await service.stop();
    }
  });

  it('finishes a valid Orchestra drop when source drag-end cancellation races the preview', async () => {
    const data = new BlueData();
    let projectRevision = 0;
    const projectAdapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 7,
      revision: projectRevision,
      commit: () => ++projectRevision,
    }));
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(
      ':memory:',
      (path) => {
        client = UnifiedLibraryRepositoryClient.openForTesting(path);
        return client;
      },
      projectAdapter,
    );
    await service.start();
    try {
      const instrument = new GenericInstrument();
      instrument.setName('Drop Me');
      const payloadXml = instrument.saveAsXML().toXml();
      const item = await client!.runForTesting((repository) =>
        repository.createItem({
          libraryType: 'instrument',
          parentId: repository.getRoot('instrument').id,
          displayName: 'Drop Me',
          payload: {
            embeddedName: 'Drop Me',
            objectType: 'blue.orchestra.GenericInstrument',
            supportStatus: 'supported',
            supportReasonCode: null,
            supportMessage: null,
            payloadXml,
            rawHash: 'raw',
            canonicalContentHash: 'canonical',
            serializerRevision: null,
            preview: {},
            dependencies: { itemOwned: [], unresolvedExternal: [] },
            metadataRevision: 1,
          },
        }),
      );
      const dragSessionId = 'orchestra-drop-race';
      await expect(
        service.beginLibraryDrag({
          dragSessionId,
          key: { scope: 'user', libraryType: 'instrument', nodeId: item.id },
          revision: item.revision,
        }),
      ).resolves.toMatchObject({ ok: true });

      const previewPromise = service.previewLibraryTransfer({
        source: { kind: 'drag', dragSessionId },
        target: {
          kind: 'orchestra',
          projectSessionId: 7,
          projectRevision: 0,
          insertIndex: 0,
        },
        mode: 'independent',
      });
      service.cancelLibraryDrag(dragSessionId);
      const preview = await previewPromise;
      expect(preview).toMatchObject({ ok: true, value: { canApply: true } });
      if (!preview.ok) throw new Error(preview.error.message);

      await expect(service.applyLibraryTransfer(preview.value.previewToken)).resolves.toMatchObject(
        {
          ok: true,
          value: { libraryType: 'instrument', projectRevision: 1 },
        },
      );
      expect(data.getArrangement().size()).toBe(1);
      expect(data.getArrangement().getArrangement()[0]?.instr?.getName()).toBe('Drop Me');
    } finally {
      await service.stop();
    }
  });

  it('copies an opaque project drag into the matching user library', async () => {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setName('Project Lead');
    data.getArrangement().addInstrument(instrument, '1');
    const projectAdapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 9,
      revision: 3,
      commit: () => 4,
    }));
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(
      ':memory:',
      (path) => {
        client = UnifiedLibraryRepositoryClient.openForTesting(path);
        return client;
      },
      projectAdapter,
    );
    await service.start();
    try {
      const source = projectAdapter.list('instrument')[0]!;
      const dragSessionId = 'project-to-user-drag';
      await expect(
        service.beginLibraryDrag({
          dragSessionId,
          key: source.key,
          revision: source.revision,
        }),
      ).resolves.toMatchObject({
        ok: true,
        value: { libraryType: 'instrument', sourceScope: 'projectOwned' },
      });

      const root = await client!.getRoot('instrument');
      const result = await service.copyLibraryTransferToUser(
        { kind: 'drag', dragSessionId },
        root.id,
      );

      expect(result).toMatchObject({
        ok: true,
        value: { affectedNodes: [{ displayName: 'Project Lead', scope: 'user' }] },
      });
      expect(service.cancelLibraryDrag(dragSessionId)).toBeUndefined();
    } finally {
      await service.stop();
    }
  });

  it('routes an exact UDO transfer into the addressed Instrument UDO list', async () => {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setName('UDO Host');
    data.getArrangement().addInstrument(instrument, '7');
    let projectRevision = 0;
    const projectAdapter = new UnifiedLibraryProjectAdapter(() => ({
      data,
      sessionId: 12,
      revision: projectRevision,
      commit: () => ++projectRevision,
    }));
    let client: UnifiedLibraryRepositoryClient;
    const service = new UnifiedLibraryService(
      ':memory:',
      (path) => {
        client = UnifiedLibraryRepositoryClient.openForTesting(path);
        return client;
      },
      projectAdapter,
    );
    await service.start();
    try {
      const payloadXml =
        '<udo><style>CLASSIC</style><opcodeName>embeddedTone</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aout = ain</codeBody><comments/></udo>';
      const item = await client!.runForTesting((repository) =>
        repository.createItem({
          libraryType: 'udo',
          parentId: repository.getRoot('udo').id,
          displayName: 'embeddedTone',
          payload: {
            embeddedName: 'embeddedTone',
            objectType: 'blue.udo.UserDefinedOpcode',
            supportStatus: 'supported',
            supportReasonCode: null,
            supportMessage: null,
            payloadXml,
            rawHash: 'raw-udo',
            canonicalContentHash: 'canonical-udo',
            serializerRevision: null,
            preview: {},
            dependencies: { itemOwned: [], unresolvedExternal: [] },
            metadataRevision: 1,
          },
        }),
      );

      const preview = await service.previewLibraryTransfer({
        source: {
          kind: 'clipboard',
          source: {
            kind: 'userNode',
            libraryType: 'udo',
            nodeId: item.id,
            revision: item.revision,
          },
        },
        target: {
          kind: 'projectUdo',
          projectSessionId: 12,
          projectRevision: 0,
          instrumentAssignmentId: '7',
          insertIndex: 0,
        },
      });
      expect(preview).toMatchObject({ ok: true, value: { canApply: true } });
      if (!preview.ok) throw new Error(preview.error.message);
      await expect(service.applyLibraryTransfer(preview.value.previewToken)).resolves.toMatchObject(
        {
          ok: true,
          value: { libraryType: 'udo', projectRevision: 1 },
        },
      );

      expect(data.getOpcodeList().size()).toBe(0);
      expect(instrument.getOpcodeList().getOpcode(0)?.getName()).toBe('embeddedTone');
    } finally {
      await service.stop();
    }
  });
});
