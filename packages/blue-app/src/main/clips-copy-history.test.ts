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
import { clipsHistory } from './clips-history-test-support';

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
