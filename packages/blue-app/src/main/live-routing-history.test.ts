import { BlueData, Channel, Send } from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import type { MixerPatch, ProjectDocumentPatch } from '../shared/project-editor/contract';
import {
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import { ProjectHistory } from './project-history';
import { captureProjectStateXml, MockHistoryContext } from './project-history-test-support';
import { ProjectSession } from './project-session';

function makeHistory() {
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
  const history = new ProjectHistory({ session });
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
