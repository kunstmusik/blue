import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BlueData, Channel, GenericInstrument } from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import { ProjectHistory } from '../../main/project-history';
import {
  FakePublicationRecorder,
  MockHistoryContext,
} from '../../main/project-history-test-support';
import { ProjectSession } from '../../main/project-session';
import { createOrchestraSnapshot } from './snapshot-mixer-orchestra';

describe('orchestra assignment changes', () => {
  it.each([' 2 ', '   '])(
    'rejects Use with an invalid instrument ID %j atomically',
    async (nextAssignmentId) => {
      const data = new BlueData();
      const lead = new GenericInstrument();
      const bass = new GenericInstrument();
      lead.setName('Lead');
      bass.setName('Bass');
      data.getArrangement().addInstrument(lead, '1');
      data.getArrangement().addInstrument(bass, '2');
      const existingChannel = new Channel();
      existingChannel.setAssociation('1');
      existingChannel.setName('1');
      existingChannel.setLevel(-9);
      const bassChannel = new Channel();
      bassChannel.setAssociation('2');
      bassChannel.setName('2');
      data.getMixer().getChannels().push(existingChannel, bassChannel);
      data.getGlobalOrcSco().setGlobalSco('i1 0 4\ni2 4 4');

      const session = new ProjectSession();
      const { documentId } = session.replace(data, join(tmpdir(), 'orchestra.blue'));
      const recorder = new FakePublicationRecorder();
      const history = new ProjectHistory({
        session,
        publishUpdated: (event) => recorder.record(event),
      });
      const context = new MockHistoryContext('orchestra');
      const beforeHistory = history.read();
      const beforeDocument = data.saveToString();
      const selectedId = '1';

      const result = await history.commit(
        context.nextCommitRequest(documentId!, 0, 'Renumber Instrument', [
          {
            orchestra: {
              type: 'updateAssignment',
              assignmentId: selectedId,
              nextAssignmentId,
              enabled: false,
            },
          },
        ]),
      );

      const current = session.read();
      expect(result.status).toBe('invalid');
      expect(current.revision).toBe(0);
      expect(history.read()).toEqual(beforeHistory);
      expect(recorder.events).toHaveLength(0);
      expect(current.data?.saveToString()).toBe(beforeDocument);
      expect(
        createOrchestraSnapshot(current.data!).arrangement.rows.map(
          ({ assignmentId, enabled }) => ({ id: assignmentId, enabled }),
        ),
      ).toEqual([
        { id: selectedId, enabled: true },
        { id: '2', enabled: true },
      ]);
      expect(current.data?.getArrangement().getInstrumentById(selectedId)).toBe(lead);
      expect(current.data?.getMixer().getChannels()).toHaveLength(2);
      expect(current.data?.getMixer().getChannels()[0]).toBe(existingChannel);
      expect(current.data?.getMixer().getChannels()[1]).toBe(bassChannel);
      expect(existingChannel.getAssociation()).toBe(selectedId);
      expect(existingChannel.getName()).toBe(selectedId);
      expect(current.data?.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4\ni2 4 4');
    },
  );

  it('commits a valid renumber and Use change together and restores the same route on Undo and Redo', async () => {
    const data = new BlueData();
    const lead = new GenericInstrument();
    data.getArrangement().addInstrument(lead, '1');
    const channel = new Channel();
    channel.setAssociation('1');
    channel.setName('1');
    channel.setLevel(-9);
    data.getMixer().getChannels().push(channel);
    data.getGlobalOrcSco().setGlobalSco('i1 0 4');
    const session = new ProjectSession();
    const { documentId } = session.replace(data, join(tmpdir(), 'orchestra.blue'));
    const history = new ProjectHistory({ session, publishUpdated: () => {} });
    history.checkpointSave();
    const context = new MockHistoryContext('orchestra');
    const inspect = (id: string, enabled: boolean) => {
      const current = session.read().data!;
      const row = current.getArrangement().getArrangement()[0]!;
      expect(row.arrangementId).toBe(id);
      expect(row.enabled).toBe(enabled);
      expect(row.instr).toBe(lead);
      expect(current.getMixer().getChannels()[0]).toBe(channel);
      expect(channel.getAssociation()).toBe(id);
      expect(channel.getName()).toBe(id);
      expect(channel.getLevel()).toBe(-9);
      expect(current.getGlobalOrcSco().getGlobalSco()).toBe('i1 0 4');
    };

    expect(
      (
        await history.commit(
          context.nextCommitRequest(documentId!, 0, 'Renumber Instrument', [
            {
              orchestra: {
                type: 'updateAssignment',
                assignmentId: '1',
                nextAssignmentId: ' 3 ',
                enabled: false,
              },
            },
          ]),
        )
      ).status,
    ).toBe('committed');
    expect(history.read().undoLabel).toBe('Renumber Instrument');
    expect(history.getSaveState()).toBe('modified');
    inspect('3', false);

    expect((await history.undo(context.nextUndoRequest(documentId!, 1))).status).toBe('committed');
    expect(history.getSaveState()).toBe('saved');
    inspect('1', true);

    expect((await history.redo(context.nextRedoRequest(documentId!, 2))).status).toBe('committed');
    expect(history.getSaveState()).toBe('modified');
    inspect('3', false);
  });
});
