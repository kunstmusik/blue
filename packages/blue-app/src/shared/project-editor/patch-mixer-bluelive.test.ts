import { describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  Channel,
  Effect,
  GenericInstrument,
  Parameter,
  Send,
  createModernProject,
} from '@blue/data';
import { ProjectSession } from '../../main/project-session';
import { ProjectHistory } from '../../main/project-history';
import { BlueLiveTriggerController } from '../../main/blue-live-trigger-controller';
import { ProjectRuntimeReconciliation } from '../../main/project-runtime-reconciliation';
import { FakeBlueLiveEngine } from '../../renderer/tests/helpers/blue-live-trigger-harness';
import {
  FakePublicationRecorder,
  MockHistoryContext,
} from '../../main/project-history-test-support';
import { applyProjectDocumentPatch } from './patch-document';
import { createProjectEditorSnapshot } from './snapshot-score';
import { getMixerChannelSnapshotId, getMixerEntrySnapshotId } from './identity';
import type { MixerChainClipboardPayload } from './contract';

/**
 * T119: mixer duplicate/paste insertion identities. The renderer allocates
 * fresh entry IDs once in the patch intent (see the project-store
 * normalization); these tests prove main adopts exactly those IDs for the
 * canonical model and that the IDs survive undo/redo and remain usable for
 * remove-by-entryId afterwards.
 */

function createMixerProject() {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setName('Lead');
  data.getArrangement().addInstrument(instrument, '1');
  const channel = new Channel();
  channel.setName('Lead Channel');
  channel.setAssociation('1');
  data.getMixer().getChannels().splice(0, 0, channel);
  return { data, channelId: getMixerChannelSnapshotId(channel) };
}

function createLibraryEffectXml(name = 'Delay'): string {
  const effect = new Effect();
  effect.setName(name);
  effect.setCode('aout = ain * 0.5');
  effect.setEnabled(true);
  effect.setNumIns(1);
  effect.setNumOuts(1);
  return effect.saveAsXML().toXml();
}

function clipboardEffectEntry(name: string) {
  return {
    entryId: `clipboard-${name}`,
    kind: 'effect' as const,
    effectXml: createLibraryEffectXml(name),
    name,
    enabled: true,
    numIns: 1,
    numOuts: 1,
    style: 'CLASSIC' as const,
    code: 'aout = ain',
    comments: '',
    editEnabled: false,
    gridSettings: { xMin: 0, xMax: 1, yMin: 0, yMax: 1 },
    objectNames: [],
    widgets: [],
    widgetTree: { type: 'bsbCanvas', children: [] },
    udos: [],
  };
}

function clipboardSendEntry(entryId: string) {
  return { entryId, kind: 'send' as const, sendChannel: 'Master', level: 0.25, enabled: true };
}

function preChainEntries(data: BlueData) {
  const snapshot = createProjectEditorSnapshot(data, null);
  return snapshot.mixer?.channels.find((entry) => entry.name === 'Lead Channel')?.preChain ?? [];
}

function setupHistory(data: BlueData) {
  const session = new ProjectSession();
  session.replace(data, '/tmp/mixer-identity.blue');
  const recorder = new FakePublicationRecorder();
  const history = new ProjectHistory({ session, publishUpdated: (evt) => recorder.record(evt) });
  const context = new MockHistoryContext('ctx-mixer-identity');
  const docId = session.read().documentId!;
  const live = () => session.read().data!;
  return { session, history, context, docId, live, recorder };
}

function setupCompiledEntry(data: BlueData) {
  const source = data.getMixer().getChannels()[0]!.getPreEffects()[0]!;
  if (source instanceof Effect) source.setParameters([new Parameter()]);
  source.getParameters()[0]!.setCompilationVarName('gk_blue_auto1');
  const fixture = setupHistory(data);
  const checkChannels = () =>
    expect(
      fixture
        .live()
        .getMixer()
        .getChannels()[0]!
        .getPreEffects()
        .map((entry) => entry.getParameters()[0]!.getCompilationVarName()),
    ).toEqual(['gk_blue_auto1', null]);

  return { ...fixture, checkChannels };
}

