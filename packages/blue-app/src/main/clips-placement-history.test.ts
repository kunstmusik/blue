import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  AudioClip,
  BlueData,
  CurveType,
  PianoRoll,
  TimeDuration,
  TimePosition,
  previewClipPlacement,
} from '@blue/data';
import { decodeWavFile } from '@blue/data/test-support';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { preflightAudioLayout } from './audio-layout-preflight';
import { getScoreObjectId } from '../shared/project-editor/identity';
import { createProjectEditorSnapshot } from '../shared/project-editor';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { clipsHistory, clipsTransferHistory } from './clips-history-test-support';
import { getClipPlacementPreview } from './ipc/project-document-ipc';

function setup(reconciliation?: ProjectRuntimeReconciliation) {
  const harness = clipsHistory(reconciliation);
  const { data, group } = harness;
  const clips = data.getClips(),
    scene = clips.addScene(),
    groupId = group.getUniqueId();
  for (let index = 0; index < group.length; index++) {
    const roll = new PianoRoll();
    roll.setName('Track ' + index);
    roll.setSubjectiveDuration(TimeDuration.beats(index === 0 ? 2 : 4));
    clips.setCell(scene.id, {
      kind: 'clip',
      id: 'clip-' + index,
      mode: index === 0 ? 'loop' : 'oneShot',
      item: roll,
      groupId,
      trackId: group[index].getUniqueId(),
    });
  }
  return { ...harness, selection: { sceneId: scene.id, startBeat: 4, durationBeats: 4 } };
}
describe('Place in Score commits the exact preview as one edit', () => {
  it('returns stable placement IDs, deduplicates a retry and rejects a second window at the same revision', async () => {
    const publish = vi.fn();
    const runtime = new ProjectRuntimeReconciliation({ onRuntimeScoreCommit: publish });
    runtime.registerPerformance(
      'timeline',
      1,
      {
        async applyOperation() {
          return { status: 'applied' };
        },
      },
      new Map(),
      { runtimeScoreOwned: true },
    );
    const { data, group, history, request, undo, redo, documentId, selection, revision } =
      setup(runtime);
    const before = data.saveToString();
    const preview = previewClipPlacement(data, selection);
    expect(preview.blockers).toEqual([]);
    expect(history.isDirty()).toBe(false);
    const patch = { type: 'place' as const, ...selection, previewRevision: revision() };
    const op = request(patch),
      other = new MockHistoryContext('detached');
    const [first, second] = await Promise.all([
      history.commit(op),
      history.commit(
        other.nextCommitRequest(documentId, 0, 'Place scene in Score', [{ clips: patch }]),
      ),
    ]);
    expect(first.status).toBe('committed');
    expect(second.status).toBe('stale');
    if (first.status !== 'committed') throw new Error('Expected commit');
    expect(history.read().undoLabel).toBe('Place scene in Score');
    const ids = () =>
      Array.from(group).flatMap((t) => Array.from(t, (item) => getScoreObjectId(item)));
    expect(first.receipt?.placementIds).toEqual(ids());
    expect(new Set(ids()).size).toBe(3);
    expect(first.changedTargets).toEqual(['score']);
    expect(await history.commit(op)).toEqual(first);
    expect(publish).toHaveBeenCalledTimes(1);
    const after = data.saveToString();
    await undo();
    expect(data.saveToString()).toBe(before);
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(data.saveToString()).toBe(after);
    expect(ids()).toEqual(first.receipt?.placementIds);
    expect(publish).toHaveBeenCalledTimes(3);
  });
  it('uses the explicit preview beat and routes a clip to its own exact root Track', async () => {
    const { data, scene, group, otherGroup, track, session, revision, apply, history, undo, redo } =
      clipsTransferHistory();
    const project = session.read();
    const startBeat = 13.25;
    const input = {
      sceneId: scene.id,
      clipId: 'linked-source',
      startBeat,
      sessionId: project.sessionId,
      documentId: project.documentId,
      revision: project.revision,
    };
    const before = data.saveToString();
    expect(getClipPlacementPreview(project, { ...input, track: track(0, otherGroup) })).toEqual({
      ok: false,
      reason: 'Invalid placement preview request.',
    });
    const preview = getClipPlacementPreview(project, input);
    expect(preview).toMatchObject({
      ok: true,
      preview: {
        startBeat,
        blockers: [],
        tracks: [{ groupId: group.getUniqueId(), trackId: track().trackId }],
      },
    });
    const patch = {
      type: 'place' as const,
      sceneId: input.sceneId,
      clipId: input.clipId,
      startBeat,
      previewRevision: revision(),
    };
    expect(data.saveToString()).toBe(before);
    expect(await apply(patch)).toMatchObject({ status: 'committed', changedTargets: ['score'] });
    const after = data.saveToString();
    expect(await apply(patch)).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/stale/),
    });
    expect(data.saveToString()).toBe(after);
    expect(group[0]).toHaveLength(1);
    expect(otherGroup[0]).toHaveLength(0);
    expect(group[0][0]!.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(startBeat);
    expect(history.read().undoLabel).toBe('Place clip in Score');
    expect(await undo()).toMatchObject({ status: 'committed' });
    expect(history.isDirty()).toBe(false);
    expect(data.saveToString()).toBe(before);
    expect(await redo()).toMatchObject({ status: 'committed' });
    expect(data.saveToString()).toBe(after);
  });

  it.each(['scene', 'track'] as const)(
    'refuses an abandoned preview after its %s is removed',
    async (kind) => {
      const { data, group, selection, history, revision, request, apply, commit } = setup();
      const before = data.saveToString();
      const preview = previewClipPlacement(data, selection);
      const oldRequest = request({ type: 'place', ...selection, previewRevision: revision() });
      expect(preview.blockers).toEqual([]);
      expect(data.saveToString()).toBe(before);
      expect(history.read().canUndo).toBe(false);
      if (kind === 'scene') await apply({ type: 'removeScene', sceneId: selection.sceneId });
      else
        await commit({
          score: { type: 'removeLayer', groupId: group.getUniqueId(), layerIndex: 1 },
        });
      const changed = data.saveToString();
      expect((await history.commit(oldRequest)).status).toBe('stale');
      expect(data.saveToString()).toBe(changed);
      expect(revision()).toBe(1);
    },
  );

  it('discards earlier prepared placements when copying the last payload fails', async () => {
    const { data, group, apply, history, revision, selection } = setup();
    const cell = data.getClips().scenes[0].cells[1];
    if (cell.kind !== 'clip' || !(cell.item instanceof PianoRoll))
      throw new Error('Expected PianoRoll fixture');
    const before = data.saveToString();
    const copy = vi.spyOn(cell.item, 'deepCopy').mockImplementation(() => {
      throw new Error('Copy failed on the final Track');
    });
    const response = await apply({ type: 'place', ...selection, previewRevision: revision() });
    copy.mockRestore();
    expect(response).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/final Track/),
    });
    expect(group.every((track) => track.length === 0)).toBe(true);
    expect(data.saveToString()).toBe(before);
    expect(revision()).toBe(0);
    expect(history.read().canUndo).toBe(false);
    expect(history.isDirty()).toBe(false);
  });
  it('recomputes a late Track conflict, refuses a stale preview and leaves every Track unchanged', async () => {
    const { data, group, apply, revision, history, selection } = setup();
    const existing = new PianoRoll();
    existing.setStartTime(TimePosition.beats(5));
    existing.setSubjectiveDuration(TimeDuration.beats(1));
    group[1].push(existing);
    const original = data.saveToString();
    const blocked = await apply({ type: 'place', ...selection, previewRevision: revision() });
    expect(blocked).toMatchObject({ status: 'invalid', reason: expect.stringMatching(/overlap/i) });
    expect(group[0]).toHaveLength(0);
    expect(data.saveToString()).toBe(original);
    expect(history.isDirty()).toBe(false);
    await apply({ type: 'createScene' });
    const stale = await apply({ type: 'place', ...selection, previewRevision: 0 });
    expect(stale).toMatchObject({ status: 'invalid', reason: expect.stringMatching(/refresh/i) });
    expect(revision()).toBe(1);
  });

  it('keeps all Tracks unchanged when the destination tempo extends an Original clip into an item', async () => {
    const { data, group, apply, revision, history, selection, undo, redo } = setup();
    const context = data.getScore().getTimeContext();
    const tempo = context.getTempoMap();
    tempo.setEnabled(true);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    const clip = new AudioClip();
    clip.setAudioFile('media/original.wav');
    clip.setAudioDuration(12);
    clip.editTiming(context, { kind: 'excerpt', startSeconds: 6, endSeconds: 8 });
    const previous = data.getClips().getScene(selection.sceneId)!.cells[1]!;
    if (previous.kind !== 'clip') throw new Error('Missing bin fixture');
    data.getClips().setCell(selection.sceneId, { ...previous, item: clip });
    const existing = new PianoRoll();
    existing.setStartTime(TimePosition.beats(11));
    existing.setSubjectiveDuration(TimeDuration.beats(1));
    group[1].push(existing);
    const original = data.saveToString();
    const request = { type: 'place' as const, sceneId: selection.sceneId, startBeat: 8 };
    expect(previewClipPlacement(data, request)).toMatchObject({
      endBeat: 12,
      blockers: [expect.stringMatching(/overlap/)],
    });
    expect(await apply({ ...request, previewRevision: revision() })).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/overlap/),
    });
    expect(data.saveToString()).toBe(original);
    expect(history.read().canUndo).toBe(false);
    expect(history.isDirty()).toBe(false);

    const touching = { ...request, startBeat: 12 };
    expect(previewClipPlacement(data, touching)).toMatchObject({ endBeat: 16, blockers: [] });
    expect(await apply({ ...touching, previewRevision: revision() })).toMatchObject({
      status: 'committed',
    });
    expect(group[0]).toHaveLength(2);
    expect(group[1]).toHaveLength(2);
    const placed = group[1][1] as AudioClip;
    expect(placed.getStartTime().toBeats(context) + placed.getTimelineDurationBeats(context)).toBe(
      16,
    );
    expect(placed.getExcerpt()).toEqual({ mode: 'original', endSeconds: 8 });
    expect(history.isDirty()).toBe(true);
    const committed = data.saveToString();
    await undo();
    expect(data.saveToString()).toBe(original);
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(data.saveToString()).toBe(committed);
  });

  it('keeps Score geometry and Clips length on their playback clocks through a fade edit and Undo', async () => {
    const { data, group, track, history, commit, undo, redo } = clipsHistory();
    data.getGlobalOrcSco().setGlobalSco('t 0 120');
    const context = data.getScore().getTimeContext();
    const clip = new AudioClip();
    clip.setAudioFile('media/original.wav');
    clip.setAudioDuration(5);
    clip.setStartTime(TimePosition.beats(8));
    clip.editTiming(context, { kind: 'excerpt', startSeconds: 1, endSeconds: 3 });
    clip.setFadeIn(0.25);
    clip.setFadeOut(0.25);
    group[0]!.push(clip);
    const bin = AudioClip.copyFrom(clip);
    bin.setStartTime(TimePosition.beats(0));
    const scene = data.getClips().addScene();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'bounded',
      mode: 'oneShot',
      item: bin,
      groupId: track().rootGroupId,
      trackId: track().trackId,
    });
    const snapshot = () => createProjectEditorSnapshot(data, null);
    const score = () =>
      snapshot().score?.layerGroups.find(({ groupId }) => groupId === group.getUniqueId());
    const item = () => score()?.layers[0]?.items[0];
    expect(score()).toMatchObject({
      audioClipTempoMap: { enabled: true, points: [{ beat: 0, tempo: 120 }] },
    });
    expect(item()).toMatchObject({
      startBeats: 8,
      durationBeats: 4,
      durationTimeBase: 'SECONDS',
      barRenderer: {
        sourceStartSeconds: 1,
        fadeInBeats: 0.5,
        fadeOutBeats: 0.5,
        edgeOffsets: { left: -2, right: 4 },
      },
    });
    expect(snapshot().clips?.scenes[0]?.cells[0]).toMatchObject({
      durationBeats: 4,
      durationTimeBase: 'SECONDS',
    });
    const target = item()?.editorTarget;
    if (!target) throw new Error('Missing bounded AudioClip editor target');
    history.markClean();
    expect(
      await commit({
        score: { type: 'updateTypeSpecificEditor', target, patch: { fadeIn: 0.75 } },
      }),
    ).toMatchObject({ status: 'committed' });
    expect(item()?.barRenderer).toMatchObject({ fadeInBeats: 1.5, fadeOutBeats: 0.5 });
    await undo();
    expect(item()?.barRenderer).toMatchObject({ fadeInBeats: 0.5, fadeOutBeats: 0.5 });
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(item()?.barRenderer).toMatchObject({ fadeInBeats: 1.5, fadeOutBeats: 0.5 });
    expect(item()).toMatchObject({ startBeats: 8, durationBeats: 4, durationTimeBase: 'SECONDS' });
  });

  it.each([false, true])(
    'rejects containment at one ULP with the shorter clip placed first: %s',
    async (shortFirst) => {
      const { data, group, apply, revision, history } = clipsHistory();
      const clips = data.getClips();
      const shortDuration = 2 ** -53;
      const spans = [
        { startBeat: 0, durationBeats: 1 },
        { startBeat: 1 - shortDuration, durationBeats: shortDuration },
      ];
      if (shortFirst) spans.reverse();
      const [first, second] = spans.map((span, index) => {
        const scene = clips.addScene();
        for (const trackIndex of index === 0 ? [0] : [0, 1]) {
          const item = new PianoRoll();
          item.setSubjectiveDuration(TimeDuration.beats(span.durationBeats));
          clips.setCell(scene.id, {
            kind: 'clip',
            id: `clip-${index}-${trackIndex}`,
            mode: 'oneShot',
            item,
            groupId: group.getUniqueId(),
            trackId: group[trackIndex].getUniqueId(),
          });
        }
        return { sceneId: scene.id, ...span };
      });
      expect((await apply({ type: 'place', ...first, previewRevision: revision() })).status).toBe(
        'committed',
      );
      const original = data.saveToString();
      const historyBefore = history.read();
      expect(previewClipPlacement(data, second).blockers[0]).toMatch(/overlap/i);
      const blocked = await apply({ type: 'place', ...second, previewRevision: revision() });
      expect(blocked).toMatchObject({
        status: 'invalid',
        reason: expect.stringMatching(/overlap/i),
      });
      expect(group[0]).toHaveLength(1);
      expect(group[1]).toHaveLength(0);
      expect(data.saveToString()).toBe(original);
      expect(history.read()).toEqual(historyBefore);
    },
  );
});

