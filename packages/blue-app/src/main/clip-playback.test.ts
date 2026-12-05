import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { createProjectEditorSnapshot, getMixerChannelSnapshotId } from '../shared/project-editor';
import {
  AudioClip,
  Channel,
  Meter,
  MeasureMeterPair,
  type ClipLaunchQuantization,
  GenericInstrument,
  GenericScore,
  PianoNote,
  PianoRoll,
  TimeBehavior,
  TimeDuration,
} from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import { isClipPlaybackRequest, type ClipPlaybackRequest } from '../shared/clip-playback';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { clipsHistory } from './clips-history-test-support';
import { buildMeterBindingMapPayload } from './meter-binding';
import type { RuntimeScoreRevision } from './engine-bridge';

function launcher(grid: ClipLaunchQuantization = 'None') {
  const fixture = clipsHistory();
  const { data, group, documentId, session } = fixture;
  const instrument = new GenericInstrument();
  instrument.setText('aout oscili p5, p4\nouts aout, aout');
  data.getArrangement().addInstrument(instrument, '1');
  const clips = data.getClips();
  clips.launchQuantization = grid;
  const [verse, fill, rest] = [clips.addScene(), clips.addScene(), clips.addScene()];
  const addr = (n: number) => ({ groupId: group.getUniqueId(), trackId: group[n]!.getUniqueId() });
  const add = (sceneId: string, n: number, id: string) => {
    const item = new GenericScore();
    item.setScoreText('i1 0 .25 440 .02');
    item.setTimeBehavior(TimeBehavior.NONE);
    item.setSubjectiveDuration(TimeDuration.beats(1));
    clips.setCell(sceneId, { ...addr(n), kind: 'clip', id, item, mode: 'loop' });
  };
  add(verse.id, 0, 'drum');
  add(verse.id, 1, 'bass');
  add(fill.id, 0, 'fill');
  clips.setCell(rest.id, { ...addr(1), kind: 'stop' });
  const sent: RuntimeScoreRevision[] = [];
  const notify = vi.fn();
  const stop = vi.fn(async () => {});
  type Host = ConstructorParameters<typeof ClipPlaybackController>[0];
  let observe: Parameters<Host['start']>[4];
  let readersClosed: Parameters<Host['start']>[5];
  let frame = 64n;
  const ack = (revision: RuntimeScoreRevision) => {
    observe({
      appliedRevision: revision.revision,
      frame: frame++,
      activeInstanceIds: revision.clips!.map((c) => c.instanceId),
    });
  };
  const publish = vi.fn<Host['publish']>(async (candidate) => {
    sent.push(candidate);
    ack(candidate);
  });
  const start = vi.fn<Host['start']>(
    async (_prep, candidate, _doc, _fence, listener, afterReadersClosed) => {
      observe = listener;
      readersClosed = afterReadersClosed;
      sent.push(candidate);
      ack(candidate);
    },
  );
  const prepare = vi.fn<Host['prepare']>((project, selection, compiled) =>
    prepareProjectClips(project, selection, null, { compiled }),
  );
  const controller = new ClipPlaybackController({
    read: () => session.read(),
    prepare,
    start,
    publish,
    stop,
    notify,
  });
  const request = (sceneId: string, clipId?: string): ClipPlaybackRequest => ({
    documentId,
    sessionId: session.read().sessionId,
    revision: fixture.revision(),
    sceneId,
    ...(clipId ? { type: 'launch-clip' as const, clipId } : { type: 'launch-scene' as const }),
  });
  return {
    ...fixture,
    prepare,
    request,
    controller,
    sent,
    start,
    publish,
    stop,
    notify,
    ack,
    addr,
    report: (state: Parameters<typeof observe>[0]) => observe(state),
    closeReaders: () => readersClosed(),
    verse,
    fill,
    rest,
  };
}

