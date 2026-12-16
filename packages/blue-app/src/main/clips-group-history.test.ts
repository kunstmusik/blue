import { PianoRoll, TrackLayerGroup } from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import type { ScorePatch } from '../shared/project-editor/contract';
import { clipsHistory } from './clips-history-test-support';

function clipsInTwoGroups() {
  const harness = clipsHistory();
  const { data, group, history } = harness;
  group.setUniqueId('drums');
  group[0].setUniqueId('track-drums');
  const other = new TrackLayerGroup();
  other.setUniqueId('bass');
  other.newLayerAt(0);
  other[0].setUniqueId('track-bass');
  data.getScore().push(other);
  const clips = data.getClips();
  const scene = clips.addScene();
  for (const owner of [group, other]) {
    const groupId = owner.getUniqueId();
    clips.setCell(scene.id, {
      kind: 'clip',
      groupId,
      trackId: owner[0].getUniqueId(),
      id: groupId + '-clip',
      mode: 'oneShot',
      item: new PianoRoll(),
    });
  }
  history.markClean();
  return { ...harness, other, clips, sceneId: scene.id };
}

const groupRemovals: ScorePatch[] = [
  { type: 'removeLayerGroup', groupId: 'drums' },
  {
    type: 'removeLayerRanges',
    ranges: [{ groupId: 'drums', startIndex: 0, endIndex: 1 }],
    deleteEmptyLayerGroups: true,
  },
];

describe('Clips group removal history', () => {
  it.each(groupRemovals)('rejects ambiguous group IDs during $type', async (score) => {
    const { data, group, other, clips, sceneId, history, commit, revision } = clipsInTwoGroups();
    const bassCell = clips.getCell(sceneId, 'bass', 'track-bass')!;
    other.setUniqueId('drums');
    bassCell.groupId = 'drums';
    const cells = clips.getScene(sceneId)!.cells.slice();
    const historyBefore = history.read();

    expect(await commit({ score })).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/ambiguous.*drums/i),
    });
    expect([...data.getScore()]).toEqual([group, other]);
    expect(clips.getScene(sceneId)?.cells).toEqual(cells);
    expect(revision()).toBe(0);
    expect(history.read()).toEqual(historyBefore);
    expect(history.isDirty()).toBe(false);
  });

  it.each(groupRemovals)(
    'undoes and redoes only the addressed group during $type',
    async (score) => {
      const { data, clips, sceneId, history, commit, undo, redo } = clipsInTwoGroups();
      const original = data.saveToString();
      const bassCell = clips.getCell(sceneId, 'bass', 'track-bass');
      expect((await commit({ score })).status).toBe('committed');
      const after = data.saveToString();
      expect(data.getScore()).toHaveLength(1);
      expect(clips.getScene(sceneId)?.cells).toEqual([bassCell]);
      expect(history.isDirty()).toBe(true);
      expect((await undo()).status).toBe('committed');
      expect(data.saveToString()).toBe(original);
      expect(history.isDirty()).toBe(false);
      expect((await redo()).status).toBe('committed');
      expect(data.saveToString()).toBe(after);
      expect(clips.getScene(sceneId)?.cells).toEqual([bassCell]);
      expect(history.isDirty()).toBe(true);
    },
  );
});
