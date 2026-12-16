import { createLibraryScorePreview } from './library-score-preview';
import { createDeferred } from './project-history-test-support';
import { expect, it, vi } from 'vite-plus/test';
import {
  TimePosition,
  GenericInstrument,
  Instance,
  PianoNote,
  PianoRoll,
  ScoreTrack,
  TrackLayerGroup,
} from '@blue/data';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { isRollRequest } from './ipc/project-performance';
import { resolveRollNotes, PianoRollAuditions } from './piano-roll-audition';
import {
  overlapsRollNote,
  type PianoRollAuditionRequest,
  type ProjectInputOutcome,
} from '../shared/project-performance';

function resolveRollNote(...args: Parameters<typeof resolveRollNotes>) {
  const notes = resolveRollNotes(...args);
  expect(notes).toHaveLength(1);
  return notes[0]!;
}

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
  track.setInstrument(null);
  // A pending or refused clear still sounds through the accepted Track.
  expect(resolveRollNote(data, linked, installed).instrument).toBe(44);
  // Once publication withdraws the Track target, use the roll's assignment.
  expect(resolveRollNote(data, linked, targets).instrument).toBe(2);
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
  const delayed = createDeferred<ReturnType<typeof resolveRollNotes>>();
  let owner = 3n;
  const input = {
    allocateOwner: () => ++owner,
    submit: vi.fn(async () => ({ ok: true })),
    release: vi.fn(async () => ({ ok: true })),
    cancellationEpoch: 1n,
    retainInput: () => () => {},
  };
  const handler = new PianoRollAuditions({ ...input, releaseRetiredBatch: input.release });
  const note = resolveRollNotes(data, request, targets);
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
  expect(input.release).toHaveBeenCalledExactlyOnceWith(4n);
});

it('prepares overlapping notes with their own fields across scale and MIDI octave boundaries', () => {
  const { data, request, roll, targets } = fixture();
  const other = new PianoNote(roll.getNotes()[0]!);
  other.start = 0.5;
  other.scaleDegree = 4;
  other.getFields()[0]!.setValue(0.125);
  other.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 73');
  roll.addNote(other);
  const chord = { ...request, companionIndices: [1], scaleDegree: 4 };
  const saved = data.saveToString();
  expect(resolveRollNotes(data, chord, targets)).toMatchObject([
    { instrument: 2, pfields: [350, 0.0625, 29], startSeconds: 0, durationSeconds: -1 },
    { instrument: 2, pfields: [400, 0.125, 73], startSeconds: 0, durationSeconds: -1 },
  ]);
  expect(data.saveToString()).toEqual(saved);
  roll.setPchGenerationMethod(2);
  other.scaleDegree = 11;
  expect(resolveRollNotes(data, chord, targets)[1]!.pfields).toEqual([108, 0.125, 73]);
  roll.setPchGenerationMethod(1);
  other.scaleDegree = 4;
  expect(resolveRollNotes(data, { ...chord, octave: 7 }, targets)[1]!.pfields[0]).toBe(8);
});

it('keeps adjacent decimal beats separate in either selection order', () => {
  const left = { start: 0.1, duration: 0.2 };
  const right = { start: 0.3, duration: 0.2 };
  expect(overlapsRollNote(left, right)).toBe(false);
  expect(overlapsRollNote(right, left)).toBe(false);
  expect(overlapsRollNote({ ...left, duration: 0.200001 }, right)).toBe(true);
});

it('rejects malformed companion indices and stale or non-overlapping note identities', () => {
  const { data, request, roll, targets } = fixture();
  const other = new PianoNote(roll.getNotes()[0]!);
  other.start = 0.75;
  roll.addNote(other);
  const chord = { ...request, companionIndices: [1] };
  expect(isRollRequest(chord)).toBe(true);
  expect(isRollRequest({ ...chord, noteIndex: undefined })).toBe(false);
  for (const companionIndices of [[0], [1, 1], [-1], [0.5], [undefined], '1', null])
    expect(isRollRequest({ ...chord, companionIndices })).toBe(false);
  expect(() => resolveRollNotes(data, chord, targets)).toThrow(/overlap/);
  expect(() => resolveRollNotes(data, { ...chord, companionIndices: [2] }, targets)).toThrow(
    /changed/,
  );
});

