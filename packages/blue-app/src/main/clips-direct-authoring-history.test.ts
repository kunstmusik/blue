import { describe, expect, it, vi } from 'vite-plus/test';
import { GenericScore, PianoRoll } from '@blue/data';
import {
  createProjectEditorSnapshot,
  createScoreObjectEditorDocument,
  resolveEditorTarget,
} from '../shared/project-editor';
import { clipsHistory } from './clips-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';

describe('Direct clip authoring', () => {
  it.each(['stop', 'keep'] as const)(
    'creates and edits a PianoRoll in a %s slot with independent undo entries',
    async (kind) => {
      const publish = vi.fn();
      const runtime = new ProjectRuntimeReconciliation({ onRuntimeScoreCommit: publish });
      const { data, group, history, track, apply, commit, undo, redo } = clipsHistory(runtime);
      const clips = data.getClips();
      const { id: sceneId } = clips.addScene();
      const { rootGroupId: groupId, trackId } = track();
      if (kind === 'stop') clips.setCell(sceneId, { kind, groupId, trackId });
      const otherTrackId = group[1].getUniqueId();
      const neighbor = new GenericScore();
      clips.setCell(sceneId, {
        kind: 'clip',
        id: 'neighbor',
        groupId,
        trackId: otherTrackId,
        mode: 'loop',
        item: neighbor,
      });
      createProjectEditorSnapshot(data, null);
      history.markClean();
      const original = data.saveToString();

      expect(
        await apply({
          type: 'createClip',
          sceneId,
          track: track(),
          expected: { kind },
          objectType: 'PianoRoll',
          clipId: 'new-roll',
        }),
      ).toMatchObject({ status: 'committed' });
      expect(history.isDirty()).toBe(true);
      expect(history.read().undoLabel).toBe('Create PianoRoll clip');
      const cell = createProjectEditorSnapshot(data, null).clips?.scenes[0]?.cells.find(
        (candidate) => candidate.kind === 'clip' && candidate.clipId === 'new-roll',
      );
      if (cell?.kind !== 'clip') throw new Error('PianoRoll clip was not published.');
      const { editorTarget: target } = cell;
      const created = resolveEditorTarget(data, target)?.sObj;
      expect(created).toBeInstanceOf(PianoRoll);
      expect(createScoreObjectEditorDocument(data, { target })?.editor).toMatchObject({
        kind: 'structured',
        editorFamily: 'PianoRoll',
      });
      expect(group[0]).toHaveLength(0);

      const score = {
        type: 'updateTypeSpecificEditor' as const,
        target,
        patch: { transposition: 12 },
      };
      expect(await commit({ score })).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(created);
      expect((created as PianoRoll).getTransposition()).toBe(12);
      expect(clips.getCell(sceneId, groupId, otherTrackId)).toMatchObject({ item: neighbor });
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect((created as PianoRoll).getTransposition()).toBe(0);
      expect(history.isDirty()).toBe(true);
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)).toBeNull();
      expect(data.saveToString()).toBe(original);
      expect(history.isDirty()).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(await redo()).toMatchObject({ status: 'committed' });
      const replayed = resolveEditorTarget(data, target)?.sObj;
      expect(replayed).toBeInstanceOf(PianoRoll);
      expect((replayed as PianoRoll).getTransposition()).toBe(12);
      expect(clips.getCell(sceneId, groupId, otherTrackId)).toMatchObject({ item: neighbor });
      expect(history.isDirty()).toBe(true);
      expect(publish).not.toHaveBeenCalled();
    },
  );

  it('keeps a clip at beat zero and rejects ineligible creation or duration without a history entry', async () => {
    const { data, history, track, apply, commit } = clipsHistory();
    const { id: sceneId } = data.getClips().addScene();
    const command = {
      type: 'createClip',
      sceneId,
      track: track(),
      expected: { kind: 'keep' },
      clipId: 'clip',
    } as const;
    expect(await apply({ ...command, objectType: 'Instance' })).toMatchObject({
      status: 'invalid',
    });
    expect(await apply({ ...command, objectType: 'GenericScore' })).toMatchObject({
      status: 'committed',
    });
    const cell = createProjectEditorSnapshot(data, null).clips?.scenes[0]?.cells[0];
    if (cell?.kind !== 'clip') throw new Error('GenericScore clip was not published.');
    const saved = data.saveToString();
    history.markClean();
    for (const patch of [
      { startTime: { value: 2, timeBase: 'BEATS' } },
      { subjectiveDuration: { value: 0, timeBase: 'BEATS' } },
    ]) {
      expect(
        await commit({
          score: { type: 'updateSharedProperties', target: cell.editorTarget, patch },
        }),
      ).toMatchObject({ status: 'invalid' });
      expect(data.saveToString()).toBe(saved);
      expect(history.isDirty()).toBe(false);
    }
  });
});