describe('Clips launcher ownership', () => {
  it('binds metered clip audio to the project mixer strips and reuses those bindings on later launches', async () => {
    const { data, verse, group } = launcher();
    const mixer = data.getMixer();
    mixer.setEnabled(true);
    const source = new Channel();
    source.setAssociation(group[0]!.getUniqueId());
    source.setName('Lead');
    mixer.getChannels().push(source);
    const selection = [{ sceneId: verse.id, clipId: 'drum' }];
    const prepared = await prepareProjectClips(data, selection, null, { emitMetering: true });
    if (!prepared.eligible) throw new Error(prepared.reason);
    const map = buildMeterBindingMapPayload(data, prepared.startup.meterBindingMap!);
    for (const [name, channel] of [
      ['Lead', source],
      ['Master', mixer.getMaster()],
    ] as const) {
      const entry = map.entries.find((e) => e.displayName === name);
      expect(entry?.stripId).toBe(getMixerChannelSnapshotId(channel));
      expect(prepared.startup.csdText).toContain('bm_meter_peak_' + entry!.csdKey + '_0');
    }
    const updated = await prepareProjectClips(data, selection, null, { compiled: prepared });
    expect(updated.eligible && updated.startup).toBe(prepared.startup);
    const unsupported = await prepareProjectClips(data, selection, null, { emitMetering: false });
    expect(unsupported.eligible && unsupported.startup.meterBindingMap).toBeUndefined();
  });

  it('queues a switch against the project bar map and projects only engine-confirmed activity', async () => {
    const { controller, request, verse, fill, sent, data, publish, report } = launcher('1 bar');
    const meter = data.getScore().getTimeContext().getMeterMap();
    meter.add(new MeasureMeterPair(2, new Meter(7, 8)));
    await controller.command(request(verse.id, 'drum'));
    const drum = sent[0]!.clips![0]!;
    expect(sent[0]!.clipLaunchGrid).toBeUndefined();
    let next = 0n;
    publish.mockImplementationOnce(async (candidate) => {
      expect(candidate.clipLaunchGrid).toEqual([
        { startBeat: 0, intervalBeats: 4 },
        { startBeat: 4, intervalBeats: 3.5 },
      ]);
      const [outgoing, incoming] = candidate.clips!;
      expect(outgoing).toMatchObject({
        instanceId: drum.instanceId,
        stopRevision: candidate.revision,
      });
      next = incoming!.instanceId;
      report({
        appliedRevision: candidate.revision,
        frame: 128n,
        activeInstanceIds: [drum.instanceId],
        queuedInstanceIds: [next],
      });
    });
    expect(await controller.command(request(fill.id, 'fill'))).toEqual({ ok: true });
    expect(controller.readStatus()).toMatchObject({
      playingClipIds: ['drum'],
      queuedClipIds: ['fill'],
    });
    report({ appliedRevision: 2n, frame: 96000n, activeInstanceIds: [next] });
    expect(controller.readStatus().playingClipIds).toEqual(['fill']);
    expect(controller.readStatus().queuedClipIds).toBeUndefined();
  });
  it('sends the selected position mode for each launch and stable per-Track keys for scenes and clips', async () => {
    const { controller, request, verse, fill, data, sent } = launcher('None');
    await controller.command(request(verse.id));
    const [drum, bass] = sent[0]!.clips!;
    expect(sent[0]!.clipLaunchMode).toBe('triggerFromStart');
    expect(drum!.trackKey).toBeGreaterThan(0);
    expect(bass!.trackKey).not.toBe(drum!.trackKey);
    data.getClips().launchMode = 'legatoFromClip';
    await controller.command(request(fill.id, 'fill'));
    expect(sent[1]!.clipLaunchGrid).toBeUndefined();
    expect(sent[1]!.clipLaunchMode).toBe('legatoFromClip');
    expect(sent[1]!.clips!.map((c) => c.trackKey)).toEqual([bass!.trackKey, drum!.trackKey]);
    data.getClips().launchQuantization = '1 bar';
    data.getClips().launchMode = 'legatoFromProject';
    await controller.command(request(verse.id));
    expect(sent[2]!.clipLaunchMode).toBe('legatoFromProject');
    expect(sent[2]!.clipLaunchGrid).toEqual([{ startBeat: 0, intervalBeats: 4 }]);
    expect(sent[2]!.clips!.filter((c) => !c.stopRevision).map((c) => c.trackKey)).toEqual([
      drum!.trackKey,
      bass!.trackKey,
    ]);
  });

  it('cancels a queued scene retrigger without stopping the sounding instance of the same clip', async () => {
    const { controller, request, verse, sent, report, publish } = launcher('1/4');
    await controller.command(request(verse.id, 'drum'));
    const original = sent[0]!.clips![0]!.instanceId;
    publish.mockImplementationOnce(async (candidate) => {
      const [outgoing, drum, bass] = candidate.clips!;
      expect(outgoing).toMatchObject({ instanceId: original, stopRevision: candidate.revision });
      expect(candidate.clipLaunchGrid).toEqual([{ startBeat: 0, intervalBeats: 1 }]);
      report({
        appliedRevision: candidate.revision,
        frame: 128n,
        activeInstanceIds: [original],
        queuedInstanceIds: [drum!.instanceId, bass!.instanceId],
      });
    });
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(controller.readStatus()).toMatchObject({
      playingClipIds: ['drum'],
      queuedClipIds: ['drum', 'bass'],
    });
    publish.mockImplementationOnce(async (candidate) => {
      const [drum, queuedDrum, bass] = candidate.clips!;
      expect(drum!.instanceId).toBe(original);
      expect(drum!.stopRevision).toBeUndefined();
      expect(queuedDrum!.stopRevision).toBe(candidate.revision);
      expect(candidate.clipLaunchGrid).toBeUndefined();
      report({
        appliedRevision: candidate.revision,
        frame: 192n,
        activeInstanceIds: [original],
        queuedInstanceIds: [bass!.instanceId],
      });
    });
    expect(
      await controller.command({ ...request(verse.id), type: 'cancel-launch', clipId: 'drum' }),
    ).toEqual({ ok: true });
    expect(controller.readStatus()).toMatchObject({
      playingClipIds: ['drum'],
      queuedClipIds: ['bass'],
    });
  });

  it('submits a scene together, keeps the instance on a blank Track, and scopes Stop and retrigger by instance', async () => {
    const { controller, request, verse, fill, rest, sent, start, history, revision, data } =
      launcher();
    const saved = data.saveToString(),
      originalRevision = revision();
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);
    const [drum, bass] = sent[0]!.clips!;
    expect(drum!.events[0]!.pfields[0]).toBe(bass!.events[0]!.pfields[0]);
    expect(drum!.instanceId).not.toBe(bass!.instanceId);
    await controller.command(request(fill.id));
    const [retained, firstFill] = sent[1]!.clips!;
    expect(retained).toBe(bass);
    expect(controller.readStatus().playingClipIds).toEqual(['bass', 'fill']);
    await controller.command(request(fill.id, 'fill'));
    expect(sent[2]!.clips![0]).toBe(bass);
    expect(sent[2]!.clips![1]!.instanceId).not.toBe(firstFill!.instanceId);
    await controller.command(request(rest.id));
    expect(controller.readStatus().playingClipIds).toEqual(['fill']);
    await controller.command({ ...request(fill.id), type: 'stop-clip', clipId: 'fill' });
    expect(controller.readStatus().playingClipIds).toEqual([]);
    expect(start).toHaveBeenCalledTimes(1);
    expect(revision()).toBe(originalRevision);
    expect(history.isDirty()).toBe(false);
    expect(data.saveToString()).toBe(saved);
  });

  it('publishes the edited PianoRoll on the same instance through edit, silence, undo and redo', async () => {
    const { controller, request, verse, addr, data, sent, commit, undo, redo, start, prepare } =
      launcher();
    const roll = new PianoRoll();
    const note = new PianoNote();
    note.initFields(roll.getFieldDefinitions());
    note.duration = 0.25;
    roll.addNote(note);
    roll.setTimeBehavior(TimeBehavior.NONE);
    roll.setSubjectiveDuration(TimeDuration.beats(4));
    data
      .getClips()
      .setCell(verse.id, { kind: 'clip', ...addr(0), id: 'roll', mode: 'loop', item: roll });
    const cell = createProjectEditorSnapshot(data, null).clips!.scenes[0]!.cells.find(
      (c) => c.kind === 'clip' && c.clipId === 'roll',
    );
    if (cell?.kind !== 'clip') throw new Error('Missing clip');
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    const initial = sent[0]!.clips!;
    const [rollClip, neighbor] = [
      initial.find((c) => c.durationBeats === 4)!,
      initial.find((c) => c.durationBeats === 1)!,
    ];
    const events = () =>
      sent.at(-1)!.clips!.find((c) => c.instanceId === rollClip.instanceId)!.events;
    const pitch = events()[0]!.pfields[3]!;
    const change = async (operation: Record<string, unknown>) => {
      expect(
        await commit({
          score: {
            type: 'updateTypeSpecificEditor',
            target: cell.editorTarget,
            patch: { pianoRollNoteBatch: { operations: [operation] } },
          },
        }),
      ).toMatchObject({ status: 'committed' });
      controller.onProjectEdit(['clips']);
    };
    await change({ kind: 'move', noteIndex: 0, deltaScaleDegree: 2 });
    await vi.waitFor(() => expect(events()[0]!.pfields[3]).toBeGreaterThan(pitch));
    expect(sent.at(-1)!.clips).toContain(neighbor);
    expect(prepare.mock.calls.slice(1).every((call) => call[2] !== undefined)).toBe(true);
    await change({ kind: 'remove', noteIndices: [0] });
    await vi.waitFor(() => expect(events()).toHaveLength(0));
    expect(await undo()).toMatchObject({ status: 'committed' });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(events()).toHaveLength(1));
    expect(await redo()).toMatchObject({ status: 'committed' });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(events()).toHaveLength(0));
    expect(controller.readStatus().playingClipIds).toContain('roll');
    expect(start).toHaveBeenCalledTimes(1);
  });

  it('keeps valid cycles through a bad edit and ignores a late preparation after Stop', async () => {
    const { controller, request, verse, data, sent, prepare, addr } = launcher();
    await controller.command(request(verse.id));
    const address = addr(0);
    const cell = data.getClips().getCell(verse.id, address.groupId, address.trackId);
    if (cell?.kind !== 'clip' || !(cell.item instanceof GenericScore))
      throw new Error('Missing clip');
    cell.item.setScoreText('i1 0 1 "bad"');
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(controller.readStatus().error).toMatch(/numeric/));
    expect(sent).toHaveLength(1);
    cell.item.setScoreText('i1 0 .25 880');
    let resume!: () => void;
    prepare.mockImplementationOnce(async (project, clips, compiled) => {
      await new Promise<void>((resolve) => {
        resume = resolve;
      });
      return prepareProjectClips(project, clips, null, { compiled });
    });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(resume).toBeTypeOf('function'));
    controller.reset();
    resume();
    await controller.command(request(verse.id));
    expect(sent).toHaveLength(2);
    expect(sent[1]!.clips![0]!.instanceId).not.toBe(sent[0]!.clips![0]!.instanceId);
    expect(controller.readStatus().error).toBeUndefined();
  });

  it('rejects an unplayable scene or stale request before changing either running Track', async () => {
    const { controller, request, verse, fill, addr, data, sent } = launcher();
    await controller.command(request(verse.id));
    const audio = new AudioClip();
    audio.setAudioFile('missing-clip-for-launch-test.wav');
    audio.setSubjectiveDuration(TimeDuration.beats(1));
    data
      .getClips()
      .setCell(fill.id, { ...addr(1), kind: 'clip', id: 'missing', item: audio, mode: 'oneShot' });
    expect(await controller.command(request(fill.id))).toMatchObject({
      ok: false,
      reason: expect.stringMatching(/missing|unavailable|read/i),
    });
    expect(await controller.command({ ...request(fill.id), sessionId: -1 })).toMatchObject({
      ok: false,
    });
    expect(sent).toHaveLength(1);
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);
  });

  it('projects acknowledgments and one-shot completion and drops observations for a retired owner', async () => {
    const { controller, request, verse, fill, report, publish, ack, notify } = launcher();
    await controller.command(request(verse.id));
    let confirm!: () => void;
    publish.mockImplementationOnce(async (revision) => {
      await new Promise<void>((resolve) => {
        confirm = resolve;
      });
      ack(revision);
    });
    const pending = controller.command(request(fill.id));
    await vi.waitFor(() => expect(confirm).toBeTypeOf('function'));
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);
    confirm();
    expect(await pending).toEqual({ ok: true });
    report({ appliedRevision: 2n, frame: 512n, activeInstanceIds: [2n] });
    expect(controller.readStatus().playingClipIds).toEqual(['bass']);
    const sequence = controller.readStatus().sequence;
    report({ appliedRevision: 1n, frame: 512n, activeInstanceIds: [1n, 2n] });
    report({ appliedRevision: 2n, frame: 511n, activeInstanceIds: [2n, 3n] });
    expect(controller.readStatus().sequence).toBe(sequence);
    controller.reset();
    notify.mockClear();
    report({ appliedRevision: 2n, frame: 1024n, activeInstanceIds: [2n] });
    expect(notify).not.toHaveBeenCalled();
    expect(controller.readStatus()).toMatchObject({ documentId: null, playingClipIds: [] });
  });

  it('releases removed sources even across a rejected in-flight replacement; Undo does not restart them', async () => {
    const { controller, request, verse, fill, apply, track, undo, history, publish } = launcher();
    await controller.command(request(verse.id));
    let reject!: () => void;
    publish.mockImplementationOnce(async () => {
      await new Promise<void>((_, fail) => {
        reject = () => fail(new Error('Publication rejected'));
      });
    });
    const pending = controller.command(request(fill.id));
    await vi.waitFor(() => expect(reject).toBeTypeOf('function'));
    expect(
      (
        await apply({
          type: 'clearCell',
          sceneId: verse.id,
          track: track(0),
          expected: { kind: 'clip', clipId: 'drum' },
        })
      ).status,
    ).toBe('committed');
    controller.onProjectEdit();
    reject();
    expect(await pending).toMatchObject({ ok: false });
    await vi.waitFor(() => expect(controller.readStatus().playingClipIds).toEqual(['bass']));
    await undo();
    controller.onProjectEdit();
    expect(history.isDirty()).toBe(false);
    expect(controller.readStatus().playingClipIds).toEqual(['bass']);
    expect(publish).toHaveBeenCalledTimes(2);
  });

  it('discards a slow instrument generation after transport Stop and starts fresh on retry', async () => {
    const { controller, request, verse, prepare, start } = launcher();
    let resume!: () => void;
    prepare.mockImplementationOnce(async (data, clips) => {
      await new Promise<void>((resolve) => {
        resume = resolve;
      });
      return prepareProjectClips(data, clips, null);
    });
    const first = controller.command(request(verse.id));
    await vi.waitFor(() => expect(resume).toBeTypeOf('function'));
    controller.reset();
    resume();
    expect(await first).toMatchObject({ ok: false });
    expect(start).not.toHaveBeenCalled();
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(start).toHaveBeenCalledTimes(1);
  });

  it('fences queued launches and late confirmations when the project closes during startup', async () => {
    const { controller, request, session, start, publish, verse, fill } = launcher();
    let finish!: () => void;
    start.mockImplementationOnce(async (_prepared, candidate, _doc, current, observe) => {
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
      expect(current()).toBe(false);
      observe({ appliedRevision: candidate.revision, frame: 64n, activeInstanceIds: [1n, 2n] });
    });
    const first = controller.command(request(verse.id));
    const queued = controller.command(request(fill.id));
    await vi.waitFor(() => expect(finish).toBeTypeOf('function'));
    controller.reset();
    session.close();
    finish();
    expect(await first).toMatchObject({ ok: false });
    expect(await queued).toMatchObject({ ok: false });
    expect(controller.readStatus()).toMatchObject({ documentId: null, playingClipIds: [] });
    expect(start).toHaveBeenCalledTimes(1);
    expect(publish).not.toHaveBeenCalled();
  });

  it('checks the exact workspace command and rejects foreign or non-finite fields', () => {
    const { request, verse } = launcher();
    const valid = request(verse.id);
    expect(isClipPlaybackRequest(valid)).toBe(true);
    expect(isClipPlaybackRequest({ ...valid, clipId: 'unsolicited' })).toBe(false);
    expect(isClipPlaybackRequest({ ...valid, revision: NaN })).toBe(false);
    expect(isClipPlaybackRequest({ ...valid, type: 'stop-clip', clipId: '' })).toBe(false);
  });
});

