import type { JavaRuntimeClientContract } from '../java-runtime';
import { posix, win32 } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { Arrangement } from '../arrangement';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { GenericInstrument } from '../instruments/generic-instrument';
import { Instrument } from '../instruments/instrument';
import { JavaScriptInstrument } from '../instruments/javascript-instrument';
import { PythonInstrument } from '../instruments/python-instrument';
import { AudioClip } from '../score/audio/audio-clip';
import { Channel } from '../mixer/channel';
import { AddProcessor } from '../note-processors/add-processor';
import { MultiplyProcessor } from '../note-processors/multiply-processor';
import { RandomAddProcessor } from '../note-processors/random-add-processor';
import { prepareSharedScore } from '../score/runtime-score';
import {
  MAX_RUNTIME_SCORE_EVENTS,
  MAX_RUNTIME_SCORE_PFIELDS,
  MAX_RUNTIME_SCORE_TOTAL_PFIELDS,
} from '../score/runtime-score-provenance';
import { Track } from '../score/track/track';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { JavaScriptObject } from '../sound-objects/javascript-object';
import { ClojureObject } from '../sound-objects/clojure-object';
import { Machine } from '../sound-objects/machine';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import { PatternObject } from '../sound-objects/pattern-object';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PythonObject } from '../sound-objects/python-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TempoPoint } from '../time/tempo-point';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { copyClipItem } from './clip-copy';
import {
  assessClipPlaybackEligibility,
  getClipPlaybackProfile,
  prepareClipPlayback,
  prepareClipPlaybackAsync,
  type ClipPlaybackSelection,
} from './clip-playback';
import { clipFixture, clipStartupFromScore } from './clips-test-fixtures';

function fixture() {
  const { data, group, other, roll, audio, definition, instance } = clipFixture();
  const track = group[0]!;
  const instrument = new GenericInstrument();
  instrument.setText('aTone oscili p5, p4\nblueMixerOut aTone, aTone');
  track.setInstrument(instrument);

  const scene = data.getClips().addScene();
  const audioScene = data.getClips().addScene();
  const rollSelection = { sceneId: scene.id, clipId: 'roll' };
  const audioSelection = { sceneId: audioScene.id, clipId: 'audio' };
  const instanceSelection = { sceneId: scene.id, clipId: 'instance' };
  definition.setScoreText('i1 0 1 440 .25');
  roll.getNotes()[0]!.initFields(roll.getFieldDefinitions());
  roll.getNotes()[0]!.start = 0.25;
  roll.getNotes()[0]!.duration = 0.5;
  roll.setTimeBehavior(TimeBehavior.NONE);
  data.getClips().setCell(scene.id, {
    kind: 'clip',
    id: rollSelection.clipId,
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'loop',
    item: copyClipItem(data, roll),
  });
  data.getClips().setCell(audioScene.id, {
    kind: 'clip',
    id: audioSelection.clipId,
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'oneShot',
    item: copyClipItem(data, audio),
  });
  data.getClips().setCell(scene.id, {
    kind: 'clip',
    id: instanceSelection.clipId,
    groupId: other.getUniqueId(),
    trackId: other[0]!.getUniqueId(),
    mode: 'oneShot',
    item: copyClipItem(data, instance),
  });
  return {
    data,
    group,
    track,
    instrument,
    scene,
    rollSelection,
    audioSelection,
    instanceSelection,
  };
}

const playbackPath = '/Media/Töm "$1".wav';
const manifest = {
  observations: new Map([
    [
      'samples/pulse.wav',
      { filePath: playbackPath, status: 'verified', channels: 2, duration: 8 } as const,
    ],
  ]),
  playbackPaths: new Map([['samples/pulse.wav', playbackPath]]),
};

function prepared(data: ReturnType<typeof fixture>['data'], clips: ClipPlaybackSelection[]) {
  const result = prepareClipPlayback(data, clips, { layoutManifest: manifest });
  if (!result.eligible) throw new Error(result.reason);
  return result;
}