it.each([false, true])(
  'places an independent synced prefix with reverse=%s in one history entry',
  async (reverse) => {
    const { data, group, request, history, selection, revision, undo, redo } = setup();
    const clip = new AudioClip();
    clip.setAudioFile('media/once.wav');
    clip.setAudioDuration(8);
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'fitBeats',
      beats: 4,
      startSeconds: 6,
      endSeconds: 8,
    });
    clip.setReverse(reverse);
    data.getClips().setCell(selection.sceneId, {
      kind: 'clip',
      id: 'fit',
      item: clip,
      mode: 'oneShot',
      groupId: group.getUniqueId(),
      trackId: group[0]!.getUniqueId(),
    });
    history.markClean();
    const before = data.saveToString();
    expect(
      await history.commit(
        request({
          type: 'place',
          ...selection,
          clipId: 'fit',
          durationBeats: 2,
          previewRevision: revision(),
        }),
      ),
    ).toMatchObject({ status: 'committed' });
    const item = group[0]![0] as AudioClip;
    expect(item).not.toBe(clip);
    expect(item.getFileStartTime()).toBe(reverse ? 7 : 6);
    expect(item.getExcerpt()).toEqual({
      mode: 'sync',
      endSeconds: reverse ? 8 : 7,
      sourceBpm: 120,
    });
    expect(item.getAudioFile()).toBe('media/once.wav');
    const saved = data.saveToString();
    expect(BlueData.loadFromString(saved).saveToString()).toBe(saved);
    expect(history.isDirty()).toBe(true);
    expect(await undo()).toMatchObject({ status: 'committed' });
    expect(data.saveToString()).toBe(before);
    expect(history.isDirty()).toBe(false);
    expect(await redo()).toMatchObject({ status: 'committed' });
    expect(data.saveToString()).toBe(saved);
  },
);

