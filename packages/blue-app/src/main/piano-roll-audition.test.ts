import { createLibraryScorePreview } from './library-score-preview';
import { createDeferred } from './project-history-test-support';
import { expect, it, vi } from 'vite-plus/test';
import {
  TimePosition,
  GenericInstrument,
  Instance,
  PianoRoll,
  ScoreTrack,
  TrackLayerGroup,
} from '@blue/data';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { resolveRollNote, PianoRollAuditions } from './piano-roll-audition';
import type { PianoRollAuditionRequest } from '../shared/project-performance';

function fixture() {
  const { data, roll, trackId, sceneId, clipId, groupId } = createProjectPerformanceFixture({
    kind: 'tuned-roll',
    sampleRate: 44100,
  });
  const group = data.getScore().find((g) => g instanceof TrackLayerGroup) as TrackLayerGroup;
  const track = group[0] as ScoreTrack;
  const target = () =>
    createScoreDocumentSnapshot(data).layerGroups.find((g) => g.layers[0]?.items.length === 2)!
      .layers[0]!.items[1]!.editorTarget!;
  const request: PianoRollAuditionRequest = {
    target: target(),
    gestureId: 'roll',
    sequence: 1,
    type: 'begin',
    sessionId: 1,
    documentRevision: 0,
    inputEpoch: '1',
    noteIndex: 0,
    octave: 8,
    scaleDegree: 3,
  };
  const targets = [{ kind: 'orchestra' as const, assignmentId: '2', runtimeInstrumentId: 2 }];
  return {
    data,
    roll,
    request,
    targets,
    track,
    trackId: trackId!,
    sceneId: sceneId!,
    clipId: clipId!,
    groupId: groupId!,
    target,
  };
}
it('resolves a placed roll and its Instance against the installed Track, never unrelated keyboard focus', () => {
  const { data, roll, request, targets, track, trackId, target } = fixture();
  expect(resolveRollNote(data, request, targets)).toMatchObject({
    instrument: 2,
    pfields: [300, 0.0625, 29],
  });
  track.setInstrument(new GenericInstrument());
  expect(() => resolveRollNote(data, request, targets)).toThrow(/Track/);
  const installed = [...targets, { kind: 'track' as const, trackId, runtimeInstrumentId: 44 }];
  expect(resolveRollNote(data, request, installed).instrument).toBe(44);
  const instance = new Instance();
  instance.setLibraryId(data.getSoundObjectLibrary().addObject(roll));
  instance.setSoundObject(roll);
  track[1] = instance;
  const linked = { ...request, target: target() };
  expect(resolveRollNote(data, linked, installed).instrument).toBe(44);
  expect(
    resolveRollNote(data, linked, [...targets, { kind: 'track', trackId, runtimeInstrumentId: 45 }])
      .instrument,
  ).toBe(45);
  expect(() => resolveRollNote(data, { ...linked, noteIndex: 9 }, installed)).toThrow();
});
it('resolves Clip and Live cell edits without substituting an unrelated target', () => {
  const { data, roll, request, targets, trackId, sceneId, groupId, clipId } = fixture();
  const cell = data.getClips().getCell(sceneId, groupId, trackId);
  if (cell?.kind !== 'clip') throw new Error('missing fixture clip');
  const clipRoll = roll.deepCopy();
  clipRoll.setStartTime(TimePosition.beats(0));
  data.getClips().setCell(sceneId, { ...cell, item: clipRoll });
  const clip = {
    ...request.target,
    selectionId: clipId,
    ownerKind: 'clips' as const,
    displayContext: 'clips' as const,
    location: undefined,
    clips: { trackId, groupId, sceneId, clipId },
  };
  expect(resolveRollNote(data, { ...request, target: clip }, targets).instrument).toBe(2);
  const obj = data.getLiveData().getLiveObjectBins().getLiveObject(0, 2)!;
  obj.setSoundObject(roll);
  const liveObjectId = obj.getUniqueId();
  const live = {
    ...request.target,
    selectionId: liveObjectId,
    location: undefined,
    ownerKind: 'blueLive' as const,
    displayContext: 'blueLive' as const,
    blueLive: { column: 0, row: 2, liveObjectId },
  };
  expect(resolveRollNote(data, { ...request, target: live }, targets).instrument).toBe(2);
  expect(() => resolveRollNote(data, { ...request, target: live }, [])).toThrow();
});
it('uses the library draft template through the installed Orchestra assignment', () => {
  const { data, roll, request, targets } = fixture();
  const draft = new PianoRoll(roll);
  draft.getNotes()[0]!.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 71');
  const original = data.saveToString();
  const preview = createLibraryScorePreview(data, draft.saveAsXML().toXml());
  expect(
    resolveRollNote(preview.data, { ...request, target: preview.target }, targets),
  ).toMatchObject({
    instrument: 2,
    pfields: [300, 0.0625, 71],
  });
  expect(data.saveToString()).toBe(original);
});

it('cancels a superseded resolution and accepts an end after a document edit', async () => {
  const { data, request, targets } = fixture();
  const delayed = createDeferred<ReturnType<typeof resolveRollNote>>();
  let token = 0n;
  const input = {
    allocateToken: () => ++token,
    submit: vi.fn(async () => ({ ok: true })),
    release: vi.fn(async () => ({ ok: true })),
    cancellationEpoch: 1n,
    retainInput: () => () => {},
  };
  const handler = new PianoRollAuditions(input as never);
  const note = resolveRollNote(data, request, targets);
  const first = handler.handle(
    3n,
    request,
    () => true,
    () => delayed.promise,
  );
  await handler.handle(
    3n,
    { ...request, type: 'replace', sequence: 2, scaleDegree: 4 },
    () => true,
    () => note,
  );
  delayed.resolve(note);
  await first;
  expect(input.submit).toHaveBeenCalledOnce();
  for (const type of ['replace', 'end'] as const) {
    await handler.handle(
      3n,
      { ...request, inputEpoch: '0', sequence: 3, type },
      () => true,
      () => note,
    );
  }
  await handler.handle(
    3n,
    { ...request, type: 'replace', sequence: 3 },
    () => false,
    () => note,
  );
  expect(input.release).not.toHaveBeenCalled();
  expect(input.submit).toHaveBeenCalledOnce();
  await handler.handle(
    3n,
    { ...request, type: 'end', sequence: 3 },
    () => false,
    () => note,
  );
  expect(input.release).toHaveBeenCalledWith(3n, input.submit.mock.calls[0]!.at(3));
});