describe('portable Clips playback', () => {
  it('qualifies scripted Machines without execution and prepares only an opted-in private cycle', async () => {
    const { data, group, track, scene } = fixture();
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('JAVASCRIPT');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(2));
    machine.setCode('score = "i<MACHINE_ID> 0 1 " + clipPitch;');
    const setup = new JavaScriptObject();
    setup.setOnLoadProcessable(true);
    setup.setJavaScriptCode('globalThis.clipPitch = (globalThis.clipPitch ?? 439) + 1;');
    track.push(setup);
    machine
      .getBlueSynthBuilder()
      .setInstrumentText('aTone oscili 0.03, p4\nblueMixerOut aTone, aTone');
    const selection = { sceneId: scene.id, clipId: 'machine' };
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: selection.clipId,
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: copyClipItem(data, machine),
    });
    const generation = vi.spyOn(Machine.prototype, 'generateForCSDAsync');
    try {
      expect(assessClipPlaybackEligibility(data, selection).status).toBe('outstanding');
      expect(generation).not.toHaveBeenCalled();
      const denied = await prepareClipPlaybackAsync(data, [selection]);
      expect(denied).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('private Machine'),
      });
      const admitted = await prepareClipPlaybackAsync(data, [selection], {
        privateMachines: true,
        liveOrchestra: {},
      });
      if (!admitted.eligible) throw new Error(admitted.reason);
      const warm = await prepareClipPlaybackAsync(
        data,
        [selection],
        {
          privateMachines: true,
          liveOrchestra: {},
        },
        undefined,
        undefined,
        admitted,
      );
      if (!warm.eligible) throw new Error(warm.reason);
      const cycle = admitted.clips[0]!;
      expect(warm.clips).toEqual(admitted.clips);
      expect(cycle.events[0]?.pfields[3]).toBe(440);
      expect(cycle.privateMachinePlan?.definitions[0]?.dependencySignature).toBe(
        admitted.startupDependencySignature,
      );
      expect(cycle.events[0]).not.toHaveProperty('trackTarget');
      expect(cycle).toMatchObject({
        clipId: selection.clipId,
        loop: true,
        durationBeats: 2,
        events: [{ target: { kind: 'self' }, startBeat: 0, endBeat: 1 }],
        privateMachinePlan: {
          occurrences: [{ originBeat: 0, spanBeats: 2, trackId: track.getUniqueId() }],
        },
      });
    } finally {
      generation.mockRestore();
    }
  });

  it.each(['PYTHON', 'CLOJURE'] as const)(
    'lazily acquires the %s runtime for a selected Clip on an installed orchestra',
    async (language) => {
      const { data, group, track, scene, audioSelection, rollSelection } = fixture();
      const machine = new Machine();
      machine.setOutputMode('SCORE');
      machine.setScoreMode('SCRIPT');
      machine.setLanguageType(language);
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setCode('authorized fixture source');
      machine.setSubjectiveDuration(TimeDuration.beats(2));
      const selection = { sceneId: audioSelection.sceneId, clipId: 'java-machine' };
      data.getClips().setCell(selection.sceneId, {
        kind: 'clip',
        id: selection.clipId,
        groupId: group.getUniqueId(),
        trackId: track.getUniqueId(),
        mode: 'loop',
        item: copyClipItem(data, machine),
      });
      const setup = language === 'PYTHON' ? new PythonObject() : new ClojureObject();
      if (setup instanceof PythonObject) setup.setPythonCode('project definitions');
      else setup.setClojureCode('project definitions');
      setup.setOnLoadProcessable(true);
      track.push(setup);
      const onLoad = vi.fn().mockResolvedValue({ ok: true });
      const evaluate = vi.fn().mockResolvedValue({ ok: true, result: { scoreText: 'i1 0 1 440' } });
      const client = {
        [language === 'PYTHON' ? 'evaluateJythonObjectBuilder' : 'evaluateClojureScoreObject']:
          evaluate,
        [language === 'PYTHON' ? 'evaluateJythonScoreObject' : 'evaluateClojure']: onLoad,
      } as unknown as JavaRuntimeClientContract;
      const ensureJavaRuntime = vi.fn().mockResolvedValue(client);
      const startup = await prepareClipPlaybackAsync(data, [rollSelection], { ensureJavaRuntime });
      if (!startup.eligible) throw new Error(startup.reason);
      expect(ensureJavaRuntime).not.toHaveBeenCalled();
      const prepared = await prepareClipPlaybackAsync(
        data,
        [selection],
        { ensureJavaRuntime },
        undefined,
        undefined,
        startup,
      );
      if (!prepared.eligible) throw new Error(prepared.reason);
      expect(prepared.clips[0]?.events[0]).toMatchObject({ startBeat: 0, endBeat: 1 });
      expect(ensureJavaRuntime).toHaveBeenCalledTimes(1);
      expect(evaluate).toHaveBeenCalledTimes(1);
      expect(onLoad).toHaveBeenCalledOnce();
      expect(onLoad).toHaveBeenCalledWith(expect.objectContaining({ code: 'project definitions' }));
      expect(onLoad.mock.invocationCallOrder[0]).toBeLessThan(
        evaluate.mock.invocationCallOrder[0]!,
      );
      const missing = await prepareClipPlaybackAsync(data, [selection]);
      expect(missing).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('requires a Java runtime session'),
      });
      expect(evaluate).toHaveBeenCalledTimes(1);
      expect(scene.id).not.toBe(selection.sceneId);
    },
  );

  it('abandons Clip preparation when Java becomes ready after its request was cancelled', async () => {
    const { data, group, track, audioSelection } = fixture();
    const machine = new Machine();
    machine.setOutputMode('SCORE');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('PYTHON');
    machine.setCode('unreachable');
    const selection = { sceneId: audioSelection.sceneId, clipId: 'cancelled-machine' };
    data.getClips().setCell(selection.sceneId, {
      kind: 'clip',
      id: selection.clipId,
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'oneShot',
      item: copyClipItem(data, machine),
    });
    let current = true;
    const evaluateJythonObjectBuilder = vi.fn();
    const ensureJavaRuntime = vi.fn(async () => {
      current = false;
      return { evaluateJythonObjectBuilder } as unknown as JavaRuntimeClientContract;
    });
    await expect(
      prepareClipPlaybackAsync(data, [selection], {
        ensureJavaRuntime,
        isCurrent: () => current,
      }),
    ).resolves.toMatchObject({ eligible: false, reason: expect.stringContaining('cancelled') });
    expect(ensureJavaRuntime).toHaveBeenCalledOnce();
    expect(evaluateJythonObjectBuilder).not.toHaveBeenCalled();
  });

  it('keeps cached audio readers after reserved Orchestra and Track instruments', async () => {
    const { data, audioSelection } = fixture();
    const liveOrchestra = { coldSources: true, coldTrackSources: true } as const;
    const score = prepareSharedScore(data, { liveOrchestra, layoutManifest: manifest });
    if (!score.eligible) throw new Error(score.reason);
    const dormant = score.startup.liveOrchestra?.definitions.filter((d) => d.dormant) ?? [];
    expect(dormant.length).toBeGreaterThan(0);
    const launch = await prepareClipPlaybackAsync(
      data,
      [audioSelection],
      { sharedOrchestra: true, liveOrchestra, layoutManifest: manifest },
      undefined,
      undefined,
      clipStartupFromScore(score),
    );
    if (!launch.eligible) throw new Error(launch.reason);
    const reader = launch.clips[0]!;
    expect(reader.audioReader).toBe(true);
    const target = reader.events[0]!.pfields[0]!;
    expect(score.instrumentNumbers.has(target)).toBe(true);
    expect(dormant.map((d) => d.publicId)).not.toContain(target);
  });

  it.each(['events', 'p-fields'] as const)(
    'counts the AudioClip reader toward the scene-wide %s limit',
    (limit) => {
      const { data, group, other, audio, definition } = clipFixture();
      const instrument = new GenericInstrument();
      instrument.setText('out 0');
      data.getArrangement().addInstrument(instrument, '1');
      definition.setSubjectiveDuration(TimeDuration.beats(1));
      definition.setTimeBehavior(TimeBehavior.NONE);
      const scene = data.getClips().addScene();
      const sound = new Instance();
      sound.setSoundObject(definition);
      sound.setSubjectiveDuration(TimeDuration.beats(1));
      sound.setTimeBehavior(TimeBehavior.NONE);
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'score',
        groupId: group.getUniqueId(),
        trackId: group[0]!.getUniqueId(),
        mode: 'oneShot',
        item: sound,
      });
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'reader',
        groupId: other.getUniqueId(),
        trackId: other[0]!.getUniqueId(),
        mode: 'oneShot',
        item: audio,
      });
      const baseRow = 'i1 0 1';
      // The non-ASCII filename contributes its UTF-8 byte count to the reader.
      const readerFields = 14 + new TextEncoder().encode(playbackPath).length;
      const fullRows = Math.floor(
        (MAX_RUNTIME_SCORE_TOTAL_PFIELDS - readerFields) / MAX_RUNTIME_SCORE_PFIELDS,
      );
      const lastRow =
        MAX_RUNTIME_SCORE_TOTAL_PFIELDS - readerFields - fullRows * MAX_RUNTIME_SCORE_PFIELDS;
      const scoreText = (extra: number) =>
        limit === 'events'
          ? `${baseRow}\n`.repeat(MAX_RUNTIME_SCORE_EVENTS - 1 + extra)
          : `${baseRow}${' 1'.repeat(lastRow - 3 + extra)}\n` +
            `${baseRow}${' 1'.repeat(MAX_RUNTIME_SCORE_PFIELDS - 3)}\n`.repeat(fullRows);
      definition.setScoreText(scoreText(0));
      const sceneTarget = { sceneId: scene.id };
      const options = { layoutManifest: manifest };
      expect(assessClipPlaybackEligibility(data, sceneTarget, options)).toMatchObject({
        status: 'passed',
        reasons: [],
      });
      definition.setScoreText(scoreText(1));
      expect(assessClipPlaybackEligibility(data, sceneTarget, options)).toMatchObject({
        status: 'blocked',
        reasons: [expect.objectContaining({ code: 'scene-event-limit-exceeded' })],
      });
    },
  );

  it('reports the prepared AudioClip table limit before launch', () => {
    const { data, track, audioSelection } = fixture();
    const audioCell = data.getClips().getCell(audioSelection.sceneId, 'g1', track.getUniqueId());
    if (audioCell?.kind !== 'clip' || !(audioCell.item instanceof AudioClip))
      throw new Error('Expected an AudioClip.');
    audioCell.item.setReverse(true);
    const frameCount = 2 ** 24;
    const sampleRate = 44100;
    const layoutManifest = {
      observations: new Map([
        [
          'samples/pulse.wav',
          {
            filePath: 'samples/pulse.wav',
            status: 'verified' as const,
            channels: 2 as const,
            sampleRate,
            frameCount,
            duration: frameCount / sampleRate,
          },
        ],
      ]),
    };
    expect(assessClipPlaybackEligibility(data, audioSelection, { layoutManifest })).toMatchObject({
      status: 'blocked',
      reasons: [expect.objectContaining({ code: 'audio-preparation-bounds' })],
    });
  });
  it('compiles the authored PianoRoll through its Track processors at local zero without Score playback', () => {
    const { data, track, rollSelection } = fixture();
    const add = new AddProcessor();
    add.setPfield('4');
    add.setVal('7');
    track.getNoteProcessorChain().addProcessor(add);
    const unreachable = new PythonObject();
    track.push(unreachable);
    data.getGlobalOrcSco().setGlobalSco('t 0 60');
    data.setRenderStartTime(12);
    data.setRenderEndTime(24);
    const before = data.saveAsXML().toString();

    const { clips, startup, tempo } = prepared(data, [rollSelection]);
    expect(tempo).toEqual([{ beat: 0, bpm: 60, linear: false }]);
    expect(clips).toMatchObject([
      {
        clipId: 'roll',
        durationBeats: 4,
        loop: true,
        events: [{ startBeat: 0.25, endBeat: 0.75 }],
      },
    ]);
    expect(clips[0]!.events[0]!.pfields).toEqual([1, 0.25, 0.5, expect.closeTo(268.625565, 5), 1]);
    expect(startup.csdText).toContain(';@blue-score-host-v1\n;@blue-score-clips-v2');
    expect(startup.csdText).not.toMatch(/^i\d/m);
    expect(data.saveAsXML().toString()).toBe(before);
  });

  it('keeps one startup and routing when selected clips and verified media change', () => {
    const { data, track, rollSelection, audioSelection, instanceSelection, instrument } = fixture();
    data.getArrangement().addInstrument(instrument, '1');
    const channel = new Channel();
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);
    const map = data.getScore().getTimeContext().getTempoMap();
    const beforeTempoChange = prepared(data, []).startupDependencySignature;
    map.setTempo(120);
    map.setEnabled(true);

    const empty = prepared(data, []);
    const audio = prepared(data, [audioSelection]);
    const music = prepared(data, [rollSelection, instanceSelection]);
    expect(audio.startupDependencySignature).toBe(empty.startupDependencySignature);
    expect(empty.startupDependencySignature).not.toBe(beforeTempoChange);
    expect(music.startup.csdText).toBe(audio.startup.csdText);
    expect(audio.startup.csdText).not.toContain(playbackPath);
    expect(audio.startup.csdText).toContain('iByte pindex iField');
    expect(audio.startup.csdText).toContain('ioffset = max(p6, p7 - p3)');
    expect(audio.clips[0]).toMatchObject({ durationBeats: 4, loop: false, audioReader: true });
    expect(music.clips[0]!.audioReader).toBeUndefined();
    const reader = audio.clips[0]!.events[0]!;
    expect(reader).toMatchObject({ startBeat: 0, endBeat: 4 });
    expect(reader.pfields.slice(4, 12)).toEqual([0.125, 0, 2, 0, 0.125, 0, 0.25, 0]);
    expect(reader.pfields[3]).toBe(reader.pfields.slice(12, -2).length);
    expect(new TextDecoder().decode(new Uint8Array(reader.pfields.slice(12, -2)))).toBe(
      playbackPath,
    );
    expect(reader.pfields.slice(-2)).toEqual([0, 1]);
    expect(music.clips[1]!.events[0]!.pfields).toEqual([1, 0, 2, 440, 0.25]);
  });

  it('reports the missing instrument number while preserving the fractional p1 diagnostic', () => {
    const { data, scene, track, rollSelection } = fixture();
    track.setInstrument(null);
    const item = new GenericScore();
    item.setScoreText('i3.125 0 1 440 .25');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: rollSelection.clipId,
      groupId: 'g1',
      trackId: track.getUniqueId(),
      mode: 'oneShot',
      item,
    });
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      missingInstrument: 3,
      reason: expect.stringContaining('currently 3.125'),
    });
  });

  it('rejects missing media, unavailable instruments, nonlocal notes and changing tempo with recoverable diagnostics', () => {
    const { data, track, scene, rollSelection, audioSelection, instanceSelection } = fixture();
    expect(prepareClipPlayback(data, [audioSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('relink'),
    });
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('choose an enabled Arrangement instrument for p1'),
    });
    const cell = data.getClips().getCell(scene.id, 'g1', track.getUniqueId());
    if (cell?.kind !== 'clip' || !(cell.item instanceof PianoRoll))
      throw new Error('Expected a PianoRoll.');
    cell.item.getNotes()[0]!.start = 5;
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('end within the clip'),
    });
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.addTempoPoint(new TempoPoint(TimePosition.beats(4), 100));
    tempo.setEnabled(true);
    expect(prepareClipPlayback(data, [rollSelection])).toEqual({
      eligible: false,
      reason: 'Use a constant project tempo for Clips playback.',
    });
  });

  it('rejects empty cycles and oversized internal repeats before playback', () => {
    const { data, scene, track, rollSelection } = fixture();
    const cell = data.getClips().getCell(scene.id, 'g1', track.getUniqueId());
    if (cell?.kind !== 'clip' || !(cell.item instanceof PianoRoll))
      throw new Error('Expected a PianoRoll.');
    cell.item.setTimeBehavior(TimeBehavior.REPEAT);
    cell.item.setRepeatPoint(TimeDuration.beats(1 / 1024));
    cell.item.setSubjectiveDuration(TimeDuration.beats(100));
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('capacity'),
    });
    cell.item.removeNote(0);
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('Add at least one playable event'),
    });
    const silent = prepared(data, [{ ...rollSelection, allowEmptyCycle: true }]);
    expect(silent.clips[0]).toMatchObject({ loop: true, events: [] });
  });

  it('uses the same BlueSynthBuilder control, UDO and instrument dependencies as Blue Live', async () => {
    const { data, track, rollSelection } = fixture();
    const synth = new BlueSynthBuilder();
    const cutoff = new BSBKnob();
    cutoff.objectName = 'CUTOFF';
    cutoff.maximum = 16000;
    cutoff.value = 1400;
    synth.getGraphicInterface().getRootGroup().addChild(cutoff);
    synth.setInstrumentText(
      'asig = vco2(p5, p4)\nasig = zdf2pole(asig, <CUTOFF>, 0.5)\nblueMixerOut(Shape(asig), asig)',
    );
    synth.setGlobalOrc('giSynth init 2');
    synth.setGlobalSco('f 31 0 128 10 1');
    synth.setAlwaysOnInstrumentText('chnset 1, "synth-always-on"');
    track.setInstrument(synth);
    data.getTableSet().setTables('f 32 0 128 10 1');
    data.getGlobalOrcSco().setGlobalOrc('giProject init 1');
    const effect = new GenericInstrument();
    effect.setText('chnset 1, "room-active"');
    data.getArrangement().addInstrument(effect, 'Room');
    data.getGlobalOrcSco().setGlobalSco('f 33 0 128 10 1\ni "Room" 0 -1');
    const udo = new OpcodeDefinition();
    udo.setName('Shape');
    udo.setInTypes('a');
    udo.setOutTypes('a');
    udo.setCode('ain xin\nxout tanh(ain)');
    data.getOpcodeList().addOpcode(udo);
    const before = data.saveToString();
    const live = await data.toBlueLiveCSDAsync();
    const { startup, clips } = prepared(data, [rollSelection]);
    const parameter = startup.parameters?.find((p) => p.getName() === 'CUTOFF');
    const binding = parameter?.getCompilationVarName();
    expect(binding).toBeTruthy();
    expect(parameter?.getValue(0)).toBe(1400);
    for (const csd of [startup.csdText, live.csdText]) {
      for (const dependency of [
        'zdf2pole(asig, ' + binding + ', 0.5)',
        'xout tanh(ain)',
        'giProject init 1',
        'giSynth init 2',
        'f 32 0 128 10 1',
        'f 33 0 128 10 1',
        'i "Room" 0 -1',
        'chnset 1, "synth-always-on"',
      ]) {
        expect(csd).toContain(dependency);
      }
      expect(csd).not.toContain('<CUTOFF>');
    }
    expect(startup.csdText).toContain('f 31 0 128 10 1');
    const target = clips[0]!.events[0]!.pfields[0];
    expect(startup.csdText).toContain(`instr ${target}\t;untitled\nblueClipVoice p1`);
    expect(data.saveToString()).toBe(before);
  });

  it('keeps a raw numeric target distinct from a generated Track or file-reader number', () => {
    const { data, instanceSelection, audioSelection, instrument } = fixture();
    prepared(data, [audioSelection]);
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('enabled Arrangement instrument'),
    });
    data.getArrangement().addInstrument(instrument, '1');
    data.getArrangement().getArrangement()[0]!.enabled = false;
    expect(prepareClipPlayback(data, [instanceSelection])).toMatchObject({ eligible: false });
  });

  it('launches a Track and arrangement voice with a band-limited oscillator, note-duration envelope and mixer call', () => {
    const { data, track, instrument, rollSelection, instanceSelection } = fixture();
    const channel = new Channel();
    channel.setAssociation(track.getUniqueId());
    data.getMixer().getChannels().push(channel);
    instrument.setText(
      [
        '; lead voice',
        'aLead = vco2(p5, p4)',
        '',
        'aLead *= linen:a(.8, .005, p3, .04) ; fade at the note boundary',
        'blueMixerOut(aLead, aLead)',
      ].join('\n'),
    );
    track.setInstrument(instrument);
    data.getArrangement().addInstrument(instrument.deepCopy(), '1');
    const before = data.saveToString();
    const { clips, startup } = prepared(data, [rollSelection, instanceSelection]);
    expect(clips[0]!.events[0]!.pfields).toEqual([2, 0.25, 0.5, expect.any(Number), 1]);
    expect(clips[1]!.events[0]!.pfields[0]).toBe(1);
    expect(startup.csdText).toContain('aLead = vco2(p5, p4)');
    expect(startup.csdText).toContain('aLead *= linen:a(.8, .005, p3, .04)');
    expect(startup.csdText).toMatch(/ga_bluemix_\d+_0\s*\+=\s*aLead/i);
    expect(data.saveToString()).toBe(before);
  });

  it('leaves optional p-fields, named helpers and instrument diagnostics to Csound', () => {
    const { data, track, instrument, rollSelection } = fixture();
    const body = [
      'pset 0, 0, 0, 440, 0.25, 1200',
      'schedule "Helper", 0, p3',
      ';@blue-score-end',
      'asig = moogladder(oscili:a(p5, p4), p6, .4)',
      'outs asig, asig',
    ].join('\n');
    instrument.setText(body);
    track.setInstrument(instrument);
    const helper = new GenericInstrument();
    helper.setText('chnset 1, "helper-ran"');
    data.getArrangement().addInstrument(helper, 'Helper');
    const { startup, clips } = prepared(data, [rollSelection]);
    expect(startup.csdText).toContain(body);
    expect(startup.csdText).toContain('instr Helper');
    expect(clips[0]!.events[0]!.pfields).toHaveLength(5);
    instrument.setText('asig = undefinedOpcode(<UNBOUND>)');
    track.setInstrument(instrument);
    expect(prepared(data, [rollSelection]).startup.csdText).toContain('undefinedOpcode(<UNBOUND>)');
  });

  it('initializes controls at beat zero even when they have timeline automation', () => {
    const { data, rollSelection } = fixture();
    const gain = data.getMixer().getMaster().getLevelParameter();
    gain.setPoints([
      { time: 0, value: -6 },
      { time: 2, value: -3 },
    ]);
    gain.setAutomationEnabled(true);
    const { startup } = prepared(data, [rollSelection]);
    const level = startup.parameters?.find(
      (p) => p.getName() === gain.getName() && p.getValue(0) === -6,
    );
    expect(level?.getCompilationVarName()).toBeTruthy();
  });
});