it.each([
  { kind: 'leftEdge', startSeconds: 1, endSeconds: 2 },
  { kind: 'rightEdge', startSeconds: 2, endSeconds: 3 },
] as const)(
  'keeps the physical bounds and project identity through a reverse $kind edit',
  async ({ kind, startSeconds, endSeconds }) => {
    const { data, group, history, commit, undo, redo } = clipsHistory();
    const context = data.getScore().getTimeContext();
    const clip = new AudioClip();
    clip.setAudioFile('asymmetric.wav');
    clip.setAudioDuration(4);
    clip.setStartTime(TimePosition.beats(2));
    clip.editTiming(context, { kind: 'excerpt', startSeconds: 1, endSeconds: 3 });
    clip.setReverse(true);
    group[0]!.push(clip);
    const item = () =>
      createProjectEditorSnapshot(data, null).score?.layerGroups[0]?.layers[0]?.items[0];
    const target = item()?.editorTarget;
    if (!target) throw new Error('Missing reversed AudioClip target');
    const original = item();
    expect(original?.barRenderer).toMatchObject({
      reverse: true,
      edgeOffsets: { left: -1, right: 1 },
    });
    const committed = await commit({
      score: { type: 'editAudioClipTiming', target, edit: { kind, beat: 3 } },
    });
    expect(committed.status).toBe('committed');
    expect(item()).toMatchObject({
      objectId: original?.objectId,
      startBeats: kind === 'leftEdge' ? 3 : 2,
      durationBeats: 1,
      barRenderer: { sourceStartSeconds: startSeconds, excerpt: { endSeconds } },
    });
    const changed = item();
    expect(history.isDirty()).toBe(true);
    await undo();
    expect(item()).toEqual(original);
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(item()).toEqual(changed);
  },
);