it('keeps a synced derivative across a hot edit until its owning reader closes', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'blue-clips-ready-'));
  try {
    const { data, controller, request, addr, verse, prepare, report, closeReaders, sent } =
      launcher();
    const path = join(directory, 'source.wav');
    await writeFile(path, buildWavBytes(1, 44100, 16, 4 * 44100));
    const clip = new AudioClip();
    clip.setName('Fitted audio');
    clip.setAudioFile(path);
    clip.setAudioDuration(4);
    const context = data.getScore().getTimeContext();
    clip.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 1, endSeconds: 2 });
    data.getClips().setCell(verse.id, {
      ...addr(0),
      kind: 'clip',
      id: 'fitted',
      mode: 'loop',
      item: clip,
    });
    const leases = [vi.fn(), vi.fn()];
    const prepareFile = vi.fn().mockImplementation(async () => {
      const index = prepareFile.mock.calls.length - 1;
      return {
        path: join(directory, `derived-${index}.wav`),
        sampleRate: 48000,
        channels: 1,
        frames: 96000,
        release: leases[index],
      };
    });
    prepare.mockImplementation((project, selection, compiled, scope) =>
      prepareProjectClips(project, selection, directory, {
        compiled,
        scope,
        preparation: { prepare: prepareFile },
      }),
    );
    expect(await controller.command(request(verse.id, 'fitted'))).toEqual({ ok: true });
    const first = sent.at(-1)!.clips![0]!;
    expect(first.events[0]?.pfields.slice(4, 7)).toEqual([0, 0, 2]);
    clip.editTiming(context, { kind: 'fitBpm', bpm: 90, startSeconds: 2, endSeconds: 3 });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(sent.at(-1)!.clips![0]?.durationBeats).toBe(1.5));
    const changed = sent.at(-1)!.clips![0]!;
    expect(changed.instanceId).toBe(first.instanceId);
    expect(changed.events[0]?.pfields.slice(4, 7)).toEqual([0, 0, 1.5]);
    expect(leases.every((release) => release.mock.calls.length === 0)).toBe(true);
    controller.reset();
    expect(leases.every((release) => release.mock.calls.length === 0)).toBe(true);
    report(null);
    expect(leases.every((release) => release.mock.calls.length === 0)).toBe(true);
    closeReaders();
    expect(leases.every((release) => release.mock.calls.length === 1)).toBe(true);
    expect(data.saveToString()).not.toContain('derived-');
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

