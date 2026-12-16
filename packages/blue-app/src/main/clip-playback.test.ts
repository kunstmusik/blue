import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, normalize } from 'node:path';
import { buildExtensibleWavBytes, buildWavBytes } from '@blue/data/test-support/audio-fixtures';
import { encodeRuntimeScorePublish } from '@blue/engine-client';
import { createProjectEditorSnapshot, getMixerChannelSnapshotId } from '../shared/project-editor';
import {
  AudioClip,
  BlueData,
  Channel,
  Meter,
  MeasureMeterPair,
  type ClipLaunchQuantization,
  GenericInstrument,
  GenericScore,
  JavaScriptInstrument,
  Machine,
  type JavaRuntimeClientContract,
  PianoNote,
  PianoRoll,
  TimeBehavior,
  TimeDuration,
  TrackLayerGroup,
} from '@blue/data';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
  isClipPlaybackRequest,
  isClipPlaybackStatus,
  type ClipPlaybackRequest,
} from '../shared/clip-playback';
import { AudioFileAccess } from './audio-file-access';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { readAudioFileMetadataHeader } from './audio-file-metadata';
import { clipsHistory } from './clips-history-test-support';
import { buildMeterBindingMapPayload } from './meter-binding';
import type { RuntimeScoreRevision } from './engine-bridge';
import { createDeferred } from './project-history-test-support';

