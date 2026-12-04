import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, PianoRoll } from '@blue/data';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { clipsHistory } from './clips-history-test-support';
import {
  createProjectEditorSnapshot,
  createScopedProjectEditorSnapshot,
  validateProjectDocumentPatch,
} from '../shared/project-editor';
import type { ClipsPatch, ScorePatch } from '../shared/project-editor/contract';

describe('Clips scene history', () => {
  it('saves the launch grid even before the first scene and restores it through Undo and Redo', async () => {
    const { data, history, apply, undo, redo } = clipsHistory();
    const original = data.saveToString();
    expect(original).not.toContain('<clips');
    expect((await apply({ type: 'setLaunchQuantization', value: '1/8' })).status).toBe('committed');
    expect(history.read().undoLabel).toBe('Change clip launch quantization');
    const saved = data.saveToString();
    expect(BlueData.loadFromString(saved).getClips().launchQuantization).toBe('1/8');
    expect(() =>
      BlueData.loadFromString(
        saved.replace('launchQuantization="1/8"', 'launchQuantization="invalid"'),
      ),
    ).toThrow(/quantization/i);
    expect((await undo()).status).toBe('committed');
    expect(history.isDirty()).toBe(false);
    expect(data.saveToString()).toBe(original);
    expect((await redo()).status).toBe('committed');
    expect(data.saveToString()).toBe(saved);
  });
  it.each(['legatoFromClip', 'legatoFromProject'] as const)(
    'saves %s independently of the grid and restores it with Undo and Redo',
    async (value) => {
      const { data, history, apply, undo, redo } = clipsHistory();
      const original = data.saveToString();
      expect(BlueData.loadFromString(original).getClips().launchMode).toBe('triggerFromStart');
      expect((await apply({ type: 'setLaunchMode', value })).status).toBe('committed');
      expect(history.read().undoLabel).toBe('Change clip launch mode');
      const saved = data.saveToString();
      expect(saved).toContain('launchMode="' + value + '"');
      expect(saved).not.toContain('launchQuantization=');
      expect(BlueData.loadFromString(saved).getClips().launchMode).toBe(value);
      expect(() => BlueData.loadFromString(saved.replace(value, 'unknownMode'))).toThrow(
        /launch mode/i,
      );
      expect((await undo()).status).toBe('committed');
      expect(history.isDirty()).toBe(false);
      expect(data.saveToString()).toBe(original);
      expect((await redo()).status).toBe('committed');
      expect(data.saveToString()).toBe(saved);
      await apply({ type: 'setLaunchQuantization', value: '1/8' });
      const mixed = BlueData.loadFromString(data.saveToString()).getClips();
      expect([mixed.launchMode, mixed.launchQuantization]).toEqual([value, '1/8']);
      await apply({ type: 'setLaunchMode', value: 'triggerFromStart' });
      expect(data.saveToString()).not.toContain('launchMode=');
      expect(data.getClips().launchQuantization).toBe('1/8');
    },
  );

  it('publishes sparse rows and restores the ordered, independently identified scene children', async () => {
    const { data, history, track, apply, undo, redo, revision } = clipsHistory();
    const clips = data.getClips();
    expect(createProjectEditorSnapshot(data, null).clips).toEqual({
      scenes: [],
      launchQuantization: '1 bar',
      launchMode: 'triggerFromStart',
    });
    expect(history.isDirty()).toBe(false);
    expect((await apply({ type: 'createScene' })).status).toBe('committed');
    const sceneId = clips.scenes[0].id;
    expect(
      (await apply({ type: 'updateScene', sceneId, name: 'Verse', color: '#abcdef' })).status,
    ).toBe('committed');
    expect(
      (await apply({ type: 'setStop', sceneId, track: track(), expected: { kind: 'keep' } }))
        .status,
    ).toBe('committed');
    const before = revision();
    expect(
      (await apply({ type: 'setStop', sceneId, track: track(), expected: { kind: 'stop' } }))
        .status,
    ).toBe('unchanged');
    expect(revision()).toBe(before);
    history.markClean();
    expect((await apply({ type: 'duplicateScene', sceneId })).status).toBe('committed');
    expect(history.read().undoLabel).toBe('Duplicate scene');
    const duplicateId = clips.scenes[1].id;
    expect(duplicateId).not.toBe(sceneId);
    expect(clips.scenes[1].cells).toEqual(clips.scenes[0].cells);
    expect((await undo()).status).toBe('committed');
    expect(history.isDirty()).toBe(false);
    expect((await redo()).status).toBe('committed');
    expect(clips.scenes[1].id).toBe(duplicateId);
    await apply({ type: 'moveScene', sceneId: duplicateId, beforeSceneId: sceneId });
    expect(clips.scenes.map((s) => s.id)).toEqual([duplicateId, sceneId]);
    await apply({ type: 'clearCell', sceneId, track: track(), expected: { kind: 'stop' } });
    const scoped = createScopedProjectEditorSnapshot(data, null, 0, undefined, ['clips']);
    expect(scoped.clips?.scenes[1]).toEqual({
      id: sceneId,
      name: 'Verse',
      color: '#abcdef',
      cells: [],
    });
    expect(scoped.score).toBeUndefined();
    await apply({ type: 'removeScene', sceneId: duplicateId });
    expect(clips.scenes.map((s) => s.id)).toEqual([sceneId]);
    await undo();
    expect(clips.scenes[0].id).toBe(duplicateId);
  });

  it.each(['scene', 'clip'] as const)(
    'rejects XML-forbidden %s names without changing the document or history',
    async (kind) => {
      const { data, history, track, apply, undo, redo, revision } = clipsHistory();
      const sceneId = data.getClips().addScene().id;
      const { rootGroupId: groupId, trackId } = track();
      const clipId = 'roll';
      data.getClips().setCell(sceneId, {
        kind: 'clip',
        groupId,
        trackId,
        id: clipId,
        mode: 'oneShot',
        item: new PianoRoll(),
      });
      const readName = (project: BlueData) => {
        const clips = project.getClips();
        if (kind === 'scene') return clips.getScene(sceneId)?.name;
        const cell = clips.getCell(sceneId, groupId, trackId);
        return cell?.kind === 'clip' ? cell.item.getName() : undefined;
      };
      const rename = (name: string) =>
        apply(
          kind === 'scene'
            ? { type: 'updateScene', sceneId, name }
            : { type: 'updateClip', sceneId, track: track(), clipId, name },
        );
      const originalName = readName(data);
      const validName = 'Verse &\tChorus \u{1F3B5}';
      expect((await rename(validName)).status).toBe('committed');
      history.markClean();
      const saved = data.saveToString();
      const historyBefore = history.read();
      const revisionBefore = revision();

      for (const [name, code] of [
        ['Bad\u0001name', 'U+0001'],
        ['Bad\uD800name', 'U+D800'],
      ] as const) {
        const rejected = await rename(name);
        expect(rejected).toMatchObject({
          status: 'invalid',
          reason: expect.stringContaining(code),
        });
        expect(readName(data)).toBe(validName);
        expect(history.isDirty()).toBe(false);
        expect(revision()).toBe(revisionBefore);
        expect(history.read()).toEqual(historyBefore);
        expect(data.saveToString()).toBe(saved);
      }

      expect(readName(BlueData.loadFromString(saved))).toBe(validName);
      expect((await undo()).status).toBe('committed');
      expect(readName(data)).toBe(originalName);
      expect(history.isDirty()).toBe(true);
      expect((await redo()).status).toBe('committed');
      expect(readName(data)).toBe(validName);
      expect(history.isDirty()).toBe(false);
    },
  );

  it.each(['removeLayer', 'removeLayerRanges', 'removeLayerGroup'] as const)(
    'reverses %s and its cell cleanup in a single entry',
    async (type) => {
      const { data, group, history, commit, undo, redo } = clipsHistory();
      const groupId = group.getUniqueId(),
        trackId = group[0].getUniqueId();
      const clips = data.getClips();
      const scene = clips.addScene();
      clips.setCell(scene.id, {
        kind: 'clip',
        groupId,
        trackId,
        id: 'roll',
        mode: 'loop',
        item: new PianoRoll(),
      });
      clips.setCell(scene.id, { kind: 'stop', groupId, trackId: group[1].getUniqueId() });
      history.markClean();
      const score: ScorePatch =
        type === 'removeLayer'
          ? { type, groupId, layerIndex: 0 }
          : type === 'removeLayerRanges'
            ? {
                type,
                ranges: [{ groupId, startIndex: 0, endIndex: 1 }],
                deleteEmptyLayerGroups: false,
              }
            : { type, groupId };
      const original = data.saveToString();
      expect((await commit({ score })).status).toBe('committed');
      const after = data.saveToString();
      expect(clips.getScene(scene.id)?.cells).toHaveLength(type === 'removeLayer' ? 1 : 0);
      expect(history.isDirty()).toBe(true);
      await undo();
      expect(data.saveToString()).toBe(original);
      expect(clips.getCell(scene.id, groupId, trackId)).toMatchObject({
        kind: 'clip',
        id: 'roll',
        mode: 'loop',
      });
      expect(history.isDirty()).toBe(false);
      await redo();
      expect(data.saveToString()).toBe(after);
    },
  );

  it('publishes only real Score changes across canonical Clips edits, mixed commits and replay', async () => {
    const publish = vi.fn(),
      applyOperation = vi.fn(async () => ({ status: 'applied' as const }));
    const runtime = new ProjectRuntimeReconciliation({ onRuntimeScoreCommit: publish });
    runtime.registerPerformance('timeline', 1, { applyOperation }, new Map(), {
      runtimeScoreOwned: true,
    });
    runtime.registerPerformance('blueLive', 1, { applyOperation });
    const { data, apply, commit, undo, redo } = clipsHistory(runtime);
    expect((await apply({ type: 'createScene' })).status).toBe('committed');
    await undo();
    await redo();
    expect(publish).not.toHaveBeenCalled();
    expect(applyOperation).not.toHaveBeenCalled();
    const count = data.getScore().length;
    const mixed = {
      clips: { type: 'createScene' as const },
      score: { type: 'addLayerGroup' as const, groupType: 'track' as const },
    };
    expect((await commit(mixed)).status).toBe('committed');
    expect(data.getClips().scenes).toHaveLength(2);
    expect(data.getScore()).toHaveLength(count + 1);
    expect(publish).toHaveBeenCalledTimes(1);
    await undo();
    expect(data.getClips().scenes).toHaveLength(1);
    expect(data.getScore()).toHaveLength(count);
    await redo();
    expect(publish).toHaveBeenCalledTimes(3);
    expect(applyOperation).not.toHaveBeenCalled();
  });

  it('keeps scene operations on their exact document revision even when unrelated preconditions still match', async () => {
    const { data, context, documentId, history, apply } = clipsHistory();
    const row = data.getClips().addScene();
    await apply({ type: 'updateScene', sceneId: row.id, name: 'Current' });
    const delayed = context.nextCommitRequest(
      documentId,
      0,
      'Rename scene',
      [{ clips: { type: 'updateScene', sceneId: row.id, name: 'Outdated' } }],
      {
        preconditions: [
          {
            targetType: 'property',
            targetId: 'projectProperties',
            field: 'author',
            expectedValue: '',
          },
        ],
      },
    );
    expect((await history.commit(delayed)).status).toBe('stale');
    expect(data.getClips().getScene(row.id)?.name).toBe('Current');
  });

  it('rejects forged fields, modes, identities and mismatched Track fences', async () => {
    const { data, apply, track, revision } = clipsHistory();
    const sceneId = data.getClips().addScene().id;
    for (const clips of [
      { type: 'createScene', extra: 1 },
      { type: 'updateScene', sceneId, name: '  ' },
      { type: 'setStop', sceneId, track: track(), expected: { kind: 'stop', clipId: 'fake' } },
      { type: 'updateClip', sceneId, clipId: 'x', track: track(), mode: 'repeat' },
      {
        type: 'clearCell',
        sceneId,
        track: { ...track(), trackId: '' },
        expected: { kind: 'keep' },
      },
    ]) {
      expect(validateProjectDocumentPatch({ clips: clips as ClipsPatch }).valid).toBe(false);
    }
    for (const bad of [
      { ...track(), projectSessionId: 999 },
      { ...track(), projectRevision: 99 },
      { ...track(), trackId: 'gone' },
    ]) {
      expect(
        (await apply({ type: 'setStop', sceneId, track: bad, expected: { kind: 'keep' } })).status,
      ).toBe('invalid');
    }
    expect(revision()).toBe(0);
    expect(data.getClips().scenes[0].cells).toEqual([]);
  });
});