it('dispatches a detached synced derivative from output zero and keeps compilation stable', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  const context = data.getScore().getTimeContext();
  cell.item.editTiming(context, { kind: 'fitBpm', bpm: 120, startSeconds: 2, endSeconds: 4 });
  data.getGlobalOrcSco().setGlobalSco('t 0 120');
  const original = data.saveToString();
  const prepare = (file: string) =>
    prepareClipPlayback(data, [audioSelection], {
      layoutManifest: manifest,
      preparedAudioByClipId: new Map([[audioSelection.clipId, file]]),
    });
  expect(prepareClipPlayback(data, [audioSelection], { layoutManifest: manifest })).toMatchObject({
    eligible: false,
    reason: expect.stringContaining('Prepare the original recording'),
  });
  const first = prepare('/private/one.wav');
  const second = prepare('/private/two.wav');
  if (!first.eligible || !second.eligible) throw new Error('Clip preparation was rejected');
  expect(first.startupDependencySignature).toBe(second.startupDependencySignature);
  expect(first.startup.csdText).toBe(second.startup.csdText);
  const fields = first.clips[0]!.events[0]!.pfields;
  expect(fields.slice(4, 12)).toEqual([0, 0, 2, 0, 0.125, 0, 0.25, 0]);
  expect(new TextDecoder().decode(Uint8Array.from(fields.slice(12, -2)))).toBe('/private/one.wav');
  expect(fields.slice(-2)).toEqual([0, 1]);
  expect(data.saveToString()).toBe(original);
});