function launcher(grid: ClipLaunchQuantization = 'None', followHistory = false) {
  let controller: ClipPlaybackController;
  let changedTargets: readonly string[] | undefined;
  const fixture = clipsHistory(
    undefined,
    followHistory
      ? {
          captureSnapshot: (context) => {
            changedTargets = context.changedTargets;
            return null;
          },
          publishUpdated: (event) => {
            if (event.publicationKind !== 'checkpoint') controller.onProjectEdit(changedTargets);
          },
        }
      : undefined,
  );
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
  controller = new ClipPlaybackController({
    read: () => session.read(),
    prepare,
    start,
    publish,
    stop,
    notify,
  });
  const request = (
    sceneId: string,
    clipId?: string,
  ): Extract<ClipPlaybackRequest, { sceneId: string }> => ({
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
    add,
    report: (state: Parameters<typeof observe>[0], error?: string) => {
      if (state && state.frame >= frame) frame = state.frame + 1n;
      observe(state, error);
    },
    closeReaders: () => readersClosed(),
    verse,
    fill,
    rest,
  };
}

describe('Clips launcher ownership', () => {
  it('passes a lazy Java adapter to cold and cached Clip Machine preparation', async () => {
    const { data, verse, fill, addr } = launcher();
    const machine = new Machine();
    machine.setOutputMode('SCORE');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('PYTHON');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(2));
    machine.setCode('fixture');
    data
      .getClips()
      .setCell(fill.id, { ...addr(0), id: 'script', kind: 'clip', item: machine, mode: 'loop' });
    const evaluateJythonObjectBuilder = vi.fn().mockResolvedValue({
      ok: true,
      result: { scoreText: 'i1 0 1 440' },
    });
    const ensureJavaRuntime = vi.fn().mockResolvedValue({
      evaluateJythonObjectBuilder,
    } as unknown as JavaRuntimeClientContract);
    const installed = await prepareProjectClips(
      data,
      [{ sceneId: verse.id, clipId: 'drum' }],
      null,
      {
        ensureJavaRuntime,
      },
    );
    if (!installed.eligible) throw new Error(installed.reason);
    expect(ensureJavaRuntime).not.toHaveBeenCalled();
    const launch = await prepareProjectClips(data, [{ sceneId: fill.id, clipId: 'script' }], null, {
      compiled: installed,
      ensureJavaRuntime,
    });
    if (!launch.eligible) throw new Error(launch.reason);
    expect(launch.clips[0]?.events).toMatchObject([{ startBeat: 0, endBeat: 1 }]);
    expect(evaluateJythonObjectBuilder).toHaveBeenCalledOnce();
  });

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

  it('keeps launch, replacement and queued cancellation local to a root group', async () => {
    const { controller, request, verse, fill, data, addr, prepare, publish, sent, report } =
      launcher('1/4');
    const compiled = await prepareProjectClips(
      data,
      [
        { sceneId: verse.id, clipId: 'drum' },
        { sceneId: verse.id, clipId: 'bass' },
        { sceneId: fill.id, clipId: 'fill' },
      ],
      null,
    );
    if (!compiled.eligible) throw new Error(compiled.reason);
    const clips = data.getClips();
    const drumAddress = addr(0);
    const otherGroup = new TrackLayerGroup();
    otherGroup.newLayerAt(0).setUniqueId(drumAddress.trackId);
    data.getScore().push(otherGroup);
    const otherGroupId = otherGroup.getUniqueId();
    const bassAddress = addr(1);
    const bassCell = clips.getCell(verse.id, bassAddress.groupId, bassAddress.trackId)!;
    if (bassCell.kind !== 'clip') throw new Error('Expected the bass clip to exist.');
    const keyedBass = {
      ...bassCell,
      id: 'other',
      groupId: otherGroupId,
      trackId: drumAddress.trackId,
    };
    clips.setCell(verse.id, keyedBass);
    clips.setCell(fill.id, { ...keyedBass, id: 'other-fill' });
    // The production compiler currently requires globally unique Track IDs. Exercise
    // the controller's own contribution to scoped identity at its host boundary.
    prepare.mockImplementation(async (_project, selected) => ({
      ...compiled,
      clips: selected.map(({ clipId }) => {
        const clip = compiled.clips.find((entry) => entry.clipId === clipId);
        return (
          clip ?? {
            ...compiled.clips.find((entry) => entry.clipId === 'bass')!,
            ...drumAddress,
            groupId: otherGroupId,
            clipId,
          }
        );
      }),
    }));
    await controller.command(request(verse.id, 'drum'));
    const [drum] = sent[0]!.clips!;
    expect(await controller.command(request(verse.id, 'other'))).toEqual({ ok: true });
    const [stillDrum, bass] = sent[1]!.clips!;
    expect(stillDrum).toEqual(drum);
    expect(bass!.trackKey).not.toBe(drum!.trackKey);

    publish.mockImplementationOnce(async (candidate) => {
      sent.push(candidate);
      report({
        appliedRevision: candidate.revision,
        frame: 128n,
        activeInstanceIds: [drum!.instanceId, bass!.instanceId],
        queuedInstanceIds: candidate.clips!.slice(2).map((clip) => clip.instanceId),
      });
    });
    expect(await controller.command(request(fill.id))).toEqual({ ok: true });
    const switching = sent[2]!;
    expect(switching.clips!.slice(2).map((clip) => clip.trackKey)).toEqual([
      drum!.trackKey,
      bass!.trackKey,
    ]);
    expect(
      await controller.command({ ...request(fill.id), type: 'cancel-launch', clipId: 'fill' }),
    ).toEqual({ ok: true });
    expect(sent[3]!.clips!.slice(0, 2)).toEqual([
      drum,
      { ...bass, stopRevision: switching.revision },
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

  it.each([
    [140, 13.3],
    [150, 1.23],
  ])('encodes the launch of an Original excerpt at %i BPM (%d seconds)', async (bpm, seconds) => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-clip-excerpt-'));
    try {
      const { data, addr, verse, controller, request, prepare, start, sent } = launcher();
      const sampleRate = 44100;
      const frames = Math.ceil((seconds + 1) * sampleRate);
      await writeFile(join(directory, 'excerpt.wav'), buildWavBytes(1, sampleRate, 16, frames));
      const context = data.getScore().getTimeContext();
      context.getTempoMap().setTempo(bpm);
      context.getTempoMap().setEnabled(true);
      const clip = new AudioClip();
      clip.setAudioFile('excerpt.wav');
      clip.setAudioDuration(frames / sampleRate);
      clip.editTiming(context, { kind: 'excerpt', startSeconds: 0, endSeconds: seconds });
      data.getClips().setCell(verse.id, {
        ...addr(0),
        kind: 'clip',
        id: 'excerpt',
        mode: 'loop',
        item: clip,
      });
      prepare.mockImplementation((project, selection, compiled) =>
        prepareProjectClips(project, selection, directory, { compiled }),
      );
      const accept = start.getMockImplementation()!;
      start.mockImplementation(async (prepared, revision, ...args) => {
        encodeRuntimeScorePublish({
          ...revision,
          owner: { sessionId: 1n, generation: 1n },
          expectedAppliedRevision: 0n,
        });
        return accept(prepared, revision, ...args);
      });

      expect(await controller.command(request(verse.id, 'excerpt'))).toEqual({ ok: true });
      const cycle = sent[0]!.clips![0]!;
      expect(cycle).toMatchObject({ durationBeats: seconds / (60 / bpm), audioReader: true });
      expect(cycle.events[0]!.endBeat).toBe(cycle.durationBeats);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it('uses an edited Loop or One-shot mode at the next launch', async () => {
    const { data, addr, verse, controller, request, apply, undo, redo, track, sent, history } =
      launcher('None', true);
    const clips = data.getClips();
    const bass = clips.getCell(verse.id, addr(1).groupId, addr(1).trackId);
    if (bass?.kind !== 'clip') throw new Error('Missing bass clip');
    clips.setCell(verse.id, { ...bass, mode: 'oneShot' });
    history.markClean();
    const modes = () =>
      [0, 1].map((i) => {
        const { groupId, trackId } = addr(i);
        const cell = clips.getCell(verse.id, groupId, trackId);
        return cell?.kind === 'clip' ? cell.mode : undefined;
      });

    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(sent[0]!.clips!.map(({ loop }) => loop)).toEqual([true, false]);
    for (const [i, clipId, mode] of [
      [0, 'drum', 'oneShot'],
      [1, 'bass', 'loop'],
    ] as const) {
      expect(
        await apply({ type: 'updateClip', sceneId: verse.id, track: track(i), clipId, mode }),
      ).toMatchObject({ status: 'committed' });
    }
    expect(modes()).toEqual(['oneShot', 'loop']);
    expect(history.isDirty()).toBe(true);
    for (const reverse of [undo, undo, redo, redo])
      expect(await reverse()).toMatchObject({ status: 'committed' });
    expect(modes()).toEqual(['oneShot', 'loop']);

    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(sent).toHaveLength(2);
    expect(sent[1]!.clips!.map(({ loop }) => loop)).toEqual([false, true]);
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

  it('keeps a sounding copy source and a reordered scene in place, then retires both old move addresses', async () => {
    const {
      controller,
      request,
      verse,
      fill,
      group,
      add,
      apply,
      track,
      undo,
      redo,
      sent,
      publish,
    } = launcher('None', true);
    group.newLayerAt(2);
    add(verse.id, 2, 'unrelated');
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    const unrelated = sent[0]!.clips![2];

    const drain = async () => {
      // This command waits behind edit reconciliation without changing the sounding voices.
      expect(
        await controller.command({
          ...request(verse.id, 'unrelated'),
          type: 'cancel-launch',
          clipId: 'unrelated',
        }),
      ).toEqual({ ok: true });
    };
    expect(
      await apply({
        type: 'transferClip',
        intent: 'copy',
        sceneId: fill.id,
        track: track(1),
        expected: { kind: 'keep' },
        newClipId: 'copied-drum',
        source: { sceneId: verse.id, track: track(), clipId: 'drum' },
      }),
    ).toMatchObject({ status: 'committed', changedTargets: ['clips'] });
    await drain();
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass', 'unrelated']);
    expect(publish).not.toHaveBeenCalled();

    expect(
      await apply({ type: 'moveScene', sceneId: verse.id, beforeSceneId: null }),
    ).toMatchObject({ status: 'committed', changedTargets: ['clips'] });
    await drain();
    expect(controller.readStatus().sceneFeedback).toEqual({
      mode: 'single',
      contributingSceneIds: [verse.id],
    });
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass', 'unrelated']);
    expect(publish).not.toHaveBeenCalled();

    expect(
      await apply({
        type: 'transferClip',
        intent: 'move',
        sceneId: verse.id,
        track: track(1),
        expected: { kind: 'clip', clipId: 'bass' },
        source: { sceneId: verse.id, track: track(), clipId: 'drum' },
      }),
    ).toMatchObject({ status: 'committed', changedTargets: ['clips'] });
    await drain();
    expect(controller.readStatus().playingClipIds).toEqual(['unrelated']);
    expect(sent[1]!.clips).toEqual([unrelated]);
    expect(sent[1]!.clips![0]).toBe(unrelated);

    for (const replay of [undo, redo]) {
      expect(await replay()).toMatchObject({ status: 'committed' });
      await drain();
      expect(controller.readStatus().playingClipIds).toEqual(['unrelated']);
      expect(controller.readStatus().queuedClipIds ?? []).toEqual([]);
      expect(publish).toHaveBeenCalledTimes(1);
    }
  });

  it('retires a moved queued clip and cancels its replacement of the sounding Track voice', async () => {
    const {
      controller,
      request,
      verse,
      fill,
      rest,
      apply,
      track,
      undo,
      redo,
      sent,
      report,
      publish,
    } = launcher('1/4', true);
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    const [drum, bass] = sent[0]!.clips!;
    let queuedInstance: bigint | undefined;
    publish.mockImplementationOnce(async (candidate) => {
      const queued = candidate.clips!.find((clip) => clip.instanceId > bass!.instanceId)!;
      queuedInstance = queued.instanceId;
      expect(queued.trackKey).toBe(drum!.trackKey);
      expect(candidate.clips).toContainEqual({ ...drum, stopRevision: candidate.revision });
      report({
        appliedRevision: candidate.revision,
        frame: 128n,
        activeInstanceIds: [drum!.instanceId, bass!.instanceId],
        queuedInstanceIds: [queued.instanceId],
      });
    });
    expect(await controller.command(request(fill.id, 'fill'))).toEqual({ ok: true });
    expect(queuedInstance).toBeDefined();
    expect(controller.readStatus()).toMatchObject({
      playingClipIds: ['drum', 'bass'],
      queuedClipIds: ['fill'],
    });
    expect(
      await apply({
        type: 'transferClip',
        intent: 'move',
        sceneId: rest.id,
        track: track(1),
        expected: { kind: 'stop' },
        source: { sceneId: fill.id, track: track(), clipId: 'fill' },
      }),
    ).toMatchObject({ status: 'committed' });

    const check = async () => {
      expect(
        await controller.command({
          ...request(verse.id, 'bass'),
          type: 'cancel-launch',
          clipId: 'bass',
        }),
      ).toEqual({ ok: true });
      expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);
      expect(controller.readStatus().queuedClipIds ?? []).toEqual([]);
      expect(publish).toHaveBeenCalledTimes(2);
      const retained = sent[1]!.clips!;
      expect(retained.map((clip) => clip.instanceId)).not.toContain(queuedInstance);
      expect(retained.find((clip) => clip.instanceId === drum!.instanceId)).toMatchObject({
        trackKey: drum!.trackKey,
        stopRevision: undefined,
      });
      expect(retained.find((clip) => clip.instanceId === bass!.instanceId)).toBe(bass);
    };
    await check();
    expect(await undo()).toMatchObject({ status: 'committed' });
    await check();
    expect(await redo()).toMatchObject({ status: 'committed' });
    await check();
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
    const { controller, request, session, start, publish, stop, verse, fill } = launcher();
    const discardStart = vi.fn(async () => {});
    let finish!: () => void;
    start.mockImplementationOnce(async (_prepared, candidate, _doc, current, observe) => {
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
      expect(current()).toBe(false);
      observe({ appliedRevision: candidate.revision, frame: 64n, activeInstanceIds: [1n, 2n] });
      return discardStart;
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
    expect(stop).not.toHaveBeenCalled();
    expect(discardStart).toHaveBeenCalledOnce();
  });

  it('checks the exact workspace command and rejects foreign or non-finite fields', () => {
    const { request, verse } = launcher();
    const valid = request(verse.id);
    expect(isClipPlaybackRequest(valid)).toBe(true);
    expect(isClipPlaybackRequest({ ...valid, clipId: 'unsolicited' })).toBe(false);
    expect(isClipPlaybackRequest({ ...valid, revision: NaN })).toBe(false);
    expect(isClipPlaybackRequest({ ...valid, type: 'stop-clip', clipId: '' })).toBe(false);
  });

  it('issues a provisional performance handle during first launch and binds it once engine start succeeds', async () => {
    const { controller, request, verse, documentId, session, prepare, start, notify } = launcher();
    let resumePrepare!: () => void;
    prepare.mockImplementationOnce(async (data, selection, compiled, scope) => {
      await new Promise<void>((resolve) => {
        resumePrepare = resolve;
      });
      return prepareProjectClips(data, selection, null, { compiled, scope });
    });

    const pending = controller.command(request(verse.id, 'drum'));
    await vi.waitFor(() => expect(resumePrepare).toBeTypeOf('function'));

    const preparingStatus = controller.readStatus();
    expect(preparingStatus).toMatchObject({
      documentId,
      sessionId: session.read().sessionId,
      preparing: true,
      clockRunning: false,
      playingClipIds: [],
    });
    expect(preparingStatus.performanceId).toBeTruthy();
    const handle = preparingStatus.performanceId!;
    expect(controller.ownsPerformance).toBe(true);
    expect(start).not.toHaveBeenCalled();

    resumePrepare();
    expect(await pending).toEqual({ ok: true });
    expect(start).toHaveBeenCalledTimes(1);

    const activeStatus = controller.readStatus();
    expect(activeStatus).toMatchObject({
      documentId,
      sessionId: session.read().sessionId,
      performanceId: handle,
      preparing: false,
      clockRunning: true,
      playingClipIds: ['drum'],
    });
    expect(activeStatus.sequence).toBeGreaterThan(preparingStatus.sequence);
    expect(notify).toHaveBeenCalledWith(preparingStatus);
    expect(notify).toHaveBeenCalledWith(activeStatus);
  });

  it('retires the provisional performance handle on failed start or preparation failure and never reuses it', async () => {
    const { controller, request, verse, prepare, start, stop } = launcher();
    prepare.mockResolvedValueOnce({ eligible: false, reason: 'Blocked clip.' });
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({
      ok: false,
      reason: 'Blocked clip.',
    });
    expect(controller.ownsPerformance).toBe(false);
    expect(controller.readStatus()).toMatchObject({
      documentId: null,
      performanceId: null,
      playingClipIds: [],
    });
    expect(start).not.toHaveBeenCalled();

    start.mockRejectedValueOnce(new Error('Engine failed to start.'));
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({
      ok: false,
      reason: 'Engine failed to start.',
    });
    expect(stop).not.toHaveBeenCalled();
    expect(controller.ownsPerformance).toBe(false);
    expect(controller.readStatus()).toMatchObject({
      documentId: null,
      performanceId: null,
      playingClipIds: [],
    });

    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
    const thirdStatus = controller.readStatus();
    expect(thirdStatus.performanceId).toBeTruthy();
    expect(thirdStatus.clockRunning).toBe(true);
  });

  it('preserves an existing transport and releases prepared readers when the host refuses Clips', async () => {
    const { controller, request, verse, prepare, start, stop } = launcher();
    const prepareTrack = prepare.getMockImplementation()!;
    const release = vi.fn();
    prepare.mockImplementationOnce((data, selection, compiled, scope) => {
      scope?.retain({ path: 'prepared.wav', sampleRate: 48000, channels: 1, frames: 64, release });
      return prepareTrack(data, selection, compiled, scope);
    });
    start.mockImplementationOnce(async (_prepared, _candidate, _doc, _current, _observe, close) => {
      close();
      throw new Error('Stop Score playback or audition before launching clips.');
    });

    expect(await controller.command(request(verse.id, 'drum'))).toEqual({
      ok: false,
      reason: 'Stop Score playback or audition before launching clips.',
    });
    expect(stop).not.toHaveBeenCalled();
    expect(release).toHaveBeenCalledOnce();
    expect(controller.ownsPerformance).toBe(false);
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
  });

  it('discards only the startup session when the host cannot confirm the first launch', async () => {
    const { controller, request, verse, start, stop } = launcher();
    const discardStart = vi.fn(async () => {});
    start.mockResolvedValueOnce(discardStart);

    expect(await controller.command(request(verse.id, 'drum'))).toEqual({
      ok: false,
      reason: 'Blue Engine could not confirm the clip change.',
    });
    expect(discardStart).toHaveBeenCalledOnce();
    expect(stop).not.toHaveBeenCalled();
    expect(controller.ownsPerformance).toBe(false);
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
  });

  it('cancels a preparing first launch before engine admission via stop-clip or cancel-launch', async () => {
    const { controller, request, verse, prepare, start } = launcher();
    for (const stopType of ['stop-clip', 'cancel-launch'] as const) {
      let resumePrepare!: () => void;
      prepare.mockImplementationOnce(async (data, selection, compiled, scope) => {
        await new Promise<void>((resolve) => {
          resumePrepare = resolve;
        });
        return prepareProjectClips(data, selection, null, { compiled, scope });
      });

      const pendingLaunch = controller.command(request(verse.id, 'drum'));
      await vi.waitFor(() => expect(resumePrepare).toBeTypeOf('function'));
      const handle = controller.readStatus().performanceId!;
      expect(handle).toBeTruthy();

      // A mismatched stale handle must not cancel the active preparation.
      const staleStop = controller.command({
        ...request(verse.id),
        type: stopType,
        clipId: 'drum',
        performanceId: 'perf-stale',
      });

      const stopReq = controller.command({
        ...request(verse.id),
        type: stopType,
        clipId: 'drum',
        performanceId: handle,
      });

      expect(controller.readStatus().performanceId).toBeNull();
      expect(controller.ownsPerformance).toBe(false);

      resumePrepare();
      expect(await pendingLaunch).toMatchObject({ ok: false });
      expect(await staleStop).toMatchObject({ ok: false });
      expect(await stopReq).toEqual({ ok: true });
      expect(start).not.toHaveBeenCalled();
      expect(controller.readStatus()).toMatchObject({
        documentId: null,
        performanceId: null,
        playingClipIds: [],
      });
    }
  });

  it('invalidates handles on teardown, project switch, and supersession', async () => {
    const { controller, request, verse, fill, session, prepare, start, publish, report } =
      launcher();
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
    const firstHandle = controller.readStatus().performanceId!;
    expect(firstHandle).toBeTruthy();

    controller.reset();
    expect(controller.readStatus()).toMatchObject({
      documentId: null,
      performanceId: null,
      playingClipIds: [],
    });
    expect(
      await controller.command({
        ...request(verse.id, 'drum'),
        performanceId: firstHandle,
      }),
    ).toMatchObject({ ok: false });

    // Supersession via edit during first-launch preparation retires handle before engine start.
    let resumeFirst!: () => void;
    prepare.mockImplementationOnce(async (data, selection, compiled, scope) => {
      await new Promise<void>((resolve) => {
        resumeFirst = resolve;
      });
      return prepareProjectClips(data, selection, null, { compiled, scope });
    });
    const editedLaunch = controller.command(request(verse.id, 'drum'));
    await vi.waitFor(() => expect(resumeFirst).toBeTypeOf('function'));
    const preparingHandle = controller.readStatus().performanceId!;
    expect(preparingHandle).not.toBe(firstHandle);
    controller.onProjectEdit(['clips']);
    expect(controller.ownsPerformance).toBe(false);
    expect(controller.readStatus().performanceId).toBeNull();
    resumeFirst();
    expect(await editedLaunch).toMatchObject({ ok: false });
    expect(start).toHaveBeenCalledTimes(1);
    expect(controller.readStatus().performanceId).toBeNull();

    // Start a fresh performance, then switch projects without reusing the previous handle.
    expect(await controller.command(request(fill.id, 'fill'))).toEqual({ ok: true });
    const secondHandle = controller.readStatus().performanceId!;
    expect(secondHandle).toBeTruthy();
    expect(secondHandle).not.toBe(firstHandle);
    expect(secondHandle).not.toBe(preparingHandle);

    // Stale handle from retired performance cannot operate on the new performance.
    expect(
      await controller.command({
        ...request(verse.id),
        type: 'stop-clip',
        clipId: 'drum',
        performanceId: firstHandle,
      }),
    ).toMatchObject({ ok: false });
    expect(controller.readStatus().playingClipIds).toEqual(['fill']);

    const nextData = new BlueData();
    nextData.getScore().length = 0;
    const nextGroup = new TrackLayerGroup();
    nextGroup.newLayerAt(0);
    nextData.getScore().push(nextGroup);
    const nextInst = new GenericInstrument();
    nextInst.setText('aout oscili p5, p4\nouts aout, aout');
    nextData.getArrangement().addInstrument(nextInst, '1');
    const nextScene = nextData.getClips().addScene();
    const nextScore = new GenericScore();
    nextScore.setScoreText('i1 0 .25 440 .02');
    nextScore.setTimeBehavior(TimeBehavior.NONE);
    nextScore.setSubjectiveDuration(TimeDuration.beats(1));
    nextData.getClips().setCell(nextScene.id, {
      groupId: nextGroup.getUniqueId(),
      trackId: nextGroup[0]!.getUniqueId(),
      kind: 'clip',
      id: 'next-clip',
      item: nextScore,
      mode: 'loop',
    });
    const nextSnap = session.replace(nextData, null);
    expect(
      await controller.command({
        documentId: nextSnap.documentId!,
        sessionId: nextSnap.sessionId,
        revision: nextSnap.revision,
        sceneId: nextScene.id,
        type: 'launch-clip',
        clipId: 'next-clip',
        performanceId: secondHandle,
      }),
    ).toMatchObject({ ok: false });
    // After project switch, launching on the new project retires the old performance and issues a new handle.
    expect(
      await controller.command({
        documentId: nextSnap.documentId!,
        sessionId: nextSnap.sessionId,
        revision: nextSnap.revision,
        sceneId: nextScene.id,
        type: 'launch-clip',
        clipId: 'next-clip',
        performanceId: null,
      }),
    ).toEqual({ ok: true });
    const switchedStatus = controller.readStatus();
    expect(switchedStatus.documentId).toBe(nextSnap.documentId);
    expect(switchedStatus.sessionId).toBe(nextSnap.sessionId);
    expect(switchedStatus.performanceId).toBeTruthy();
    expect(switchedStatus.performanceId).not.toBe(secondHandle);
    expect(publish).toHaveBeenCalledTimes(0);

    // Whitespace-only errors are normalized out, and a session change clears prior engine errors on read.
    report(null, '   ');
    expect(controller.readStatus().error).toBeUndefined();
    expect(
      await controller.command({
        documentId: nextSnap.documentId!,
        sessionId: nextSnap.sessionId,
        revision: nextSnap.revision,
        sceneId: nextScene.id,
        type: 'launch-clip',
        clipId: 'next-clip',
      }),
    ).toEqual({ ok: true });
    report(null, 'Engine lost.');
    expect(controller.readStatus()).toMatchObject({
      documentId: nextSnap.documentId,
      sessionId: nextSnap.sessionId,
      performanceId: null,
      error: 'Engine lost.',
    });
    const closedSnap = session.close();
    expect(controller.readStatus()).toEqual({
      documentId: null,
      sessionId: closedSnap.sessionId,
      performanceId: null,
      sequence: expect.any(Number),
      playingClipIds: [],
    });
  });

  it('keeps idle stop a clean no-op without starting the engine or dirtying project history', async () => {
    const {
      controller,
      request,
      verse,
      data,
      history,
      revision,
      prepare,
      start,
      publish,
      stop,
      notify,
    } = launcher();
    const savedBefore = data.saveToString();
    const revBefore = revision();

    expect(
      await controller.command({
        ...request(verse.id),
        type: 'stop-clip',
        clipId: 'drum',
        performanceId: null,
      }),
    ).toEqual({ ok: true });
    expect(
      await controller.command({
        ...request(verse.id),
        type: 'cancel-launch',
        clipId: 'drum',
        performanceId: null,
      }),
    ).toEqual({ ok: true });

    expect(prepare).not.toHaveBeenCalled();
    expect(start).not.toHaveBeenCalled();
    expect(publish).not.toHaveBeenCalled();
    expect(stop).not.toHaveBeenCalled();
    expect(notify).not.toHaveBeenCalled();
    expect(controller.ownsPerformance).toBe(false);
    expect(controller.readStatus()).toMatchObject({
      documentId: null,
      performanceId: null,
      playingClipIds: [],
    });
    expect(history.isDirty()).toBe(false);
    expect(revision()).toBe(revBefore);
    expect(data.saveToString()).toBe(savedBefore);

    // An idle-observed stop (performanceId: null) cannot stop a running performance.
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
    expect(await controller.command({ ...request(verse.id, 'bass'), performanceId: null })).toEqual(
      { ok: true },
    );
    expect(publish).not.toHaveBeenCalled();
    expect(
      await controller.command({
        ...request(verse.id),
        type: 'stop-clip',
        clipId: 'drum',
        performanceId: null,
      }),
    ).toMatchObject({ ok: false });
    expect(controller.readStatus().playingClipIds).toEqual(['drum']);
  });

  it('cancels preparing first launches, queued intersecting launches, and multi-Track scenes as one unit while releasing leases', async () => {
    const {
      controller,
      request,
      verse,
      fill,
      addr,
      data,
      group,
      documentId,
      session,
      revision,
      prepare,
      start,
      publish,
    } = launcher();
    group.newLayerAt(2);
    const leadClip = new GenericScore();
    leadClip.setScoreText('i1 0 .25 660 .02');
    leadClip.setTimeBehavior(TimeBehavior.NONE);
    leadClip.setSubjectiveDuration(TimeDuration.beats(1));
    const leadScene = data.getClips().addScene();
    data.getClips().setCell(leadScene.id, {
      ...addr(2),
      kind: 'clip',
      id: 'lead',
      item: leadClip,
      mode: 'loop',
    });

    // 1. stop-track cancels a first-launch preparation before engine start and releases leases.
    const firstLease = vi.fn();
    let resumeFirstPrep!: () => void;
    prepare.mockImplementationOnce(async (project, selection, compiled, scope) => {
      scope?.retain({
        path: 'first.wav',
        sampleRate: 48000,
        channels: 1,
        frames: 64,
        release: firstLease,
      });
      await new Promise<void>((resolve) => {
        resumeFirstPrep = resolve;
      });
      return prepareProjectClips(project, selection, null, { compiled, scope });
    });
    const firstLaunch = controller.command(request(verse.id));
    await vi.waitFor(() => expect(resumeFirstPrep).toBeTypeOf('function'));
    const provisionalId = controller.readStatus().performanceId!;
    expect(provisionalId).toBeTruthy();

    const staleRevisionStop = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision() + 1,
      type: 'stop-track',
      performanceId: provisionalId,
      ...addr(0),
    });
    expect(firstLease).not.toHaveBeenCalled();
    expect(controller.readStatus().performanceId).toBe(provisionalId);

    const stopFirst = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision(),
      type: 'stop-track',
      performanceId: provisionalId,
      ...addr(0),
    });
    expect(firstLease).toHaveBeenCalledExactlyOnceWith();
    expect(controller.readStatus().performanceId).toBeNull();
    expect(controller.ownsPerformance).toBe(false);
    resumeFirstPrep();
    expect(await firstLaunch).toMatchObject({ ok: false });
    expect(await staleRevisionStop).toEqual({ ok: true });
    expect(await stopFirst).toEqual({ ok: true });
    expect(start).not.toHaveBeenCalled();

    // 2. Start Track 3 ('lead'), then queue an intersecting multi-Track scene ('verse' on Track 1+2)
    //    and a queued launch on Track 1 behind another preparation on Track 3; stop-track Track 1
    //    aborts the intersecting scene as one unit and cancels older Track 1 queued starts while
    //    preserving Track 3 and unrelated accepted work.
    expect(await controller.command(request(leadScene.id, 'lead'))).toEqual({ ok: true });
    const activeId = controller.readStatus().performanceId!;

    const sceneLease = vi.fn();
    let resumeScenePrep!: () => void;
    prepare.mockImplementationOnce(async (project, selection, compiled, scope) => {
      scope?.retain({
        path: 'scene.wav',
        sampleRate: 48000,
        channels: 1,
        frames: 64,
        release: sceneLease,
      });
      await new Promise<void>((resolve) => {
        resumeScenePrep = resolve;
      });
      return prepareProjectClips(project, selection, null, { compiled, scope });
    });

    const queuedScene = controller.command({ ...request(verse.id), performanceId: activeId });
    await vi.waitFor(() => expect(resumeScenePrep).toBeTypeOf('function'));
    const queuedFill = controller.command({ ...request(fill.id, 'fill'), performanceId: activeId });

    // Stale performanceId must not abort or touch anything.
    const staleStop = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision(),
      type: 'stop-track',
      performanceId: 'perf-stale',
      ...addr(0),
    });
    expect(sceneLease).not.toHaveBeenCalled();

    const stopTrack1 = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision(),
      type: 'stop-track',
      performanceId: activeId,
      ...addr(0),
    });
    expect(sceneLease).toHaveBeenCalledExactlyOnceWith();
    resumeScenePrep();

    expect(await queuedScene).toMatchObject({ ok: false });
    expect(await queuedFill).toMatchObject({ ok: false });
    expect(await staleStop).toEqual({ ok: true });
    expect(await stopTrack1).toEqual({ ok: true });
    expect(publish).not.toHaveBeenCalled();
    expect(controller.readStatus().playingClipIds).toEqual(['lead']);

    // 3. Stopping an older queued Track 1 launch behind an unrelated Track 3 preparation keeps Track 3 intact.
    let resumeLeadPrep!: () => void;
    prepare.mockImplementationOnce(async (project, selection, compiled, scope) => {
      await new Promise<void>((resolve) => {
        resumeLeadPrep = resolve;
      });
      return prepareProjectClips(project, selection, null, { compiled, scope });
    });
    const leadRetrigger = controller.command({
      ...request(leadScene.id, 'lead'),
      performanceId: activeId,
    });
    await vi.waitFor(() => expect(resumeLeadPrep).toBeTypeOf('function'));
    const queuedDrum = controller.command({
      ...request(verse.id, 'drum'),
      performanceId: activeId,
    });
    const stopTrack1Behind = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision(),
      type: 'stop-track',
      performanceId: activeId,
      ...addr(0),
    });
    resumeLeadPrep();
    expect(await leadRetrigger).toEqual({ ok: true });
    expect(await queuedDrum).toMatchObject({ ok: false });
    expect(await stopTrack1Behind).toEqual({ ok: true });
    expect(controller.readStatus().playingClipIds).toEqual(['lead']);
  });

  it('settles an already-submitted publication before applying a stop and preserves accepted stops on failed launch', async () => {
    const {
      controller,
      request,
      verse,
      fill,
      addr,
      data,
      documentId,
      session,
      revision,
      sent,
      publish,
      ack,
      prepare,
    } = launcher('1 bar');
    const meter = data.getScore().getTimeContext().getMeterMap();
    meter.add(new MeasureMeterPair(2, new Meter(7, 8)));
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    const activeId = controller.readStatus().performanceId!;
    const [drum, bass] = sent[0]!.clips!;

    // Quantized Track Stop on Track 0 ('drum') while Track 1 ('bass') continues.
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-track',
        performanceId: activeId,
        ...addr(0),
      }),
    ).toEqual({ ok: true });
    const pendingStop = controller.readStatus().pendingStops?.[0];
    expect(pendingStop).toMatchObject({
      ...addr(0),
      clipId: 'drum',
      instanceId: drum!.instanceId.toString(),
      quantizationLabel: '1 bar',
    });

    // A failed new launch on Track 0 preserves both active tracks and the accepted pending stop.
    prepare.mockResolvedValueOnce({ eligible: false, reason: 'Blocked replacement.' });
    expect(
      await controller.command({ ...request(fill.id, 'fill'), performanceId: activeId }),
    ).toEqual({ ok: false, reason: 'Blocked replacement.' });
    expect(controller.readStatus().pendingStops).toEqual([pendingStop]);
    expect(controller.readStatus().playingClipIds).toEqual(['drum', 'bass']);

    // An already-submitted launch publication must settle before a subsequent stop-track runs.
    let resolvePublish!: () => void;
    let submittedCandidate!: RuntimeScoreRevision;
    publish.mockImplementationOnce(async (candidate) => {
      submittedCandidate = candidate;
      await new Promise<void>((resolve) => {
        resolvePublish = resolve;
      });
      sent.push(candidate);
      ack(candidate);
    });
    const launchFill = controller.command({
      ...request(fill.id, 'fill'),
      performanceId: activeId,
    });
    await vi.waitFor(() => expect(resolvePublish).toBeTypeOf('function'));
    const stopAfterSubmit = controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: revision(),
      type: 'stop-track',
      performanceId: activeId,
      ...addr(0),
    });
    data.getClips().launchQuantization = 'None';
    meter.add(new MeasureMeterPair(3, new Meter(5, 4)));
    session.recordMutation({ changed: true });
    // Publication was already submitted so it settles first.
    resolvePublish();
    expect(await launchFill).toEqual({ ok: true });
    expect(await stopAfterSubmit).toEqual({ ok: true });
    const fillClip = submittedCandidate.clips!.find(
      (c) => c.instanceId !== drum!.instanceId && c.instanceId !== bass!.instanceId,
    )!;
    const finalStopClips = sent.at(-1)!.clips!;
    expect(sent.at(-1)!.clipLaunchGrid).toEqual([
      { startBeat: 0, intervalBeats: 4 },
      { startBeat: 4, intervalBeats: 3.5 },
    ]);
    // Both outgoing drum and incoming fill on Track 0 receive the stop revision; Track 1 bass is untouched.
    expect(finalStopClips.find((c) => c.instanceId === drum!.instanceId)?.stopRevision).toBe(
      sent.at(-1)!.revision,
    );
    expect(finalStopClips.find((c) => c.instanceId === fillClip.instanceId)?.stopRevision).toBe(
      sent.at(-1)!.revision,
    );
    expect(
      finalStopClips.find((c) => c.instanceId === bass!.instanceId)?.stopRevision,
    ).toBeUndefined();
    expect(controller.readStatus().pendingStops).toHaveLength(2);
    expect(
      controller.readStatus().pendingStops?.every((stop) => stop.quantizationLabel === '1 bar'),
    ).toBe(true);
  });

  it('preserves independently queued launches admitted under a cancelled provisional handle', async () => {
    const { controller, request, verse, fill, prepare, start } = launcher();
    let resume!: () => void;
    prepare.mockImplementationOnce(async (project, selection, compiled, scope) => {
      await new Promise<void>((resolve) => {
        resume = resolve;
      });
      return prepareProjectClips(project, selection, null, { compiled, scope });
    });
    const drum = controller.command(request(verse.id, 'drum'));
    await vi.waitFor(() => expect(resume).toBeTypeOf('function'));
    const performanceId = controller.readStatus().performanceId!;
    const bass = controller.command({ ...request(verse.id, 'bass'), performanceId });
    const queuedFill = controller.command({ ...request(fill.id, 'fill'), performanceId });
    const cancel = controller.command({
      ...request(verse.id, 'drum'),
      type: 'cancel-launch',
      clipId: 'drum',
      performanceId,
    });
    expect(controller.readStatus().performanceId).toBeNull();
    resume();
    expect(await drum).toMatchObject({ ok: false });
    expect(await bass).toEqual({ ok: true });
    expect(await queuedFill).toEqual({ ok: true });
    expect(await cancel).toEqual({ ok: true });
    expect(start).toHaveBeenCalledTimes(1);
    expect(controller.readStatus().performanceId).not.toBe(performanceId);
    expect(controller.readStatus().playingClipIds).toEqual(['bass', 'fill']);
    expect(await controller.command({ ...request(verse.id, 'drum'), performanceId })).toMatchObject(
      { ok: false },
    );
  });

  it.each(['stop-clip', 'cancel-launch'] as const)(
    '%s only invalidates preparation for its own bin or an unpublished scene containing it',
    async (type) => {
      const { controller, request, verse, fill, prepare } = launcher();
      expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
      const performanceId = controller.readStatus().performanceId!;
      const cancelDrum = () =>
        controller.command({
          ...request(verse.id, 'drum'),
          type,
          clipId: 'drum',
          performanceId,
        });
      const block = () => {
        const entered = createDeferred<AbortSignal | undefined>();
        const resume = createDeferred<void>();
        prepare.mockImplementationOnce(async (project, selection, compiled, scope) => {
          entered.resolve(scope?.signal);
          await resume.promise;
          return prepareProjectClips(project, selection, null, { compiled, scope });
        });
        return { entered: entered.promise, resume: resume.resolve };
      };

      const fillPreparation = block();
      const pendingFill = controller.command({ ...request(fill.id, 'fill'), performanceId });
      const fillSignal = await fillPreparation.entered;
      const lateCancel = cancelDrum();
      expect(fillSignal?.aborted).toBe(false);
      fillPreparation.resume();
      expect(await pendingFill).toEqual({ ok: true });
      expect(await lateCancel).toEqual({ ok: true });
      expect(controller.readStatus().playingClipIds).toEqual(['fill']);

      const scenePreparation = block();
      const pendingScene = controller.command({ ...request(verse.id), performanceId });
      const sceneSignal = await scenePreparation.entered;
      const cancelScene = cancelDrum();
      expect(sceneSignal?.aborted).toBe(true);
      scenePreparation.resume();
      expect(await pendingScene).toMatchObject({ ok: false });
      expect(await cancelScene).toEqual({ ok: true });
      expect(controller.readStatus().playingClipIds).toEqual(['fill']);
    },
  );

  it('publishes quantized Track Stop, Stop All, coalescing, cancel-track-stop, None omission, and silent-clock relaunch', async () => {
    const {
      controller,
      request,
      verse,
      addr,
      data,
      documentId,
      session,
      revision,
      sent,
      start,
      publish,
      report,
    } = launcher('1 bar');
    const meter = data.getScore().getTimeContext().getMeterMap();
    meter.add(new MeasureMeterPair(2, new Meter(7, 8)));

    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    const activeId = controller.readStatus().performanceId!;
    const [drum, bass] = sent[0]!.clips!;

    // Quantized Track Stop on Track 0 with meter-aware 1 bar grid.
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-track',
        performanceId: activeId,
        ...addr(0),
      }),
    ).toEqual({ ok: true });
    const trackStopPub = sent.at(-1)!;
    expect(trackStopPub.clipLaunchGrid).toEqual([
      { startBeat: 0, intervalBeats: 4 },
      { startBeat: 4, intervalBeats: 3.5 },
    ]);
    expect(trackStopPub.clips).toEqual([{ ...drum!, stopRevision: trackStopPub.revision }, bass!]);
    const drumPending = controller.readStatus().pendingStops![0]!;
    expect(drumPending.stopRevision).toBe(trackStopPub.revision.toString());

    // Repeating Track Stop coalesces without a new publication.
    const pubCountBeforeRepeat = publish.mock.calls.length;
    data.getClips().launchQuantization = 'None';
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-track',
        performanceId: activeId,
        ...addr(0),
      }),
    ).toEqual({ ok: true });
    expect(publish).toHaveBeenCalledTimes(pubCountBeforeRepeat);

    // Changing grid and invoking Stop All supersedes the earlier individual Track Stop onto the new common boundary.
    data.getClips().launchQuantization = '1/4';
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-all',
        performanceId: activeId,
      }),
    ).toEqual({ ok: true });
    const stopAllPub = sent.at(-1)!;
    expect(stopAllPub.clipLaunchGrid).toEqual([{ startBeat: 0, intervalBeats: 1 }]);
    expect(stopAllPub.clips).toEqual([
      { ...drum!, stopRevision: stopAllPub.revision },
      { ...bass!, stopRevision: stopAllPub.revision },
    ]);
    expect(controller.readStatus().pendingStops).toHaveLength(2);

    // Repeating Stop All with unchanged covered targets coalesces and keeps tokens/boundary.
    const pubCountAfterStopAll = publish.mock.calls.length;
    data.getClips().launchQuantization = 'None';
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-all',
        performanceId: activeId,
      }),
    ).toEqual({ ok: true });
    expect(publish).toHaveBeenCalledTimes(pubCountAfterStopAll);

    // Expired cancel-track-stop (using superseded trackStopPub.revision) is a harmless no-op.
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'cancel-track-stop',
        performanceId: activeId,
        ...addr(0),
        instanceId: drum!.instanceId.toString(),
        stopRevision: trackStopPub.revision.toString(),
      }),
    ).toEqual({ ok: true });
    expect(publish).toHaveBeenCalledTimes(pubCountAfterStopAll);

    // Matching cancel-track-stop clears stopRevision ONLY on Track 0 and leaves Track 1 stopping.
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'cancel-track-stop',
        performanceId: activeId,
        ...addr(0),
        instanceId: drum!.instanceId.toString(),
        stopRevision: stopAllPub.revision.toString(),
      }),
    ).toEqual({ ok: true });
    const cancelPub = sent.at(-1)!;
    expect(cancelPub.clipLaunchGrid).toBeUndefined();
    expect(
      cancelPub.clips!.find((c) => c.instanceId === drum!.instanceId)?.stopRevision,
    ).toBeUndefined();
    expect(cancelPub.clips!.find((c) => c.instanceId === bass!.instanceId)?.stopRevision).toBe(
      stopAllPub.revision,
    );
    expect(controller.readStatus().pendingStops).toEqual([
      expect.objectContaining({
        ...addr(1),
        clipId: 'bass',
        stopRevision: stopAllPub.revision.toString(),
      }),
    ]);

    // When all clips release into silence, the established owner and clock stay alive.
    report({ appliedRevision: cancelPub.revision, frame: 48000n, activeInstanceIds: [] });
    expect(controller.ownsPerformance).toBe(true);
    expect(controller.readStatus()).toMatchObject({
      documentId,
      performanceId: activeId,
      clockRunning: true,
      playingClipIds: [],
    });
    expect(controller.readStatus().pendingStops).toBeUndefined();

    // Relaunching after silent bars uses publish with the running clock grid (not host.start).
    data.getClips().launchQuantization = '1/4';
    expect(await controller.command(request(verse.id))).toEqual({ ok: true });
    expect(start).toHaveBeenCalledTimes(1);
    expect(sent.at(-1)!.clipLaunchGrid).toEqual([{ startBeat: 0, intervalBeats: 1 }]);

    // None quantization omits targeted instances immediately without clipLaunchGrid.
    data.getClips().launchQuantization = 'None';
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-track',
        performanceId: activeId,
        ...addr(0),
      }),
    ).toEqual({ ok: true });
    expect(sent.at(-1)!.clipLaunchGrid).toBeUndefined();
    expect(sent.at(-1)!.clips).toHaveLength(1);
    expect(controller.readStatus().playingClipIds).toEqual(['bass']);

    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: revision(),
        type: 'stop-all',
        performanceId: activeId,
      }),
    ).toEqual({ ok: true });
    expect(sent.at(-1)!.clips).toEqual([]);
    expect(controller.readStatus()).toMatchObject({
      performanceId: activeId,
      clockRunning: true,
      playingClipIds: [],
    });

    // Ordinary Transport Stop resets the owner so the next launch uses host.start immediately.
    controller.reset();
    expect(controller.readStatus().performanceId).toBeNull();
    data.getClips().launchQuantization = '1 bar';
    expect(await controller.command(request(verse.id, 'drum'))).toEqual({ ok: true });
    expect(start).toHaveBeenCalledTimes(2);
    expect(sent.at(-1)!.clipLaunchGrid).toBeUndefined();
  });
});

