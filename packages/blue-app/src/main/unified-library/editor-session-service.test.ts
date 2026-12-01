import { describe, expect, it } from 'vite-plus/test';
import { UnifiedLibraryEditorSessionService } from './editor-session-service';
import { UnifiedLibraryRepositoryClient } from './repository-client';
import { BlueData, BSBKnob, GenericInstrument, GenericScore, Machine } from '@blue/data';
import { UnifiedLibraryProjectAdapter } from './project-adapter';

function instrumentXml(name: string): string {
  const instrument = new GenericInstrument();
  instrument.setName(name);
  return instrument.saveAsXML().toXml();
}

const PAYLOAD = {
  embeddedName: 'Pad',
  objectType: 'GenericInstrument',
  supportStatus: 'supported' as const,
  supportReasonCode: null,
  supportMessage: null,
  payloadXml: instrumentXml('Pad'),
  rawHash: 'raw',
  canonicalContentHash: 'canonical',
  serializerRevision: '1',
  preview: {},
  dependencies: {},
  metadataRevision: 1,
};

async function fixture() {
  const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
  const nodes = await client.runForTesting((repository) => {
    const root = repository.getRoot('instrument');
    return ['A', 'B', 'C', 'D'].map((name) =>
      repository.createItem({
        libraryType: 'instrument',
        parentId: root.id,
        displayName: name,
        payload: { ...PAYLOAD, embeddedName: name, payloadXml: instrumentXml(name) },
      }),
    );
  });
  return { client, nodes, sessions: new UnifiedLibraryEditorSessionService(client) };
}

