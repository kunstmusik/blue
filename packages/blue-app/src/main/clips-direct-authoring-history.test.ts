import { describe, expect, it, vi } from 'vite-plus/test';
import {
  AudioClip,
  BlueData,
  GenericScore,
  PianoRoll,
  TimeDuration,
  TimePosition,
} from '@blue/data';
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

  it.each(['score', 'clips'] as const)(
    'fits an existing %s AudioClip in one reversible edit',
    async (owner) => {
      const { data, group, track, history, commit, undo, redo } = clipsHistory();
      const clip = new AudioClip();
      clip.setAudioFile('offline.wav');
      clip.setAudioDuration(9);
      clip.setStartTime(TimePosition.beats(owner === 'clips' ? 0 : 3));
      clip.setSubjectiveDuration(TimeDuration.seconds(5));
      if (owner === 'clips') {
        const scene = data.getClips().addScene();
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: 'fit-me',
          groupId: track().rootGroupId,
          trackId: track().trackId,
          mode: 'oneShot',
          item: clip,
        });
      } else {
        group[0]!.push(clip);
      }
      const snapshot = createProjectEditorSnapshot(data, null);
      const cell = snapshot.clips?.scenes[0]?.cells[0];
      const target =
        cell?.kind === 'clip'
          ? cell.editorTarget
          : snapshot.score?.layerGroups[0]?.layers[0]?.items[0]?.editorTarget;
      if (!target) throw new Error('No audio editor target');
      history.markClean();
      const original = data.saveToString();
      const score = {
        type: 'editAudioClipTiming' as const,
        target,
        edit: { kind: 'fitBeats' as const, beats: 4, startSeconds: 6, endSeconds: 8 },
      };
      expect(await commit({ score })).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(clip.getAudioFile()).toBe('offline.wav');
      expect(clip.getExcerpt()).toEqual({ mode: 'sync', endSeconds: 8, sourceBpm: 120 });
      expect(history.isDirty()).toBe(true);
      const updated = data.saveToString();
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(data.saveToString()).toBe(original);
      expect(history.isDirty()).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(data.saveToString()).toBe(updated);
      expect(clip.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(
        owner === 'clips' ? 0 : 3,
      );
      history.markClean();
      expect(
        (await commit({ score: { ...score, target: { ...target, selectionId: 'stale-audio' } } }))
          .status,
      ).not.toBe('committed');
      expect(data.saveToString()).toBe(updated);
      expect(history.isDirty()).toBe(false);
    },
  );

  it.each(
    (['score', 'clips'] as const).flatMap((owner) =>
      (['name', 'color'] as const).map((field) => ({ owner, field })),
    ),
  )(
    'edits AudioClip $field in $owner as one save-checkpoint-aware history entry',
    async ({ owner, field }) => {
      const { data, group, track, history, context, documentId, revision, undo, redo } =
        clipsHistory();
      const clip = new AudioClip();
      clip.setName('Original name');
      clip.setBackgroundColor(0xffef4444);
      clip.setAudioFile('offline.wav');
      clip.setAudioDuration(4);
      clip.setSubjectiveDuration(TimeDuration.seconds(4));
      if (owner === 'clips') {
        const scene = data.getClips().addScene();
        const { rootGroupId: groupId, trackId } = track();
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: 'renamed',
          groupId,
          trackId,
          mode: 'loop',
          item: clip,
        });
      } else {
        group[0]!.push(clip);
      }
      const snapshot = createProjectEditorSnapshot(data, null);
      const cell = snapshot.clips?.scenes[0]?.cells[0];
      const target =
        cell?.kind === 'clip'
          ? cell.editorTarget
          : snapshot.score?.layerGroups[0]?.layers[0]?.items[0]?.editorTarget;
      if (!target) throw new Error('Missing AudioClip target');
      history.markClean();

      const { label, patch } =
        field === 'name'
          ? { label: 'Rename Audio Clip', patch: { name: 'Edited naïve take' } }
          : { label: 'Change Audio Clip Color', patch: { backgroundColor: 0xff654321 } };
      const properties = (project: BlueData) => {
        const item = resolveEditorTarget(project, target)?.sObj;
        return { name: item?.getName(), backgroundColor: item?.getBackgroundColor() };
      };
      const before = { name: 'Original name', backgroundColor: 0xffef4444 | 0 };
      const after =
        field === 'name'
          ? { ...before, name: 'Edited naïve take' }
          : { ...before, backgroundColor: 0xff654321 | 0 };
      expect(properties(data)).toEqual(before);
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, revision(), label, [
            {
              score: { type: 'updateSharedProperties', target, patch },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      expect(history.read()).toMatchObject({ cursor: 1, length: 1, undoLabel: label });
      expect(history.isDirty()).toBe(true);
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(clip.getAudioFile()).toBe('offline.wav');
      const saved = BlueData.loadFromString(data.saveToString());
      history.checkpointSave();
      expect(properties(saved)).toEqual(after);
      expect(history.isDirty()).toBe(false);

      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(history.read()).toMatchObject({ cursor: 0, redoLabel: label });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(properties(data)).toEqual(before);
      expect(history.isDirty()).toBe(true);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(properties(data)).toEqual(after);
      expect(history.isDirty()).toBe(false);
    },
  );

  it.each(['score', 'clips'] as const)(
    'round-trips a reversed %s Duration edit and preserves the audible start',
    async (owner) => {
      const { data, group, track, history, context, documentId, revision, undo, redo } =
        clipsHistory();
      const clock = data.getScore().getTimeContext();
      clock.getTempoMap().setEnabled(true);
      clock.getTempoMap().setTempo(120);
      const bin = owner === 'clips';
      const startBeat = bin ? 0 : 3;
      const clip = new AudioClip();
      clip.setAudioFile('offline.wav');
      clip.setAudioDuration(4);
      clip.setStartTime(TimePosition.beats(startBeat));
      const range = { startSeconds: bin ? 2 : 0.5, endSeconds: 3.5 };
      clip.editTiming(
        clock,
        bin ? { kind: 'fitBpm', bpm: 120, ...range } : { kind: 'excerpt', ...range },
      );
      clip.setReverse(true);
      if (bin) {
        const scene = data.getClips().addScene();
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: 'reversed',
          groupId: track().rootGroupId,
          trackId: track().trackId,
          mode: 'loop',
          item: clip,
        });
      } else {
        group[0]!.push(clip);
      }
      const snapshot = createProjectEditorSnapshot(data, null);
      const cell = snapshot.clips?.scenes[0]?.cells[0];
      const target =
        cell?.kind === 'clip'
          ? cell.editorTarget
          : snapshot.score?.layerGroups[0]?.layers[0]?.items[0]?.editorTarget;
      if (!target) throw new Error('No reversed audio editor target');
      history.markClean();
      const before = data.saveToString();

      const seconds = 1.00012345;
      const endBeat = startBeat + (bin ? 6 : seconds * 2);
      const edge = AudioClip.copyFrom(clip);
      edge.resizeRight(clock, endBeat);
      const label = 'Trim Audio Clip';
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, revision(), label, [
            {
              score: {
                type: 'editAudioClipTiming',
                target,
                edit: bin
                  ? { kind: 'rightEdge', beat: endBeat }
                  : {
                      kind: 'excerpt',
                      startSeconds: range.endSeconds - seconds,
                      endSeconds: range.endSeconds,
                    },
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      expect(clip.getFileStartTime()).toBeCloseTo(edge.getFileStartTime(), 12);
      expect(clip.getExcerpt()).toEqual(edge.getExcerpt());
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(history.read()).toMatchObject({ undoLabel: label, length: 1 });
      expect(history.isDirty()).toBe(true);

      const after = data.saveToString();
      const reopened = BlueData.loadFromString(after);
      const restored = resolveEditorTarget(reopened, target)?.sObj;
      expect(restored).toBeInstanceOf(AudioClip);
      if (!(restored instanceof AudioClip)) throw new Error('Missing reopened AudioClip');
      expect(restored.getAudioFile()).toBe('offline.wav');
      expect(restored.getFileStartTime()).toBe(clip.getFileStartTime());
      expect(restored.getExcerpt()).toEqual(clip.getExcerpt());
      expect(restored.getSubjectiveDuration()).toEqual(clip.getSubjectiveDuration());
      expect(restored.getSubjectiveDuration().getValue()).toBeCloseTo(bin ? 6 : seconds, 12);

      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(data.saveToString()).toBe(before);
      expect(history.isDirty()).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(resolveEditorTarget(data, target)?.sObj).toBe(clip);
      expect(data.saveToString()).toBe(after);
      expect(history.isDirty()).toBe(true);
    },
  );

  it.each(['score', 'clips'] as const)(
    'uses the effective Global Score clock when fitting and editing %s fades',
    async (owner) => {
      const { data, group, track, history, commit, undo, redo } = clipsHistory();
      data.getGlobalOrcSco().setGlobalSco('t 0 120');
      const clip = new AudioClip();
      clip.setAudioFile('offline.wav');
      clip.setAudioDuration(9);
      clip.setStartTime(TimePosition.beats(owner === 'clips' ? 0 : 3));
      clip.setSubjectiveDuration(TimeDuration.seconds(3));
      clip.setFadeIn(1.25);
      clip.setFadeOut(1);
      if (owner === 'clips') {
        const scene = data.getClips().addScene();
        data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: 'fit-fades',
          groupId: track().rootGroupId,
          trackId: track().trackId,
          mode: 'oneShot',
          item: clip,
        });
      } else {
        group[0]!.push(clip);
      }
      const snapshot = createProjectEditorSnapshot(data, null);
      const cell = snapshot.clips?.scenes[0]?.cells[0];
      const target =
        cell?.kind === 'clip'
          ? cell.editorTarget
          : snapshot.score?.layerGroups[0]?.layers[0]?.items[0]?.editorTarget;
      if (!target) throw new Error('No audio editor target');
      const shortFit = {
        type: 'editAudioClipTiming' as const,
        target,
        edit: { kind: 'fitBeats' as const, beats: 4, startSeconds: 6, endSeconds: 8 },
      };
      history.markClean();
      const original = data.saveToString();
      expect(await commit({ score: shortFit })).toMatchObject({ status: 'invalid' });
      expect(data.saveToString()).toBe(original);
      expect(history.isDirty()).toBe(false);
      expect(
        await commit({ score: { ...shortFit, edit: { ...shortFit.edit, beats: 6 } } }),
      ).toMatchObject({
        status: 'committed',
      });
      const fitted = data.saveToString();
      const fade = (fadeIn: number) =>
        commit({ score: { type: 'updateTypeSpecificEditor', target, patch: { fadeIn } } });
      expect(await fade(2.1)).toMatchObject({ status: 'invalid' });
      expect(data.saveToString()).toBe(fitted);
      expect(await fade(2)).toMatchObject({ status: 'committed' });
      expect(clip.getFadeIn()).toBe(2);
      await undo();
      expect(data.saveToString()).toBe(fitted);
      await redo();
      expect(clip.getFadeIn()).toBe(2);
    },
  );
});