describe('Clips pre-launch eligibility reads', () => {
  it('scopes file/header probes to target cells, coalesces duplicate files, and causes zero execution or history side effects', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-clips-elig-'));
    try {
      const {
        data,
        group,
        session,
        history,
        revision,
        prepare,
        start,
        publish,
        stop,
        notify,
        addr,
      } = launcher();
      const sharedPath = join(directory, 'shared.wav');
      const otherPath = join(directory, 'other-scene.wav');
      await writeFile(sharedPath, buildWavBytes(1, 44100, 16, 44100));
      await writeFile(otherPath, buildWavBytes(2, 48000, 16, 48000));
      const snap = session.replace(data, join(directory, 'project.blue'));
      history.markClean();

      const clipA = new AudioClip();
      clipA.setAudioFile('shared.wav');
      clipA.setAudioDuration(1);
      clipA.setSubjectiveDuration(TimeDuration.beats(1));
      const clipB = new AudioClip();
      clipB.setAudioFile('./shared.wav');
      clipB.setAudioDuration(1);
      clipB.setSubjectiveDuration(TimeDuration.beats(1));
      const clipOther = new AudioClip();
      clipOther.setAudioFile('other-scene.wav');
      clipOther.setAudioDuration(1);
      clipOther.setSubjectiveDuration(TimeDuration.beats(1));

      const clips = data.getClips();
      const sceneA = clips.addScene();
      const sceneB = clips.addScene();
      group.newLayerAt(2);
      clips.setCell(sceneA.id, { ...addr(0), kind: 'clip', id: 'a', item: clipA, mode: 'loop' });
      clips.setCell(sceneA.id, { ...addr(1), kind: 'clip', id: 'b', item: clipB, mode: 'loop' });
      clips.setCell(sceneA.id, { ...addr(2), kind: 'stop' });
      clips.setCell(sceneB.id, {
        ...addr(0),
        kind: 'clip',
        id: 'other',
        item: clipOther,
        mode: 'loop',
      });

      const inspectAudio = vi.fn((filePath: string, verifySamples: boolean) =>
        readAudioFileMetadataHeader(filePath, verifySamples),
      );
      const controller = new ClipPlaybackController(
        {
          read: () => session.read(),
          prepare,
          start,
          publish,
          stop,
          notify,
        },
        { inspectAudio },
      );

      const savedBefore = data.saveToString();
      const revBefore = revision();
      const commitSpy = vi.spyOn(history, 'commit');

      const sceneResult = await controller.assessEligibility({
        documentId: snap.documentId!,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: sceneA.id,
      });

      expect(sceneResult).toMatchObject({
        documentId: snap.documentId,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: sceneA.id,
        status: 'passed',
        reasons: [],
      });
      expect(sceneResult.mediaAnchor).toBeTruthy();
      expect(sceneResult.deferredChecks.length).toBeGreaterThan(0);
      // Both 'shared.wav' and './shared.wav' coalesce to 1 probe; 'other-scene.wav' is untouched.
      expect(inspectAudio).toHaveBeenCalledTimes(1);
      expect(inspectAudio).toHaveBeenCalledWith(sharedPath, false);
      expect(prepare).not.toHaveBeenCalled();
      expect(start).not.toHaveBeenCalled();
      expect(publish).not.toHaveBeenCalled();
      expect(stop).not.toHaveBeenCalled();
      expect(notify).not.toHaveBeenCalled();
      expect(commitSpy).not.toHaveBeenCalled();
      expect(history.isDirty()).toBe(false);
      expect(revision()).toBe(revBefore);
      expect(data.saveToString()).toBe(savedBefore);

      // Single-bin selection ignores sibling bins in the same scene.
      inspectAudio.mockClear();
      const binResult = await controller.assessEligibility({
        documentId: snap.documentId!,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: sceneA.id,
        clipId: 'b',
      });
      expect(binResult.status).toBe('passed');
      expect(binResult.clipId).toBe('b');
      expect(inspectAudio).toHaveBeenCalledTimes(1);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it('matches launch checks for streaming and bounded/prepared readers of an extensible PCM WAV', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-clips-extensible-'));
    try {
      const { data, group, session, prepare, start, publish, stop, notify, addr } = launcher();
      const sourcePath = join(directory, 'extensible.wav');
      await writeFile(sourcePath, buildExtensibleWavBytes(2, 48000, 24, 48000));
      const prepareFile = vi.fn(async () => ({
        path: sourcePath,
        frames: 48000,
        sampleRate: 48000,
        channels: 2 as const,
        release: vi.fn(),
      }));

      const snap = session.replace(data, join(directory, 'project.blue'));
      const clips = data.getClips();
      const scene = clips.addScene();
      group.newLayerAt(2);
      const paths = ['extensible.wav', './extensible.wav', sourcePath];
      for (const [index, id] of ['stream', 'bounded', 'prepared'].entries()) {
        const item = new AudioClip();
        item.setAudioFile(paths[index]!);
        item.setAudioDuration(1);
        item.setSubjectiveDuration(TimeDuration.beats(1));
        if (id === 'bounded') {
          item.editTiming(data.getScore().getTimeContext(), {
            kind: 'excerpt',
            startSeconds: 0,
            endSeconds: 0.5,
          });
        }
        if (id === 'prepared') item.setReverse(true);
        clips.setCell(scene.id, { ...addr(index), kind: 'clip', id, item, mode: 'loop' });
      }

      const inspectAudio = vi.fn(readAudioFileMetadataHeader);
      const controller = new ClipPlaybackController(
        { read: () => session.read(), prepare, start, publish, stop, notify },
        { inspectAudio },
      );
      const request = {
        documentId: snap.documentId!,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: scene.id,
      };
      for (const [clipId, verifySamples] of [
        ['stream', false],
        ['bounded', true],
        ['prepared', true],
      ] as const) {
        inspectAudio.mockClear();
        const assessment = await controller.assessEligibility({ ...request, clipId });
        const launch = await prepareProjectClips(data, [{ sceneId: scene.id, clipId }], directory, {
          scope: { signal: new AbortController().signal, retain: () => {} },
          preparation: { prepare: prepareFile },
        });
        expect(assessment.status).toBe('passed');
        expect(launch).toMatchObject({ eligible: true });
        expect(inspectAudio).toHaveBeenCalledOnce();
        const [inspectedPath, verifiedSamples] = inspectAudio.mock.calls[0]!;
        expect(normalize(inspectedPath)).toBe(sourcePath);
        expect(verifiedSamples).toBe(verifySamples);
      }

      expect(prepareFile).toHaveBeenCalledOnce();
      expect(prepareFile).toHaveBeenCalledWith(
        expect.objectContaining({ sourceFrames: 48000, channels: 2, reverse: true }),
        expect.any(AbortSignal),
      );
      inspectAudio.mockClear();
      expect(await controller.assessEligibility(request)).toMatchObject({ status: 'passed' });
      expect(inspectAudio).toHaveBeenCalledExactlyOnceWith(sourcePath, true);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it('distinguishes missing vs unreadable media without leaking host paths and enforces blocker precedence', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-clips-media-diag-'));
    try {
      const { data, group, session, prepare, start, publish, stop, notify, addr } = launcher();
      const corruptPath = join(directory, 'corrupt.wav');
      await writeFile(corruptPath, Buffer.from('not-a-valid-wav-header'));
      const snap = session.replace(data, join(directory, 'project.blue'));

      const missingClip = new AudioClip();
      missingClip.setAudioFile(join(directory, 'missing.wav'));
      missingClip.setAudioDuration(1);
      missingClip.setSubjectiveDuration(TimeDuration.beats(1));
      const corruptClip = new AudioClip();
      corruptClip.setAudioFile(corruptPath);
      corruptClip.setAudioDuration(1);
      corruptClip.setSubjectiveDuration(TimeDuration.beats(1));

      group.newLayerAt(2);
      const jsInst = new JavaScriptInstrument();
      data.getArrangement().addInstrument(jsInst, '2');
      const scriptedScore = new GenericScore();
      scriptedScore.setScoreText('i2 0 .25 440 .02');
      scriptedScore.setTimeBehavior(TimeBehavior.NONE);
      scriptedScore.setSubjectiveDuration(TimeDuration.beats(1));
      const clips = data.getClips();
      const mixed = clips.addScene();
      clips.setCell(mixed.id, {
        ...addr(0),
        kind: 'clip',
        id: 'missing-bin',
        item: missingClip,
        mode: 'loop',
      });
      clips.setCell(mixed.id, {
        ...addr(1),
        kind: 'clip',
        id: 'corrupt-bin',
        item: corruptClip,
        mode: 'loop',
      });
      clips.setCell(mixed.id, {
        ...addr(2),
        kind: 'clip',
        id: 'scripted-bin',
        item: scriptedScore,
        mode: 'loop',
      });

      const controller = new ClipPlaybackController({
        read: () => session.read(),
        prepare,
        start,
        publish,
        stop,
        notify,
      });

      const result = await controller.assessEligibility({
        documentId: snap.documentId!,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: mixed.id,
      });

      expect(result.status).toBe('blocked');
      expect(result.reasons.find((r) => r.clipId === 'missing-bin')).toMatchObject({
        code: 'missing-audio-file',
        status: 'blocked',
        remedy: expect.any(String),
      });
      expect(result.reasons.find((r) => r.clipId === 'corrupt-bin')).toMatchObject({
        code: 'unreadable-audio-file',
        status: 'blocked',
        remedy: expect.any(String),
      });
      expect(result.reasons.find((r) => r.clipId === 'scripted-bin')).toMatchObject({
        status: 'outstanding',
      });
      for (const reason of result.reasons) {
        expect(reason.message).not.toContain(directory);
        expect(reason.remedy ?? '').not.toContain(directory);
      }
      expect(result.mediaAnchor).not.toContain(directory);
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it('tracks bin-relative media anchors across Save As and refreshes after relink', async () => {
    const rootDir = await mkdtemp(join(tmpdir(), 'blue-clips-anchor-'));
    const dirA = join(rootDir, 'proj-a');
    const dirB = join(rootDir, 'proj-b');
    try {
      const { mkdir } = await import('node:fs/promises');
      await mkdir(dirA, { recursive: true });
      await mkdir(dirB, { recursive: true });
      await writeFile(join(dirA, 'drums.wav'), buildWavBytes(1, 44100, 16, 44100));

      const { data, session, prepare, start, publish, stop, notify, addr } = launcher();
      const snapA = session.replace(data, join(dirA, 'song.blue'));

      const audio = new AudioClip();
      audio.setAudioFile('drums.wav');
      audio.setAudioDuration(1);
      audio.setSubjectiveDuration(TimeDuration.beats(1));
      const scene = data.getClips().addScene();
      data
        .getClips()
        .setCell(scene.id, { ...addr(0), kind: 'clip', id: 'drums', item: audio, mode: 'loop' });

      const enteredHeader = createDeferred<void>();
      const resumeHeader = createDeferred<void>();
      const inspectAudio = vi.fn(readAudioFileMetadataHeader);
      const controller = new ClipPlaybackController(
        { read: () => session.read(), prepare, start, publish, stop, notify },
        { inspectAudio },
      );
      const request = {
        documentId: snapA.documentId!,
        sessionId: snapA.sessionId,
        revision: snapA.revision,
        sceneId: scene.id,
        clipId: 'drums',
      };
      const beforeSaveAs = await controller.assessEligibility(request);
      expect(beforeSaveAs.status).toBe('passed');
      expect(beforeSaveAs.mediaAnchor).toBeTruthy();

      inspectAudio.mockImplementationOnce(async (filePath, verifySamples) => {
        enteredHeader.resolve();
        await resumeHeader.promise;
        return readAudioFileMetadataHeader(filePath, verifySamples);
      });
      const obsoleteRead = controller.assessEligibility(request);
      await enteredHeader.promise;
      // Save As changes the request identity, while relative bins still resolve from dirA.
      const afterSaveAsSnap = session.publishPath(join(dirB, 'song.blue'));
      expect(afterSaveAsSnap.revision).toBe(request.revision);
      resumeHeader.resolve();
      expect(await obsoleteRead).toMatchObject({
        status: 'blocked',
        reasons: [expect.objectContaining({ code: 'stale-project-state' })],
        mediaAnchor: beforeSaveAs.mediaAnchor,
      });
      const afterSaveAs = await controller.assessEligibility({
        documentId: afterSaveAsSnap.documentId!,
        sessionId: afterSaveAsSnap.sessionId,
        revision: afterSaveAsSnap.revision,
        sceneId: scene.id,
        clipId: 'drums',
      });
      expect(afterSaveAs.mediaAnchor).not.toBe(beforeSaveAs.mediaAnchor);
      expect(afterSaveAs.status).toBe('passed');

      // Reopening from dirB without dirA media blocks until relinked.
      const reopenedSnap = session.replace(data, join(dirB, 'song.blue'));
      const missingInB = await controller.assessEligibility({
        documentId: reopenedSnap.documentId!,
        sessionId: reopenedSnap.sessionId,
        revision: reopenedSnap.revision,
        sceneId: scene.id,
        clipId: 'drums',
      });
      expect(missingInB.status).toBe('blocked');
      expect(missingInB.reasons[0]?.code).toBe('missing-audio-file');

      audio.setAudioFile(join(dirA, 'drums.wav'));
      const relinkedSnap = session.recordMutation({ changed: true });
      const afterRelink = await controller.assessEligibility({
        documentId: relinkedSnap.documentId!,
        sessionId: relinkedSnap.sessionId,
        revision: relinkedSnap.revision,
        sceneId: scene.id,
        clipId: 'drums',
      });
      expect(afterRelink.status).toBe('passed');
    } finally {
      await rm(rootDir, { recursive: true, force: true });
    }
  });

  it('cancels between file header checks and preserves unrelated sounding Tracks when scene launch admission fails', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-clips-cancel-elig-'));
    try {
      const wavA = join(directory, 'a.wav');
      const wavB = join(directory, 'b.wav');
      await writeFile(wavA, buildWavBytes(1, 44100, 16, 44100));
      await writeFile(wavB, buildWavBytes(1, 44100, 16, 44100));

      const { data, group, session, prepare, start, publish, stop, notify, addr, verse, request } =
        launcher();
      group.newLayerAt(2);
      const snap = session.replace(data, join(directory, 'project.blue'));

      const clipA = new AudioClip();
      clipA.setAudioFile('a.wav');
      clipA.setAudioDuration(1);
      clipA.setSubjectiveDuration(TimeDuration.beats(1));
      const clipB = new AudioClip();
      clipB.setAudioFile('b.wav');
      clipB.setAudioDuration(1);
      clipB.setSubjectiveDuration(TimeDuration.beats(1));
      const missingClip = new AudioClip();
      missingClip.setAudioFile('missing-scene-member.wav');
      missingClip.setAudioDuration(1);
      missingClip.setSubjectiveDuration(TimeDuration.beats(1));

      const clips = data.getClips();
      const twoFilesScene = clips.addScene();
      clips.setCell(twoFilesScene.id, {
        ...addr(0),
        kind: 'clip',
        id: 'bin-a',
        item: clipA,
        mode: 'loop',
      });
      clips.setCell(twoFilesScene.id, {
        ...addr(1),
        kind: 'clip',
        id: 'bin-b',
        item: clipB,
        mode: 'loop',
      });

      const mixedInvalidScene = clips.addScene();
      const playableDrum = new GenericScore();
      playableDrum.setScoreText('i1 0 .25 440 .02');
      playableDrum.setTimeBehavior(TimeBehavior.NONE);
      playableDrum.setSubjectiveDuration(TimeDuration.beats(1));
      clips.setCell(mixedInvalidScene.id, {
        ...addr(0),
        kind: 'clip',
        id: 'playable-drum',
        item: playableDrum,
        mode: 'loop',
      });
      clips.setCell(mixedInvalidScene.id, {
        ...addr(1),
        kind: 'clip',
        id: 'missing-bass',
        item: missingClip,
        mode: 'loop',
      });

      const leadScore = new GenericScore();
      leadScore.setScoreText('i1 0 .25 660 .02');
      leadScore.setTimeBehavior(TimeBehavior.NONE);
      leadScore.setSubjectiveDuration(TimeDuration.beats(1));
      const leadScene = clips.addScene();
      clips.setCell(leadScene.id, {
        ...addr(2),
        kind: 'clip',
        id: 'lead',
        item: leadScore,
        mode: 'loop',
      });

      const abortController = new AbortController();
      const inspectAudio = vi.fn(async (filePath: string, verifySamples: boolean) => {
        const meta = await readAudioFileMetadataHeader(filePath, verifySamples);
        abortController.abort();
        return meta;
      });
      const controller = new ClipPlaybackController(
        {
          read: () => session.read(),
          prepare,
          start,
          publish,
          stop,
          notify,
        },
        { inspectAudio },
      );

      const cancelled = await controller.assessEligibility(
        {
          documentId: snap.documentId!,
          sessionId: snap.sessionId,
          revision: snap.revision,
          sceneId: twoFilesScene.id,
        },
        abortController.signal,
      );
      expect(inspectAudio).toHaveBeenCalledTimes(1);
      expect(cancelled.status).toBe('outstanding');
      expect(cancelled.reasons[0]?.code).toBe('eligibility-cancelled');

      // Launch Track 2 ('lead'), verify mixed scene assessment blocks, and prove final launch
      // admission remains atomic and leaves Track 2 playing untouched.
      expect(
        await controller.command({
          documentId: snap.documentId!,
          sessionId: snap.sessionId,
          revision: snap.revision,
          sceneId: leadScene.id,
          type: 'launch-clip',
          clipId: 'lead',
        }),
      ).toEqual({ ok: true });
      expect(controller.readStatus().playingClipIds).toEqual(['lead']);

      const mixedAssessment = await controller.assessEligibility({
        documentId: snap.documentId!,
        sessionId: snap.sessionId,
        revision: snap.revision,
        sceneId: mixedInvalidScene.id,
      });
      expect(mixedAssessment.status).toBe('blocked');
      expect(mixedAssessment.reasons.some((r) => r.clipId === 'missing-bass')).toBe(true);

      expect(
        await controller.command({
          documentId: snap.documentId!,
          sessionId: snap.sessionId,
          revision: snap.revision,
          sceneId: mixedInvalidScene.id,
          type: 'launch-scene',
        }),
      ).toMatchObject({ ok: false });
      expect(controller.readStatus().playingClipIds).toEqual(['lead']);
      expect(publish).not.toHaveBeenCalled();
      expect(request(verse.id)).toBeDefined();
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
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

it('tracks verified audioSource across mid-loop edit, commit->undo->redo at wrap, and multiple pending replacements while keeping leases until teardown (T022)', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'blue-clip-t022-'));
  const mediaDir = join(dir, 'media');
  await import('node:fs/promises').then((fs) => fs.mkdir(mediaDir, { recursive: true }));
  const wavPath = join(mediaDir, 'loop.wav');
  await writeFile(wavPath, buildWavBytes(1, 48000, 16, 96000));

  const fixture = clipsHistory();
  const { data, group, session } = fixture;
  data.getProjectProperties().sampleRate = '48000';
  data.getProjectProperties().mediaFolder = 'media';

  const instrument = new GenericInstrument();
  instrument.setText('aout diskin2 p4, p5, p6, p7\nouts aout, aout');
  data.getArrangement().addInstrument(instrument, '1');
  const clips = data.getClips();
  clips.launchQuantization = 'None';
  const scene = clips.addScene();
  const track = { groupId: group.getUniqueId(), trackId: group[0]!.getUniqueId() };
  const context = data.getScore().getTimeContext();
  const audioClip = new AudioClip();
  audioClip.setName('Loop');
  audioClip.setAudioFile('media/loop.wav');
  audioClip.setAudioDuration(2);
  audioClip.editTiming(context, {
    kind: 'fitBpm',
    bpm: 120,
    startSeconds: 0.25,
    endSeconds: 0.75,
  });
  clips.setCell(scene.id, { ...track, kind: 'clip', id: 'audio-1', item: audioClip, mode: 'loop' });
  const snap = session.replace(data, join(dir, 'project.blue'));
  const documentId = snap.documentId!;
  fixture.history.markClean();
  const cellSnap = createProjectEditorSnapshot(data, snap.filePath).clips!.scenes[0]!.cells.find(
    (c) => c.kind === 'clip' && c.clipId === 'audio-1',
  );
  if (cellSnap?.kind !== 'clip') throw new Error('Missing audio cell snapshot');

  const audioAccess = new AudioFileAccess(() => session.read());
  const expectedMeta = await audioAccess.metadata('media/loop.wav', 'clip');
  expect(expectedMeta?.mediaIdentity).toMatch(/^[a-f0-9]{64}$/);

  const leaseReleases: Array<ReturnType<typeof vi.fn>> = [];
  const preparation = {
    prepare: vi.fn(async (req: { sourceInSeconds: number; sourceOutSeconds: number }) => {
      const idx = leaseReleases.length + 1;
      const release = vi.fn();
      leaseReleases.push(release);
      return {
        path: join(dir, `prepared-${idx}.wav`),
        sampleRate: 48000,
        channels: 1 as const,
        frames: Math.round((req.sourceOutSeconds - req.sourceInSeconds) * 48000) + idx * 100,
        release,
      };
    }),
  };

  const sent: RuntimeScoreRevision[] = [];
  type Host = ConstructorParameters<typeof ClipPlaybackController>[0];
  let observe!: Parameters<Host['start']>[4];
  let closeReaders!: Parameters<Host['start']>[5];
  let currentAudibleRevision = 1n;
  let frame = 1000n;

  const emitObservation = (
    revision: bigint,
    rows: Array<{
      instanceId: bigint;
      state: 'queued' | 'active';
      audibleRevision: bigint;
      phaseFrames: bigint;
      cycleFrames: bigint;
      stopRevision: bigint;
      stopFrame: bigint;
    }>,
  ) => {
    observe({
      capability: 'feedback-v1',
      sampleRate: 48000,
      observedAtMs: Number(frame),
      appliedRevision: revision,
      frame: frame++,
      activeInstanceIds: rows.filter((r) => r.state === 'active').map((r) => r.instanceId),
      queuedInstanceIds: rows.filter((r) => r.state === 'queued').map((r) => r.instanceId),
      rows,
    });
  };

  const controller = new ClipPlaybackController({
    read: () => session.read(),
    prepare: (project, selection, compiled, scope) =>
      prepareProjectClips(project, selection, dir, {
        sfDir: mediaDir,
        compiled,
        preparation,
        scope,
      }),
    start: async (_prep, candidate, _doc, _fence, listener, afterReadersClosed) => {
      observe = listener;
      closeReaders = afterReadersClosed;
      sent.push(candidate);
      emitObservation(candidate.revision, [
        {
          instanceId: candidate.clips![0]!.instanceId,
          state: 'active',
          audibleRevision: candidate.revision,
          phaseFrames: 1200n,
          cycleFrames: 24000n,
          stopRevision: 0n,
          stopFrame: 0n,
        },
      ]);
    },
    publish: async (candidate) => {
      sent.push(candidate);
      emitObservation(candidate.revision, [
        {
          instanceId: candidate.clips![0]!.instanceId,
          state: 'active',
          audibleRevision: currentAudibleRevision,
          phaseFrames: 6000n,
          cycleFrames: 24000n,
          stopRevision: 0n,
          stopFrame: 0n,
        },
      ]);
    },
    stop: async () => {},
    notify: () => {},
  });

  try {
    expect(
      await controller.command({
        documentId,
        sessionId: session.read().sessionId,
        revision: session.read().revision,
        type: 'launch-clip',
        sceneId: scene.id,
        clipId: 'audio-1',
      }),
    ).toEqual({ ok: true });

    const initialStatus = controller.readStatus();
    expect(isClipPlaybackStatus(initialStatus)).toBe(true);
    expect(initialStatus.timing).toMatchObject({ mode: 'precise', sampleRate: 48000 });
    expect(initialStatus.sceneFeedback).toEqual({
      mode: 'single',
      contributingSceneIds: [scene.id],
    });
    expect(initialStatus.instances).toHaveLength(1);
    expect(initialStatus.instances![0]).toMatchObject({
      state: 'active',
      audibleRevision: '1',
      phaseFrames: 1200,
      cycleFrames: 24000,
      audioSource: {
        mediaIdentity: expectedMeta!.mediaIdentity,
        readerMode: 'prepared-excerpt',
        excerptStartSeconds: 0.25,
        excerptEndSeconds: 0.75,
        preparedOutputFrames: 24100,
      },
    });
    const instanceId = BigInt(initialStatus.instances![0]!.instanceId);

    // Mid-loop edit (rev 2): before loop wraps, audibleRevision stays 1n so UI continues showing [0.25, 0.75].
    expect(
      await fixture.history.commit(
        fixture.context.nextCommitRequest(documentId, session.read().revision, 'Trim excerpt', [
          {
            score: {
              type: 'editAudioClipTiming',
              target: cellSnap.editorTarget,
              edit: { kind: 'excerpt', startSeconds: 0.5, endSeconds: 1.0 },
            },
          },
        ]),
      ),
    ).toMatchObject({ status: 'committed' });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(sent).toHaveLength(2));
    expect(controller.readStatus().instances![0]!.audioSource).toMatchObject({
      excerptStartSeconds: 0.25,
      excerptEndSeconds: 0.75,
      preparedOutputFrames: 24100,
    });

    // Undo (rev 3) then Redo (rev 4) before wrap: audibleRevision STILL 1n.
    expect(
      await fixture.history.undo(
        fixture.context.nextUndoRequest(documentId, session.read().revision),
      ),
    ).toMatchObject({ status: 'committed' });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(sent).toHaveLength(3));
    expect(
      await fixture.history.redo(
        fixture.context.nextRedoRequest(documentId, session.read().revision),
      ),
    ).toMatchObject({ status: 'committed' });
    controller.onProjectEdit(['clips']);
    await vi.waitFor(() => expect(sent).toHaveLength(4));

    const preWrap = controller.readStatus();
    expect(preWrap.instances![0]).toMatchObject({
      audibleRevision: '1',
      audioSource: {
        excerptStartSeconds: 0.25,
        excerptEndSeconds: 0.75,
        preparedOutputFrames: 24100,
      },
    });

    // Now the loop wraps cleanly to audibleRevision = 4n (the Redo target).
    currentAudibleRevision = 4n;
    emitObservation(4n, [
      {
        instanceId,
        state: 'active',
        audibleRevision: 4n,
        phaseFrames: 0n,
        cycleFrames: 24000n,
        stopRevision: 0n,
        stopFrame: 0n,
      },
    ]);
    const postWrap = controller.readStatus();
    expect(isClipPlaybackStatus(postWrap)).toBe(true);
    expect(postWrap.instances![0]).toMatchObject({
      audibleRevision: '4',
      phaseFrames: 0,
      cycleFrames: 24000,
      audioSource: {
        mediaIdentity: expectedMeta!.mediaIdentity,
        excerptStartSeconds: 0.5,
        excerptEndSeconds: 1.0,
        preparedOutputFrames: 24400,
      },
    });

    // Only the active display mapping (1:4) remains retained, whereas ALL 4 PreparedAudioLeases stay open until teardown.
    const perf = (
      controller as unknown as {
        performance: { displayMappings: Map<string, unknown>; preparedAudio: Map<string, unknown> };
      }
    ).performance;
    expect([...perf.displayMappings.keys()]).toEqual([`${instanceId}:4`]);
    expect(perf.preparedAudio.size).toBe(4);
    for (const release of leaseReleases) expect(release).not.toHaveBeenCalled();

    controller.reset();
    for (const release of leaseReleases) expect(release).not.toHaveBeenCalled();
    closeReaders();
    for (const release of leaseReleases) expect(release).toHaveBeenCalledExactlyOnceWith();
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

it('projects same-bin retrigger, pending stopFrame, mixed/single/silent scene contributors including empty loops, and v5 non-fabricated fallback (T022)', async () => {
  const fixture = clipsHistory();
  const { data, group, documentId, session } = fixture;
  const instrument = new GenericInstrument();
  instrument.setText('aout oscili p5, p4\nouts aout, aout');
  data.getArrangement().addInstrument(instrument, '1');
  const clips = data.getClips();
  clips.launchQuantization = '1 bar';
  const sceneA = clips.addScene();
  const sceneB = clips.addScene();
  const track0 = { groupId: group.getUniqueId(), trackId: group[0]!.getUniqueId() };
  const track1 = { groupId: group.getUniqueId(), trackId: group[1]!.getUniqueId() };

  const addLoop = (sceneId: string, addr: typeof track0, id: string, empty = false) => {
    const item = new GenericScore();
    item.setScoreText(empty ? '' : 'i1 0 .25 440 .02');
    item.setTimeBehavior(TimeBehavior.NONE);
    item.setSubjectiveDuration(TimeDuration.beats(1));
    clips.setCell(sceneId, { ...addr, kind: 'clip', id, item, mode: 'loop' });
  };
  addLoop(sceneA.id, track0, 'clip-a0');
  addLoop(sceneB.id, track0, 'clip-b0');
  addLoop(sceneB.id, track1, 'clip-b1-empty', true);
  // Make empty loop cell eligible during scene launch by setting allowEmptyCycle only if needed or launch a valid one then empty;
  // here give track1 a valid loop first or include non-empty score on sceneB track1 so initial launch passes, or test empty loop cleanly:
  const emptyItem = new PianoRoll();
  emptyItem.setSubjectiveDuration(TimeDuration.beats(1));
  clips.setCell(sceneB.id, {
    ...track1,
    kind: 'clip',
    id: 'clip-b1-rest',
    item: emptyItem,
    mode: 'loop',
  });

  type Host = ConstructorParameters<typeof ClipPlaybackController>[0];
  let observe!: Parameters<Host['start']>[4];
  let frame = 100n;
  let mode: 'v6' | 'v5' = 'v6';

  const controller = new ClipPlaybackController({
    read: () => session.read(),
    prepare: (project, selection, compiled) =>
      prepareProjectClips(
        project,
        selection.map((entry) => ({ ...entry, allowEmptyCycle: true })),
        null,
        { compiled },
      ),
    start: async (_prep, candidate, _doc, _fence, listener) => {
      observe = listener;
      const inst = candidate.clips![0]!.instanceId;
      observe({
        capability: 'feedback-v1',
        sampleRate: 48000,
        observedAtMs: 10,
        appliedRevision: candidate.revision,
        frame: frame++,
        activeInstanceIds: [inst],
        queuedInstanceIds: [],
        rows: [
          {
            instanceId: inst,
            state: 'active',
            audibleRevision: candidate.revision,
            phaseFrames: 0n,
            cycleFrames: 48000n,
            stopRevision: 0n,
            stopFrame: 0n,
          },
        ],
      });
    },
    publish: async (candidate) => {
      const clipsList = candidate.clips!;
      if (mode === 'v5') {
        observe({
          capability: 'v5-fallback',
          sampleRate: 48000,
          observedAtMs: 50,
          appliedRevision: candidate.revision,
          frame: frame++,
          activeInstanceIds: clipsList.map((c) => c.instanceId),
          queuedInstanceIds: [],
        });
        return;
      }
      // Keep older instance active with stopFrame while newer instance is queued.
      const rows = clipsList.map((c) => {
        const isQueued =
          c.stopRevision === undefined &&
          c.instanceId > 1n &&
          clipsList.some(
            (other) => other.trackKey === c.trackKey && other.instanceId < c.instanceId,
          );
        return isQueued
          ? {
              instanceId: c.instanceId,
              state: 'queued' as const,
              audibleRevision: 0n,
              phaseFrames: 0n,
              cycleFrames: 0n,
              stopRevision: 0n,
              stopFrame: 0n,
            }
          : {
              instanceId: c.instanceId,
              state: 'active' as const,
              audibleRevision: 1n,
              phaseFrames: 100n,
              cycleFrames: 48000n,
              stopRevision: c.stopRevision ?? 0n,
              stopFrame: c.stopRevision ? 48000n : 0n,
            };
      });
      observe({
        capability: 'feedback-v1',
        sampleRate: 48000,
        observedAtMs: 25,
        appliedRevision: candidate.revision,
        frame: frame++,
        activeInstanceIds: rows.filter((r) => r.state === 'active').map((r) => r.instanceId),
        queuedInstanceIds: rows.filter((r) => r.state === 'queued').map((r) => r.instanceId),
        rows,
      });
    },
    stop: async () => {},
    notify: () => {},
  });

  // 1) Launch sceneA track0 -> single scene contributor.
  expect(
    await controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: session.read().revision,
      type: 'launch-clip',
      sceneId: sceneA.id,
      clipId: 'clip-a0',
    }),
  ).toEqual({ ok: true });
  expect(controller.readStatus().sceneFeedback).toEqual({
    mode: 'single',
    contributingSceneIds: [sceneA.id],
  });

  // 2) Same-bin quantized retrigger of clip-a0: active instance (1) + queued instance (2) coexist; sceneFeedback remains 'single'.
  expect(
    await controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: session.read().revision,
      type: 'launch-clip',
      sceneId: sceneA.id,
      clipId: 'clip-a0',
    }),
  ).toEqual({ ok: true });
  const retriggerStatus = controller.readStatus();
  expect(isClipPlaybackStatus(retriggerStatus)).toBe(true);
  expect(retriggerStatus.instances?.map((i) => i.state)).toEqual(['active', 'queued']);
  expect(retriggerStatus.sceneFeedback).toEqual({
    mode: 'single',
    contributingSceneIds: [sceneA.id],
  });

  // 3) Launch sceneB clip-b1-rest (active empty loop on track 1) while sceneA clip-a0 is active -> 'mixed' from active sources only.
  expect(
    await controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: session.read().revision,
      type: 'launch-clip',
      sceneId: sceneB.id,
      clipId: 'clip-b1-rest',
    }),
  ).toEqual({ ok: true });
  expect(controller.readStatus().sceneFeedback).toEqual({
    mode: 'mixed',
    contributingSceneIds: [sceneA.id, sceneB.id],
  });

  // 4) Quantized track stop sets pendingStops.stopFrame from confirmed feedback row.stopFrame (48000).
  const perfId = controller.readStatus().performanceId!;
  expect(
    await controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: session.read().revision,
      type: 'stop-track',
      performanceId: perfId,
      groupId: track0.groupId,
      trackId: track0.trackId,
    }),
  ).toEqual({ ok: true });
  expect(controller.readStatus().pendingStops?.[0]?.stopFrame).toBe(48000);

  // 5) Silent clock -> 'silent', empty contributingSceneIds.
  observe({
    capability: 'feedback-v1',
    sampleRate: 48000,
    observedAtMs: 40,
    appliedRevision: 4n,
    frame: frame++,
    activeInstanceIds: [],
    queuedInstanceIds: [],
    rows: [],
  });
  expect(controller.readStatus().sceneFeedback).toEqual({
    mode: 'silent',
    contributingSceneIds: [],
  });

  // 6) Older v5 fallback observation omits fabricated phase/cycle/audioSource while reporting timing.mode === 'v5-fallback'.
  mode = 'v5';
  expect(
    await controller.command({
      documentId,
      sessionId: session.read().sessionId,
      revision: session.read().revision,
      type: 'launch-clip',
      sceneId: sceneA.id,
      clipId: 'clip-a0',
    }),
  ).toEqual({ ok: true });
  const v5Status = controller.readStatus();
  expect(isClipPlaybackStatus(v5Status)).toBe(true);
  expect(v5Status.timing?.mode).toBe('v5-fallback');
  expect(v5Status.instances![0]).not.toHaveProperty('phaseFrames');
  expect(v5Status.instances![0]).not.toHaveProperty('audibleRevision');
  expect(v5Status.instances![0]).not.toHaveProperty('audioSource');

  // 7) Stale and missing-sampleRate observations project 'stale' and 'unavailable' distinctly.
  observe({
    capability: 'feedback-v1',
    sampleRate: 48000,
    observedAtMs: 60,
    appliedRevision: 5n,
    frame: frame++,
    activeInstanceIds: [5n],
    queuedInstanceIds: [],
    stale: true,
    unavailableReason: 'Missed two polls.',
  });
  expect(controller.readStatus().timing).toMatchObject({
    mode: 'stale',
    reason: 'Missed two polls.',
  });

  observe({
    capability: 'feedback-v1',
    sampleRate: 0,
    observedAtMs: 70,
    appliedRevision: 5n,
    frame: frame++,
    activeInstanceIds: [5n],
    queuedInstanceIds: [],
  });
  expect(controller.readStatus().timing?.mode).toBe('unavailable');
});

