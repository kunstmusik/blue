import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve, win32 } from 'node:path';
import { clipboardSaveRefs } from '../shared/project-editor/sound-object-clipboard';
import {
  AudioClip,
  BlueData,
  GenericScore,
  Instance,
  PianoNote,
  LiveObject,
  LiveObjectSet,
  PianoRoll,
  TimeDuration,
  TimePosition,
} from '@blue/data';
import { describe, expect, it } from 'vite-plus/test';
import { assignScoreObjectId, createProjectEditorSnapshot } from '../shared/project-editor';
import type { ClipCellExpected } from '../shared/project-editor/contract';
import { isClipsPatch } from '../shared/project-editor/patch-clips';
import { clipsHistory, clipsTransferHistory } from './clips-history-test-support';

describe('Clips copying through project history', () => {
  it('restores a replaced Stop or clip in one Undo and reuses the pasted identity on Redo', async () => {
    const { data, group, track, apply, undo, redo, history } = clipsHistory();
    const clips = data.getClips();
    const sceneId = clips.addScene().id;
    clips.setCell(sceneId, {
      kind: 'stop',
      groupId: group.getUniqueId(),
      trackId: track().trackId,
    });
    const paste = {
      type: 'pasteClip' as const,
      sceneId,
      mode: 'loop' as const,
      serializedXml: new PianoRoll().saveAsXML().toXml(),
    };
    for (const [clipId, expected] of [
      ['first', { kind: 'stop' }],
      ['second', { kind: 'clip', clipId: 'first' }],
    ] as const) {
      const before = data.saveToString();
      history.markClean();
      expect((await apply({ ...paste, clipId, expected, track: track() })).status).toBe(
        'committed',
      );
      const after = data.saveToString();
      expect(clips.getCell(sceneId, group.getUniqueId(), track().trackId)).toMatchObject({
        kind: 'clip',
        id: clipId,
        mode: 'loop',
      });
      expect((await undo()).status).toBe('committed');
      expect(data.saveToString()).toBe(before);
      expect(history.isDirty()).toBe(false);
      expect((await redo()).status).toBe('committed');
      expect(data.saveToString()).toBe(after);
    }
  });
  it('pastes captured Score and clip SoundObjects after a cut, preserving notes, identity and history', async () => {
    const { data, group, track, commit, history, apply, undo, redo } = clipsHistory();
    const scene = data.getClips().addScene();
    const roll = new PianoRoll();
    const note = new PianoNote();
    note.scaleDegree = 5;
    roll.addNote(note);
    roll.setStartTime(TimePosition.beats(8));
    roll.setSubjectiveDuration(TimeDuration.seconds(2));
    group[0].push(roll);
    const source = createProjectEditorSnapshot(data, null, 0, undefined, {
      includeSerializedXml: true,
    }).score!.layerGroups.find((g) => g.groupId === group.getUniqueId())!.layers[0]!.items[0]!;
    const original = data.saveToString();
    history.markClean();
    const xml = roll.saveAsXML(clipboardSaveRefs(data.getSoundObjectLibrary())).toXml();
    expect(
      await commit({ score: { type: 'removeScoreObjects', targets: [source.editorTarget!] } }),
    ).toMatchObject({ status: 'committed' });
    expect(group[0]).toHaveLength(0);
    const paste = {
      type: 'pasteClip' as const,
      sceneId: scene.id,
      clipId: 'copied-roll',
      serializedXml: xml,
      mode: 'oneShot' as const,
      expected: { kind: 'keep' as const },
    };
    expect(await apply({ ...paste, track: track(1) })).toMatchObject({ status: 'committed' });
    expect(history.read().undoLabel).toBe('Paste clip');
    const read = () =>
      data.getClips().getCell(scene.id, group.getUniqueId(), group[1].getUniqueId());
    const cell = read();
    if (cell?.kind !== 'clip' || !(cell.item instanceof PianoRoll))
      throw new Error('Missing pasted roll');
    expect(cell.item.getNotes()[0]!.scaleDegree).toBe(5);
    expect(cell.item.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(0);
    expect(cell.item.getSubjectiveDuration().getTimeBase()).toBe(
      roll.getSubjectiveDuration().getTimeBase(),
    );
    const clipboard = cell.item.saveAsXML().toXml();
    expect(await undo()).toMatchObject({ status: 'committed' });
    expect(read()).toBeUndefined();
    expect(await undo()).toMatchObject({ status: 'committed' });
    expect(data.saveToString()).toBe(original);
    expect(history.isDirty()).toBe(false);
    expect(await redo()).toMatchObject({ status: 'committed' });
    expect(await redo()).toMatchObject({ status: 'committed' });
    expect(read()).toMatchObject({ id: 'copied-roll' });
    expect(
      await apply({
        type: 'clearCell',
        sceneId: scene.id,
        track: track(1),
        expected: { kind: 'clip', clipId: 'copied-roll' },
      }),
    ).toMatchObject({ status: 'committed' });
    expect(
      await commit({
        score: {
          type: 'addTrackItem',
          track: track(),
          item: { objectType: 'PianoRoll', serializedXml: clipboard },
          startBeats: 7,
        },
      }),
    ).toMatchObject({ status: 'committed' });
    const placed = group[0][0] as PianoRoll;
    expect(placed.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(7);
    expect(placed.getNotes()[0]!.scaleDegree).toBe(5);
    expect(placed).not.toBe(roll);
  });

  it('preserves the canonical library definition through clipboard XML, replacement and replay', async () => {
    const { data, group, track, apply, undo, redo, history } = clipsHistory();
    const sceneId = data.getClips().addScene().id;
    const definition = new GenericScore();
    data.getSoundObjectLibrary().addObject(new GenericScore());
    data.getSoundObjectLibrary().addObject(definition);
    const link = new Instance();
    link.setSoundObject(definition);
    group[0].push(link);
    const snapshot = createProjectEditorSnapshot(data, null, 0, undefined, {
      includeSerializedXml: true,
    });
    const row = snapshot.score!.layerGroups.find((g) => g.groupId === group.getUniqueId())!
      .layers[0]!.items[0]!;
    const paste = {
      type: 'pasteClip' as const,
      sceneId,
      clipId: 'link-copy',
      mode: 'loop' as const,
      expected: { kind: 'keep' as const },
      serializedXml: row.serializedXml!,
    };
    expect(await apply({ ...paste, track: track(1) })).toMatchObject({ status: 'committed' });
    const read = () => data.getClips().getCell(sceneId, group.getUniqueId(), track(1).trackId);
    const check = () => {
      const c = read();
      expect(c).toMatchObject({ kind: 'clip', id: 'link-copy', mode: 'loop' });
      expect(c?.kind === 'clip' && c.item instanceof Instance && c.item.getSoundObject()).toBe(
        data.getSoundObjectLibrary().getAllObjects()[1],
      );
    };
    check();
    expect(await undo()).toMatchObject({ status: 'committed' });
    expect(await redo()).toMatchObject({ status: 'committed' });
    check();
    const prior = history.read();
    expect(
      await apply({
        ...paste,
        track: track(1),
        clipId: 'bad',
        serializedXml: '<broken/>',
        expected: { kind: 'clip', clipId: 'link-copy' },
      }),
    ).toMatchObject({ status: 'invalid' });
    expect(history.read()).toEqual(prior);
    check();
  });

  it('copies the exact Score source and performs independent duplicates, replacements and clears', async () => {
    const { data, group, revision, track, request, history, apply, undo, redo } = clipsHistory();
    const clips = data.getClips();
    const sceneId = clips.addScene().id,
      destinationSceneId = clips.addScene().id;
    const roll = new PianoRoll();
    roll.setName('Piano');
    roll.setStartTime(TimePosition.beats(8));
    roll.setSubjectiveDuration(TimeDuration.beats(4));
    group[0].push(roll);
    const audio = new AudioClip();
    audio.setName('Sample');
    audio.setAudioFile('samples/a.wav');
    audio.setSubjectiveDuration(TimeDuration.seconds(1));
    group[0].push(audio);
    const objectId = assignScoreObjectId(roll);
    const copy = () => ({
      type: 'copyScore' as const,
      sceneId,
      track: track(),
      source: { track: track(), objectId },
      expected: { kind: 'keep' as const },
    });
    const intent = copy();
    expect((await apply({ ...intent, track: track(1) })).status).toBe('invalid');
    expect(
      (await apply({ ...intent, source: { track: track(), objectId, objectIndex: 1 } })).status,
    ).toBe('invalid');
    expect(revision()).toBe(0);
    const operation = request(intent);
    const committed = await history.commit(operation);
    expect(committed.status).toBe('committed');
    expect(await history.commit(operation)).toEqual(committed);
    const address = track();
    const read = (id: string) => {
      const cell = clips.getCell(id, address.rootGroupId, address.trackId);
      if (cell?.kind !== 'clip') throw new Error('Expected clip');
      return cell;
    };
    const clipId = read(sceneId).id;
    expect(read(sceneId).item).not.toBe(roll);
    const ctx = data.getScore().getTimeContext();
    expect(read(sceneId).item.getStartTime().toBeats(ctx)).toBe(0);
    expect(roll.getStartTime().toBeats(ctx)).toBe(8);
    expect((await apply({ ...copy(), expected: { kind: 'clip', clipId: 'old' } })).status).toBe(
      'invalid',
    );
    expect(revision()).toBe(1);
    await apply({
      type: 'updateClip',
      sceneId,
      track: track(),
      clipId,
      name: 'Bass',
      color: '#4488bb',
      mode: 'loop',
    });
    expect(roll.getName()).toBe('Piano');
    expect(createProjectEditorSnapshot(data, null).clips?.scenes[0].cells[0]).toMatchObject({
      clipId,
      name: 'Bass',
      color: '#4488bb',
      mode: 'loop',
      durationBeats: 4,
      itemType: 'PianoRoll',
    });
    await apply({
      type: 'duplicateClip',
      sceneId,
      track: track(),
      clipId,
      destinationSceneId,
      expected: { kind: 'keep' },
    });
    const duplicate = read(destinationSceneId);
    expect(duplicate.id).not.toBe(clipId);
    expect(duplicate.item).not.toBe(read(sceneId).item);
    expect(duplicate.mode).toBe('loop');
    await apply({ type: 'duplicateScene', sceneId });
    const duplicatedRow = clips.scenes[1];
    expect(read(duplicatedRow.id).id).not.toBe(clipId);
    expect(read(duplicatedRow.id).item).not.toBe(read(sceneId).item);
    history.markClean();
    await apply({
      ...copy(),
      source: { track: track(), objectId: assignScoreObjectId(audio, 'aclp') },
      expected: { kind: 'clip', clipId },
    });
    const replaced = read(sceneId).id;
    expect(replaced).not.toBe(clipId);
    expect(read(sceneId).item).toBeInstanceOf(AudioClip);
    expect(history.isDirty()).toBe(true);
    await undo();
    expect(read(sceneId).id).toBe(clipId);
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(read(sceneId).id).toBe(replaced);
    await apply({
      type: 'clearCell',
      sceneId,
      track: track(),
      expected: { kind: 'clip', clipId: replaced },
    });
    expect(clips.getCell(sceneId, address.rootGroupId, address.trackId)).toBeUndefined();
    await undo();
    expect(read(sceneId).id).toBe(replaced);
  });

  it('keeps one canonical library definition across source, clip, Score placement and replay', async () => {
    const { data, group, apply, track, revision, undo, redo } = clipsHistory();
    const original = new GenericScore();
    const libraryId = data.getSoundObjectLibrary().addObject(original);
    const source = new Instance();
    source.setSoundObject(original);
    source.setLibraryId(libraryId);
    source.setSubjectiveDuration(TimeDuration.beats(2));
    source.setStartTime(TimePosition.beats(8));
    group[0].push(source);
    const sceneId = data.getClips().addScene().id;
    expect(
      (
        await apply({
          type: 'copyScore',
          sceneId,
          track: track(),
          source: { track: track(), objectId: assignScoreObjectId(source) },
          expected: { kind: 'keep' },
        })
      ).status,
    ).toBe('committed');
    const clip = data.getClips().scenes[0].cells[0];
    if (clip.kind !== 'clip' || !(clip.item instanceof Instance))
      throw new Error('Expected copied instance');
    expect(clip.item).not.toBe(source);
    expect(clip.item.getSoundObject()).toBe(original);
    const result = await apply({
      type: 'place',
      sceneId,
      clipId: clip.id,
      startBeat: 0,
      previewRevision: revision(),
    });
    if (result.status !== 'committed') throw new Error(JSON.stringify(result));
    const checkPlacement = () => {
      const placed = group[0][1];
      if (!(placed instanceof Instance)) throw new Error('Expected placed instance');
      expect(placed).not.toBe(clip.item);
      expect(placed.getSoundObject()).toBe(original);
      expect(data.getSoundObjectLibrary().containsObject(placed.getSoundObject()!)).toBe(true);
    };
    checkPlacement();
    await undo();
    expect(group[0]).toEqual(expect.arrayContaining([source]));
    await redo();
    checkPlacement();
  });

  it('copies only the selected Blue Live object and preserves its multi-member set and enablement', async () => {
    const { data, track, apply, undo, redo, history } = clipsHistory();
    const sceneId = data.getClips().addScene().id;
    const live = data.getLiveData(),
      bins = live.getLiveObjectBins();
    const liveCells = ['First', 'Second'].map((name, row) => {
      const obj = new LiveObject();
      const roll = new PianoRoll();
      roll.setName(name);
      obj.setSoundObject(roll);
      obj.setEnabled(row === 0);
      bins.setLiveObject(0, row, obj);
      return obj;
    });
    const set = new LiveObjectSet();
    set.setLiveObjectIds(liveCells.map((c) => c.getUniqueId()));
    live.getLiveObjectSets().add(set);
    const empty = new LiveObject();
    bins.setLiveObject(0, 3, empty);
    const reopenedEmpty = BlueData.loadFromString(data.saveToString())
      .getLiveData()
      .getLiveObjectBins()
      .getLiveObject(0, 3);
    expect(reopenedEmpty?.getUniqueId()).toBe(empty.getUniqueId());
    expect(reopenedEmpty?.getSoundObject()).toBeNull();
    bins.setLiveObject(0, 3, reopenedEmpty);
    const xml = live.saveAsXML().toString();
    const intent = {
      type: 'copyLive' as const,
      track: track(1),
      expected: { kind: 'keep' as const },
      sceneId,
      liveObjectId: liveCells[1].getUniqueId(),
    };
    const before = data.saveToString();
    expect(await apply({ ...intent, liveObjectId: 'gone' })).toMatchObject({
      status: 'invalid',
      reason: 'The Blue Live source has changed. Choose it again.',
    });
    expect(await apply({ ...intent, liveObjectId: empty.getUniqueId() })).toMatchObject({
      status: 'invalid',
      reason: 'The Blue Live source has no SoundObject to copy.',
    });
    expect(data.saveToString()).toBe(before);
    expect(history.isDirty()).toBe(false);
    expect(history.read().canUndo).toBe(false);
    const duplicate = new LiveObject();
    duplicate.setUniqueId(liveCells[1].getUniqueId());
    bins.setLiveObject(0, 2, duplicate);
    expect(await apply(intent)).toMatchObject({
      status: 'invalid',
      reason: expect.stringMatching(/ambiguous/i),
    });
    bins.setLiveObject(0, 2, null);
    expect((await apply(intent)).status).toBe('committed');
    const address = intent.track;
    const get = () => data.getClips().getCell(sceneId, address.rootGroupId, address.trackId);
    const clip = get();
    if (clip?.kind !== 'clip') throw new Error('Expected copied Live clip');
    expect(clip.item.getName()).toBe('Second');
    expect(clip.item).not.toBe(liveCells[1].getSoundObject());
    await undo();
    expect(get()).toBeUndefined();
    expect(history.isDirty()).toBe(false);
    await redo();
    expect(get()).toMatchObject({ id: clip.id });
    expect(live.saveAsXML().toString()).toBe(xml);
  });
});

describe('atomic clip transfers', () => {
  it.each(['other scene', 'other Track', 'other group'] as const)(
    'moves a linked clip to the %s and restores both cells in one history step',
    async (target) => {
      const {
        data,
        scene,
        otherScene,
        track,
        otherGroup,
        linked,
        definition,
        commit,
        request,
        history,
        undo,
        redo,
      } = clipsTransferHistory();
      const sceneId = target === 'other Track' ? scene.id : otherScene.id;
      const destination = () =>
        track(target === 'other Track' ? 1 : 0, target === 'other group' ? otherGroup : undefined);
      const expected: Record<typeof target, ClipCellExpected> = {
        'other scene': { kind: 'stop' },
        'other Track': { kind: 'keep' },
        'other group': { kind: 'clip', clipId: 'audio-source' },
      };
      const read = (row: string, ref: ReturnType<typeof track>) =>
        data.getClips().getCell(row, ref.rootGroupId, ref.trackId);
      const source = read(scene.id, track());
      const occupant = read(sceneId, destination());
      const editorCell = createProjectEditorSnapshot(data, null).clips?.scenes[0]?.cells[0];
      if (editorCell?.kind !== 'clip') throw new Error('Missing original editor target');
      const original = data.saveToString();
      const move = {
        type: 'transferClip',
        intent: 'move',
        sceneId,
        track: destination(),
        expected: expected[target],
        source: { sceneId: scene.id, track: track(), clipId: 'linked-source' },
      } as const;
      const operation = request(move);
      const result = await history.commit(operation);
      expect(result).toMatchObject({ status: 'committed', changedTargets: ['clips'] });
      expect(await history.commit(operation)).toEqual(result);
      expect(history.read().undoLabel).toBe('Move clip');
      const moved = () => {
        expect(read(scene.id, track())).toBeUndefined();
        const cell = read(sceneId, destination());
        expect(cell).toMatchObject({ kind: 'clip', id: 'linked-source', mode: 'loop' });
        expect(cell?.kind === 'clip' && cell.item).toBe(linked);
        expect(linked.getSoundObject()).toBe(definition);
        expect(history.isDirty()).toBe(true);
      };
      moved();
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(read(scene.id, track())).toEqual(source);
      expect(read(sceneId, destination())).toEqual(occupant);
      expect(data.saveToString()).toBe(original);
      expect(history.isDirty()).toBe(false);
      expect(history.read().canUndo).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      moved();
      const after = data.saveToString();
      expect(
        await commit({
          score: {
            type: 'updateSharedProperties',
            target: editorCell.editorTarget,
            patch: { name: 'Obsolete editor' },
          },
        }),
      ).toMatchObject({ status: 'unchanged' });
      expect(data.saveToString()).toBe(after);
    },
  );

  it('copies a linked wrapper and a synced excerpt with fresh IDs and independent settings', async () => {
    const {
      data,
      scene,
      otherScene,
      track,
      otherGroup,
      linked,
      audio,
      definition,
      request,
      history,
      undo,
      redo,
    } = clipsTransferHistory();
    const read = (row: string, ref: ReturnType<typeof track>) =>
      data.getClips().getCell(row, ref.rootGroupId, ref.trackId);
    const changes = [
      {
        source: { sceneId: scene.id, track: () => track(), clipId: 'linked-source' },
        destination: { sceneId: otherScene.id, track: () => track() },
        expected: { kind: 'stop' },
        newClipId: 'linked-copy',
        item: linked,
        mode: 'loop',
      },
      {
        source: {
          sceneId: otherScene.id,
          track: () => track(0, otherGroup),
          clipId: 'audio-source',
        },
        destination: { sceneId: scene.id, track: () => track() },
        expected: { kind: 'clip', clipId: 'linked-source' },
        newClipId: 'audio-copy',
        item: audio,
        mode: 'oneShot',
      },
    ] as const;
    for (const { source, destination, expected, newClipId, item, mode } of changes) {
      const before = data.saveToString();
      const priorDestination = read(destination.sceneId, destination.track());
      history.markClean();
      const operation = request({
        type: 'transferClip',
        intent: 'copy',
        sceneId: destination.sceneId,
        track: destination.track(),
        source: { ...source, track: source.track() },
        expected,
        newClipId,
      });
      const result = await history.commit(operation);
      expect(result).toMatchObject({ status: 'committed', changedTargets: ['clips'] });
      expect(await history.commit(operation)).toEqual(result);
      expect(history.read().undoLabel).toBe('Copy clip');
      const after = data.saveToString();
      const check = () => {
        const copy = read(destination.sceneId, destination.track());
        const original = read(source.sceneId, source.track());
        expect(original?.kind === 'clip' && original.item).toBe(item);
        expect(copy).toMatchObject({ id: newClipId, mode, kind: 'clip' });
        if (copy?.kind !== 'clip') throw new Error('Missing copied item');
        expect(copy.item).not.toBe(item);
        expect(copy.item.getName()).toBe(item.getName());
        expect(copy.item.getBackgroundColor()).toBe(item.getBackgroundColor());
        if (item instanceof Instance) {
          expect(copy.item).toBeInstanceOf(Instance);
          expect((copy.item as Instance).getSoundObject()).toBe(definition);
        } else {
          expect(copy.item).toBeInstanceOf(AudioClip);
          const excerpt = copy.item as AudioClip;
          expect(excerpt.getAudioFile()).toBe(item.getAudioFile());
          expect(excerpt.getExcerpt()).toEqual(item.getExcerpt());
          expect(excerpt.getFileStartTime()).toBe(item.getFileStartTime());
          expect(excerpt.isReverse()).toBe(true);
        }
        expect(history.isDirty()).toBe(true);
      };
      check();
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(read(destination.sceneId, destination.track())).toEqual(priorDestination);
      expect(data.saveToString()).toBe(before);
      expect(history.isDirty()).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(data.saveToString()).toBe(after);
      check();
    }
  });

  it('rejects malformed, obsolete, or ambiguous intents and keeps same-bin drops unchanged', async () => {
    const { data, scene, otherScene, otherGroup, track, apply, history, revision } =
      clipsTransferHistory();
    const move = {
      type: 'transferClip',
      intent: 'move',
      sceneId: otherScene.id,
      track: track(),
      source: { sceneId: scene.id, track: track(), clipId: 'linked-source' },
      expected: { kind: 'stop' },
    } as const;
    const copy = { ...move, intent: 'copy', newClipId: 'fresh' } as const;
    expect(isClipsPatch(move)).toBe(true);
    expect(isClipsPatch(copy)).toBe(true);
    for (const invalid of [
      { ...move, intent: 'duplicate' },
      { ...move, newClipId: undefined },
      { ...move, intent: 'copy' },
      { ...copy, newClipId: '' },
      { ...move, unknown: true },
      { ...move, expected: { ...move.expected, clipId: 'unwanted' } },
      { ...move, source: { ...move.source, unknown: true } },
      { ...move, source: { ...move.source, track: { ...move.track, unknown: true } } },
      { ...move, source: { ...move.source, track: { ...move.track, projectRevision: 1 } } },
      { ...move, source: { ...move.source, track: { ...move.track, projectSessionId: 99 } } },
    ]) {
      expect(isClipsPatch(invalid)).toBe(false);
    }
    const before = data.saveToString();
    for (const stale of [
      { ...move, sceneId: 'missing' },
      { ...move, source: { ...move.source, sceneId: 'missing' } },
      { ...move, source: { ...move.source, clipId: 'obsolete' } },
      { ...move, expected: { kind: 'keep' } },
      { ...move, track: { ...move.track, trackId: 'missing' } },
      { ...move, source: { ...move.source, track: { ...move.track, trackId: 'missing' } } },
      {
        ...move,
        track: { ...move.track, projectRevision: 1 },
        source: { ...move.source, track: { ...move.track, projectRevision: 1 } },
      },
      { ...copy, newClipId: 'linked-source' },
      { ...copy, newClipId: 'audio-source' },
      {
        ...copy,
        track: track(0, otherGroup),
        newClipId: 'audio-source',
        expected: { kind: 'clip', clipId: 'audio-source' },
      },
    ] as const) {
      expect(await apply(stale)).toMatchObject({ status: 'invalid' });
    }
    for (const transfer of [move, copy]) {
      expect(
        await apply({
          ...transfer,
          sceneId: scene.id,
          expected: { kind: 'clip', clipId: 'linked-source' },
        }),
      ).toMatchObject({ status: 'unchanged' });
    }
    expect(revision()).toBe(0);
    expect(history.read().canUndo).toBe(false);
    expect(history.isDirty()).toBe(false);
    expect(data.saveToString()).toBe(before);
  });
});

it.each([
  ['relative', 'copyScore'],
  ['relative', 'pasteClip'],
  ['Windows', 'copyScore'],
  ['Windows', 'pasteClip'],
] as const)(
  'preserves a synced Score item with a %s media path through %s and history',
  async (pathKind, method) => {
    const directory = mkdtempSync(join(tmpdir(), 'blue-score-to-clips-'));
    try {
      const base = join(directory, 'original', 'project.blue');
      const current = join(directory, 'moved', 'project.blue');
      mkdirSync(dirname(base));
      mkdirSync(dirname(current));
      const {
        data,
        group,
        otherGroup,
        otherScene,
        session,
        history,
        track,
        apply,
        undo,
        redo,
        audio,
      } = clipsTransferHistory({ filePath: base });
      session.publishPath(current);
      const originalPath =
        pathKind === 'relative'
          ? join('samples', 'kick.wav')
          : win32.join('W:/', 'recordings', 'kick.wav');
      const unrelated = new AudioClip();
      unrelated.setName(audio.getName());
      const source = AudioClip.copyFrom(audio);
      source.setAudioFile(originalPath);
      source.setStartTime(TimePosition.beats(4));
      group[0].push(unrelated, source);
      const id = assignScoreObjectId(source, 'aclp');
      const routedCopy = () => ({
        type: 'copyScore' as const,
        sceneId: otherScene.id,
        track: track(),
        expected: { kind: 'stop' as const },
        source: { track: track(), objectId: id, objectIndex: 1 },
      });
      const destination = () => (method === 'copyScore' ? track() : track(0, otherGroup));
      const patch = () =>
        method === 'copyScore'
          ? routedCopy()
          : {
              type: 'pasteClip' as const,
              sceneId: otherScene.id,
              track: destination(),
              expected: { kind: 'clip' as const, clipId: 'audio-source' },
              clipId: 'clipboard-audio',
              mode: 'oneShot' as const,
              serializedXml: source.saveAsXML().toXml(),
            };
      const clean = data.saveToString();
      expect(
        await apply({
          ...routedCopy(),
          track: track(0, otherGroup),
          expected: { kind: 'clip', clipId: 'audio-source' },
        }),
      ).toMatchObject({ status: 'invalid', reason: expect.stringMatching(/source Track/) });
      expect(
        await apply({ ...routedCopy(), source: { ...routedCopy().source, objectId: 'deleted' } }),
      ).toMatchObject({ status: 'invalid' });
      expect(
        await apply({ ...routedCopy(), source: { ...routedCopy().source, objectIndex: 0 } }),
      ).toMatchObject({ status: 'invalid' });
      expect(data.saveToString()).toBe(clean);
      expect(history.isDirty()).toBe(false);
      expect(await apply(patch())).toMatchObject({
        status: 'committed',
        changedTargets: ['clips'],
      });
      const read = () => {
        const { rootGroupId, trackId } = destination();
        return data.getClips().getCell(otherScene.id, rootGroupId, trackId);
      };
      const check = () => {
        const cell = read();
        expect(cell).toMatchObject({ kind: 'clip', mode: 'oneShot' });
        if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
          throw new Error('Missing copied AudioClip');
        expect(cell.item).not.toBe(source);
        expect(cell.item.getExcerpt()).toEqual(source.getExcerpt());
        expect(cell.item.getFileStartTime()).toBe(source.getFileStartTime());
        expect(cell.item.isReverse()).toBe(true);
        expect(cell.item.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(0);
        expect(source.getStartTime().toBeats(data.getScore().getTimeContext())).toBe(4);
        if (pathKind === 'relative') {
          expect(resolve(dirname(base), cell.item.getAudioFile())).toBe(
            resolve(dirname(current), originalPath),
          );
        } else expect(cell.item.getAudioFile()).toBe(originalPath);
        return cell.id;
      };
      const clipId = check();
      expect(history.isDirty()).toBe(true);
      expect(await undo()).toMatchObject({ status: 'committed' });
      expect(read()).toMatchObject(
        method === 'copyScore' ? { kind: 'stop' } : { kind: 'clip', id: 'audio-source' },
      );
      expect(history.isDirty()).toBe(false);
      expect(await redo()).toMatchObject({ status: 'committed' });
      expect(check()).toBe(clipId);
      expect(history.isDirty()).toBe(true);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  },
);
