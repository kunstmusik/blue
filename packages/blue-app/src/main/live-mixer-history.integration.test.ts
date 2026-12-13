import {
  BlueData,
  BSBFileSelector,
  BSBHSlider,
  Channel,
  Effect,
  GenericInstrument,
  Parameter,
  Send,
  readLiveMixerEffectStringValue,
} from '@blue/data';
import { spawnSync } from 'node:child_process';
import { readFileSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import type { MixerRevisionReply } from '@blue/engine-client';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import type { MixerPatch } from '../shared/project-editor/contract';
import {
  assignBsbWidgetSnapshotId,
  getBsbWidgetSnapshotId,
  getMixerEntrySnapshotId,
  getMixerChannelSnapshotId,
} from '../shared/project-editor/identity';
import { createMixerSnapshot } from '../shared/project-editor/snapshot-mixer-orchestra';
import { ProjectHistory } from './project-history';
import {
  captureProjectStateXml,
  createDeferred,
  MockHistoryContext,
} from './project-history-test-support';
import { createHistoryLibraryAdapter } from './unified-library/project-history-test-support';
import { LiveMixerReconciliation, type LiveMixerIssue } from './live-mixer-reconciliation';
import { mixerEndpoint } from './live-mixer-project';
import {
  mixerStringControlTargets,
  ProjectRuntimeReconciliation,
  type CommittedRuntimeRevision,
} from './project-runtime-reconciliation';
import { writeProjectXml } from './project-file-writer';
import { ProjectSession } from './project-session';
import { createSecondaryEditorCoordinator } from './secondary-editor-coordinator';

function fixture(
  onLiveMixerCommit?: (request: CommittedRuntimeRevision) => boolean,
  hasStartupReturn = true,
) {
  const data = new BlueData();
  data.getProjectProperties().diskUseZeroDbFS = true;
  data.getProjectProperties().diskZeroDbFS = '1';
  const instrument = new GenericInstrument();
  instrument.setText('aTone oscili 0.125, 440\nblueMixerOut aTone, aTone');
  data.getArrangement().addInstrumentWithId(instrument, '1');
  data.getGlobalOrcSco().setGlobalSco('i 1 0 0.1');
  const source = new Channel();
  source.setName('1');
  source.setAssociation('1');
  data.getMixer().getChannels().push(source);
  data.getMixer().setEnabled(true);

  if (hasStartupReturn) {
    const send = new Send();
    send.setSendChannel('Room');
    getMixerEntrySnapshotId(send, 'send');
    source.getPreEffects().push(send);
    const room = new Channel();
    room.setName('Room');
    data.getMixer().getSubChannels().push(room);
  }

  const effect = new Effect();
  effect.setName('Echo');
  effect.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * 0.5');
  const decay = new Parameter();
  decay.setName('decay');
  decay.setUniqueId('decay-owner');
  decay.setAutomationEnabled(true);
  decay.addPoint(0, 0.2);
  decay.addPoint(8, 0.6);
  effect.setParameters([decay]);

  const session = new ProjectSession();
  session.replace(data, 'mixer-history.blue');
  const history = new ProjectHistory({
    session,
    reconciliation: new ProjectRuntimeReconciliation({ onLiveMixerCommit }),
  });
  history.checkpointSave();
  const context = new MockHistoryContext('mixer');
  const commit = async (label: string, patch: MixerPatch) => {
    const { documentId, revision } = session.read();
    return history.commit(
      context.nextCommitRequest(documentId!, revision, label, [{ mixer: patch }]),
    );
  };
  const undo = async () => {
    const { documentId, revision } = session.read();
    expect(await history.undo(context.nextUndoRequest(documentId!, revision))).toMatchObject({
      status: 'committed',
    });
  };
  const redo = async () => {
    const { documentId, revision } = session.read();
    expect(await history.redo(context.nextRedoRequest(documentId!, revision))).toMatchObject({
      status: 'committed',
    });
  };
  const add = () =>
    commit('Add Mixer Effect', {
      type: 'addEffectFromLibrary',
      channelId: '1',
      chain: 'pre',
      entryId: 'echo',
      libraryEffectId: '__new__',
      effectXml: effect.saveAsXML().toXml(),
      insertIndex: 0,
    });
  const mixer = () => session.read().data!.getMixer();
  const state = () => ({
    xml: captureProjectStateXml(session),
    source: mixer()
      .getChannels()[0]!
      .getPreEffects()
      .map((entry) => getMixerEntrySnapshotId(entry)),
    master: mixer()
      .getMaster()
      .getPostEffects()
      .map((entry) => getMixerEntrySnapshotId(entry)),
  });
  return { history, session, mixer, effect, commit, undo, redo, add, state };
}

describe('live Mixer effect edits in project history', () => {
  it('reconciles structural effect edits through Undo and Redo', async () => {
    const reconcile = vi.fn(() => true);
    const f = fixture(reconcile);
    await f.add();
    f.history.checkpointSave();
    const enabled = () => (f.mixer().getChannels()[0]!.getPreEffects()[0] as Effect).isEnabled();

    expect(
      await f.commit('Bypass Effect', {
        type: 'updateEffect',
        channelId: '1',
        chain: 'pre',
        entryId: 'echo',
        patch: { enabled: false },
      }),
    ).toMatchObject({ status: 'committed' });
    expect(enabled()).toBe(false);
    expect(f.history.isDirty()).toBe(true);
    await f.undo();
    expect(enabled()).toBe(true);
    expect(f.state().source[0]).toBe('echo');
    expect(f.history.isDirty()).toBe(false);
    expect(reconcile).toHaveBeenLastCalledWith(
      expect.objectContaining({
        patches: [{ historyMixerTopology: true }],
      }),
    );
    await f.redo();
    expect(enabled()).toBe(false);
    expect(f.state().source[0]).toBe('echo');
    expect(f.history.isDirty()).toBe(true);
    expect(reconcile).toHaveBeenLastCalledWith(
      expect.objectContaining({
        patches: [{ historyMixerTopology: true }],
      }),
    );
  });

  it('an open effect editor updates numeric and file values after a move and replays both', async () => {
    const requests: CommittedRuntimeRevision[] = [];
    const f = fixture((request) => {
      requests.push(request);
      return true;
    });
    const slider = new BSBHSlider();
    slider.objectName = 'decay';
    slider.id = 'decay-slider';
    slider.setValue(0.2);
    f.effect.getGraphicInterface().getRootGroup().addChild(slider);
    const file = new BSBFileSelector();
    file.id = 'delay-file';
    file.objectName = 'delayFile';
    file.fileName = 'initial.wav';
    f.effect.setCode('Sfile strcpy <delayFile>\n' + f.effect.getCode());
    f.effect.getGraphicInterface().getRootGroup().addChild(file);
    await f.add();
    const editor = createSecondaryEditorCoordinator({
      getCurrentData: () => f.session.read().data,
      getCurrentProjectRevision: () => f.session.read().revision,
      getCurrentProjectSessionId: () => f.session.read().sessionId,
      getEngineBridge: () => null,
      isBlueLiveRunning: () => false,
      syncEngineWithProjectPatch: vi.fn(),
      commitProjectDocumentPatchBatch: async (patches, meta) => {
        expect(patches).toHaveLength(1);
        const result = await f.commit(meta?.label ?? 'Update Effect', patches[0]!.mixer!);
        if (result.status !== 'committed' || !result.receipt)
          throw new Error('Effect edit did not commit');
        return result.receipt;
      },
    });
    const request = {
      ownerType: 'project' as const,
      effectId: 'echo',
      projectRef: { channelId: '1', chain: 'pre' as const, entryId: 'echo' },
    };
    expect(editor.getProjectEffectEditorSnapshot(request)?.projectRef).toEqual(request.projectRef);
    await f.commit('Move Mixer Effect', {
      type: 'moveChainEntryAcrossChains',
      fromChannelId: '1',
      fromChain: 'pre',
      toChannelId: 'master',
      toChain: 'post',
      entryId: 'echo',
      index: 0,
    });
    const moved = editor.getProjectEffectEntryByRequest(request)!;
    const widgetId = moved.entry.getGraphicInterface().getRootGroup().getChildren()[0]!.id;
    const value = () =>
      editor
        .getProjectEffectEntryByRequest(request)
        ?.entry.getGraphicInterface()
        .getRootGroup()
        .getChildren()[0]?.value;
    expect(moved.ref).toEqual({ channelId: 'master', chain: 'post', entryId: 'echo' });
    f.history.checkpointSave();
    const updated = await editor.applyProjectEffectEditorPatch({
      ...request,
      patch: {
        bsbInterface: { type: 'updateWidgetProperties', widgetId, properties: { value: 0.8 } },
      },
    });
    expect(updated?.projectRef).toEqual(moved.ref);
    expect(value()).toBeCloseTo(0.8);
    expect(f.history.read().undoLabel).toBe('Update Effect');
    await f.undo();
    expect(value()).toBeCloseTo(0.2);
    expect(f.history.isDirty()).toBe(false);
    await f.undo();
    expect(editor.getProjectEffectEntryByRequest(request)?.ref).toEqual(request.projectRef);
    await f.redo();
    await f.redo();
    expect(value()).toBeCloseTo(0.8);
    expect(editor.getProjectEffectEntryByRequest(request)?.ref).toEqual(moved.ref);

    const fileWidget = editor
      .getProjectEffectEntryByRequest(request)!
      .entry.getGraphicInterface()
      .getRootGroup()
      .getChildren()[1]!;
    const fileId = assignBsbWidgetSnapshotId(fileWidget, fileWidget.id);
    const fileValue = () =>
      readLiveMixerEffectStringValue(
        editor.getProjectEffectEntryByRequest(request)!.entry,
        fileId,
        getBsbWidgetSnapshotId,
      );
    const acceptedValues: (string | undefined)[] = [];
    const accepted = () => {
      const targets = requests.at(-1)!.patches.flatMap(mixerStringControlTargets);
      expect(targets).toEqual([{ effectId: 'echo', widgetId: fileId }]);
      acceptedValues.push(fileValue());
    };
    expect(fileValue()).toBe('initial.wav');
    expect(
      await editor.applyProjectEffectEditorPatch({
        ...request,
        patch: {
          bsbInterface: {
            type: 'updateWidgetProperties',
            widgetId: fileId,
            properties: { fileName: 'edited file.wav' },
          },
        },
      }),
    ).toMatchObject({ projectRef: moved.ref });
    accepted();
    await f.undo();
    accepted();
    await f.redo();
    accepted();
    expect(acceptedValues).toEqual(['edited file.wav', 'initial.wav', 'edited file.wav']);
  });

  it('replays moves across a Send and between strips with the saved identity, order and automation', async () => {
    const f = fixture();
    const original = f.state();
    expect(await f.add()).toMatchObject({ status: 'committed' });
    const added = f.state();
    expect(added.source).toEqual(['echo', 'send']);
    await f.commit('Reorder Mixer Effect', {
      type: 'reorderChainEntry',
      channelId: '1',
      chain: 'pre',
      from: 0,
      to: 1,
    });
    const reordered = f.state();
    expect(reordered.source).toEqual(['send', 'echo']);
    f.history.checkpointSave();
    await f.commit('Move Mixer Effect', {
      type: 'moveChainEntryAcrossChains',
      fromChannelId: '1',
      fromChain: 'pre',
      toChannelId: 'master',
      toChain: 'post',
      entryId: 'echo',
      index: 0,
    });
    const moved = f.state();
    expect(moved.source).toEqual(['send']);
    expect(moved.master).toEqual(['echo']);
    const movedEffect = f.mixer().getMaster().getPostEffects()[0] as Effect;
    expect(movedEffect.getParameters()[0]!.getUniqueId()).toBe('decay-owner');
    expect(movedEffect.getParameters()[0]!.getPoints().at(-1)).toMatchObject({
      time: 8,
      value: 0.6,
    });
    expect(f.history.isDirty()).toBe(true);
    expect(f.history.read()).toMatchObject({ length: 3, undoLabel: 'Move Mixer Effect' });
    await f.undo();
    expect(f.state()).toEqual(reordered);
    expect(f.history.isDirty()).toBe(false);
    await f.undo();
    expect(f.state()).toEqual(added);
    await f.undo();
    expect(f.state()).toEqual(original);
    for (const endpoint of [added, reordered, moved]) {
      await f.redo();
      expect(f.state()).toEqual(endpoint);
    }
  });

  it('keeps equal-named instances independent and keeps an unused clipboard or drop out of history', async () => {
    const f = fixture();
    await f.add();
    const added = f.state();
    await f.commit('Duplicate Mixer Effect', {
      type: 'duplicateChainEntry',
      channelId: '1',
      chain: 'pre',
      entryId: 'echo',
      newEntryId: 'copy',
    });
    const duplicate = f.state();
    expect(duplicate.source).toEqual(['echo', 'copy', 'send']);
    const [a, b] = f.mixer().getChannels()[0]!.getPreEffects() as Effect[];
    expect(a!.getParameters()[0]).not.toBe(b!.getParameters()[0]);
    await f.undo();
    f.history.checkpointSave();
    for (const patch of [
      { type: 'copyChainEntry', channelId: '1', chain: 'pre', entryId: 'echo' },
      {
        type: 'moveChainEntryAcrossChains',
        fromChannelId: '1',
        fromChain: 'pre',
        toChannelId: '1',
        toChain: 'pre',
        entryId: 'echo',
        index: 0,
      },
    ] satisfies MixerPatch[]) {
      await f.commit('Unchanged gesture', patch);
      expect(f.state()).toEqual(added);
      expect(f.history.read()).toMatchObject({ length: 2, canRedo: true });
      expect(f.history.isDirty()).toBe(false);
    }
    await f.redo();
    expect(f.state()).toEqual(duplicate);
    await f.commit('Remove Mixer Effect', {
      type: 'removeChainEntry',
      channelId: '1',
      chain: 'pre',
      entryId: 'echo',
    });
    const removed = f.state();
    expect(removed.source).toEqual(['copy', 'send']);
    await f.undo();
    expect(f.state()).toEqual(duplicate);
    await f.redo();
    expect(f.state()).toEqual(removed);
  });

  it('cuts and pastes as two independent gestures, including a mixed effect and Send clipboard', async () => {
    const f = fixture();
    await f.add();
    const beforeCut = f.state();
    const { channels, subChannels } = createMixerSnapshot(f.mixer());
    const entries = channels[0]!.preChain.map((entry) =>
      entry.kind === 'send' ? { ...entry, sendChannel: 'Master' } : entry,
    );
    await f.commit('Cut Mixer Effect', {
      type: 'removeChainEntry',
      channelId: '1',
      chain: 'pre',
      entryId: 'echo',
    });
    const cut = f.state();
    expect(f.history.read().undoLabel).toBe('Cut Mixer Effect');
    await f.commit('Paste Mixer Effect', {
      type: 'pasteChainEntries',
      channelId: subChannels[0]!.id,
      chain: 'post',
      index: 0,
      payload: { sourceKind: 'project', entries },
      newEntryIds: ['pasted-echo', 'pasted-send'],
    });
    const pasted = f.state();
    expect(
      f
        .mixer()
        .getSubChannels()[0]!
        .getPostEffects()
        .map((entry) => getMixerEntrySnapshotId(entry)),
    ).toEqual(['pasted-echo', 'pasted-send']);
    expect(f.history.read()).toMatchObject({ length: 3, undoLabel: 'Paste Mixer Effect' });
    await f.undo();
    expect(f.state()).toEqual(cut);
    await f.undo();
    expect(f.state()).toEqual(beforeCut);
    await f.redo();
    await f.redo();
    expect(f.state()).toEqual(pasted);
  });
});

it('replays an empty Room, Library insert and Send with the same editor identities', async () => {
  const revisions: CommittedRuntimeRevision[] = [];
  const f = fixture((request) => {
    revisions.push(request);
    return true;
  }, false);
  const initial = f.state().xml;
  const room = () => f.mixer().getSubChannels()[0]!;
  expect(
    await f.commit('Add Subchannel', {
      type: 'addSubChannel',
      channelId: 'room-live',
      name: 'Room',
    }),
  ).toMatchObject({ status: 'committed' });
  const emptyRoom = f.state().xml;
  expect(getMixerChannelSnapshotId(room())).toBe('room-live');
  expect(room().getOutChannel()).toBe('Master');
  expect(room().getPreEffects()).toHaveLength(0);
  expect(room().getPostEffects()).toHaveLength(0);

  const library = createHistoryLibraryAdapter(f);
  const { sessionId, revision } = f.session.read();
  const target = {
    kind: 'effectChain' as const,
    projectSessionId: sessionId,
    projectRevision: revision,
    channelId: 'room-live',
    chain: 'pre' as const,
    insertIndex: 0,
    chainRevision: '',
  };
  expect(library.validateTransferTarget(target, 'effect')).toBeNull();
  const effect = await library.applyInsertion({
    key: { scope: 'user', libraryType: 'effect', nodeId: 'room-delay' },
    mode: 'independent',
    payloadXml: f.effect.saveAsXML().toXml(),
    target: {
      libraryType: 'effect',
      label: 'Room Pre',
      valid: true,
      projectSessionId: target.projectSessionId,
      targetRevision: String(target.projectRevision),
      channelId: target.channelId,
      chain: target.chain,
      insertIndex: target.insertIndex,
    },
  });
  const withEffect = f.state().xml;
  expect(getMixerEntrySnapshotId(room().getPreEffects()[0]!)).toBe(effect.insertedIdentity);

  expect(
    await f.commit('Add Send', {
      type: 'addSend',
      channelId: '1',
      chain: 'post',
      entryId: 'lead-room',
      sendChannel: 'Room',
      level: 0.4,
    }),
  ).toMatchObject({ status: 'committed' });
  const withSend = f.state().xml;
  f.history.checkpointSave();
  const saved = BlueData.loadFromString(withSend);
  expect(saved.getMixer().getSubChannels()[0]!.getName()).toBe('Room');
  expect((saved.getMixer().getSubChannels()[0]!.getPreEffects()[0] as Effect).getName()).toBe(
    'Echo',
  );
  expect((saved.getMixer().getChannels()[0]!.getPostEffects()[0] as Send).getSendChannel()).toBe(
    'Room',
  );

  for (const expected of [withEffect, emptyRoom, initial]) {
    await f.undo();
    expect(f.state().xml).toBe(expected);
    expect(f.history.isDirty()).toBe(true);
  }
  for (const expected of [emptyRoom, withEffect, withSend]) {
    await f.redo();
    expect(f.state().xml).toBe(expected);
    expect(getMixerChannelSnapshotId(room())).toBe('room-live');
  }
  expect(getMixerEntrySnapshotId(room().getPreEffects()[0]!)).toBe(effect.insertedIdentity);
  expect(getMixerEntrySnapshotId(f.mixer().getChannels()[0]!.getPostEffects()[0]!)).toBe(
    'lead-room',
  );
  expect(f.history.isDirty()).toBe(false);
  expect(revisions.length).toBeGreaterThanOrEqual(9);
});

it('routes library drop, Cut and Paste through the canonical ledger and rejects a stale destination', async () => {
  const f = fixture();
  const adapter = createHistoryLibraryAdapter(f);
  const libraryEffect = new Effect();
  libraryEffect.setName('Library echo');
  const key = { scope: 'user', libraryType: 'effect', nodeId: 'rack-echo' } as const;
  const target = () => ({
    libraryType: 'effect' as const,
    label: 'Master post',
    valid: true,
    projectSessionId: f.session.read().sessionId,
    targetRevision: String(f.session.read().revision),
    channelId: 'master',
    chain: 'post' as const,
    insertIndex: 0,
  });
  const input = {
    key,
    mode: 'independent' as const,
    payloadXml: libraryEffect.saveAsXML().toXml(),
  };
  const first = target();
  const dropped = await adapter.applyInsertion({ ...input, target: first });
  expect(f.history.read()).toMatchObject({ length: 1, undoLabel: 'Add Mixer Effect' });
  const initial = f.state();
  expect(initial.master).toEqual([dropped.insertedIdentity]);
  expect(() => adapter.applyInsertion({ ...input, target: first })).toThrow();
  expect(f.state()).toEqual(initial);
  expect(f.history.read().length).toBe(1);
  const source = {
    scope: 'projectOwned' as const,
    libraryType: 'effect' as const,
    projectSessionId: first.projectSessionId,
    locator: {
      kind: 'effect' as const,
      entryId: dropped.insertedIdentity,
      channelId: 'master',
      chain: 'post' as const,
    },
  };
  const ticket = adapter.previewDelete(source);
  await adapter.deleteProjectItem(source, ticket.confirmationToken, 'cut');
  expect(f.history.read()).toMatchObject({ length: 2, undoLabel: 'Cut Mixer Effect' });
  expect(f.state().master).toEqual([]);
  const pasted = await adapter.applyInsertion({ ...input, fromClipboard: true, target: target() });
  expect(f.history.read()).toMatchObject({ length: 3, undoLabel: 'Paste Mixer Effect' });
  expect(pasted.insertedIdentity).not.toBe(dropped.insertedIdentity);
  const final = f.state();
  await f.undo();
  expect(f.state().master).toEqual([]);
  await f.undo();
  expect(f.state()).toEqual(initial);
  await f.redo();
  await f.redo();
  expect(f.state()).toEqual(final);
});

async function checkSavedChain(renderAudio: boolean) {
  let onCommit: ((request: CommittedRuntimeRevision) => boolean) | undefined;
  const f = fixture((request) => onCommit?.(request) ?? false);
  await f.add();
  const original = f.state();
  const initial = f.session.read();
  const endpoint = mixerEndpoint(initial.data!, []);
  const owners = new Map(
    endpoint.flatMap((site) => site.entries).map((entry, token) => [entry.id, { entry, token }]),
  );
  const held = createDeferred<MixerRevisionReply>();
  const client = {
    getMixerRevisionStatus: vi.fn(),
    prepareMixerRevision: vi.fn(() => held.promise),
    publishMixerRevision: vi.fn(),
    cancelMixerRevision: vi.fn(),
    inspectMixerRevision: vi.fn(),
  };
  const issues: LiveMixerIssue[] = [];
  const live = new LiveMixerReconciliation({
    documentId: initial.documentId!,
    revision: initial.revision,
    endpoint,
    owners,
    status: {
      configured: true,
      ready: true,
      tail: true,
      cold: false,
      engineGeneration: 1n,
      audibleRevision: 0n,
      maxSites: 512,
      maxEntries: 2048,
      maxReceipts: 128,
    },
    client,
    onIssue: (issue) => issues.push(issue),
    isCurrent: () => true,
  });
  onCommit = (request) =>
    live.commit(request.revision, mixerEndpoint(f.session.read().data!, live.siteOrder));
  const directory = mkdtempSync(join(tmpdir(), 'blue-live-mixer-save-'));
  const render = (csd: string, name: string) => {
    writeFileSync(join(directory, name + '.csd'), csd);
    const output = spawnSync(
      'csound',
      ['-d', '-m0', '--format=wav:double', '-o', name + '.wav', name + '.csd'],
      { cwd: directory, encoding: 'utf8' },
    );
    expect(output.status, output.stderr ?? output.error?.message).toBe(0);
    return decodeWavFile(join(directory, name + '.wav'));
  };
  const save = (name: string) => {
    const current = f.session.read();
    const file = join(directory, name + '.blue');
    writeProjectXml(file, current.data!.saveToString());
    f.history.checkpointSave(current.stateId!);
    return BlueData.loadFromString(readFileSync(file, 'utf8'));
  };
  try {
    const priorDisk = initial.data!.toDiskCSD();
    await f.commit('Reorder Mixer Effect', {
      type: 'reorderChainEntry',
      channelId: '1',
      chain: 'pre',
      from: 0,
      to: 1,
    });
    expect(client.prepareMixerRevision).toHaveBeenCalledTimes(1);
    const authored = f.state();
    const expectedDisk = f.session.read().data!.toDiskCSD();
    const pending = save('pending');
    expect(pending.toDiskCSD()).toBe(expectedDisk);
    expect(pending.getMixer().getChannels()[0]!.getPreEffects()[0]).toBeInstanceOf(Send);
    held.resolve({
      ok: true,
      receipt: { outcome: 'failed', audibleRevision: 0n, detail: 'Effect initialization failed' },
    });
    await live.settled();
    expect(issues.at(-1)?.detail).toBeTruthy();
    expect(client.publishMixerRevision).not.toHaveBeenCalled();
    const refused = save('refused');
    expect(refused.toDiskCSD()).toBe(expectedDisk);
    if (renderAudio) {
      const expected = render(expectedDisk, 'authored');
      expect(expected.samples.some((sample) => Math.abs(sample) > 0.01)).toBe(true);
      assertExactRenderAudio(expected, render(pending.toDiskCSD(), 'pending'));
      assertExactRenderAudio(expected, render(refused.toDiskCSD(), 'refused'));
      const previous = render(priorDisk, 'previous');
      expect(() => assertExactRenderAudio(expected, previous)).toThrow(/sample/i);
    }
    expect(f.state()).toEqual(authored);
    expect(f.history.isDirty()).toBe(false);
    await f.undo();
    await live.settled();
    expect(f.state()).toEqual(original);
    expect(f.history.isDirty()).toBe(true);
    expect(issues.at(-1)?.detail).toBeNull();
  } finally {
    live.close();
    rmSync(directory, { recursive: true, force: true });
  }
}

it('saves authored order during pending and refused adoption and restores the audible order with Undo', () =>
  checkSavedChain(false));

it.runIf(
  process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1' ||
    process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1',
)('renders pending and refused saves sample-for-sample as the authored mixer in stock Csound', () =>
  checkSavedChain(true),
);