describe('main-owned library editor sessions', () => {
  it.each(['rename', 'nested paste'] as const)(
    'rejects a reserved Machine widget name from %s without touching the draft',
    async (operation) => {
      const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
      const sessions = new UnifiedLibraryEditorSessionService(client);
      try {
        const machine = new Machine();
        machine.setOutputMode('BOTH');
        const knob = new BSBKnob();
        knob.id = 'machine-widget';
        knob.objectName = 'gain';
        machine.getGraphicInterface().getRootGroup().addChild(knob);
        const xml = machine.saveAsXML().toXml();
        const item = await client.runForTesting((repository) =>
          repository.createItem({
            libraryType: 'soundObject',
            parentId: repository.getRoot('soundObject').id,
            displayName: 'Machine',
            payload: { ...PAYLOAD, objectType: 'blue.soundObject.Machine', payloadXml: xml },
          }),
        );
        const opened = await sessions.open({
          scope: 'user',
          libraryType: 'soundObject',
          nodeId: item.id,
        });
        const document = opened.document;
        if (document.kind !== 'soundObject' || document.snapshot.editor.kind !== 'machine')
          throw new Error('Expected Machine editor');
        const widget = document.snapshot.editor.bsbInstrument.widgetTree.children?.[0];
        if (!widget) throw new Error('Expected a Machine widget');
        const interfacePatch =
          operation === 'rename'
            ? {
                type: 'updateWidgetProperties' as const,
                widgetId: widget.id,
                properties: { objectName: 'MACHINE_ID' },
              }
            : {
                type: 'pasteWidgets' as const,
                widgetData: JSON.stringify([
                  {
                    ...widget,
                    type: 'BSBGroup',
                    objectName: '',
                    children: [{ ...widget, objectName: 'MACHINE_ID' }],
                  },
                ]),
              };
        const before = sessions.getSoundObjectDraft(opened.sessionId);
        expect(() =>
          sessions.patch(opened.sessionId, {
            documentPatch: {
              kind: 'soundObject',
              patch: {
                type: 'updateTypeSpecificEditor',
                target: document.snapshot.target,
                patch: { machine: { type: 'bsbInterface', patch: interfacePatch } },
              },
            },
          }),
        ).toThrow(/reserves the MACHINE_ID control name/);
        expect(sessions.getSoundObjectDraft(opened.sessionId)).toEqual(before);
        expect(sessions.get(opened.sessionId)).toEqual(opened);
        const persisted = await client.runForTesting((repository) => ({
          node: repository.getNode(item.id),
          payload: repository.getItemPayload(item.id),
        }));
        expect(persisted.node.revision).toBe(item.revision);
        expect(persisted.payload.payloadXml).toBe(xml);
      } finally {
        await client.close();
      }
    },
  );

  it('retains accepted compatibility warnings through successive typed draft patches', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      const rawXml =
        '<instrument type="blue.orchestra.BlueSynthBuilder"><name>Pad</name><graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="same" version="2"/><bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="same" version="2"/></graphicInterface></instrument>';
      await client.updateItem(nodes[0]!.id, nodes[0]!.revision, 'Pad', {
        ...PAYLOAD,
        objectType: 'BlueSynthBuilder',
        payloadXml: rawXml,
      });
      const opened = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[0]!.id,
      });
      expect(opened.document.diagnostics).toEqual(
        expect.arrayContaining([expect.objectContaining({ code: 'R-BSB-IDENTITY' })]),
      );
      for (const name of ['First', 'Second']) {
        const patched = sessions.patch(opened.sessionId, {
          documentPatch: {
            kind: 'instrument',
            patch: { type: 'updateInstrument', assignmentId: 'library-item', patch: { name } },
          },
        });
        expect(patched.document.diagnostics).toEqual(
          expect.arrayContaining([expect.objectContaining({ code: 'R-BSB-IDENTITY' })]),
        );
      }
    } finally {
      await client.close();
    }
  });

  it('refreshes clean project SoundObject sessions and preserves dirty drafts as conflicts', async () => {
    const client = UnifiedLibraryRepositoryClient.openForTesting(':memory:');
    const data = new BlueData();
    const definition = new GenericScore();
    definition.setName('Shared Phrase');
    definition.setScoreText('i1 0 1');
    data.getSoundObjectLibrary().addObject(definition);
    const adapter = new UnifiedLibraryProjectAdapter(() => ({ data, sessionId: 7 }));
    const sessions = new UnifiedLibraryEditorSessionService(client, adapter);
    try {
      const key = adapter.list('soundObject')[0]!.key;
      const opened = await sessions.open(key, true);
      expect(opened.document).toMatchObject({
        kind: 'soundObject',
        snapshot: { editor: { kind: 'code', text: 'i1 0 1' } },
      });

      definition.setScoreText('i2 0 2');
      expect(sessions.reconcileProjectItems()).toHaveLength(1);
      expect(sessions.get(opened.sessionId)).toMatchObject({
        dirty: false,
        status: 'ready',
        document: { kind: 'soundObject', snapshot: { editor: { kind: 'code', text: 'i2 0 2' } } },
      });

      const current = sessions.get(opened.sessionId);
      if (current?.document.kind !== 'soundObject') throw new Error('Expected SoundObject editor');
      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'soundObject',
          patch: {
            type: 'updateTypeSpecificEditor',
            target: current.document.snapshot.target,
            patch: { text: 'my unsaved draft' },
          },
        },
      });
      expect(sessions.getSoundObjectDraft(opened.sessionId).payloadXml).toContain(
        'my unsaved draft',
      );
      expect(definition.getScoreText()).toBe('i2 0 2');
      definition.setScoreText('external canonical edit');

      expect(sessions.reconcileProjectItems()).toHaveLength(1);
      expect(sessions.get(opened.sessionId)).toMatchObject({
        dirty: true,
        status: 'conflict',
        document: {
          kind: 'soundObject',
          snapshot: { editor: { kind: 'code', text: 'my unsaved draft' } },
        },
      });
      const reopened = await sessions.open(adapter.list('soundObject')[0]!.key, true);
      expect(reopened.sessionId).toBe(opened.sessionId);
    } finally {
      await client.close();
    }
  });

  it('pins an existing clean preview when it is explicitly reopened', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      const preview = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[0]!.id,
      });
      const pinned = await sessions.open(preview.key, true);
      expect(pinned).toMatchObject({ sessionId: preview.sessionId, pinned: true, dirty: false });
    } finally {
      await client.close();
    }
  });

  it('serializes concurrent preview opens into one reusable slot', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      await Promise.all(
        Array.from({ length: 100 }, (_, index) =>
          sessions.open({
            scope: 'user',
            libraryType: 'instrument',
            nodeId: nodes[index % nodes.length]!.id,
          }),
        ),
      );
      expect(sessions.list()).toHaveLength(1);
      expect(sessions.list()[0]).toMatchObject({ dirty: false, pinned: false });
    } finally {
      await client.close();
    }
  });

  it('reuses logical items and only replaces the clean unpinned preview slot', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      const first = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[0]!.id,
      });
      expect((await sessions.open(first.key)).sessionId).toBe(first.sessionId);
      const second = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[1]!.id,
      });
      expect(sessions.get(first.sessionId)).toBeNull();
      const dirty = sessions.patch(second.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Edited' },
          },
        },
      });
      expect(dirty).toMatchObject({ dirty: true, pinned: true });
      await sessions.open({ scope: 'user', libraryType: 'instrument', nodeId: nodes[0]!.id });
      expect(sessions.get(second.sessionId)?.dirty).toBe(true);

      const pinned = await sessions.open(
        { scope: 'user', libraryType: 'instrument', nodeId: nodes[2]!.id },
        true,
      );
      const preview = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[3]!.id,
      });
      for (let index = 0; index < 100; index += 1) {
        const node = nodes[index % 3 === 0 ? 1 : index % 3 === 1 ? 2 : 3]!;
        await sessions.open({ scope: 'user', libraryType: 'instrument', nodeId: node.id });
      }
      expect(sessions.get(second.sessionId)).toMatchObject({ dirty: true, pinned: true });
      expect(sessions.get(pinned.sessionId)).toMatchObject({ pinned: true });
      expect(sessions.get(preview.sessionId)).toMatchObject({ dirty: false, pinned: false });
    } finally {
      await client.close();
    }
  });

  it('saves, reverts, and reports external revision conflicts without losing drafts', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      const opened = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[0]!.id,
      });
      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Saved' },
          },
        },
      });
      expect(await sessions.save(opened.sessionId)).toMatchObject({ status: 'saved' });
      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Draft' },
          },
        },
      });
      const reverted = await sessions.revert(opened.sessionId);
      expect(reverted.document).toMatchObject({ kind: 'instrument', snapshot: { name: 'Saved' } });

      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'My Draft' },
          },
        },
      });
      await client.runForTesting((repository) => {
        const node = repository.getNode(nodes[0]!.id);
        repository.renameNode(node.id, node.revision, 'Externally Renamed');
      });
      expect(await sessions.save(opened.sessionId)).toMatchObject({ status: 'conflict' });
      expect(sessions.get(opened.sessionId)?.document).toMatchObject({
        kind: 'instrument',
        snapshot: { name: 'My Draft' },
      });

      const cancelled = await sessions.resolveConflict(opened.sessionId, 'cancel');
      expect(cancelled).toMatchObject({ status: 'conflict', dirty: true });
      expect(cancelled.document).toMatchObject({
        kind: 'instrument',
        snapshot: { name: 'My Draft' },
      });

      const overwritten = await sessions.resolveConflict(opened.sessionId, 'overwrite');
      expect(overwritten).toMatchObject({ status: 'ready', dirty: false, displayName: 'A' });
      expect((await client.getNode(nodes[0]!.id)).displayName).toBe('A');
      expect((await client.getItemPayload(nodes[0]!.id)).payloadXml).toContain('My Draft');

      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Second Draft' },
          },
        },
      });
      await client.runForTesting((repository) => {
        const node = repository.getNode(nodes[0]!.id);
        repository.renameNode(node.id, node.revision, 'Latest Name');
      });
      expect(await sessions.save(opened.sessionId)).toMatchObject({ status: 'conflict' });
      const reloaded = await sessions.resolveConflict(opened.sessionId, 'reloadLatest');
      expect(reloaded).toMatchObject({ status: 'ready', dirty: false, displayName: 'Latest Name' });
      expect(reloaded.document).toMatchObject({
        kind: 'instrument',
        snapshot: { name: 'My Draft' },
      });
    } finally {
      await client.close();
    }
  });

  it('refreshes clean organization metadata and refuses to close dirty deleted-node drafts', async () => {
    const { client, nodes, sessions } = await fixture();
    try {
      const opened = await sessions.open({
        scope: 'user',
        libraryType: 'instrument',
        nodeId: nodes[0]!.id,
      });
      const renamed = await client.renameNode(nodes[0]!.id, nodes[0]!.revision, 'Renamed in Tree');
      await sessions.reconcileUserNode(renamed.id);
      expect(sessions.get(opened.sessionId)).toMatchObject({
        displayName: 'Renamed in Tree',
        baseRevision: renamed.revision,
        dirty: false,
      });

      sessions.patch(opened.sessionId, {
        documentPatch: {
          kind: 'instrument',
          patch: {
            type: 'updateInstrument',
            assignmentId: 'library-item',
            patch: { name: 'Protected Draft' },
          },
        },
      });
      expect(sessions.getUserSessionsForNodeIds([renamed.id])).toHaveLength(1);
      expect(() => sessions.closeDeletedUserNodes([renamed.id])).toThrow(/dirty/i);
      expect(sessions.get(opened.sessionId)?.document).toMatchObject({
        kind: 'instrument',
        snapshot: { name: 'Protected Draft' },
      });

      await sessions.revert(opened.sessionId);
      expect(sessions.closeDeletedUserNodes([renamed.id])).toEqual([opened.sessionId]);
      expect(sessions.get(opened.sessionId)).toBeNull();
    } finally {
      await client.close();
    }
  });
});
