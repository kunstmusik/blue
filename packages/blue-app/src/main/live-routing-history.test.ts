import { BlueData, Channel, Effect, Send } from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { MixerPatch, ProjectDocumentPatch } from '../shared/project-editor/contract';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import type { EngineBridge } from './engine-bridge';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectHistory } from './project-history';
import { captureProjectStateXml, MockHistoryContext } from './project-history-test-support';
import { ProjectSession } from './project-session';

function makeHistory(bridge?: EngineBridge) {
  const data = new BlueData();
  const mixer = data.getMixer();
  mixer.setEnabled(true);
  for (const name of ['Room', 'Echo']) {
    const channel = new Channel();
    channel.setName(name);
    getMixerChannelSnapshotId(channel, name.toLowerCase());
    mixer.getSubChannels().push(channel);
  }
  const session = new ProjectSession();
  session.replace(data, 'routing.blue');
  const history = new ProjectHistory({
    session,
    ...(bridge && {
      reconciliation: new ProjectRuntimeReconciliation({
        onLiveMixerCommit: (commit) =>
          reconcileLiveMixerCommit(bridge, () => session.read(), commit),
      }),
    }),
  });
  history.checkpointSave();
  const context = new MockHistoryContext('mixer');
  const commit = (label: string, ...patches: ProjectDocumentPatch[]) => {
    const { documentId, revision } = session.read();
    return history.commit(context.nextCommitRequest(documentId!, revision, label, patches));
  };
  const step = (direction: 'undo' | 'redo') => {
    const { documentId, revision } = session.read();
    return direction === 'undo'
      ? history.undo(context.nextUndoRequest(documentId!, revision))
      : history.redo(context.nextRedoRequest(documentId!, revision));
  };
  const strip = (index: number) => session.read().data!.getMixer().getSubChannels()[index]!;
  const xml = () => captureProjectStateXml(session);
  return { commit, step, strip, xml, history, session };
}

function addRoomSend(level = 0.5): Extract<MixerPatch, { type: 'addSend' }> {
  return {
    type: 'addSend',
    channelId: 'echo',
    chain: 'post',
    entryId: 'send-to-room',
    sendChannel: 'Room',
    level,
  };
}