it('matches AudioFileAccess mediaIdentity across sfDir and mediaFolder in all four AudioClip reader modes (T022)', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'blue-clip-identity-'));
  const mediaDir = join(dir, 'media');
  const sfDir = join(dir, 'sfdir');
  await import('node:fs/promises').then(async (fs) => {
    await fs.mkdir(mediaDir, { recursive: true });
    await fs.mkdir(sfDir, { recursive: true });
  });
  await writeFile(join(mediaDir, 'local.wav'), buildWavBytes(1, 48000, 16, 96000));
  await writeFile(join(sfDir, 'shared.wav'), buildWavBytes(2, 44100, 16, 88200));

  const fixture = clipsHistory();
  const { data, group, session } = fixture;
  data.getProjectProperties().sampleRate = '48000';
  data.getProjectProperties().mediaFolder = 'media';
  group.newLayerAt(2);
  group.newLayerAt(3);
  const instrument = new GenericInstrument();
  instrument.setText('aout diskin2 p4, p5, p6, p7\nouts aout, aout');
  data.getArrangement().addInstrument(instrument, '1');
  const scene = data.getClips().addScene();
  const context = data.getScore().getTimeContext();
  const makeAudio = (
    id: string,
    file: string,
    trackIndex: number,
    durationSec: number,
    setup: (clip: AudioClip) => void,
  ) => {
    const clip = new AudioClip();
    clip.setName(id);
    clip.setAudioFile(file);
    clip.setAudioDuration(durationSec);
    clip.setSubjectiveDuration(TimeDuration.beats(durationSec));
    setup(clip);
    data.getClips().setCell(scene.id, {
      groupId: group.getUniqueId(),
      trackId: group[trackIndex]!.getUniqueId(),
      kind: 'clip',
      id,
      item: clip,
      mode: 'loop',
    });
  };
  makeAudio('direct-legacy', 'media/local.wav', 0, 2, () => {});
  makeAudio('direct-excerpt', 'media/local.wav', 1, 2, (c) => {
    c.editTiming(context, { kind: 'excerpt', startSeconds: 0.1, endSeconds: 0.6 });
  });
  makeAudio('prepared-legacy', 'shared.wav', 2, 2, (c) => {
    c.setReverse(true);
  });
  makeAudio('prepared-excerpt', 'shared.wav', 3, 2, (c) => {
    c.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 0.2, endSeconds: 0.8 });
  });
  session.replace(data, join(dir, 'project.blue'));

  const audioAccess = new AudioFileAccess(() => session.read());
  const localMeta = await audioAccess.metadata('media/local.wav', 'clip');

  const leases: Array<{ release: ReturnType<typeof vi.fn> }> = [];
  const prepared = await prepareProjectClips(
    data,
    [
      { sceneId: scene.id, clipId: 'direct-legacy' },
      { sceneId: scene.id, clipId: 'direct-excerpt' },
      { sceneId: scene.id, clipId: 'prepared-legacy' },
      { sceneId: scene.id, clipId: 'prepared-excerpt' },
    ],
    dir,
    {
      sfDir,
      preparation: {
        prepare: async () => {
          const lease = {
            path: join(dir, `prep-${leases.length}.wav`),
            sampleRate: 48000,
            channels: 2 as const,
            frames: 48000,
            release: vi.fn(),
          };
          leases.push(lease);
          return lease;
        },
      },
      scope: { signal: new AbortController().signal, retain: () => {} },
    },
  );
  try {
    expect(prepared.eligible).toBe(true);
    const sources = (
      prepared as {
        audioSourcesByClipId?: ReadonlyMap<
          string,
          { mediaIdentity: string; readerMode: string; preparedOutputFrames?: number }
        >;
      }
    ).audioSourcesByClipId!;
    expect(sources.get('direct-legacy')).toMatchObject({
      mediaIdentity: localMeta!.mediaIdentity,
      readerMode: 'direct-legacy',
    });
    expect(sources.get('direct-excerpt')).toMatchObject({
      mediaIdentity: localMeta!.mediaIdentity,
      readerMode: 'direct-excerpt',
      excerptStartSeconds: 0.1,
      excerptEndSeconds: 0.6,
    });
    expect(sources.get('prepared-legacy')).toMatchObject({
      readerMode: 'prepared-legacy',
      preparedOutputFrames: 48000,
    });
    expect(sources.get('prepared-legacy')!.mediaIdentity).toMatch(/^[a-f0-9]{64}$/);
    expect(sources.get('prepared-excerpt')).toMatchObject({
      readerMode: 'prepared-excerpt',
      excerptStartSeconds: 0.2,
      excerptEndSeconds: 0.8,
      preparedOutputFrames: 48000,
    });
    expect(sources.get('prepared-excerpt')!.mediaIdentity).toBe(
      sources.get('prepared-legacy')!.mediaIdentity,
    );
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
