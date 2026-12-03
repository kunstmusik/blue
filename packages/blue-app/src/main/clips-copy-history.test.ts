import {
  AudioClip,
  GenericScore,
  Instance,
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
    const xml = live.saveAsXML().toString();
    const intent = {
      type: 'copyLive' as const,
      track: track(1),
      expected: { kind: 'keep' as const },
      sceneId,
      liveObjectId: liveCells[1].getUniqueId(),
    };
    expect((await apply({ ...intent, liveObjectId: 'gone' })).status).toBe('invalid');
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