describe('whole Mixer proposals in project history', () => {
  it('rejects a mixed batch with an output and disabled Send cycle before changing history', async () => {
    const f = makeHistory();
    const before = f.xml();
    const { revision } = f.session.read();
    await expect(
      f.commit(
        'Reject feedback',
        { mixer: addRoomSend() },
        {
          mixer: {
            type: 'updateSend',
            channelId: 'echo',
            chain: 'post',
            entryId: 'send-to-room',
            patch: { enabled: false },
          },
        },
        { mixer: { type: 'updateChannel', channelId: 'room', patch: { outChannel: 'Echo' } } },
      ),
    ).resolves.toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/cycle|feedback/i),
    });
    expect(f.xml()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
    expect(f.session.read().revision).toBe(revision);
  });

  it('preserves identity, saved state and routing through labeled Undo and Redo', async () => {
    const f = makeHistory();
    const before = f.xml();
    expect(await f.commit('Add Send', { mixer: addRoomSend() })).toMatchObject({
      status: 'committed',
    });
    expect(f.history.isDirty()).toBe(true);
    const after = f.xml();
    const send = f.strip(1).getPostEffects()[0] as Send;
    expect(getMixerEntrySnapshotId(send)).toBe('send-to-room');
    expect(send.getSendChannel()).toBe('Room');
    expect(send.getLevel()).toBe(0.5);
    f.history.checkpointSave();
    expect(f.history.isDirty()).toBe(false);
    expect(await f.step('undo')).toMatchObject({ status: 'committed' });
    expect(f.xml()).toBe(before);
    expect(f.history.isDirty()).toBe(true);
    expect(await f.step('redo')).toMatchObject({ status: 'committed' });
    expect(f.xml()).toBe(after);
    expect(getMixerEntrySnapshotId(f.strip(1).getPostEffects()[0]!)).toBe('send-to-room');
    expect(f.history.isDirty()).toBe(false);
  });

  it('reconciles output, return rename and scoped Send level through Undo and Redo', async () => {
    const audible = vi.fn((data: BlueData) => {
      const [room, echo] = data.getMixer().getSubChannels();
      const send = echo!.getPostEffects()[0];
      expect(send).toBeInstanceOf(Send);
      return [
        room!.getName(),
        echo!.getOutChannel(),
        (send as Send).getSendChannel(),
        (send as Send).getLevel(),
      ];
    });
    const bridge = {
      acceptsLiveMixerEdits: () => true,
      acceptsMixerStringControls: () => false,
      refreshLiveMixerAutomation: () => undefined,
      hasLiveMixerRouting: () => true,
      hasScopedSend: () => true,
      reconcileLiveMixer: (data: BlueData) => {
        audible(data);
        return true;
      },
    } as unknown as EngineBridge;
    const f = makeHistory(bridge);
    expect(await f.commit('Add Send', { mixer: addRoomSend() })).toMatchObject({
      status: 'committed',
    });
    for (const [patch, expected] of [
      [
        { type: 'updateChannel', channelId: 'echo', patch: { outChannel: 'Room' } },
        ['Room', 'Room', 'Room', 0.5],
      ],
      [
        { type: 'updateChannel', channelId: 'room', patch: { name: 'Space' } },
        ['Space', 'Space', 'Space', 0.5],
      ],
      [
        {
          type: 'updateSend',
          channelId: 'echo',
          chain: 'post',
          entryId: 'send-to-room',
          patch: { level: 0.25 },
        },
        ['Space', 'Space', 'Space', 0.25],
      ],
    ] as const) {
      const before = audible.mock.results.at(-1)?.value;
      const calls = audible.mock.calls.length;
      const beforeXml = f.xml();
      f.history.checkpointSave();
      expect(await f.commit('Edit Mixer Routing', { mixer: patch })).toMatchObject({
        status: 'committed',
      });
      expect(f.history.isDirty()).toBe(true);
      expect(audible.mock.results.at(-1)?.value).toEqual(expected);
      expect(await f.step('undo')).toMatchObject({ status: 'committed' });
      expect(f.history.isDirty()).toBe(false);
      expect(f.xml()).toBe(beforeXml);
      expect(audible.mock.results.at(-1)?.value).toEqual(before);
      expect(await f.step('redo')).toMatchObject({ status: 'committed' });
      expect(f.history.isDirty()).toBe(true);
      expect(audible.mock.results.at(-1)?.value).toEqual(expected);
      expect(audible).toHaveBeenCalledTimes(calls + 3);
      expect(getMixerEntrySnapshotId(f.strip(1).getPostEffects()[0]!)).toBe('send-to-room');
    }
  });

  it('accepts unrelated edits and repairs in a legacy mix', async () => {
    const f = makeHistory();
    f.strip(0).setOutChannel('Removed Bus');
    f.history.checkpointSave();
    expect(
      await f.commit('Set Channel Level', {
        mixer: { type: 'updateChannel', channelId: 'echo', patch: { level: -6 } },
      }),
    ).toMatchObject({ status: 'committed' });
    expect(f.strip(0).getOutChannel()).toBe('Removed Bus');
    expect(
      await f.commit('Repair Output', {
        mixer: { type: 'updateChannel', channelId: 'room', patch: { outChannel: 'Master' } },
      }),
    ).toMatchObject({ status: 'committed' });
    expect(f.strip(0).getOutChannel()).toBe('Master');
  });

  it('rejects an invalid paste atomically even if its first Send is valid', async () => {
    const f = makeHistory();
    const before = f.xml();
    const receipt = await f.commit('Paste Sends', {
      mixer: {
        type: 'pasteChainEntries',
        channelId: 'echo',
        chain: 'post',
        payload: {
          sourceKind: 'project',
          entries: [
            { kind: 'send', entryId: 'copy-room', sendChannel: 'Room', level: 0.2, enabled: true },
            {
              kind: 'send',
              entryId: 'copy-stale',
              sendChannel: 'Missing',
              level: 0.3,
              enabled: false,
            },
          ],
        },
      },
    });
    expect(receipt).toMatchObject({
      status: 'invalid',
      reason: expect.stringContaining('Missing'),
    });
    expect(f.xml()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
  });

  it('rejects an invalid Send amount and labels masquerading as target IDs', async () => {
    const f = makeHistory();
    await expect(f.commit('Add Send', { mixer: addRoomSend(1.1) })).resolves.toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/amount|level/i),
    });
    await expect(
      f.commit('Add Send', { mixer: { ...addRoomSend(), sendChannel: 'room' } }),
    ).resolves.toMatchObject({ status: 'invalid' });
    expect(f.strip(1).getPostEffects()).toHaveLength(0);
    expect(f.history.isDirty()).toBe(false);
  });
});