it.runIf(process.env.BLUE_REQUIRE_CSOUND_AUDIO_TESTS === '1')(
  'restores the actual Original file traversal after undoing Reverse',
  async () => {
    const directory = mkdtempSync(join(tmpdir(), 'blue-reverse-undo-'));
    try {
      const rate = 48000;
      const source = join(directory, 'source.wav');
      const bytes = Buffer.from(buildWavBytes(1, rate, 16, 2 * rate));
      for (let frame = 0; frame < 2 * rate; frame++) {
        const frequency = frame < rate ? 240 : 720;
        const pcm = Math.round(8000 * Math.sin((2 * Math.PI * frequency * frame) / rate));
        bytes.writeInt16LE(pcm, 44 + 2 * frame);
      }
      writeFileSync(source, bytes);
      const { data, group, history, commit, undo, redo } = clipsHistory();
      data.getMixer().setEnabled(false);
      data.getMixer().setPanningEnabled(false);
      Object.assign(data.getProjectProperties(), {
        diskChannels: '1',
        diskSampleRate: String(rate),
        diskUseZeroDbFS: true,
        diskZeroDbFS: '1',
      });
      const clip = new AudioClip();
      clip.setAudioFile(source);
      clip.setAudioDuration(2);
      clip.setFileStartTime(0.25);
      clip.setSubjectiveDuration(TimeDuration.seconds(4));
      group[0]!.push(clip);
      const target = createProjectEditorSnapshot(data, null).score?.layerGroups[0]?.layers[0]
        ?.items[0]?.editorTarget;
      if (!target) throw new Error('Missing historical AudioClip target');

      const render = (name: string) => {
        const layout = preflightAudioLayout(data, { isDiskRender: true });
        expect(layout.success, JSON.stringify(layout.diagnostics)).toBe(true);
        const csd = join(directory, name + '.csd');
        const wav = join(directory, name + '.wav');
        writeFileSync(csd, data.toDiskCSD(undefined, layout.manifest));
        const result = spawnSync('csound', ['-d', '-m0', '-W', '-f', '-o', wav, csd], {
          encoding: 'utf8',
        });
        expect(result.status, result.stderr + result.stdout).toBe(0);
        return decodeWavFile(wav).samples;
      };
      const original = render('original');
      expect(
        await commit({
          score: { type: 'updateTypeSpecificEditor', target, patch: { reverse: true } },
        }),
      ).toMatchObject({ status: 'committed' });
      const reversed = render('reversed');
      const crossings = (samples: Float64Array, seconds: number) => {
        const first = Math.round(seconds * rate);
        let count = 0;
        for (let frame = first; frame < first + rate / 4; frame++) {
          if (samples[frame]! >= 0 && samples[frame - 1]! < 0) count++;
        }
        return count;
      };
      expect(crossings(original, 0.2)).toBeCloseTo(60, 0);
      expect(crossings(reversed, 0.2)).toBeCloseTo(180, 0);
      expect(crossings(reversed, 2.2)).toBeCloseTo(180, 0);
      await undo();
      expect(render('undo')).toEqual(original);
      expect(history.isDirty()).toBe(false);
      await redo();
      expect(render('redo')).toEqual(reversed);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  },
);