describe('mixer duplicate/paste identity adoption through project history (T119)', () => {
  it('adopts the renderer duplicate id canonically and keeps it stable across undo/redo', async () => {
    const { data, channelId } = createMixerProject();
    applyProjectDocumentPatch(data, {
      mixer: {
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: 'library-effect-1',
        effectXml: createLibraryEffectXml('Reverb'),
        entryId: 'source',
      },
    });
    const { history, context, docId, live, checkChannels } = setupCompiledEntry(data);

    const commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Duplicate Mixer Chain Entry', [
        {
          mixer: {
            type: 'duplicateChainEntry',
            channelId,
            chain: 'pre',
            entryId: 'source',
            newEntryId: 'dup-effect-1',
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');

    let entries = preChainEntries(live());
    expect(entries).toHaveLength(2);
    expect(entries[1]?.entryId).toBe('dup-effect-1');
    expect(entries[1]?.projectRef?.entryId).toBe('dup-effect-1');
    checkChannels();

    const undo = await history.undo(context.nextUndoRequest(docId, 1));
    expect(undo.status).toBe('committed');
    expect(preChainEntries(live())).toHaveLength(1);

    const redo = await history.redo(context.nextRedoRequest(docId, 2));
    expect(redo.status).toBe('committed');
    entries = preChainEntries(live());
    expect(entries[1]?.entryId).toBe('dup-effect-1');
    expect(entries[1]?.projectRef?.entryId).toBe('dup-effect-1');
    checkChannels();
  });

  it('adopts the renderer duplicate id for a send and keeps it stable across undo/redo', async () => {
    const { data, channelId } = createMixerProject();
    applyProjectDocumentPatch(data, {
      mixer: {
        type: 'addSend',
        channelId,
        chain: 'pre',
        sendChannel: 'Master',
        level: 0.4,
        entryId: 'source-send',
      },
    });
    const { history, context, docId, live, checkChannels } = setupCompiledEntry(data);

    const commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Duplicate Mixer Chain Entry', [
        {
          mixer: {
            type: 'duplicateChainEntry',
            channelId,
            chain: 'pre',
            entryId: 'source-send',
            newEntryId: 'dup-send-1',
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');
    expect(preChainEntries(live())[1]?.entryId).toBe('dup-send-1');
    checkChannels();
    expect(preChainEntries(live())[1]?.kind).toBe('send');

    await history.undo(context.nextUndoRequest(docId, 1));
    expect(preChainEntries(live())).toHaveLength(1);

    await history.redo(context.nextRedoRequest(docId, 2));
    expect(preChainEntries(live())[1]?.entryId).toBe('dup-send-1');
    checkChannels();
  });

  it('adopts fresh ids for a two-effect paste and keeps them stable across undo/redo', async () => {
    const { data, channelId } = createMixerProject();
    const { history, context, docId, live } = setupHistory(data);

    const payload: MixerChainClipboardPayload = {
      sourceKind: 'project',
      entries: [clipboardEffectEntry('Chorus'), clipboardEffectEntry('Phaser')],
    };

    const commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Paste Mixer Chain Entries', [
        {
          mixer: {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            payload,
            newEntryIds: ['paste-effect-1', 'paste-effect-2'],
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');

    let entries = preChainEntries(live());
    expect(entries).toHaveLength(2);
    expect(entries[0]?.entryId).toBe('paste-effect-1');
    expect(entries[0]?.projectRef?.entryId).toBe('paste-effect-1');
    expect(entries[1]?.entryId).toBe('paste-effect-2');
    expect(entries[1]?.projectRef?.entryId).toBe('paste-effect-2');

    await history.undo(context.nextUndoRequest(docId, 1));
    expect(preChainEntries(live())).toHaveLength(0);

    await history.redo(context.nextRedoRequest(docId, 2));
    entries = preChainEntries(live());
    expect(entries.map((entry) => entry.entryId)).toEqual(['paste-effect-1', 'paste-effect-2']);
  });

  it('adopts the renderer paste id for a send and keeps it stable across undo/redo', async () => {
    const { data, channelId } = createMixerProject();
    const { history, context, docId, live } = setupHistory(data);

    const payload: MixerChainClipboardPayload = {
      sourceKind: 'project',
      entries: [clipboardSendEntry('clipboard-send-1')],
    };
    const commit = await history.commit(
      context.nextCommitRequest(docId, 0, 'Paste Mixer Chain Entries', [
        {
          mixer: {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            payload,
            newEntryIds: ['paste-send-1'],
          },
        },
      ]),
    );
    expect(commit.status).toBe('committed');
    expect(preChainEntries(live())[0]?.entryId).toBe('paste-send-1');
    expect(preChainEntries(live())[0]?.kind).toBe('send');

    await history.undo(context.nextUndoRequest(docId, 1));
    await history.redo(context.nextRedoRequest(docId, 2));
    expect(preChainEntries(live())[0]?.entryId).toBe('paste-send-1');
  });

  it('keeps repeated pastes distinct and stable across undo/redo', async () => {
    const { data, channelId } = createMixerProject();
    const { history, context, docId, live } = setupHistory(data);

    const payload: MixerChainClipboardPayload = {
      sourceKind: 'project',
      entries: [clipboardEffectEntry('Echo')],
    };

    await history.commit(
      context.nextCommitRequest(docId, 0, 'Paste Mixer Chain Entries', [
        {
          mixer: {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            payload,
            newEntryIds: ['paste-a'],
          },
        },
      ]),
    );
    const second = await history.commit(
      context.nextCommitRequest(docId, 1, 'Paste Mixer Chain Entries', [
        {
          mixer: {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            payload,
            newEntryIds: ['paste-b'],
          },
        },
      ]),
    );
    expect(second.status).toBe('committed');

    let ids = preChainEntries(live()).map((entry) => entry.entryId);
    expect(ids).toEqual(['paste-a', 'paste-b']);

    await history.undo(context.nextUndoRequest(docId, 2));
    ids = preChainEntries(live()).map((entry) => entry.entryId);
    expect(ids).toEqual(['paste-a']);

    await history.redo(context.nextRedoRequest(docId, 3));
    ids = preChainEntries(live()).map((entry) => entry.entryId);
    expect(ids).toEqual(['paste-a', 'paste-b']);
  });

  it('keeps the adopted duplicate id usable for removeChainEntry after acknowledgement', async () => {
    const { data, channelId } = createMixerProject();
    applyProjectDocumentPatch(data, {
      mixer: {
        type: 'addEffectFromLibrary',
        channelId,
        chain: 'pre',
        libraryEffectId: 'library-effect-1',
        effectXml: createLibraryEffectXml('Reverb'),
        entryId: 'source',
      },
    });
    const { history, context, docId, live } = setupHistory(data);

    await history.commit(
      context.nextCommitRequest(docId, 0, 'Duplicate Mixer Chain Entry', [
        {
          mixer: {
            type: 'duplicateChainEntry',
            channelId,
            chain: 'pre',
            entryId: 'source',
            newEntryId: 'dup-effect-1',
          },
        },
      ]),
    );

    // The renderer removes the duplicate by the same id it generated.
    const remove = await history.commit(
      context.nextCommitRequest(docId, 1, 'Remove Mixer Chain Entry', [
        { mixer: { type: 'removeChainEntry', channelId, chain: 'pre', entryId: 'dup-effect-1' } },
      ]),
    );
    expect(remove.status).toBe('committed');
    expect(preChainEntries(live())).toHaveLength(1);

    // Undoing the removal brings the duplicate back with its original id.
    await history.undo(context.nextUndoRequest(docId, 2));
    expect(preChainEntries(live())[1]?.entryId).toBe('dup-effect-1');
  });

  it('keeps the adopted paste id usable for removeChainEntry of a send after acknowledgement', async () => {
    const { data, channelId } = createMixerProject();
    const { history, context, docId, live } = setupHistory(data);

    const payload: MixerChainClipboardPayload = {
      sourceKind: 'project',
      entries: [clipboardSendEntry('clipboard-send-1')],
    };
    await history.commit(
      context.nextCommitRequest(docId, 0, 'Paste Mixer Chain Entries', [
        {
          mixer: {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            payload,
            newEntryIds: ['paste-send-1'],
          },
        },
      ]),
    );

    const remove = await history.commit(
      context.nextCommitRequest(docId, 1, 'Remove Mixer Chain Entry', [
        { mixer: { type: 'removeChainEntry', channelId, chain: 'pre', entryId: 'paste-send-1' } },
      ]),
    );
    expect(remove.status).toBe('committed');
    expect(preChainEntries(live())).toHaveLength(0);

    await history.undo(context.nextUndoRequest(docId, 2));
    expect(preChainEntries(live())[0]?.entryId).toBe('paste-send-1');
  });

  describe('meter presentation patches (T010)', () => {
    it('applies setMeterEnabled and returns false on same value', () => {
      const data = new BlueData();
      expect(data.getMixer().isEnableMeters()).toBe(true);

      // Same value no-op
      expect(
        applyProjectDocumentPatch(data, { mixer: { type: 'setMeterEnabled', value: true } }),
      ).toBe(false);
      expect(data.getMixer().isEnableMeters()).toBe(true);

      // Value change
      expect(
        applyProjectDocumentPatch(data, { mixer: { type: 'setMeterEnabled', value: false } }),
      ).toBe(true);
      expect(data.getMixer().isEnableMeters()).toBe(false);
    });

    it('applies setMeterProfile and returns false on same value or invalid key', () => {
      const data = new BlueData();
      expect(data.getMixer().getMeterProfileKey()).toBe('peak-rms-mixing-plus-6');

      // Same value no-op
      expect(
        applyProjectDocumentPatch(data, {
          mixer: { type: 'setMeterProfile', value: 'peak-rms-mixing-plus-6' },
        }),
      ).toBe(false);

      // Change value
      expect(
        applyProjectDocumentPatch(data, {
          mixer: { type: 'setMeterProfile', value: 'k14-rms-peak' },
        }),
      ).toBe(true);
      expect(data.getMixer().getMeterProfileKey()).toBe('k14-rms-peak');

      // Invalid key rejection throws Error from validateProjectDocumentPatch
      expect(() =>
        applyProjectDocumentPatch(data, {
          mixer: { type: 'setMeterProfile', value: 'invalid-key' as any },
        }),
      ).toThrow();
      expect(data.getMixer().getMeterProfileKey()).toBe('k14-rms-peak');
    });

    it('round-trips setMeterEnabled and setMeterProfile through ProjectHistory', async () => {
      const { data } = createMixerProject();
      const { history, context, docId, live } = setupHistory(data);

      expect(live().getMixer().isEnableMeters()).toBe(true);
      expect(live().getMixer().getMeterProfileKey()).toBe('peak-rms-mixing-plus-6');

      // Commit Disable Meters
      const commitDisable = await history.commit(
        context.nextCommitRequest(docId, 0, 'Disable Meters', [
          { mixer: { type: 'setMeterEnabled', value: false } },
        ]),
      );
      expect(commitDisable.status).toBe('committed');
      expect(live().getMixer().isEnableMeters()).toBe(false);

      // Commit Set Meter Profile
      const commitProfile = await history.commit(
        context.nextCommitRequest(docId, 1, 'Set Meter Profile', [
          { mixer: { type: 'setMeterProfile', value: 'k20-rms-peak' } },
        ]),
      );
      expect(commitProfile.status).toBe('committed');
      expect(live().getMixer().getMeterProfileKey()).toBe('k20-rms-peak');

      // Undo Set Meter Profile
      const undoProfile = await history.undo(context.nextUndoRequest(docId, 2));
      expect(undoProfile.status).toBe('committed');
      expect(live().getMixer().getMeterProfileKey()).toBe('peak-rms-mixing-plus-6');
      expect(live().getMixer().isEnableMeters()).toBe(false);

      // Undo Disable Meters
      const undoDisable = await history.undo(context.nextUndoRequest(docId, 3));
      expect(undoDisable.status).toBe('committed');
      expect(live().getMixer().isEnableMeters()).toBe(true);

      // Redo Disable Meters
      const redoDisable = await history.redo(context.nextRedoRequest(docId, 4));
      expect(redoDisable.status).toBe('committed');
      expect(live().getMixer().isEnableMeters()).toBe(false);
    });
  });

  describe('channel stereo panning patches (T029, T030, T033)', () => {
    it('applies stereo pan fields and returns true on change, false on no-op', () => {
      const { data, channelId } = createMixerProject();
      const channel = data.getMixer().getChannels()[0]!;
      expect(channel.getStereoPanMode()).toBe('balance');
      expect(channel.getPanWidth()).toBe(1.0);
      expect(channel.getDualPanLeft()).toBe(0.0);
      expect(channel.getDualPanRight()).toBe(1.0);

      // Same value no-op
      expect(
        applyProjectDocumentPatch(data, {
          mixer: { type: 'updateChannel', channelId, patch: { stereoPanMode: 'balance' } },
        }),
      ).toBe(false);

      // Change mode
      expect(
        applyProjectDocumentPatch(data, {
          mixer: { type: 'updateChannel', channelId, patch: { stereoPanMode: 'stereoPan' } },
        }),
      ).toBe(true);
      expect(channel.getStereoPanMode()).toBe('stereoPan');

      // Change width
      expect(
        applyProjectDocumentPatch(data, {
          mixer: { type: 'updateChannel', channelId, patch: { panWidth: 0.6 } },
        }),
      ).toBe(true);
      expect(channel.getPanWidth()).toBe(0.6);

      // Change dual left and right
      expect(
        applyProjectDocumentPatch(data, {
          mixer: {
            type: 'updateChannel',
            channelId,
            patch: { dualPanLeft: 0.3, dualPanRight: 0.7 },
          },
        }),
      ).toBe(true);
      expect(channel.getDualPanLeft()).toBe(0.3);
      expect(channel.getDualPanRight()).toBe(0.7);

      // Invalid range throws and leaves channel intact
      expect(() =>
        applyProjectDocumentPatch(data, {
          mixer: { type: 'updateChannel', channelId, patch: { panWidth: 2.0 } },
        }),
      ).toThrow();
      expect(channel.getPanWidth()).toBe(0.6);
    });

    it('round-trips stereo pan patches through ProjectHistory with semantic labels', async () => {
      const { data, channelId } = createMixerProject();
      const { history, context, docId, live } = setupHistory(data);

      const targetChannel = () => live().getMixer().getChannels()[0]!;
      expect(targetChannel().getStereoPanMode()).toBe('balance');
      expect(targetChannel().getPanWidth()).toBe(1.0);

      // Commit Set Channel Pan Mode
      const commitMode = await history.commit(
        context.nextCommitRequest(docId, 0, 'Set Channel Pan Mode', [
          { mixer: { type: 'updateChannel', channelId, patch: { stereoPanMode: 'stereoPan' } } },
        ]),
      );
      expect(commitMode.status).toBe('committed');
      expect(targetChannel().getStereoPanMode()).toBe('stereoPan');

      // Commit Set Channel Pan Width
      const commitWidth = await history.commit(
        context.nextCommitRequest(docId, 1, 'Set Channel Pan Width', [
          { mixer: { type: 'updateChannel', channelId, patch: { panWidth: 0.5 } } },
        ]),
      );
      expect(commitWidth.status).toBe('committed');
      expect(targetChannel().getPanWidth()).toBe(0.5);

      // Commit Set Channel Left Pan
      const commitLeft = await history.commit(
        context.nextCommitRequest(docId, 2, 'Set Channel Left Pan', [
          { mixer: { type: 'updateChannel', channelId, patch: { dualPanLeft: 0.25 } } },
        ]),
      );
      expect(commitLeft.status).toBe('committed');
      expect(targetChannel().getDualPanLeft()).toBe(0.25);

      // Commit Set Channel Right Pan
      const commitRight = await history.commit(
        context.nextCommitRequest(docId, 3, 'Set Channel Right Pan', [
          { mixer: { type: 'updateChannel', channelId, patch: { dualPanRight: 0.75 } } },
        ]),
      );
      expect(commitRight.status).toBe('committed');
      expect(targetChannel().getDualPanRight()).toBe(0.75);

      // Undo Right Pan
      const undoRight = await history.undo(context.nextUndoRequest(docId, 4));
      expect(undoRight.status).toBe('committed');
      expect(targetChannel().getDualPanRight()).toBe(1.0);

      // Undo Left Pan
      const undoLeft = await history.undo(context.nextUndoRequest(docId, 5));
      expect(undoLeft.status).toBe('committed');
      expect(targetChannel().getDualPanLeft()).toBe(0.0);

      // Undo Width
      const undoWidth = await history.undo(context.nextUndoRequest(docId, 6));
      expect(undoWidth.status).toBe('committed');
      expect(targetChannel().getPanWidth()).toBe(1.0);

      // Undo Mode
      const undoMode = await history.undo(context.nextUndoRequest(docId, 7));
      expect(undoMode.status).toBe('committed');
      expect(targetChannel().getStereoPanMode()).toBe('balance');

      // Redo Mode
      const redoMode = await history.redo(context.nextRedoRequest(docId, 8));
      expect(redoMode.status).toBe('committed');
      expect(targetChannel().getStereoPanMode()).toBe('stereoPan');
    });
  });
});

it('keeps moved Send automation attached and gives copies fresh parameter owners', async () => {
  const { data, channelId } = createMixerProject();
  const channel = data.getMixer().getChannels()[0]!;
  const send = new Send();
  send.setLevel(0.4);
  send.setEnabled(false);
  const parameter = send.getLevelParameter();
  parameter.setPoints([
    { time: 0, value: 0.15 },
    { time: 2, value: 0.8 },
  ]);
  parameter.setAutomationEnabled(true);
  getMixerEntrySnapshotId(send, 'automated-source');
  channel.getPreEffects().push(send);
  const room = new Channel();
  room.setName('Room');
  getMixerChannelSnapshotId(room, 'room');
  data.getMixer().getSubChannels().push(room);
  const { history, context, docId, live, session } = setupHistory(data);
  history.checkpointSave();
  const commit = (
    label: string,
    mixer: NonNullable<Parameters<typeof applyProjectDocumentPatch>[1]['mixer']>,
  ) =>
    history.commit(context.nextCommitRequest(docId, session.read().revision, label, [{ mixer }]));
  const canonical = () => live().getMixer();
  const clipboard = preChainEntries(live())[0]!;
  expect(clipboard).toMatchObject({ kind: 'send', sendXml: expect.stringContaining('parameter') });
  expect(
    await commit('Copy Send', {
      type: 'copyChainEntry',
      channelId,
      chain: 'pre',
      entryId: 'automated-source',
    }),
  ).toMatchObject({ status: 'unchanged' });
  expect(history.isDirty()).toBe(false);
  expect(
    await commit('Duplicate Send', {
      type: 'duplicateChainEntry',
      channelId,
      chain: 'pre',
      entryId: 'automated-source',
      newEntryId: 'duplicate',
    }),
  ).toMatchObject({ status: 'committed' });
  expect(
    await commit('Paste Send', {
      type: 'pasteChainEntries',
      channelId: 'room',
      chain: 'pre',
      payload: { sourceKind: 'project', entries: [clipboard] },
      newEntryIds: ['pasted'],
    }),
  ).toMatchObject({ status: 'committed' });
  const original = canonical().getChannels()[0]!.getPreEffects()[0] as Send;
  const duplicate = canonical().getChannels()[0]!.getPreEffects()[1] as Send;
  const pasted = canonical().getSubChannels()[0]!.getPreEffects()[0] as Send;
  expect(original.getLevelParameter().isAutomationEnabled()).toBe(true);
  expect(original.getLevelParameter().getValue(2)).toBe(0.8);
  for (const copy of [duplicate, pasted]) {
    expect(copy).not.toBe(original);
    expect(copy.isEnabled()).toBe(false);
    expect(copy.getLevel()).toBe(0.4);
    expect(copy.getLevelParameter().isAutomationEnabled()).toBe(false);
    expect(copy.getLevelParameter().getValue(2)).toBe(0.4);
    expect(copy.getLevelParameter().getPoints()).toEqual(parameter.getPoints());
  }
  expect(
    new Set([original, duplicate, pasted].map((item) => item.getLevelParameter().getUniqueId()))
      .size,
  ).toBe(3);

  const pastedId = pasted.getLevelParameter().getUniqueId();
  await history.undo(context.nextUndoRequest(docId, session.read().revision));
  await history.undo(context.nextUndoRequest(docId, session.read().revision));
  expect(history.isDirty()).toBe(false);
  await history.redo(context.nextRedoRequest(docId, session.read().revision));
  await history.redo(context.nextRedoRequest(docId, session.read().revision));
  const restored = canonical().getSubChannels()[0]!.getPreEffects()[0] as Send;
  expect(restored.getLevelParameter().getUniqueId()).toBe(pastedId);
  expect(restored.getLevelParameter().isAutomationEnabled()).toBe(false);
  expect(restored.getLevelParameter().getValue(2)).toBe(0.4);
  history.checkpointSave();
  expect(
    await commit('Move Send', {
      type: 'moveChainEntryAcrossChains',
      fromChannelId: channelId,
      fromChain: 'pre',
      toChannelId: 'room',
      toChain: 'post',
      entryId: 'automated-source',
    }),
  ).toMatchObject({ status: 'committed' });
  const assertMoved = () => {
    const moved = canonical().getSubChannels()[0]!.getPostEffects()[0] as Send;
    expect(getMixerEntrySnapshotId(moved)).toBe('automated-source');
    expect(moved.getRuntimeIdentity()).toBe(original.getRuntimeIdentity());
    expect(moved.getLevelParameter().getUniqueId()).toBe(parameter.getUniqueId());
    expect(moved.getLevelParameter().getPoints()).toEqual(parameter.getPoints());
    expect(
      canonical()
        .getChannels()[0]!
        .getPreEffects()
        .map((item) => getMixerEntrySnapshotId(item)),
    ).toEqual(['duplicate']);
  };
  assertMoved();
  expect(history.isDirty()).toBe(true);
  await history.undo(context.nextUndoRequest(docId, session.read().revision));
  expect(history.isDirty()).toBe(false);
  expect(canonical().getSubChannels()[0]!.getPostEffects()).toHaveLength(0);
  expect(
    canonical()
      .getChannels()[0]!
      .getPreEffects()
      .map((item) => getMixerEntrySnapshotId(item)),
  ).toEqual(['automated-source', 'duplicate']);
  await history.redo(context.nextRedoRequest(docId, session.read().revision));
  assertMoved();
  expect(history.isDirty()).toBe(true);
});

it('round-trips Live sets and authored Repeat without arming from Undo or Redo', async () => {
  vi.useFakeTimers();
  const data = createModernProject();
  const live = data.getLiveData();
  const bins = live.getLiveObjectBins();
  const set = live.getLiveObjectSets().captureEnabledSet(bins, 'Original');
  const expectedIds = [...set.getLiveObjectIds()];
  const audio = new FakeBlueLiveEngine();
  audio.start();
  const session = new ProjectSession();
  session.replace(data, '/tmp/live-repeat.blue');
  const controller = new BlueLiveTriggerController({
    getCanonicalProject: () => session.read().data,
    getProjectSessionId: () => session.read().sessionId,
    getDocumentRevision: () => session.read().revision,
    getBlueLiveSession: () => audio,
    getJavaScriptSession: () => null,
    getJavaRuntimeSessionManager: () => null,
    getCurrentFilePath: () => null,
  });
  const reconciliation = new ProjectRuntimeReconciliation({
    onProjectPerformanceCommit: () => controller.syncRepeatSchedule(),
  });
  const history = new ProjectHistory({ session, reconciliation });
  history.checkpointSave();
  const ctx = new MockHistoryContext('ctx-live-repeat');
  const docId = session.read().documentId!;
  const revision = () => session.read().revision;
  const current = () => session.read().data!.getLiveData();
  try {
    const before = data.saveToString();
    expect(history.isDirty()).toBe(false);
    const configured = await history.commit(
      ctx.nextCommitRequest(docId, revision(), 'Enable Live Repeat', [
        {
          blueLive: {
            type: 'updateTempoRepeat',
            patch: { repeatEnabled: true, repeat: 1, tempo: 120 },
          },
        },
      ]),
    );
    expect(configured.status).toBe('committed');
    expect(history.read().undoLabel).toBe('Enable Live Repeat');
    expect(history.isDirty()).toBe(true);
    expect(controller.repeatArmed).toBe(false);
    const enabled = session.read().data!.saveToString();
    expect(controller.setRepeatArmed(true).ok).toBe(true);
    expect(session.read().data!.saveToString()).toBe(enabled);
    expect(history.read().length).toBe(1);
    await vi.advanceTimersByTimeAsync(500);
    expect(audio.submissions).toHaveLength(1);

    expect((await history.undo(ctx.nextUndoRequest(docId, revision()))).status).toBe('committed');
    expect(session.read().data!.saveToString()).toBe(before);
    expect(history.isDirty()).toBe(false);
    expect(controller.repeatArmed).toBe(false);
    expect((await history.redo(ctx.nextRedoRequest(docId, revision()))).status).toBe('committed');
    expect(current().isRepeatEnabled()).toBe(true);
    expect(history.read().undoLabel).toBe('Enable Live Repeat');

    // Powered changes commit through the guarded history path before the
    // controller starts scheduling. Replay restores authorship alone.
    await history.undo(ctx.nextUndoRequest(docId, revision()));
    const enable = (invalidate = false) =>
      controller.changeRepeat(true, async (currentAudio) => {
        const current = session.read();
        if (invalidate) audio.recompile();
        const result = await history.commitGuarded(
          ctx.nextCommitRequest(docId, revision(), 'Enable Live Repeat', [
            { blueLive: { type: 'updateTempoRepeat', patch: { repeatEnabled: true } } },
          ]),
          {
            expectedDocumentId: docId,
            expectedRevision: current.revision,
            expectedStateId: current.stateId!,
            authorizeBeforeCommit: () =>
              currentAudio()
                ? { ok: true }
                : { ok: false, code: 'CONFLICT', reason: 'Audio changed' },
          },
        );
        return result.status === 'committed' && result.receipt?.patchAccepted?.[0] === true;
      });
    expect((await enable(true)).ok).toBe(false);
    expect(history.isDirty()).toBe(false);
    expect(current().isRepeatEnabled()).toBe(false);
    expect(history.read().canRedo).toBe(true);
    expect((await enable()).ok).toBe(true);
    expect(controller.repeatArmed).toBe(true);
    expect(history.isDirty()).toBe(true);
    expect(history.read().length).toBe(1);
    await history.undo(ctx.nextUndoRequest(docId, revision()));
    expect(controller.repeatArmed).toBe(false);
    expect(session.read().data!.saveToString()).toBe(before);
    expect(history.isDirty()).toBe(false);
    await history.redo(ctx.nextRedoRequest(docId, revision()));
    expect(current().isRepeatEnabled()).toBe(true);
    expect(controller.repeatArmed).toBe(false);

    const rename = await history.commit(
      ctx.nextCommitRequest(docId, revision(), 'Rename Live Set', [
        {
          blueLive: {
            type: 'renameSet',
            index: live.getLiveObjectSets().getSets().length - 1,
            name: 'New Set',
          },
        },
      ]),
    );
    expect(rename.status).toBe('committed');
    const lastSet = () => current().getLiveObjectSets().getSets().at(-1)!;
    expect(lastSet().getName()).toBe('New Set');
    expect(lastSet().getLiveObjectIds()).toEqual(expectedIds);
    await history.undo(ctx.nextUndoRequest(docId, revision()));
    expect(lastSet().getName()).toBe('Original');
    await history.redo(ctx.nextRedoRequest(docId, revision()));
    expect(lastSet().getName()).toBe('New Set');
    expect(lastSet().getLiveObjectIds()).toEqual(expectedIds);

    await vi.advanceTimersByTimeAsync(5000);
    expect(audio.submissions).toHaveLength(1);
    expect(controller.repeatArmed).toBe(false);
  } finally {
    controller.stopRepeatSchedule();
    vi.useRealTimers();
  }
});