it('rejects moving a zero disabled Send into feedback and accepts a valid final route batch', async () => {
  const f = makeHistory();
  await f.commit(
    'Add sends',
    { mixer: addRoomSend(0) },
    {
      mixer: {
        type: 'updateSend',
        channelId: 'echo',
        chain: 'post',
        entryId: 'send-to-room',
        patch: { enabled: false },
      },
    },
  );
  f.history.checkpointSave();
  const before = f.xml();
  await expect(
    f.commit('Move Send', {
      mixer: {
        type: 'moveChainEntryAcrossChains',
        fromChannelId: 'echo',
        fromChain: 'post',
        toChannelId: 'room',
        toChain: 'pre',
        entryId: 'send-to-room',
      },
    }),
  ).resolves.toMatchObject({ status: 'invalid', reason: expect.stringMatching(/cycle/i) });
  expect(f.xml()).toBe(before);
  expect(f.history.isDirty()).toBe(false);
  await expect(
    f.commit(
      'Replace routes',
      { mixer: { type: 'updateChannel', channelId: 'room', patch: { outChannel: 'Echo' } } },
      {
        mixer: {
          type: 'updateSend',
          channelId: 'echo',
          chain: 'post',
          entryId: 'send-to-room',
          patch: { sendChannel: 'Master' },
        },
      },
    ),
  ).resolves.toMatchObject({ status: 'committed' });
  expect(f.strip(0).getOutChannel()).toBe('Echo');
  expect((f.strip(1).getPostEffects()[0] as Send).getSendChannel()).toBe('Master');
  expect(await f.step('undo')).toMatchObject({ status: 'committed' });
  expect(f.xml()).toBe(before);
  expect(f.history.isDirty()).toBe(false);
});

it('rejects a forged duplicate processor owner and leaves a valid companion edit unapplied', async () => {
  const f = makeHistory();
  const original = new Effect();
  getMixerEntrySnapshotId(original, 'effect-owner');
  f.strip(0).getPreEffects().push(original);
  f.history.checkpointSave();
  const before = f.xml();
  await expect(
    f.commit(
      'Duplicate owner',
      { mixer: { type: 'updateChannel', channelId: 'echo', patch: { outChannel: 'Room' } } },
      { mixer: { ...addRoomSend(), entryId: 'effect-owner' } },
    ),
  ).resolves.toMatchObject({ status: 'invalid', reason: expect.stringMatching(/identit|owner/i) });
  expect(f.xml()).toBe(before);
  expect(f.history.isDirty()).toBe(false);
});