it('streams legacy playback controls and applies them once when the same clip needs a derivative', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  cell.item.setGainDb(-3);
  cell.item.setInvertPolarity(true);
  cell.item.setChannelMode('right');
  cell.item.setFileStartTime(0.5);
  cell.item.setLooping(data.getScore().getTimeContext(), true);
  data.getGlobalOrcSco().setGlobalSco('t 0 120');
  const streamed = prepared(data, [audioSelection]);
  const streamedFields = streamed.clips[0]!.events[0]!.pfields;
  expect(streamedFields[4]).toBe(0.5);
  expect(streamedFields[11]).toBe(1);
  expect(streamedFields.slice(-2)).toEqual([3, expect.closeTo(-(10 ** (-3 / 20)), 10)]);

  cell.item.setReverse(true);
  expect(prepareClipPlayback(data, [audioSelection], { layoutManifest: manifest })).toMatchObject({
    eligible: false,
    reason: expect.stringContaining('Prepare the original recording'),
  });
  const ok = prepareClipPlayback(data, [audioSelection], {
    layoutManifest: manifest,
    preparedAudioByClipId: new Map([[audioSelection.clipId, '/private/processed.wav']]),
  });
  expect(ok.eligible).toBe(true);
  if (!ok.eligible) throw new Error(ok.reason);
  const fields = ok.clips[0]!.events[0]!.pfields;
  expect(fields[4]).toBe(0.5);
  expect(fields[11]).toBe(1);
  expect(fields.slice(-2)).toEqual([0, 1]);
  expect(ok.startup.csdText).toBe(streamed.startup.csdText);
});

it('keeps multibyte filenames and processing distinct at the launcher path limit', () => {
  const { data, track, group, audioSelection } = fixture();
  const cell = data
    .getClips()
    .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
  if (cell?.kind !== 'clip' || !(cell.item instanceof AudioClip))
    throw new Error('Expected AudioClip');
  const path = '/' + 'é'.repeat(2047) + 'a';
  const layoutManifest = { ...manifest, playbackPaths: new Map([['samples/pulse.wav', path]]) };
  cell.item.setChannelMode('swap');
  cell.item.setTransposeSemitones(1);
  cell.item.setDetuneCents(-100);
  const streamed = prepareClipPlayback(data, [audioSelection], { layoutManifest });
  cell.item.setDetuneCents(-99);
  const derived = prepareClipPlayback(data, [audioSelection], {
    layoutManifest,
    preparedAudioByClipId: new Map([[audioSelection.clipId, path]]),
  });
  for (const [result, channelMode] of [
    [streamed, 4],
    [derived, 0],
  ] as const) {
    if (!result.eligible) throw new Error(result.reason);
    const fields = result.clips[0]!.events[0]!.pfields;
    expect(fields[3]).toBe(4096);
    expect(fields.length).toBe(4110);
    expect(new TextDecoder().decode(Uint8Array.from(fields.slice(12, -2)))).toBe(path);
    expect(fields.slice(-2)).toEqual([channelMode, 1]);
  }
});

