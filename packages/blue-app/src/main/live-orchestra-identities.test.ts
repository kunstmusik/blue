import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BlueData, GenericInstrument, ScoreTrack, TrackLayerGroup } from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import {
  getLiveOrchestraAssignmentKey,
  getLiveOrchestraTrackKey,
  transferProjectEditorIdentities,
} from '../shared/project-editor/identity';
import type { ProjectDocumentPatch } from '../shared/project-editor';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectSession } from './project-session';

function setup() {
  const data = new BlueData();
  const arrangement = data.getArrangement();
  arrangement.addInstrument(new GenericInstrument(), '1');
  arrangement.addInstrument(new GenericInstrument(), '2');
  const session = new ProjectSession();
  session.replace(data, join(tmpdir(), 'orchestra.blue'));
  const history = new ProjectHistory({ session, publishUpdated: () => {} });
  const context = new MockHistoryContext('orchestra');
  const commit = (label: string, ...patches: ProjectDocumentPatch[]) => {
    const { documentId, revision } = session.read();
    return history.commit(context.nextCommitRequest(documentId!, revision, label, patches));
  };
  const undo = () => {
    const { documentId, revision } = session.read();
    return history.undo(context.nextUndoRequest(documentId!, revision));
  };
  const redo = () => {
    const { documentId, revision } = session.read();
    return history.redo(context.nextRedoRequest(documentId!, revision));
  };
  return { data, session, commit, undo, redo };
}

function assignmentKey(data: BlueData, id: string): string {
  const assignment = data
    .getArrangement()
    .getArrangement()
    .find((row) => row.arrangementId === id);
  expect(assignment, id).toBeDefined();
  return getLiveOrchestraAssignmentKey(assignment!);
}

describe('live orchestra owner identities', () => {
  it('preserves keys across detached copies, renumbering, replacement and Undo/Redo', async () => {
    const { data, session, commit, undo, redo } = setup();
    const original = assignmentKey(data, '1');
    const second = assignmentKey(data, '2');
    const detached = data.deepCopy('history');
    transferProjectEditorIdentities(data, detached);
    expect(assignmentKey(detached, '1')).toBe(original);
    expect(assignmentKey(data.deepCopy(), '1')).not.toBe(original);

    const read = (id: string) => assignmentKey(session.read().data!, id);
    expect(
      (
        await commit('Renumber Instrument', {
          orchestra: { type: 'updateAssignment', assignmentId: '1', nextAssignmentId: '3' },
        })
      ).status,
    ).toBe('committed');
    expect(read('2')).toBe(second);
    expect(read('3')).toBe(original);

    expect(
      (
        await commit('Replace Instrument', {
          orchestra: {
            type: 'replaceInstrument',
            assignmentId: '3',
            instrumentType: 'blueSynthBuilder',
          },
        })
      ).status,
    ).toBe('committed');
    expect(read('3')).toBe(original);
    await undo();
    await undo();
    expect(read('1')).toBe(original);
    expect(read('2')).toBe(second);
    await redo();
    await redo();
    expect(read('3')).toBe(original);
    expect(read('2')).toBe(second);
  });

  it('preserves a duplicate’s own key and prevents same-position ID reuse from inheriting an old key', async () => {
    const { data, session, commit, undo, redo } = setup();
    const read = (id: string) => assignmentKey(session.read().data!, id);
    const original = assignmentKey(data, '1');
    const removed = assignmentKey(data, '2');
    expect(
      (
        await commit('Duplicate Instrument', {
          orchestra: { type: 'duplicateAssignment', sourceAssignmentId: '1' },
        })
      ).status,
    ).toBe('committed');
    const duplicate = read('3');
    expect(duplicate).not.toBe(original);
    await undo();
    await redo();
    expect(read('3')).toBe(duplicate);

    expect(
      (
        await commit(
          'Recreate Instrument',
          { orchestra: { type: 'removeAssignment', assignmentId: '2' } },
          { orchestra: { type: 'updateAssignment', assignmentId: '3', nextAssignmentId: '2' } },
          { orchestra: { type: 'addInstrument', instrumentType: 'generic' } },
        )
      ).status,
    ).toBe('committed');
    expect(read('2')).toBe(duplicate);
    expect(read('3')).not.toBe(removed);
    expect(read('3')).not.toBe(duplicate);
    const added = read('3');
    await undo();
    expect(read('2')).toBe(removed);
    expect(read('3')).toBe(duplicate);
    await redo();
    expect(read('2')).toBe(duplicate);
    expect(read('3')).toBe(added);
  });

  it('assigns a fresh key to a row removed and added with the same ID in one history action', async () => {
    const { data, session, commit, undo, redo } = setup();
    const original = assignmentKey(data, '2');
    const read = () => assignmentKey(session.read().data!, '2');
    expect(
      (
        await commit(
          'Recreate Instrument',
          { orchestra: { type: 'removeAssignment', assignmentId: '2' } },
          { orchestra: { type: 'addInstrument', instrumentType: 'generic' } },
        )
      ).status,
    ).toBe('committed');
    const recreated = read();
    expect(recreated).not.toBe(original);
    await undo();
    expect(read()).toBe(original);
    await redo();
    expect(read()).toBe(recreated);
  });

  it('includes the Track group and Track incarnation even when persistent IDs repeat', () => {
    const { data } = setup();
    const group = new TrackLayerGroup();
    const track = new ScoreTrack();
    group.push(track);
    data.getScore().push(group);
    const original = getLiveOrchestraTrackKey(group, track);
    const copy = data.deepCopy('history');
    transferProjectEditorIdentities(data, copy);
    const detachedGroup = copy.getScore().at(-1) as TrackLayerGroup;
    expect(getLiveOrchestraTrackKey(detachedGroup, detachedGroup[0]!)).toBe(original);

    const laterTrack = new ScoreTrack();
    laterTrack.setUniqueId(track.getUniqueId());
    expect(getLiveOrchestraTrackKey(group, laterTrack)).not.toBe(original);
    const laterGroup = new TrackLayerGroup();
    laterGroup.setUniqueId(group.getUniqueId());
    expect(getLiveOrchestraTrackKey(laterGroup, track)).not.toBe(original);
  });
});