it('admits and releases each pitch batch as one owner, even across pending work and window loss', async () => {
  const { data, request, targets, roll } = fixture();
  roll.addNote(new PianoNote(roll.getNotes()[0]!));
  const chord = { ...request, companionIndices: [1] };
  const pending = createDeferred<{ ok: boolean }>();
  let nextOwner = 10n;
  const input = {
    allocateOwner: () => nextOwner++,
    submit: vi.fn(async () => ({ ok: true })).mockImplementationOnce(() => pending.promise),
    release: vi.fn(async () => ({ ok: true })),
    cancellationEpoch: 1n,
    retainInput: () => () => {},
  };
  const handler = new PianoRollAuditions({ ...input, releaseRetiredBatch: input.release });
  const prepare = () => resolveRollNotes(data, chord, targets);
  const first = handler.handle(2n, chord, () => true, prepare);
  await Promise.resolve();
  expect(input.submit).toHaveBeenCalledWith(prepare(), 10n, expect.any(Function));
  await handler.handle(2n, { ...chord, sequence: 2, type: 'replace' }, () => true, prepare);
  expect(input.release).toHaveBeenCalledExactlyOnceWith(10n);
  pending.resolve({ ok: true });
  await first;
  await handler.handle(3n, chord, () => true, prepare);
  handler.disconnect(2n);
  handler.disconnect(2n);
  expect(input.release.mock.calls).toEqual([[10n], [11n]]);
  await handler.handle(3n, { ...chord, type: 'end', sequence: 2 }, () => false, prepare);
  expect(input.release.mock.calls).toEqual([[10n], [11n], [12n]]);
  expect(input.submit).toHaveBeenCalledTimes(3);
});

it('rejects a whole chord on an unavailable companion and permits a fresh press', async () => {
  const { data, request, targets, roll } = fixture();
  const other = new PianoNote(roll.getNotes()[0]!);
  other.setNoteTemplate('i 77 <START> <DUR> <FREQ> <AMP>');
  roll.addNote(other);
  const chord = { ...request, companionIndices: [1] };
  const input = {
    allocateOwner: () => 4n,
    submit: vi.fn(async () => ({ ok: true })),
    release: vi.fn(async () => ({ ok: true })),
    cancellationEpoch: 1n,
    retainInput: () => () => {},
  };
  const handler = new PianoRollAuditions({ ...input, releaseRetiredBatch: input.release });
  const issue = (r: PianoRollAuditionRequest) =>
    handler.handle(
      2n,
      r,
      () => true,
      () => resolveRollNotes(data, r, targets),
    );
  expect(await issue(chord)).toEqual({ ok: false, message: expect.stringContaining('77') });
  expect(await issue({ ...chord, type: 'replace', sequence: 2 })).toEqual({ ok: true });
  expect(input.submit).not.toHaveBeenCalled();
  other.setNoteTemplate(null);
  const fresh = { ...chord, gestureId: 'retry' };
  expect(await issue(fresh)).toEqual({ ok: true });
  expect(input.submit).toHaveBeenCalledExactlyOnceWith(
    expect.arrayContaining([expect.objectContaining({ instrument: 2 })]),
    4n,
    expect.any(Function),
  );
  await issue({ ...fresh, type: 'end', sequence: 2 });
  expect(input.release).toHaveBeenCalledExactlyOnceWith(4n);
});

function releaseFixture() {
  const { data, request, targets } = fixture();
  const notes = resolveRollNotes(data, request, targets);
  const input = {
    allocateOwner: () => 10n,
    submit: vi.fn(async () => ({ ok: true })),
    release: vi.fn(async (): Promise<ProjectInputOutcome> => ({ ok: true })),
    releaseRetiredBatch: vi.fn(async (): Promise<ProjectInputOutcome> => ({ ok: true })),
    cancellationEpoch: 1n,
    retainInput: () => () => {},
  };
  const handler = new PianoRollAuditions(input);
  const issue = (type: PianoRollAuditionRequest['type'], sequence: number) =>
    handler.handle(
      2n,
      { ...request, type, sequence },
      () => true,
      () => notes,
    );
  return { handler, input, issue };
}

it('keeps the original batch available to End after a replacement release fails', async () => {
  const { input, issue } = releaseFixture();
  input.release.mockResolvedValueOnce({ ok: false, message: 'Release rejected.' });
  await issue('begin', 1);
  expect(await issue('replace', 2)).toEqual({ ok: false, message: 'Release rejected.' });
  expect(await issue('end', 3)).toEqual({ ok: true });
  expect(input.submit).toHaveBeenCalledTimes(1);
  expect(input.release).toHaveBeenCalledExactlyOnceWith(10n);
  expect(input.releaseRetiredBatch).toHaveBeenCalledExactlyOnceWith(10n);
});

it('settles the same batch if the window disconnects while competing replacements await release', async () => {
  const { handler, input, issue } = releaseFixture();
  const pending = createDeferred<ProjectInputOutcome>();
  input.release.mockReturnValueOnce(pending.promise);
  await issue('begin', 1);
  const first = issue('replace', 2);
  const second = issue('replace', 3);
  handler.disconnect(2n);
  handler.disconnect(2n);
  expect(input.release).toHaveBeenCalledExactlyOnceWith(10n);
  expect(input.releaseRetiredBatch).not.toHaveBeenCalled();
  pending.resolve({ ok: false, message: 'Release rejected.' });
  await Promise.all([first, second]);
  expect(input.releaseRetiredBatch).toHaveBeenCalledExactlyOnceWith(10n);
  expect(input.submit).toHaveBeenCalledTimes(1);
});