describe('pre-launch Clips eligibility assessment', () => {
  it.each([32_000, 88_200, 96_000, 192_000])(
    'preflights and compiles standalone Clips at %i Hz',
    (sampleRate) => {
      const { data, rollSelection } = fixture();
      data.getProjectProperties().sampleRate = String(sampleRate);

      expect(getClipPlaybackProfile(data).sampleRate).toBe(sampleRate);
      expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
        status: 'passed',
        reasons: [],
      });
      expect(prepared(data, [rollSelection]).startup.csdText).toContain(`sr=${sampleRate}\n`);
    },
  );

  it.each(['', '0', '-1', 'NaN', 'Infinity'])(
    'rejects an invalid project sample rate %j',
    (rate) => {
      const { data, rollSelection } = fixture();
      data.getProjectProperties().sampleRate = rate;

      expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
        status: 'blocked',
        reasons: [{ kind: 'project', status: 'blocked', code: 'unsupported-sample-rate' }],
      });
      expect(prepareClipPlayback(data, [rollSelection])).toEqual({
        eligible: false,
        reason: expect.stringContaining('finite positive realtime sample rate'),
      });
    },
  );

  it.each([
    [1, 96],
    [4, 1536],
    [64, 1],
    [65, 75],
    [256, 96],
  ])('preflights and compiles Clips with %i outputs and ksmps %i', (channels, ksmps) => {
    const { data, instrument, rollSelection, audioSelection } = fixture();
    const props = data.getProjectProperties();
    props.channels = String(channels);
    props.ksmps = String(ksmps);
    data.getMixer().setPanningEnabled(false);
    if (channels === 1) instrument.setText('aTone oscili p5, p4\nblueMixerOut aTone');
    expect(getClipPlaybackProfile(data).ksmps).toBe(ksmps);
    expect(assessClipPlaybackEligibility(data, rollSelection).status).toBe('passed');
    const launcher = prepared(data, [rollSelection, audioSelection]);
    expect(launcher.startup.csdText).toContain(`ksmps=${ksmps}\nnchnls=${channels}\n`);
    expect(launcher.clips[1]!.audioReader).toBe(true);
  });

  it('catches multichannel project panning before launching', () => {
    const { data, rollSelection } = fixture();
    data.getProjectProperties().channels = '4';
    data.getMixer().setPanningEnabled(true);
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'blocked',
      reasons: [{ code: 'unsupported-panning-layout' }],
    });
    expect(prepareClipPlayback(data, [rollSelection])).toMatchObject({
      eligible: false,
      reason: 'Mixer panning requires mono or stereo project output.',
    });
    data.getMixer().setEnabled(false);
    expect(assessClipPlaybackEligibility(data, rollSelection).status).toBe('passed');
    expect(prepared(data, [rollSelection]).startup.csdText).toContain('nchnls=4');
    expect(data.getMixer().isPanningEnabled()).toBe(true);
  });

  it.each([
    { source: 'a library Instance with an Arrangement instrument', linked: true, p1: 1.125 },
    { source: 'a direct PianoRoll with a Track instrument', linked: false, p1: 2.375 },
  ])('preflights and prepares fractional targets for $source', async ({ linked, p1 }) => {
    const { data, group, roll, instance } = clipFixture();
    data.getProjectProperties().sampleRate = '48000';
    const track = group[0]!;
    const instrument = new GenericInstrument();
    instrument.setText('aTone oscili p5, p4\nblueMixerOut aTone, aTone');
    data.getArrangement().addInstrument(instrument, '1');

    roll.setInstrumentId('1.125');
    roll.setTimeBehavior(TimeBehavior.REPEAT);
    roll.setRepeatPoint(TimeDuration.beats(4));
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const note = roll.getNotes()[0]!;
    note.initFields(roll.getFieldDefinitions());
    if (linked) {
      data.getSoundObjectLibrary().addObject(roll);
      instance.setSoundObject(roll);
      instance.setTimeBehavior(TimeBehavior.NONE);
      instance.setSubjectiveDuration(TimeDuration.beats(8));
    } else {
      track.setInstrument(instrument.deepCopy());
      note.setNoteTemplate('i 99.375 <START> <DUR> <FREQ> <AMP>');
    }
    const scene = data.getClips().addScene();
    const selection = { sceneId: scene.id, clipId: 'bass-fill' };
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: selection.clipId,
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: copyClipItem(data, linked ? instance : roll),
    });

    const score = prepareSharedScore(data);
    if (!score.eligible) throw new Error(score.reason);
    const shared = await prepareClipPlaybackAsync(
      data,
      [selection],
      { sharedOrchestra: true },
      undefined,
      undefined,
      clipStartupFromScore(score),
    );
    const expectedClips = [
      {
        durationBeats: 8,
        loop: true,
        events: [
          { pfields: [p1, 0, 1, expect.any(Number), 1] },
          { pfields: [p1, 4, 1, expect.any(Number), 1] },
        ],
      },
    ];
    expect(shared).toMatchObject({ eligible: true, clips: expectedClips });
    expect(assessClipPlaybackEligibility(data, selection)).toMatchObject({
      status: 'passed',
      reasons: [],
    });
    const standalone = await prepareClipPlaybackAsync(data, [selection]);
    expect(standalone).toMatchObject({ eligible: true, clips: expectedClips });
  });

  it('passes playable PianoRoll, numeric GenericScore, linked Instance chains, and verified AudioClips without mutating project XML', () => {
    const { data, track, instrument, scene, rollSelection, audioSelection, instanceSelection } =
      fixture();
    const extraTrack = new Track();
    extraTrack.setUniqueId('t-extra');
    const secondGroup = data.getScore()[1] as TrackLayerGroup;
    secondGroup.push(extraTrack);

    const chainedScore = new GenericScore();
    chainedScore.setScoreText('i2.25 0 1 440 0.25\n; comment\n');
    chainedScore.setSubjectiveDuration(TimeDuration.beats(2));
    chainedScore.setTimeBehavior(TimeBehavior.NONE);
    data.getSoundObjectLibrary().addObject(chainedScore);

    const middle = new Instance();
    middle.setSoundObject(chainedScore);
    middle.setSubjectiveDuration(TimeDuration.beats(2));
    data.getSoundObjectLibrary().addObject(middle);

    const outer = new Instance();
    outer.setSoundObject(middle);
    outer.setSubjectiveDuration(TimeDuration.beats(2));

    data.getArrangement().addInstrument(instrument.deepCopy(), '1, 2');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'chained-instance',
      groupId: secondGroup.getUniqueId(),
      trackId: extraTrack.getUniqueId(),
      mode: 'loop',
      item: outer,
    });
    // Add an empty stop cell to verify empty/stop cells are ignored by scene assessment.
    const stopTrack = new Track();
    stopTrack.setUniqueId('t-stop');
    secondGroup.push(stopTrack);
    data.getClips().setCell(scene.id, {
      kind: 'stop',
      groupId: secondGroup.getUniqueId(),
      trackId: stopTrack.getUniqueId(),
    });

    const add = new AddProcessor();
    add.setPfield('4');
    add.setVal('7');
    track.getNoteProcessorChain().addProcessor(add);
    const mult = new MultiplyProcessor();
    mult.setPfield('5');
    mult.setVal('0.5');
    data.getScore().getNoteProcessorChain().addProcessor(mult);

    const before = data.saveAsXML().toString();

    const rollResult = assessClipPlaybackEligibility(data, rollSelection);
    expect(rollResult.status).toBe('passed');
    expect(rollResult.reasons).toEqual([]);
    expect(rollResult.deferredChecks.length).toBeGreaterThan(0);

    const instanceResult = assessClipPlaybackEligibility(data, instanceSelection);
    expect(instanceResult.status).toBe('passed');
    expect(instanceResult.reasons).toEqual([]);

    const chainedResult = assessClipPlaybackEligibility(data, {
      sceneId: scene.id,
      clipId: 'chained-instance',
    });
    expect(chainedResult.status).toBe('passed');
    expect(chainedResult.reasons).toEqual([]);

    const sceneResult = assessClipPlaybackEligibility(data, { sceneId: scene.id });
    expect(sceneResult.status).toBe('passed');
    expect(sceneResult.reasons).toEqual([]);

    // Remove Score/Track processors before testing verified AudioClip.
    track.getNoteProcessorChain().clear();
    data.getScore().getNoteProcessorChain().clear();
    const audioResult = assessClipPlaybackEligibility(data, audioSelection, {
      layoutManifest: manifest,
    });
    expect(audioResult.status).toBe('passed');
    expect(audioResult.reasons).toEqual([]);

    expect(data.saveAsXML().toString()).toBe(before);
  });

  it('reports invalid project channels, sample rate, ksmps and 0dBFS, changing tempo and duplicate Track IDs', () => {
    const { data, rollSelection } = fixture();
    const props = data.getProjectProperties();
    props.channels = '257';
    props.sampleRate = '0';
    props.ksmps = '0';
    props.useZeroDbFS = true;
    props.zeroDbFS = '0';

    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.addTempoPoint(new TempoPoint(TimePosition.beats(4), 120));
    tempo.setEnabled(true);

    const dupGroup = new TrackLayerGroup();
    dupGroup.setUniqueId('g-dup');
    const dupTrack = new Track();
    dupTrack.setUniqueId('t-g1');
    dupGroup.push(dupTrack);
    data.getScore().push(dupGroup);

    const result = assessClipPlaybackEligibility(data, rollSelection);
    expect(result.status).toBe('blocked');
    expect(result.reasons).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'unsupported-output-channels',
          remedy: expect.any(String),
        }),
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'unsupported-sample-rate',
          remedy: expect.any(String),
        }),
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'unsupported-ksmps',
          remedy: expect.any(String),
        }),
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'invalid-zero-dbfs',
          remedy: expect.any(String),
        }),
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'non-constant-tempo',
          remedy: expect.any(String),
        }),
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'duplicate-track-id',
          trackId: 't-g1',
          remedy: expect.any(String),
        }),
      ]),
    );
  });

  it('enforces Score, Track, Instance, and source processor restrictions and empty chains for AudioClip', () => {
    const { data, group, track, scene, rollSelection, audioSelection } = fixture();

    // Disallowed processor class on Score.
    const randomProc = new RandomAddProcessor();
    data.getScore().getNoteProcessorChain().addProcessor(randomProc);
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'project',
          status: 'blocked',
          code: 'unsupported-score-processors',
        }),
      ]),
    });
    data.getScore().getNoteProcessorChain().clear();

    // Disallowed pfield (p6) on Track processor.
    const badField = new AddProcessor();
    badField.setPfield('6');
    badField.setVal('1');
    track.getNoteProcessorChain().addProcessor(badField);
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'track',
          status: 'blocked',
          code: 'unsupported-track-processors',
          trackId: track.getUniqueId(),
          groupId: group.getUniqueId(),
        }),
      ]),
    });
    track.getNoteProcessorChain().clear();

    // Valid p4 AddProcessor on Track still blocks AudioClip.
    const p4Add = new AddProcessor();
    p4Add.setPfield('4');
    p4Add.setVal('2');
    track.getNoteProcessorChain().addProcessor(p4Add);
    expect(
      assessClipPlaybackEligibility(data, audioSelection, { layoutManifest: manifest }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'audio-clip-processors-disallowed',
          sceneId: audioSelection.sceneId,
          clipId: audioSelection.clipId,
        }),
      ]),
    });
    track.getNoteProcessorChain().clear();

    // Valid p4 AddProcessor on Score also blocks AudioClip.
    data.getScore().getNoteProcessorChain().addProcessor(p4Add);
    expect(
      assessClipPlaybackEligibility(data, audioSelection, { layoutManifest: manifest }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'audio-clip-processors-disallowed',
          clipId: audioSelection.clipId,
        }),
      ]),
    });
    data.getScore().getNoteProcessorChain().clear();

    // Disallowed processor on Instance and inner source SoundObject.
    const source = new GenericScore();
    source.setScoreText('i1 0 1 440 0.25');
    source.getNoteProcessorChain().addProcessor(new RandomAddProcessor());
    data.getSoundObjectLibrary().addObject(source);
    const badInst = new Instance();
    badInst.setSoundObject(source);
    const multBadPfield = new MultiplyProcessor();
    multBadPfield.setPfield('3');
    multBadPfield.setVal('2');
    badInst.getNoteProcessorChain().addProcessor(multBadPfield);
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'bad-inst-procs',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: badInst,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'bad-inst-procs' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'unsupported-instance-processors',
          clipId: 'bad-inst-procs',
        }),
      ]),
    });

    badInst.getNoteProcessorChain().clear();
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'bad-inst-procs' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'unsupported-source-processors',
          clipId: 'bad-inst-procs',
        }),
      ]),
    });
  });

  it('blocks unresolved and cyclic Instance chains', () => {
    const { data, group, track, scene } = fixture();
    const removable = new GenericScore();
    removable.setScoreText('i1 0 1 440 0.25');
    const removableId = data.getSoundObjectLibrary().addObject(removable);
    const unlinked = new Instance();
    unlinked.setSoundObject(removable);
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'unlinked-inst',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'oneShot',
      item: unlinked,
    });
    // Simulate library removal or unresolved reference after placement.
    data.getSoundObjectLibrary().removeObjectById(removableId);
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'unlinked-inst' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'unresolved-instance-reference',
          clipId: 'unlinked-inst',
        }),
      ]),
    });

    const cycleA = new Instance();
    const cycleB = new Instance();
    data.getSoundObjectLibrary().addObject(cycleA);
    data.getSoundObjectLibrary().addObject(cycleB);
    const outer = new Instance();
    outer.setSoundObject(cycleA);
    scene.cells.push({
      kind: 'clip',
      id: 'cyclic-inst',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'oneShot',
      item: outer,
    });
    cycleA.setSoundObject(cycleB);
    cycleB.setSoundObject(cycleA);
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'cyclic-inst' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'cyclic-instance-reference',
          clipId: 'cyclic-inst',
        }),
      ]),
    });
  });

  it('blocks malformed numeric GenericScores, nonlocal/tied notes, empty cycles, and unsupported generators', () => {
    const { data, group, track, scene, instrument } = fixture();
    data.getArrangement().addInstrument(instrument.deepCopy(), '1');

    const malformed = new GenericScore();
    malformed.setScoreText('f 1 0 1024 10 1\ni1 0 1 "non-numeric"');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'malformed-score',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: malformed,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'malformed-score' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'malformed-numeric-score',
          clipId: 'malformed-score',
        }),
      ]),
    });

    const tiedOrOutOfBounds = new GenericScore();
    tiedOrOutOfBounds.setTimeBehavior(TimeBehavior.NONE);
    tiedOrOutOfBounds.setSubjectiveDuration(TimeDuration.beats(2));
    tiedOrOutOfBounds.setScoreText('i1 3 1 440 0.25');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'oob-score',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: tiedOrOutOfBounds,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'oob-score' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'note-out-of-bounds',
          clipId: 'oob-score',
        }),
      ]),
    });

    const emptyScore = new GenericScore();
    emptyScore.setScoreText('; just comments\n');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'empty-score',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: emptyScore,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'empty-score' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'empty-clip-cycle',
          clipId: 'empty-score',
        }),
      ]),
    });
    expect(
      assessClipPlaybackEligibility(data, {
        sceneId: scene.id,
        clipId: 'empty-score',
        allowEmptyCycle: true,
      }).status,
    ).toBe('passed');

    const unsupported = new PatternObject();
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'unsupported-pattern',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: unsupported,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'unsupported-pattern' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'unsupported-sound-object',
          clipId: 'unsupported-pattern',
        }),
      ]),
    });
  });

  it('follows enabled Track instrument override vs enabled Arrangement numeric fallback (comma-separated positive integers and fractional p1) and disabled/missing targets', () => {
    const { data, group, track, instrument, scene, instanceSelection } = fixture();
    const otherGroup = data.getScore()[1] as TrackLayerGroup;
    const otherTrack = otherGroup[0]!;

    // Track 1 has enabled GenericInstrument: fractional p1 (99.75) overrides to Track instrument even without Arrangement 99.
    const fractionalOnTrack = new GenericScore();
    fractionalOnTrack.setTimeBehavior(TimeBehavior.NONE);
    fractionalOnTrack.setSubjectiveDuration(TimeDuration.beats(2));
    fractionalOnTrack.setScoreText('i99.75 0 1 440 0.25');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'track-fractional',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: fractionalOnTrack,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'track-fractional' }).status,
    ).toBe('passed');

    // Disabling Track 1's instrument disables the override and exposes missing Arrangement target 99.
    track.getInstrument()!.setEnabled(false);
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'track-fractional' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'missing-instrument-target',
          clipId: 'track-fractional',
        }),
      ]),
    });

    // Arrangement fallback with comma-separated positive integers `/^[1-9]\d*$/` and fractional p1.
    const fractionalOnArrangement = new GenericScore();
    fractionalOnArrangement.setTimeBehavior(TimeBehavior.NONE);
    fractionalOnArrangement.setSubjectiveDuration(TimeDuration.beats(2));
    fractionalOnArrangement.setScoreText('i2.5 0 1 440 0.25');
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'arr-fractional',
      groupId: otherGroup.getUniqueId(),
      trackId: otherTrack.getUniqueId(),
      mode: 'loop',
      item: fractionalOnArrangement,
    });

    // Non-positive / non-integer arrangement IDs ('0', '1.5', 'Lead') do not satisfy numeric p1 fallback.
    data.getArrangement().addInstrument(instrument.deepCopy(), '0, 1.5, Lead');
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'arr-fractional' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'missing-instrument-target',
          clipId: 'arr-fractional',
        }),
      ]),
    });

    // Disabled matching Arrangement target reports disabled-instrument-target.
    data.getArrangement().addInstrument(instrument.deepCopy(), '1, 2');
    const twoAssignment = data
      .getArrangement()
      .getArrangement()
      .find((entry) => entry.arrangementId === '1, 2')!;
    twoAssignment.enabled = false;
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'arr-fractional' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'disabled-instrument-target',
          clipId: 'arr-fractional',
        }),
      ]),
    });

    // Enabling '1, 2' satisfies both p1=1 (instanceSelection) and p1=2.5 (arr-fractional).
    twoAssignment.enabled = true;
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'arr-fractional' }).status,
    ).toBe('passed');
    expect(assessClipPlaybackEligibility(data, instanceSelection).status).toBe('passed');
  });

  it('reports compiler/script-only checks (JavaScriptInstrument, PythonInstrument, unverified media, empty instrument) as outstanding without ever executing scripts or orchestra generation', () => {
    const { data, track, scene, rollSelection, audioSelection, instanceSelection } = fixture();
    const otherGroup = data.getScore()[1] as TrackLayerGroup;
    const otherTrack = otherGroup[0]!;

    const jsSpy = vi.spyOn(JavaScriptInstrument.prototype, 'generateInstrument');
    const jsAsyncSpy = vi.spyOn(JavaScriptInstrument.prototype, 'generateInstrumentAsync');
    const pySpy = vi.spyOn(PythonInstrument.prototype, 'generateInstrument');
    const pyAsyncSpy = vi.spyOn(PythonInstrument.prototype, 'generateInstrumentAsync');
    const orchSpy = vi.spyOn(Arrangement.prototype, 'generateOrchestra');
    const orchAsyncSpy = vi.spyOn(Arrangement.prototype, 'generateOrchestraAsync');

    try {
      // Unused scripted instruments in Arrangement must not affect unrelated passed clips or be executed.
      const unusedJs = new JavaScriptInstrument();
      unusedJs.setText('throw new Error("never execute")');
      data.getArrangement().addInstrument(unusedJs, '99');

      expect(assessClipPlaybackEligibility(data, rollSelection).status).toBe('passed');

      // Track JavaScriptInstrument -> outstanding, never executed.
      const trackJs = new JavaScriptInstrument();
      trackJs.setText('throw new Error("never execute track js")');
      track.setInstrument(trackJs);
      const jsResult = assessClipPlaybackEligibility(data, rollSelection);
      expect(jsResult.status).toBe('outstanding');
      expect(jsResult.reasons).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            kind: 'track',
            status: 'outstanding',
            code: 'script-instrument-outstanding',
            trackId: track.getUniqueId(),
          }),
        ]),
      );

      // Arrangement PythonInstrument targeted by instanceSelection -> outstanding, never executed.
      const pyInstr = new PythonInstrument();
      pyInstr.setText('raise RuntimeError("never execute python")');
      data.getArrangement().addInstrument(pyInstr, '1');
      const pyResult = assessClipPlaybackEligibility(data, instanceSelection);
      expect(pyResult.status).toBe('outstanding');
      expect(pyResult.reasons).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            kind: 'bin',
            status: 'outstanding',
            code: 'script-instrument-outstanding',
            clipId: instanceSelection.clipId,
          }),
        ]),
      );

      // Scene containing outstanding bins only -> overall outstanding.
      expect(assessClipPlaybackEligibility(data, { sceneId: scene.id }).status).toBe('outstanding');

      // Scene containing both outstanding and blocked -> blocked takes precedence and preserves both diagnostics.
      const badTrack = new Track();
      badTrack.setUniqueId('t-bad');
      otherGroup.push(badTrack);
      data.getClips().setCell(scene.id, {
        kind: 'clip',
        id: 'bad-obj',
        groupId: otherGroup.getUniqueId(),
        trackId: badTrack.getUniqueId(),
        mode: 'loop',
        item: new PythonObject(),
      });
      const mixedScene = assessClipPlaybackEligibility(data, { sceneId: scene.id });
      expect(mixedScene.status).toBe('blocked');
      expect(mixedScene.reasons).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            status: 'outstanding',
            code: 'script-instrument-outstanding',
          }),
          expect.objectContaining({
            status: 'blocked',
            code: 'unsupported-sound-object',
            clipId: 'bad-obj',
          }),
        ]),
      );

      // AudioClip without host layoutManifest -> outstanding (media observation pending).
      expect(assessClipPlaybackEligibility(data, audioSelection)).toMatchObject({
        status: 'outstanding',
        reasons: expect.arrayContaining([
          expect.objectContaining({
            kind: 'bin',
            status: 'outstanding',
            code: 'media-observation-outstanding',
            clipId: audioSelection.clipId,
          }),
        ]),
      });

      // AudioClip with missing observation in supplied layoutManifest -> blocked.
      expect(
        assessClipPlaybackEligibility(data, audioSelection, {
          layoutManifest: { observations: new Map(), playbackPaths: new Map() },
        }),
      ).toMatchObject({
        status: 'blocked',
        reasons: expect.arrayContaining([
          expect.objectContaining({
            kind: 'bin',
            status: 'blocked',
            code: 'missing-audio-file',
            clipId: audioSelection.clipId,
          }),
        ]),
      });

      // Custom/unknown Instrument subclass -> outstanding (compiler-only check).
      class CustomRuntimeInstrument extends Instrument {
        generateInstrument(): string {
          throw new Error('must not run');
        }
        saveAsXML(): never {
          throw new Error('unused');
        }
        deepCopy() {
          return new CustomRuntimeInstrument();
        }
      }
      otherTrack.setInstrument(new CustomRuntimeInstrument());
      const customScore = new GenericScore();
      customScore.setScoreText('i1 0 1 440 0.25');
      customScore.setTimeBehavior(TimeBehavior.NONE);
      customScore.setSubjectiveDuration(TimeDuration.beats(2));
      const customScene = data.getClips().addScene();
      data.getClips().setCell(customScene.id, {
        kind: 'clip',
        id: 'custom-instr-clip',
        groupId: otherGroup.getUniqueId(),
        trackId: otherTrack.getUniqueId(),
        mode: 'loop',
        item: customScore,
      });
      expect(
        assessClipPlaybackEligibility(data, {
          sceneId: customScene.id,
          clipId: 'custom-instr-clip',
        }).status,
      ).toBe('outstanding');

      expect(jsSpy).not.toHaveBeenCalled();
      expect(jsAsyncSpy).not.toHaveBeenCalled();
      expect(pySpy).not.toHaveBeenCalled();
      expect(pyAsyncSpy).not.toHaveBeenCalled();
      expect(orchSpy).not.toHaveBeenCalled();
      expect(orchAsyncSpy).not.toHaveBeenCalled();
    } finally {
      vi.restoreAllMocks();
    }
  });

  it.each([
    posix.join('/', 'private-recordings', 'Take A.wav'),
    win32.join('C:\\', 'private-recordings', 'Take A.wav'),
    win32.join('\\\\studio\\recordings', 'private-recordings', 'Take A.wav'),
    new URL('file:///private-recordings/Take%20A.wav').href,
  ])(
    'describes recording eligibility by bin without echoing the media location (%s)',
    (authoredPath) => {
      const { data, group, track, audioSelection } = fixture();
      const audioCell = data
        .getClips()
        .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
      if (audioCell?.kind !== 'clip' || !(audioCell.item instanceof AudioClip))
        throw new Error('Expected AudioClip');
      const clip = audioCell.item;
      clip.setAudioFile(authoredPath);
      const privatePlaybackPath = posix.join('/', 'blue-prepared-audio', 'private-derivative.wav');
      clip.setName(privatePlaybackPath);

      const check = (
        code: string,
        options?: Parameters<typeof assessClipPlaybackEligibility>[2],
      ) => {
        const result = assessClipPlaybackEligibility(data, audioSelection, options);
        const reason = result.reasons.find((entry) => entry.code === code);
        expect(reason).toMatchObject({
          sceneId: audioSelection.sceneId,
          clipId: audioSelection.clipId,
          groupId: group.getUniqueId(),
          trackId: track.getUniqueId(),
          message: expect.any(String),
        });
        for (const text of [reason?.message, reason?.remedy, ...result.deferredChecks]) {
          expect(text ?? '').not.toContain('private-recordings');
          expect(text ?? '').not.toContain('private-derivative');
        }
      };

      check('media-observation-outstanding');
      for (const [status, code] of [
        ['missing', 'missing-audio-file'],
        ['unreadable', 'unreadable-audio-file'],
        ['unsupported', 'unsupported-audio-channels'],
      ] as const) {
        check(code, {
          layoutManifest: {
            observations: new Map([
              [authoredPath, { filePath: privatePlaybackPath, status, channels: 'unsupported' }],
            ]),
          },
        });
      }

      const observations = new Map([
        [
          authoredPath,
          {
            filePath: privatePlaybackPath,
            status: 'verified',
            channels: 2,
            duration: 1,
            frameCount: 48000,
            sampleRate: 48000,
          } as const,
        ],
      ]);
      check('missing-audio-file', { layoutManifest: { observations } });
      check('invalid-audio-path', {
        layoutManifest: {
          observations,
          playbackPaths: new Map([[authoredPath, `${privatePlaybackPath}\0`]]),
        },
      });

      const playbackPaths = new Map([[authoredPath, privatePlaybackPath]]);
      clip.setFileStartTime(1.5);
      clip.setLooping(null, false);
      check('audio-offset-out-of-bounds', { layoutManifest: { observations, playbackPaths } });
      vi.spyOn(clip, 'getExcerpt').mockReturnValue({ mode: 'original', endSeconds: 2 });
      check('audio-excerpt-out-of-bounds', { layoutManifest: { observations, playbackPaths } });
    },
  );

  it('validates PianoRoll templates/bounds, AudioClip fades/media, empty/missing targets, and static vs empty instruments', () => {
    const { data, group, track, scene, rollSelection, audioSelection } = fixture();

    // Missing scene and missing clip.
    expect(assessClipPlaybackEligibility(data, { sceneId: 'missing-scene' })).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({ kind: 'bin', status: 'blocked', code: 'missing-scene' }),
      ]),
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'missing-clip' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'missing-clip',
          sceneId: scene.id,
          clipId: 'missing-clip',
        }),
      ]),
    });

    // Empty scene passes.
    const emptyScene = data.getClips().addScene();
    expect(assessClipPlaybackEligibility(data, { sceneId: emptyScene.id })).toMatchObject({
      status: 'passed',
      reasons: [],
    });

    // PianoRoll out-of-bounds note and invalid template.
    const rollCell = data.getClips().getCell(scene.id, group.getUniqueId(), track.getUniqueId());
    if (rollCell?.kind !== 'clip' || !(rollCell.item instanceof PianoRoll))
      throw new Error('Expected PianoRoll');
    rollCell.item.getNotes()[0]!.start = 5;
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({ kind: 'bin', status: 'blocked', code: 'note-out-of-bounds' }),
      ]),
    });
    rollCell.item.getNotes()[0]!.start = 0.25;
    rollCell.item.setNoteTemplate('i "Named" <START> <DUR> <FREQ> <AMP>');
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'invalid-piano-roll-template',
        }),
      ]),
    });
    rollCell.item.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP>');

    // AudioClip fades exceeding duration and unreadable/unsupported media manifest entries.
    const audioCell = data
      .getClips()
      .getCell(audioSelection.sceneId, group.getUniqueId(), track.getUniqueId());
    if (audioCell?.kind !== 'clip' || !(audioCell.item instanceof AudioClip))
      throw new Error('Expected AudioClip');
    audioCell.item.setFadeIn(3);
    expect(
      assessClipPlaybackEligibility(data, audioSelection, { layoutManifest: manifest }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'audio-fades-exceed-duration',
        }),
      ]),
    });
    audioCell.item.setFadeIn(0.125);

    expect(
      assessClipPlaybackEligibility(data, audioSelection, {
        layoutManifest: {
          observations: new Map([
            [
              'samples/pulse.wav',
              { filePath: playbackPath, status: 'unreadable', channels: 'unsupported' },
            ],
          ]),
          playbackPaths: new Map(),
        },
      }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({ kind: 'bin', status: 'blocked', code: 'unreadable-audio-file' }),
      ]),
    });

    expect(
      assessClipPlaybackEligibility(data, audioSelection, {
        layoutManifest: {
          observations: new Map([
            [
              'samples/pulse.wav',
              { filePath: playbackPath, status: 'verified', channels: 'unsupported', duration: 8 },
            ],
          ]),
          playbackPaths: new Map([['samples/pulse.wav', playbackPath]]),
        },
      }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'unsupported-audio-channels',
        }),
      ]),
    });

    // Empty GenericInstrument text leaves emitted definition unverified until launch compilation.
    const emptyInstr = new GenericInstrument();
    track.setInstrument(emptyInstr);
    expect(assessClipPlaybackEligibility(data, rollSelection)).toMatchObject({
      status: 'outstanding',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'track',
          status: 'outstanding',
          code: 'instrument-definition-unverified',
        }),
      ]),
    });

    // Non-empty BlueSynthBuilder passes without execution.
    const bsb = new BlueSynthBuilder();
    bsb.setInstrumentText('aout oscili p5, p4\nouts aout, aout');
    track.setInstrument(bsb);
    expect(assessClipPlaybackEligibility(data, rollSelection).status).toBe('passed');

    // Oversized GenericScore repeat budget is blocked cleanly without allocating unbounded notes.
    const repeatingScore = new GenericScore();
    repeatingScore.setScoreText('i1 0 1 440 0.25');
    repeatingScore.setTimeBehavior(TimeBehavior.REPEAT);
    repeatingScore.setRepeatPoint(TimeDuration.beats(1 / 1024));
    repeatingScore.setSubjectiveDuration(TimeDuration.beats(100));
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'oversized-repeat-score',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: repeatingScore,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'oversized-repeat-score' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'clip-event-limit-exceeded',
          clipId: 'oversized-repeat-score',
        }),
      ]),
    });

    // Scientific-notation p1 (1e0) is not rewritten by Track override and fails when Arrangement 1 is absent.
    const sciScore = new GenericScore();
    sciScore.setScoreText('i1e0 0 1 440 0.25');
    sciScore.setTimeBehavior(TimeBehavior.NONE);
    sciScore.setSubjectiveDuration(TimeDuration.beats(2));
    data.getClips().setCell(scene.id, {
      kind: 'clip',
      id: 'scientific-p1',
      groupId: group.getUniqueId(),
      trackId: track.getUniqueId(),
      mode: 'loop',
      item: sciScore,
    });
    expect(
      assessClipPlaybackEligibility(data, { sceneId: scene.id, clipId: 'scientific-p1' }),
    ).toMatchObject({
      status: 'blocked',
      reasons: expect.arrayContaining([
        expect.objectContaining({
          kind: 'bin',
          status: 'blocked',
          code: 'missing-instrument-target',
          clipId: 'scientific-p1',
        }),
      ]),
    });

    // Synced AudioClip excerpt missing sourceBpm is blocked with invalid-audio-excerpt.
    const excerptSpy = vi
      .spyOn(audioCell.item, 'getExcerpt')
      .mockReturnValue({ mode: 'sync', endSeconds: 4 });
    try {
      expect(
        assessClipPlaybackEligibility(data, audioSelection, { layoutManifest: manifest }),
      ).toMatchObject({
        status: 'blocked',
        reasons: expect.arrayContaining([
          expect.objectContaining({
            kind: 'bin',
            status: 'blocked',
            code: 'invalid-audio-excerpt',
            clipId: audioSelection.clipId,
          }),
        ]),
      });
    } finally {
      excerptSpy.mockRestore();
    }
  });
});