it('renames and repairs every incoming route, and keeps a recreated name independent', async () => {
  const f = makeHistory();
  await f.commit(
    'Route Echo',
    { mixer: addRoomSend() },
    { mixer: { ...addRoomSend(0.3), entryId: 'send-pre', chain: 'pre' } },
    { mixer: { type: 'updateChannel', channelId: 'echo', patch: { outChannel: 'Room' } } },
  );
  const originalId = f.strip(0).getRuntimeIdentity();
  const send = () => [...f.strip(1).getPreEffects(), ...f.strip(1).getPostEffects()] as Send[];
  const authored = () => [
    f.strip(1).getOutChannel(),
    ...send().map((item) => item.getSendChannel()),
  ];
  const amounts = () => send().map((item) => item.getLevel());
  const ids = () => send().map((item) => item.getRuntimeIdentity());
  const originalSends = ids();

  await expect(
    f.commit('Rename Sub Channel', {
      mixer: { type: 'updateChannel', channelId: 'room', patch: { name: 'Room Return' } },
    }),
  ).resolves.toMatchObject({ status: 'committed' });
  expect(authored()).toEqual(['Room Return', 'Room Return', 'Room Return']);
  expect(f.strip(0).getRuntimeIdentity()).toBe(originalId);
  f.history.checkpointSave();
  const before = f.xml();
  await expect(
    f.commit('Add duplicate return', { mixer: { type: 'addSubChannel', name: 'Room_Return' } }),
  ).resolves.toMatchObject({
    status: 'invalid',
    reason: expect.stringContaining('audio destination'),
  });
  await expect(
    f.commit('Remove Sub Channel', { mixer: { type: 'removeSubChannel', channelId: 'room' } }),
  ).resolves.toMatchObject({ status: 'committed' });
  const repaired = f.session.read().data!.getMixer().getSubChannels()[0]!;
  expect(repaired.getOutChannel()).toBe('Master');
  expect(
    [repaired.getPreEffects()[0], repaired.getPostEffects()[0]].map((item) =>
      (item as Send).getSendChannel(),
    ),
  ).toEqual(['Master', 'Master']);
  await expect(
    f.commit('Add Sub Channel', {
      mixer: { type: 'addSubChannel', name: 'Room Return', insertIndex: 0 },
    }),
  ).resolves.toMatchObject({ status: 'committed' });
  expect(getMixerChannelSnapshotId(f.strip(0))).not.toBe('room');
  expect(f.strip(0).getRuntimeIdentity()).not.toBe(originalId);
  expect(authored()).toEqual(['Master', 'Master', 'Master']);
  expect(amounts()).toEqual([0.3, 0.5]);
  expect(ids()).toEqual(originalSends);
  await f.step('undo');
  await f.step('undo');
  expect(f.xml()).toBe(before);
  expect(f.history.isDirty()).toBe(false);
  expect(f.strip(0).getRuntimeIdentity()).toBe(originalId);
  expect(authored()).toEqual(['Room Return', 'Room Return', 'Room Return']);
  expect(ids()).toEqual(originalSends);
  await f.step('redo');
  await f.step('redo');
  expect(authored()).toEqual(['Master', 'Master', 'Master']);
  expect(f.history.isDirty()).toBe(true);
});

it('resolves copied destination identity through rename but rejects its same-name replacement', async () => {
  const f = makeHistory();
  const paste: MixerPatch = {
    type: 'pasteChainEntries',
    channelId: 'echo',
    chain: 'pre',
    payload: {
      sourceKind: 'project',
      entries: [
        {
          kind: 'send',
          entryId: 'copied',
          sendChannel: 'Room',
          targetChannelId: 'room',
          enabled: true,
          level: 0.25,
        },
      ],
    },
  };
  await f.commit('Rename Sub Channel', {
    mixer: { type: 'updateChannel', channelId: 'room', patch: { name: 'Room Return' } },
  });
  expect(await f.commit('Paste Send', { mixer: paste })).toMatchObject({ status: 'committed' });
  expect((f.strip(1).getPreEffects()[0] as Send).getSendChannel()).toBe('Room Return');
  await f.commit(
    'Replace Sub Channel',
    { mixer: { type: 'removeSubChannel', channelId: 'room' } },
    { mixer: { type: 'addSubChannel', name: 'Room', insertIndex: 0 } },
  );
  const before = f.xml();
  expect(await f.commit('Paste Send', { mixer: paste })).toMatchObject({
    status: 'invalid',
    reason: expect.stringMatching(/no longer|unavailable/i),
  });
  expect(f.xml()).toBe(before);
});

it('rejects a forged Send chain or stale move without committing companion edits', async () => {
  const f = makeHistory();
  const before = f.xml();
  const companion = {
    mixer: { type: 'updateChannel', channelId: 'echo', patch: { outChannel: 'Room' } },
  } as const;
  for (const mixer of [
    { ...addRoomSend(), chain: 'forged' } as unknown as MixerPatch,
    {
      type: 'moveChainEntryAcrossChains',
      fromChannelId: 'echo',
      fromChain: 'post',
      toChannelId: 'room',
      toChain: 'pre',
      entryId: 'removed',
    } as const,
  ]) {
    expect(await f.commit('Invalid patch', companion, { mixer })).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/chain|unavailable/i),
    });
    expect(f.xml()).toBe(before);
    expect(f.history.isDirty()).toBe(false);
  }
});