it('releases an unsent Track retry as soon as a newer edit cancels the mixed scene', async () => {
  const { controller, request, verse, prepare, publish, sent, closeReaders } = launcher();
  const prepareTrack = prepare.getMockImplementation()!;
  const unsentRelease = vi.fn();
  const lateRelease = vi.fn();
  let enterSecond!: () => void;
  const secondEntered = new Promise<void>((resolve) => {
    enterSecond = resolve;
  });
  let completeSecond!: () => void;
  const secondFinished = new Promise<void>((resolve) => {
    completeSecond = resolve;
  });
  let latest = false;
  expect(await controller.command(request(verse.id))).toEqual({ ok: true });
  prepare.mockImplementation(async (data, selection, compiled, scope) => {
    if (latest || selection.length === 2) return { eligible: false, reason: 'Missing recording.' };
    if (selection[0]?.clipId === 'bass') {
      enterSecond();
      // Keep the second worker in flight after its signal is cancelled.
      await secondFinished;
      expect(scope?.signal.aborted).toBe(true);
      scope?.retain({
        path: 'late.wav',
        sampleRate: 48000,
        channels: 1,
        frames: 64,
        release: lateRelease,
      });
      return { eligible: false, reason: 'Superseded.' };
    }
    scope?.retain({
      path: 'unsent.wav',
      sampleRate: 48000,
      channels: 1,
      frames: 64,
      release: unsentRelease,
    });
    const result = await prepareTrack(data, selection, compiled, scope);
    if (result.eligible) {
      return { ...result, clips: result.clips.map((entry) => ({ ...entry, durationBeats: 2 })) };
    }
    return result;
  });
  controller.onProjectEdit(['clips']);
  await secondEntered;
  expect(unsentRelease).not.toHaveBeenCalled();
  latest = true;
  controller.onProjectEdit(['clips']);
  try {
    expect(unsentRelease).toHaveBeenCalledExactlyOnceWith();
    expect(publish).not.toHaveBeenCalled();
    expect(sent).toHaveLength(1);
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);
  } finally {
    completeSecond();
  }
  await vi.waitFor(() => expect(lateRelease).toHaveBeenCalledExactlyOnceWith());
  controller.reset();
  closeReaders();
  expect(unsentRelease).toHaveBeenCalledTimes(1);
});

it('keeps a possibly delivered loop replacement until the engine readers close', async () => {
  const { controller, request, verse, prepare, publish, report, closeReaders } = launcher();
  const prepareTrack = prepare.getMockImplementation()!;
  const release = vi.fn();
  expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
  prepare.mockImplementation(async (data, selection, compiled, scope) => {
    scope?.retain({
      path: 'possibly-sent.wav',
      sampleRate: 48000,
      channels: 1,
      frames: 64,
      release,
    });
    const result = await prepareTrack(data, selection, compiled, scope);
    if (result.eligible) {
      return { ...result, clips: result.clips.map((entry) => ({ ...entry, durationBeats: 2 })) };
    }
    return result;
  });
  publish.mockRejectedValueOnce(new Error('Publication outcome could not be confirmed.'));
  controller.onProjectEdit(['clips']);
  await vi.waitFor(() =>
    expect(controller.readStatus().error).toMatch(/outcome could not be confirmed/),
  );
  expect(publish).toHaveBeenCalledOnce();
  expect(release).not.toHaveBeenCalled();
  controller.reset();
  report(null);
  expect(release).not.toHaveBeenCalled();
  closeReaders();
  expect(release).toHaveBeenCalledExactlyOnceWith();
});

it('releases a prepared lease when the running loop needs no replacement', async () => {
  const { controller, request, verse, prepare, publish, closeReaders } = launcher();
  const prepareTrack = prepare.getMockImplementation()!;
  const release = vi.fn();
  expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
  prepare.mockImplementation(async (data, selection, compiled, scope) => {
    scope?.retain({ path: 'unchanged.wav', sampleRate: 48000, channels: 1, frames: 64, release });
    return prepareTrack(data, selection, compiled, scope);
  });
  controller.onProjectEdit(['clips']);
  await vi.waitFor(() => expect(release).toHaveBeenCalledExactlyOnceWith());
  expect(publish).not.toHaveBeenCalled();
  controller.reset();
  closeReaders();
  expect(release).toHaveBeenCalledTimes(1);
});
