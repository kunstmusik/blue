import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { prepareSharedMachineInstrument } from '../blue-data/shared-machine-plan';
import { buildSharedRuntimeScoreCSDAsync } from '../blue-data/csd-policy';
import { BlueData } from '../blue-data';
import { Parameter } from '../automation/parameter';
import { GenericInstrument } from '../instruments/generic-instrument';
import { Channel } from '../mixer/channel';
import { Effect } from '../mixer/effect';
import { Send } from '../mixer/send';
import { AddProcessor } from '../note-processors/add-processor';
import { MultiplyProcessor } from '../note-processors/multiply-processor';
import { AudioFile } from '../sound-objects/audio-file';
import { JavaScriptSession } from '../javascript-runtime';
import { JavaScriptObject } from '../sound-objects/javascript-object';
import {
  createSharedMachineFixture,
  numericFixtureScore,
} from './shared-machine-fixtures.test-support';
import type { JavaRuntimeClientContract } from '../java-runtime';
import { Comment } from '../sound-objects/comment';
import { GenericScore } from '../sound-objects/generic-score';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { CurveType } from '../time/curve-type';
import { MeasureMeterPair } from '../time/measure-meter-pair';
import { Meter } from '../time/meter';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { AudioClip } from './audio/audio-clip';
import {
  collectSharedScoreAudioReaders,
  prepareRuntimeScore,
  prepareSharedScore,
  prepareSharedScoreAsync,
  prepareSharedStockScore,
} from './runtime-score';
import { Track } from './track/track';
import { TrackLayerGroup } from './track/track-layer-group';
import { createSharedPlaybackProject } from '../test-support/shared-playback-project';

const instrumentBody = 'aout oscili p5, p4\nouts aout, aout';

function createPianoRoll(): PianoRoll {
  const roll = new PianoRoll();
  roll.setTimeBehavior(TimeBehavior.NONE);
  roll.setSubjectiveDuration(TimeDuration.beats(8));
  return roll;
}

function addNote(roll: PianoRoll, start: number, duration: number, degree = 0): PianoNote {
  const note = new PianoNote();
  note.start = start;
  note.duration = duration;
  note.scaleDegree = degree;
  note.initFields(roll.getFieldDefinitions());
  roll.addNote(note);
  return note;
}

function fixture() {
  const data = new BlueData();
  data.getMixer().setEnabled(false);
  const instrument = new GenericInstrument();
  instrument.setText(instrumentBody);
  data.getArrangement().addInstrument(instrument, '1');
  const roll = createPianoRoll();
  (data.getScore()[0] as PolyObject)[0]!.push(roll);
  return { data, instrument, roll };
}

function prepared(data: BlueData) {
  const result = prepareRuntimeScore(data);
  if (!result.eligible) throw new Error(result.reason);
  return result;
}

function numericEvents(csdText: string): number[][] {
  const score = csdText.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
  return Array.from(score.matchAll(/^i([1-9]\d*\s+[^\n]+)$/gm), ([, fields]) =>
    fields!.split(/\s+/).map(Number),
  );
}

describe('pre-generated shared Score', () => {
  function scripted() {
    const { data, roll } = fixture();
    const root = data.getScore()[0] as PolyObject;
    const setup = new JavaScriptObject();
    setup.setOnLoadProcessable(true);
    setup.setJavaScriptCode('globalThis.pitch = 60;');
    root[0]!.push(new Comment(), setup);
    const phrase = new JavaScriptObject();
    phrase.setJavaScriptCode('score = "i1 0 1 " + pitch + " -12";');
    phrase.setStartTime(TimePosition.beats(4));
    phrase.setSubjectiveDuration(TimeDuration.beats(4));
    phrase.setTimeBehavior(TimeBehavior.REPEAT);
    const layer = root.newLayerAt(1);
    layer.push(phrase);
    layer.setSolo(true);
    return { data, roll, layer, phrase, setup };
  }

  it('reuses a generated phrase for earlier reader windows but reruns it for a new revision', async () => {
    const { data, phrase } = scripted();
    data.setRenderStartTime(5);
    const initial = await prepareSharedScoreAsync(data);
    if (!initial.eligible) throw new Error(initial.reason);
    const onLoad = vi.spyOn(JavaScriptObject.prototype, 'processOnLoad');
    try {
      let installed = initial;
      for (const audioWindowStartBeat of [3, 0]) {
        const extended = await prepareSharedScoreAsync(data, {
          audioWindowStartBeat,
          readerExtensionOf: installed.startup,
        });
        if (!extended.eligible) throw new Error(extended.reason);
        expect(extended.events).toEqual(initial.events);
        installed = extended;
      }
      expect(onLoad).not.toHaveBeenCalled();
      phrase.setJavaScriptCode('score = "i1 0 1 " + (pitch + 1) + " -12";');
      const edited = await prepareSharedScoreAsync(data);
      if (!edited.eligible) throw new Error(edited.reason);
      expect(edited.events[0]!.pfields[3]).toBe(61);
      expect(onLoad).toHaveBeenCalled();
    } finally {
      onLoad.mockRestore();
    }
  });

  it('initializes excluded on-load definitions and preserves processors, repeats and placement identity', async () => {
    const { data, phrase, setup } = scripted();
    const add = new AddProcessor();
    add.setPfield('4');
    add.setVal('7');
    phrase.getNoteProcessorChain().addProcessor(add);
    const original = data.saveToString();
    const shared = await prepareSharedScoreAsync(data);
    if (!shared.eligible) throw new Error(shared.reason);
    expect(shared.events.map(({ pfields }) => pfields)).toEqual(
      [4, 5, 6, 7].map((beat) => [1, beat, 1, 67, -12]),
    );
    expect(new Set(shared.events.map((event) => event.key)).size).toBe(4);
    expect(numericEvents(shared.startup.csdText)).toEqual([]);
    const session = new JavaScriptSession();
    try {
      data.processOnLoad(session);
      expect(numericEvents(data.toRealtimePlaybackCSD(session).csdText)).toEqual(
        shared.events.map(({ pfields }) => pfields),
      );
    } finally {
      session.dispose();
    }
    expect(data.saveToString()).toBe(original);
    setup.setJavaScriptCode('globalThis.pitch = 61;');
    const revised = await prepareSharedScoreAsync(data);
    if (!revised.eligible) throw new Error(revised.reason);
    expect(revised.events.map((event) => event.key)).toEqual(
      shared.events.map((event) => event.key),
    );
    expect(revised.events[0]!.pfields[3]).toBe(68);
    expect(shared.events[0]!.pfields[3]).toBe(67);
  });

  it('cancels before on-load execution when the project changes during initialization', async () => {
    const { data } = scripted();
    const onLoad = vi.spyOn(JavaScriptObject.prototype, 'processOnLoad');
    try {
      const result = await prepareSharedScoreAsync(data, {}, () => false);
      expect(result).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('cancelled'),
      });
      expect(onLoad).not.toHaveBeenCalled();
    } finally {
      onLoad.mockRestore();
    }
  });

  it('retains the first generated phrase if optional Orchestra compilation retries', async () => {
    const { data, phrase } = scripted();
    (data.getArrangement().getInstrumentById('1') as GenericInstrument).setGlobalSco(
      'i1 0 1 60 -12',
    );
    phrase.setJavaScriptCode('score = "i1 0 1 " + (++pitch) + " -12";');
    const generation = vi.spyOn(JavaScriptObject.prototype, 'generateForCSD');
    try {
      const result = await prepareSharedScoreAsync(data, { liveOrchestra: { coldSources: true } });
      if (!result.eligible) throw new Error(result.reason);
      expect(generation).toHaveBeenCalledTimes(2);
      expect(result.events.map((event) => event.pfields[3])).toEqual([61, 61, 61, 61]);
    } finally {
      generation.mockRestore();
    }
  });

  it('keeps a pickup at its absolute beat without moving it to the render start', async () => {
    const { data, layer, roll } = scripted();
    layer.setSolo(false);
    roll.setStartTime(TimePosition.beats(40));
    addNote(roll, -0.25, 3);
    data.setRenderStartTime(40);
    const result = await prepareSharedScoreAsync(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.startBeat).toBe(40);
    expect(result.events.at(-1)?.startBeat).toBe(39.75);
    roll.setStartTime(TimePosition.beats(0));
    expect((await prepareSharedScoreAsync(data)).eligible).toBe(false);
  });

  it.each([
    ['throw Error("broken phrase")', /broken phrase/],
    ['score = \'i1 0 1 "text" -12\'', /numeric/],
    ['score = "i1 0 0.00001 60 -12"', /capacity/],
    ['score = "i99 0 1 60 -12"', /enabled instrument/],
  ] as const)(
    'rejects a whole invalid generation and can retry after %s',
    async (script, reason) => {
      const { data, phrase } = scripted();
      phrase.setJavaScriptCode(script);
      expect(await prepareSharedScoreAsync(data)).toMatchObject({
        eligible: false,
        reason: expect.stringMatching(reason),
      });
      phrase.setJavaScriptCode('score = "i1 0 1 60 -12"');
      expect((await prepareSharedScoreAsync(data)).eligible).toBe(true);
    },
  );
});

describe('shared Score Machines', () => {
  it('keeps linked Score placements distinct and uses the Track target like ordinary CSD', async () => {
    const { data, group, selectedTrack, machine, linked } = createSharedMachineFixture();
    machine.setOutputMode('SCORE');
    machine.setNoteText('i2 0 1 220');
    machine.getBlueSynthBuilder().setInstrumentText('inactive code');
    group[0]!.push(linked(1));
    selectedTrack.push(linked(3));
    const result = prepareSharedScore(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.events.map((event) => event.pfields)).toEqual(
      numericFixtureScore(await data.toCSDAsync()).filter((row) => row[3] === 220),
    );
    expect(result.events[0]!.trackId).toBeNull();
    expect(result.events[1]!.trackId).toBe(selectedTrack.getUniqueId());
    expect(result.events[0]!.pfields[0]).not.toBe(result.events[1]!.pfields[0]);
    expect(result.events[0]!.key).not.toBe(result.events[1]!.key);
    expect(result.startup.csdText).not.toContain('inactive code');
  });

  it('plans independent private phases for two linked Both placements and keeps ordinary Track events', async () => {
    const { data, selectedTrack, otherTrack, machine, linked } = createSharedMachineFixture();
    selectedTrack.push(linked(1));
    otherTrack.push(linked(2));
    const result = prepareSharedScore(data, { liveOrchestra: {} });
    if (!result.eligible) throw new Error(result.reason);
    const plan = result.privateMachinePlan;
    expect(
      plan?.occurrences.map(({ originBeat, spanBeats, trackId }) => ({
        originBeat,
        spanBeats,
        trackId,
      })),
    ).toEqual([
      { originBeat: 1, spanBeats: 3, trackId: selectedTrack.getUniqueId() },
      { originBeat: 2, spanBeats: 3, trackId: otherTrack.getUniqueId() },
    ]);
    const self = result.events.filter((event) => event.target.kind === 'self');
    expect(self).toHaveLength(4);
    for (const event of self) expect(event).not.toHaveProperty('trackTarget');
    expect(result.events.filter((event) => event.target.kind === 'ordinary')).toHaveLength(2);
    expect(self.map((event) => event.target)).toEqual([
      { kind: 'self', occurrenceId: plan!.occurrences[0]!.id },
      { kind: 'self', occurrenceId: plan!.occurrences[1]!.id },
      { kind: 'self', occurrenceId: plan!.occurrences[0]!.id },
      { kind: 'self', occurrenceId: plan!.occurrences[1]!.id },
    ]);
    expect(result.events.map((event) => event.pfields.slice(1))).toEqual(
      numericFixtureScore(await data.toCSDAsync())
        .filter((row) => [220, 330, 440].includes(row[3]!))
        .sort((left, right) => left[1]! - right[1]!)
        .map((row) => row.slice(1)),
    );

    machine.setOutputMode('AUDIO');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('PYTHON');
    machine.setCode('raise Exception("inactive")');
    const audio = prepareSharedScore(data, { liveOrchestra: {} });
    if (!audio.eligible) throw new Error(audio.reason);
    expect(audio.events).toHaveLength(2);
    expect(audio.events.every((event) => event.target.kind === 'self')).toBe(true);
    expect(audio.startupDependencySignature).toBe(result.startupDependencySignature);
  });

  it('retains the full Audio Machine envelope on a clipped final repetition', () => {
    const { data, group, machine } = createSharedMachineFixture();
    machine.setOutputMode('AUDIO');
    const parent = new PolyObject(false);
    parent.setTimeBehavior(TimeBehavior.REPEAT);
    parent.setSubjectiveDuration(TimeDuration.beats(4));
    parent.newLayerAt(0).push(machine);
    group[0]!.push(parent);
    const result = prepareSharedScore(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.events.map(({ startBeat, endBeat }) => [startBeat, endBeat])).toEqual([
      [0, 3],
      [3, 4],
    ]);
    expect(
      result.privateMachinePlan!.occurrences.map(({ originBeat, spanBeats }) => [
        originBeat,
        spanBeats,
      ]),
    ).toEqual([
      [0, 3],
      [3, 3],
    ]);
  });

  it('requires complete startup dependency statements outside comments, strings and instruments', () => {
    const { machine } = createSharedMachineFixture();
    const instrument = machine.getBlueSynthBuilder();
    instrument.setGlobalOrc('giPitch init 440');
    const prepare = (orchestra: string) =>
      prepareSharedMachineInstrument(instrument, null, {
        csdText: `<CsInstruments>\n${orchestra}\n</CsInstruments>`,
        dependencySignature: 'startup',
      });
    expect(() => prepare('giPitch init 440 ; installed')).not.toThrow();
    for (const fragment of [
      'giPitch init 4400',
      '/*\ngiPitch init 440\n*/',
      'SExample = {{\ngiPitch init 440\n}}',
      'instr 10\ngiPitch init 440\nendin',
    ]) {
      expect(() => prepare(fragment)).toThrow(/standalone/);
    }
  });

  it('does not recompile rejected warm Orchestra reservations as cold startup', async () => {
    const { data } = createSharedMachineFixture();
    data.getGlobalOrcSco().setGlobalOrc('schedule 99, 0, 1');
    const configure = vi.fn();
    const { startup } = await buildSharedRuntimeScoreCSDAsync(data, configure, {
      liveOrchestra: { coldSources: [] },
    });
    expect(startup.liveOrchestra).toBeUndefined();
    expect(configure).toHaveBeenCalledTimes(1);
  });

  it('namespaces fixed tables by owner, retains the installed bank and never mutates authored code', async () => {
    const { data, selectedTrack, otherTrack, machine, linked } = createSharedMachineFixture();
    const instrument = machine.getBlueSynthBuilder();
    instrument.setGlobalOrc('giSource_<INSTR_ID> ftgen 0,0,1024,10,1');
    instrument.setInstrumentText(
      [
        'giMask ftgen 0,0,1024,-24,giSource_<INSTR_ID>,0,1',
        'tableiw 0,0,giMask',
        'aTone oscili .04, p4, giMask',
        'outs aTone, aTone',
      ].join('\n'),
    );
    selectedTrack.push(linked(0), linked(3));
    otherTrack.push(machine.deepCopy());
    const original = await data.toCSDAsync();
    const cold = prepareSharedScore(data);
    if (!cold.eligible) throw new Error(cold.reason);
    const banks = cold.startup.machineTables!;
    expect(banks).toHaveLength(2);
    expect(cold.startup.csdText.match(/giBlueMachineTable_\w+ ftgen/g)).toHaveLength(2);
    expect(new Set(banks.map((b) => b.ownerId)).size).toBe(2);
    expect(cold.privateMachinePlan!.occurrences).toHaveLength(3);
    expect(cold.privateMachinePlan!.definitions.map((d) => d.body)).toEqual(
      banks.map((b) =>
        expect.stringContaining(
          'ftgentmp 0, 0, 1024, -24, giBlueMachineTable_' + b.namespace + '_0',
        ),
      ),
    );
    for (const { key, trackId, dependencySignature } of cold.privateMachinePlan!.definitions) {
      expect(dependencySignature).toBe(cold.startupDependencySignature);
      const ownerId = cold.privateMachinePlan!.occurrences.find(
        (occurrence) => occurrence.definitionKey === key,
      )!.ownerId;
      const { definition } = prepareSharedMachineInstrument(
        instrument,
        trackId,
        {
          csdText: cold.startup.csdText,
          dependencySignature,
          machineTables: banks,
        },
        ownerId,
      );
      expect(definition.key).toBe(key);
    }
    expect(cold.startup.csdText).not.toContain('ftgentmp');
    expect(await data.toCSDAsync()).toBe(original);
    const extension = prepareSharedScore(data, { readerExtensionOf: cold.startup });
    if (!extension.eligible) throw new Error(extension.reason);
    expect(extension.startupDependencySignature).toBe(cold.startupDependencySignature);
    expect(extension.startup.csdText).toBe(cold.startup.csdText);

    otherTrack.length = 0;
    const warm = prepareSharedScore(data, { installedMachineTables: banks });
    if (!warm.eligible) throw new Error(warm.reason);
    expect(warm.startup.machineTables).toEqual(banks);
    expect(warm.startupDependencySignature).toBe(cold.startupDependencySignature);
    instrument.setGlobalOrc('giSource_<INSTR_ID> ftgen 0,0,1024,10,1,0.25');
    expect(prepareSharedScore(data, { installedMachineTables: banks })).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/reopen project audio/i),
    });
    expect(prepareSharedScore(data, { installedMachineTables: [] })).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/reopen project audio/i),
    });
    const reopened = prepareSharedScore(data);
    if (!reopened.eligible) throw new Error(reopened.reason);
    expect(reopened.startupDependencySignature).not.toBe(cold.startupDependencySignature);
    expect(reopened.startup.machineTables).toHaveLength(1);
  });

  it('ignores private dependencies when no self note survives and preserves intentional retargeting', () => {
    const { data, group, machine } = createSharedMachineFixture();
    group[0]!.push(machine);
    machine.getBlueSynthBuilder().setAlwaysOnInstrumentText('restart required');
    machine.setNoteText('i1 0 1 220');
    const ordinary = prepareSharedScore(data);
    expect(ordinary).toMatchObject({ eligible: true, events: [{ target: { kind: 'ordinary' } }] });
    machine.setNoteText('i<MACHINE_ID> 0 1 220');
    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('always-on'),
    });
    machine.getBlueSynthBuilder().setAlwaysOnInstrumentText('');
    const retarget = new MultiplyProcessor();
    retarget.setPfield('1');
    retarget.setVal('0');
    const offset = new AddProcessor();
    offset.setPfield('1');
    offset.setVal('2');
    machine.getNoteProcessorChain().addProcessor(retarget);
    machine.getNoteProcessorChain().addProcessor(offset);
    expect(prepareSharedScore(data)).toMatchObject({
      eligible: true,
      events: [{ target: { kind: 'ordinary' }, pfields: [2, 0, 1, 220] }],
    });
  });

  it('uses the request-local external Machine host exactly once and rejects a missing adapter', async () => {
    const { data, group, machine, linked } = createSharedMachineFixture();
    machine.setOutputMode('SCORE');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('EXTERNAL');
    machine.setName('External Generator');
    machine.setCode('café かな');
    machine.setCommandLine('isolated-generator $infile');
    group[0]!.push(linked(2));
    const missing = await prepareSharedScoreAsync(data);
    expect(missing).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/External Generator.*EXTERNAL.*host adapter/),
    });
    const executeExternalMachine = vi.fn().mockResolvedValue('i1 0 1 330');
    const prepared = await prepareSharedScoreAsync(data, { executeExternalMachine });
    if (!prepared.eligible) throw new Error(prepared.reason);
    expect(executeExternalMachine).toHaveBeenCalledExactlyOnceWith({
      commandLine: 'isolated-generator $infile',
      text: 'café かな',
    });
    const replay = await prepareSharedScoreAsync(data, {
      executeExternalMachine,
      readerExtensionOf: prepared.startup,
    });
    if (!replay.eligible) throw new Error(replay.reason);
    expect(replay.events).toEqual(prepared.events);
    expect(executeExternalMachine).toHaveBeenCalledTimes(1);
  });

  it('runs a Java-backed source once for an unchanged Score revision and validates final events', async () => {
    const { data, group, machine, linked } = createSharedMachineFixture();
    machine.setOutputMode('SCORE');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('PYTHON');
    machine.setCode('text emitted by the fixture runtime');
    group[0]!.push(linked(2));
    const evaluateJythonObjectBuilder = vi.fn().mockResolvedValue({
      ok: true,
      result: { scoreText: 'i1 0 1 330' },
    });
    const javaRuntimeClient = {
      evaluateJythonObjectBuilder,
    } as unknown as JavaRuntimeClientContract;
    const first = await prepareSharedScoreAsync(data, { javaRuntimeClient });
    if (!first.eligible) throw new Error(first.reason);
    expect(first.events).toMatchObject([{ startBeat: 2, endBeat: 3 }]);
    const replay = await prepareSharedScoreAsync(data, {
      readerExtensionOf: first.startup,
      javaRuntimeClient,
    });
    if (!replay.eligible) throw new Error(replay.reason);
    expect(replay.events).toEqual(first.events);
    expect(evaluateJythonObjectBuilder).toHaveBeenCalledTimes(1);
    evaluateJythonObjectBuilder.mockResolvedValue({
      ok: true,
      result: { scoreText: 'i99 0 1 330' },
    });
    await expect(prepareSharedScoreAsync(data, { javaRuntimeClient })).resolves.toMatchObject({
      eligible: false,
      reason: expect.stringContaining('enabled instrument'),
    });
  });
});

describe('shared Score preparation', () => {
  it('ignores block-comment openers inside Score line comments', () => {
    const { data, roll } = fixture();
    addNote(roll, 0, 1);
    data.getGlobalOrcSco().setGlobalSco('; marker /*\nc ignored /*\nt 0 123\n; end */');
    const result = prepareSharedScore(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.tempo[0]?.bpm).toBe(123);
  });

  it('keeps time-zero f statements in the shared CSD without changing tempo or dropping ordinary Score setup', () => {
    const { data, instrument, roll } = fixture();
    addNote(roll, 0, 1);
    data.getGlobalOrcSco().setGlobalSco('f101 0 16 10 1\nt 0 120');
    instrument.setGlobalSco('f 102 0.0 16 10 0.5');
    const result = prepareSharedScore(data, { liveOrchestra: {} });
    if (!result.eligible) throw new Error(result.reason);
    expect(result.tempo[0]?.bpm).toBe(120);
    expect(result.startup.liveOrchestra?.definitions.map((d) => d.publicId)).toContain(1);
    expect(result.startup.csdText).toContain('f101 0 16 10 1');
    expect(result.startup.csdText).toContain('f 102 0.0 16 10 0.5');
    expect(prepareRuntimeScore(data).eligible).toBe(false);
    data.getGlobalOrcSco().setGlobalSco('f101 2 16 10 1');
    expect(prepareSharedScore(data).eligible).toBe(false);
  });

  it('leaves stock Score sections, tables, string fields and tied notes intact', () => {
    const { data, instrument } = fixture();
    instrument.setText('Smessage = p4\nprints Smessage');
    data
      .getGlobalOrcSco()
      .setGlobalSco('f 2 0 16 10 1\nt0 90 12 60\ni1 1 -2 "first"\ns\ni1 0 1 "second"');
    const startup = data.toRealtimePlaybackCSD();
    const prepared = prepareSharedStockScore(data, startup);
    if (!prepared.eligible) throw new Error(prepared.reason);
    expect(prepared).toMatchObject({ scoreSource: 'csound', events: [], trackIds: [] });
    expect(prepared.startup.csdText.replace(/^;@blue-.*\n/gm, '')).toBe(startup.csdText);
    expect(prepared.startup.parameters).toBe(startup.parameters);
    expect(prepared.tempo).toEqual([{ beat: 0, bpm: 60, linear: false }]);
    expect(
      prepareSharedStockScore(data, {
        ...startup,
        csdText: startup.csdText.replace('</CsInstruments>', ''),
      }),
    ).toMatchObject({ eligible: false, reason: expect.stringContaining('orchestra is missing') });
  });

  it('maps emitted stock tempo for the selected range without changing the Score', () => {
    const { data } = fixture();
    data.setRenderStartTime(2);
    data.setRenderEndTime(8);
    data.getGlobalOrcSco().setGlobalSco('t 0 90 2 60');
    const startup = data.toRealtimePlaybackCSD();
    const prepared = prepareSharedStockScore(data, startup);
    expect(prepared).toMatchObject({
      eligible: true,
      startBeat: 2,
      endBeat: 8,
      bounded: true,
      tempo: [
        { beat: 0, bpm: 90, linear: false },
        { beat: 2, bpm: 90, linear: true },
        { beat: 4, bpm: 60, linear: true },
      ],
    });
    const group = new TrackLayerGroup();
    group.push(new Track());
    data.getScore().push(group);
    expect(prepareSharedStockScore(data, startup)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('without Tracks'),
    });
  });

  function audioFixture() {
    const { data } = fixture();
    const group = new TrackLayerGroup();
    const track = new Track();
    const clip = new AudioClip();
    const filename = 'original.wav';
    clip.setAudioFile(filename);
    clip.setAudioDuration(4);
    clip.setStartTime(TimePosition.beats(3));
    clip.editTiming(data.getScore().getTimeContext(), {
      kind: 'excerpt',
      startSeconds: 0.25,
      endSeconds: 1.25,
    });
    data.getGlobalOrcSco().setGlobalSco('t 0 120');
    data.getScore().push(group);
    group.push(track);
    track.push(clip);
    const options = {
      layoutManifest: {
        observations: new Map([
          [filename, { filePath: filename, channels: 1 as const, status: 'verified' as const }],
        ]),
        playbackPaths: new Map([[filename, filename]]),
      },
    };
    return { data, track, clip, options };
  }

  it('uses the effective Global Score clock for a bounded Original reader', () => {
    const { data, options } = audioFixture();
    expect(prepareSharedScore(data, options)).toMatchObject({
      eligible: true,
      endBeat: 5,
      events: [{ startBeat: 3, endBeat: 5, readerEntry: { remainingFrames: 44100 } }],
    });
  });

  it('selects the same audio readers for preflight and playback without cropping their intervals', () => {
    const { data, track, clip, options } = audioFixture();
    data.setRenderStartTime(4);
    data.setRenderEndTime(4.5);
    expect(collectSharedScoreAudioReaders(data)).toEqual([clip]);
    expect(prepareSharedScore(data, options)).toMatchObject({
      eligible: true,
      events: [{ startBeat: 3, endBeat: 5, readerEntry: { remainingFrames: 44100 } }],
    });

    track.setMuted(true);
    expect(collectSharedScoreAudioReaders(data)).toEqual([]);
    expect(prepareSharedScore(data)).toMatchObject({ eligible: true, events: [] });
    data.getMixer().setEnabled(true);
    data.getScore().trackLayerMuteSoloMode = 'audio';
    expect(collectSharedScoreAudioReaders(data)).toEqual([clip]);
    expect(prepareSharedScore(data, options)).toMatchObject({
      eligible: true,
      events: [{ reader: true }],
    });

    data.setRenderStartTime(5);
    expect(collectSharedScoreAudioReaders(data)).toEqual([]);
    expect(prepareSharedScore(data)).toMatchObject({ eligible: true, events: [] });
    expect(collectSharedScoreAudioReaders(data, 4)).toEqual([clip]);
  });

  it.each([
    [TimePosition.seconds(1.5), TimeDuration.seconds(1)],
    [TimePosition.time(0, 0, 1, 500), TimeDuration.time(0, 0, 1, 0)],
    [TimePosition.frames(66150), TimeDuration.frames(44100)],
  ])('converts legacy reader positions and durations at Global Score tempo', (start, duration) => {
    const { data, track, clip, options } = audioFixture();
    const legacy = new AudioClip();
    legacy.setAudioFile(clip.getAudioFile());
    legacy.setAudioDuration(4);
    legacy.setStartTime(start);
    legacy.setSubjectiveDuration(duration);
    track.splice(0, 1, legacy);

    expect(prepareSharedScore(data, options)).toMatchObject({
      eligible: true,
      events: [{ startBeat: 3, endBeat: 5, readerEntry: { remainingFrames: 44100 } }],
    });
    expect(data.getScore().getTimeContext().getTempoMap().isEnabled()).toBe(false);
  });

  it('places a seconds-based PianoRoll at the effective Global Score beat', () => {
    const { data, roll } = fixture();
    data.getGlobalOrcSco().setGlobalSco('t 0 120');
    roll.setStartTime(TimePosition.seconds(1.5));
    addNote(roll, 0, 1);

    expect(prepareSharedScore(data)).toMatchObject({
      eligible: true,
      events: [{ startBeat: 3, endBeat: 4 }],
    });
  });

  it('rejects invalid reader fades and processors that would change the path or source offset', () => {
    const { data, track, clip, options } = audioFixture();
    clip.setFadeOut(2);
    expect(prepareSharedScore(data, options)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('fit within the AudioClip pass'),
    });
    clip.setFadeOut(0);
    for (const chain of [track.getNoteProcessorChain(), data.getScore().getNoteProcessorChain()]) {
      const add = new AddProcessor();
      add.setPfield('4');
      add.setVal('1');
      chain.addProcessor(add);
      expect(prepareSharedScore(data, options)).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('Track and Score note processors'),
      });
      chain.clear();
    }
  });

  it('keeps open-ended automation available after the authored notes', () => {
    const { data, roll } = fixture();
    data.getMixer().setEnabled(true);
    data.setRenderStartTime(1);
    data.setRenderEndTime(-1);
    addNote(roll, 1, 1);
    const level = data.getMixer().getMaster().getLevelParameter();
    level.setPoints([
      { time: 0, value: -2 },
      { time: 8, value: 0 },
    ]);
    level.setAutomationEnabled(true);
    const open = prepareSharedScore(data);
    if (!open.eligible) throw new Error(open.reason);
    expect(open.events.some(({ endBeat }) => endBeat >= 8)).toBe(true);
    expect(open.endBeat).toBe(2);

    data.setRenderEndTime(3);
    const bounded = prepareSharedScore(data);
    if (!bounded.eligible) throw new Error(bounded.reason);
    expect(bounded.events.every(({ startBeat }) => startBeat <= 3)).toBe(true);
  });

  it('keeps stock effect automation bound to its original owner through a move, removal and restore', () => {
    const { data } = createSharedPlaybackProject();
    const source = data.getMixer().getSubChannels()[0]!.getPreEffects();
    const destination = data.getMixer().getMaster().getPostEffects();
    const reverb = source[0] as Effect;
    function compile(sharedEffectAutomation?: readonly string[]) {
      const result = prepareSharedScore(data, { liveMixer: { sharedEffectAutomation } });
      if (!result.eligible) throw new Error(result.reason);
      return result;
    }
    const initial = compile();
    const channels = initial.startup.sharedEffectAutomation!;
    expect(channels).toHaveLength(1);
    const notes = (result: typeof initial) =>
      result.events.filter(({ key }) => key.includes(channels[0]!));
    const original = notes(initial);
    expect(original.length).toBeGreaterThan(1);
    const target = original[0]!.pfields[0];
    source.splice(0, 1);
    destination.push(reverb);
    expect(notes(compile(channels))).toEqual(original);
    destination.pop();
    const removed = compile(channels);
    expect(removed.startupDependencySignature).toBe(initial.startupDependencySignature);
    expect(notes(removed)).toEqual([]);
    destination.push(reverb.deepCopy('duplication') as Effect);
    expect(notes(compile(channels))).toEqual([]);
    source.push(reverb);
    reverb.getParameters()[0]!.setResolution(0.05);
    const restored = compile(channels);
    expect(restored.startupDependencySignature).toBe(initial.startupDependencySignature);
    const steps = notes(restored);
    expect(steps.length).toBeGreaterThan(1);
    expect(steps.every(({ pfields }) => pfields[0] === target && pfields[3] === pfields[4])).toBe(
      true,
    );
  });

  it('preserves unscoped and same-target Track ownership, source order, and original fields', () => {
    const { data, roll, instrument } = fixture();
    instrument.setText('aout oscili p5, p4\nouts aout * p1, aout * p3');
    addNote(roll, 2, 0.25);
    const group = new TrackLayerGroup();
    data.getScore().push(group);
    for (const [id, text] of [
      ['first', 'i1.125 2 0.5 220 0.1\ni1 0.25 0.1 110 0.2'],
      ['second', 'i1.125 2 0.25 330 0.3'],
    ]) {
      const track = new Track();
      track.setUniqueId(id!);
      group.push(track);
      const item = new GenericScore();
      item.setTimeBehavior(TimeBehavior.NONE);
      item.setSubjectiveDuration(TimeDuration.beats(8));
      item.setScoreText(text!);
      track.push(item);
    }

    const result = prepareSharedScore(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.trackIds).toEqual(['first', 'second']);
    expect(
      result.events.map(({ trackId, sourceOrder, pfields }) => [
        trackId,
        sourceOrder,
        pfields.slice(0, 3),
      ]),
    ).toEqual([
      ['first', 2, [1, 0.25, 0.1]],
      [null, 0, [1, 2, 0.25]],
      ['first', 1, [1.125, 2, 0.5]],
      ['second', 3, [1.125, 2, 0.25]],
    ]);
    expect(new Set(result.events.map(({ key }) => key)).size).toBe(4);
    expect(result.startup.csdText).toContain('instr 1');
    expect(result.startup.csdText).toContain(
      'p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration',
    );
    expect(result.startup.csdText).toContain('outs aout * p1, aout * p3');
    expect(numericEvents(result.startup.csdText)).toEqual([]);

    group[1]!.setUniqueId('first');
    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('unique Track IDs'),
    });
  });

  it('keeps the pre-override fractional target for a Track note and leaves ordinary Score notes intact', () => {
    const { data, instrument, roll } = fixture();
    instrument.setText('aSignal = p4\nblueMixerOut aSignal, aSignal');
    addNote(roll, 0, 0.125);
    const group = new TrackLayerGroup();
    const track = new Track();
    track.setUniqueId('embedded');
    track.setInstrument(instrument.deepCopy());
    const item = new GenericScore();
    item.setTimeBehavior(TimeBehavior.NONE);
    item.setSubjectiveDuration(TimeDuration.beats(1));
    item.setScoreText('i1.125 0.25 0.125 0.25');
    track.push(item);
    group.push(track);
    data.getScore().push(group);

    const score = prepareSharedScore(data, { liveOrchestra: {} });
    if (!score.eligible) throw new Error(score.reason);
    expect(score.events[0]!.trackTarget).toBeUndefined();
    expect(score.events[1]).toMatchObject({
      trackId: 'embedded',
      pfields: [2.125, 0.25, 0.125, 0.25],
      trackTarget: { originalP1: '1.125', assignable: true },
    });
    expect(item.getScoreText()).toBe('i1.125 0.25 0.125 0.25');

    track.setInstrument(null);
    const cleared = prepareSharedScore(data, { liveOrchestra: {} });
    if (!cleared.eligible) throw new Error(cleared.reason);
    expect(cleared.events[1]).toMatchObject({
      pfields: [1.125, 0.25, 0.125, 0.25],
      trackTarget: { originalP1: '1.125', assignable: true },
    });
  });

  it('keeps native audio reader p-fields independent of Track instrument edits', () => {
    const { data, track, options } = audioFixture();
    const first = prepareSharedScore(data, { ...options, liveOrchestra: {} });
    if (!first.eligible) throw new Error(first.reason);
    const instrument = new GenericInstrument();
    instrument.setText('aSignal = p4\nblueMixerOut aSignal, aSignal');
    track.setInstrument(instrument);
    const next = prepareSharedScore(data, { ...options, liveOrchestra: {} });
    if (!next.eligible) throw new Error(next.reason);
    const [reader] = next.events;
    expect(reader?.reader).toBe(true);
    expect(reader?.trackTarget).toBeUndefined();
    expect(reader?.pfields.slice(1)).toEqual(first.events[0]!.pfields.slice(1));
  });
});

describe('portable runtime Score preparation', () => {
  it('converts the mixer tail from score beats using the effective playback tempo', () => {
    const { data, roll } = fixture();
    data.getMixer().setEnabled(true);
    data.getMixer().setExtraRenderTime(2);
    data.getGlobalOrcSco().setGlobalSco('t 0 120');
    addNote(roll, 0, 2);
    expect(prepared(data)).toMatchObject({ endBeat: 2, tailSeconds: 1 });

    data.getGlobalOrcSco().setGlobalSco('t 0 60 4 120');
    expect(prepared(data)).toMatchObject({ endBeat: 2, tailSeconds: 1.25 });
  });

  it('uses the whole-CSD tempo splice for a bounded mixer tail and a legacy zero end', () => {
    const { data, roll } = fixture();
    data.getMixer().setEnabled(true);
    data.getMixer().setExtraRenderTime(2);
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setTempo(120);
    tempo.setEnabled(true);
    tempo.setTempoPoint(1, 4, 60, CurveType.CONSTANT);
    addNote(roll, 0, 4);

    expect(prepared(data)).toMatchObject({ endBeat: 4, tailSeconds: 2 });
    data.setRenderEndTime(4);
    expect(prepared(data)).toMatchObject({ endBeat: 4, tailSeconds: 1 });

    const legacy = BlueData.loadFromString(
      data.saveToString().replace(/<renderEndTime>[^<]+/, '<renderEndTime>0'),
    );
    expect(legacy.getRenderEndTime()).toBe(0);
    expect(prepared(legacy)).toMatchObject({ endBeat: 4, tailSeconds: 1 });
  });

  it('keeps qualified note generation and editable taps in the same startup', () => {
    const { data, instrument, roll } = fixture();
    const mixer = data.getMixer();
    mixer.setEnabled(true);
    instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
    addNote(roll, 0, 1);
    const source = new Channel();
    source.setName('1');
    mixer.getChannels().push(source);
    const returned = new Channel();
    returned.setName('Return');
    mixer.getSubChannels().push(returned);
    const send = new Send();
    send.setSendChannel('Return');
    const fx = new Effect();
    fx.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * 0.5');
    source.getPreEffects().push(fx, send);

    expect(prepareRuntimeScore(data)).toMatchObject({ eligible: false });
    const started = prepareRuntimeScore(data, { liveMixer: {} });
    if (!started.eligible) throw new Error(started.reason);
    expect(started.events.map((event) => event.pfields.slice(0, 3))).toEqual([[1, 0, 1]]);
    expect(started.startup.liveMixer!.sites[0]!.entries.map((entry) => entry.kind)).toEqual([
      'effect',
      'send',
    ]);

    source.getPreEffects().reverse();
    const moved = prepareRuntimeScore(data, { liveMixer: {} });
    if (!moved.eligible) throw new Error(moved.reason);
    expect(moved.events).toEqual(started.events);
    expect(moved.startupDependencySignature).toBe(started.startupDependencySignature);

    send.setSendChannel('Unknown return');
    expect(prepareRuntimeScore(data, { liveMixer: {} })).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('resolved acyclic'),
    });
  });

  it('keeps full-precision finite events in project coordinates and preserves equal-onset generation order', () => {
    const { data, roll } = fixture();
    addNote(roll, 2, 0.25, 2);
    addNote(roll, 2, 0.25, 0);
    addNote(roll, 0, 0.12345678901234567, 1);
    const { events, startup } = prepared(data);

    const staticEvents = numericEvents(data.toCSD());
    expect(
      events.map(({ pfields }) =>
        pfields.map((value, index) => (index === 2 ? Number(value.toFixed(10)) : value)),
      ),
    ).toEqual(staticEvents);
    expect(events[0]).toMatchObject({ startBeat: 0, endBeat: 0.12345678901234567 });
    expect(events[0]?.pfields[2]).toBe(0.12345678901234567);
    expect(numericEvents(startup.csdText)).toEqual([]);
    expect(new Set(events.map(({ key }) => key)).size).toBe(3);

    data.setRenderStartTime(2);
    data.setRenderEndTime(2.125);
    const bounded = prepared(data);
    expect(bounded).toMatchObject({ startBeat: 2, endBeat: 2.125 });
    expect(bounded.events.map(({ startBeat }) => startBeat)).toEqual([0, 2, 2]);
    expect(bounded.startup.csdText).not.toContain('turnoff');
  });

  it('preserves every numeric field through the stock realtime limit and diagnoses one extra', () => {
    const { data, roll, instrument } = fixture();
    instrument.setText('aout oscili p4, p32767\nouts aout, aout');
    addNote(roll, 0, 1);
    const extraFields = Array.from({ length: 32_767 - 3 }, (_, i) => i - 0.25);
    const template = ['i <INSTR_ID> <START> <DUR>', ...extraFields].join(' ');
    roll.setNoteTemplate(template);
    expect(prepared(data).events[0]?.pfields).toEqual([1, 0, 1, ...extraFields]);
    roll.setNoteTemplate(template + ' 1');
    expect(prepareRuntimeScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('32,767'),
    });
  });

  it.each(['p3', 'p32768', 'p040', 'p4 + p5'])(
    'keeps oscillator operand %s outside qualification',
    (operand) => {
      const { data, instrument } = fixture();
      instrument.setText(`aout oscili ${operand}, p4\nouts aout, aout`);
      expect(prepareRuntimeScore(data)).toMatchObject({
        eligible: false,
        reason: expect.stringContaining('instrument'),
      });
    },
  );

  it('bounds the numeric payload across rolls and charges only emitted repetitions', () => {
    const { data, roll } = fixture();
    roll.setNoteTemplate(
      ['i <INSTR_ID> <START> <DUR>', ...Array<string>(32_767 - 3).fill('1')].join(' '),
    );
    addNote(roll, 0, 0.5);
    addNote(roll, 1, 0.5);
    roll.setTimeBehavior(TimeBehavior.REPEAT);
    roll.setRepeatPoint(TimeDuration.beats(1));
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const other = roll.deepCopy() as PianoRoll;
    other.setSubjectiveDuration(TimeDuration.beats(7));
    (data.getScore()[0] as PolyObject)[0]!.push(other);
    expect(prepared(data).events).toHaveLength(15);
    other.setSubjectiveDuration(TimeDuration.beats(9));
    expect(prepareRuntimeScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('4 MiB'),
    });
  });

  it('qualifies global tempo against the authored order, enabled project tempo, and render start', () => {
    const { data, roll } = fixture();
    addNote(roll, 2, 0.25);
    const global = data.getGlobalOrcSco();
    const project = data.getScore().getTimeContext().getTempoMap();
    project.setEnabled(true);
    global.setGlobalSco('t 0 120');
    expect(prepareRuntimeScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/global.*project tempo/i),
    });

    project.setEnabled(false);
    data.setRenderStartTime(2);
    global.setGlobalSco('t 0 60 4 120');
    expect(prepareRuntimeScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/global.*start/i),
    });
    global.setGlobalSco('t 0 120');
    expect(prepared(data).tempo).toEqual([{ beat: 0, bpm: 120, linear: true }]);
    data.setRenderStartTime(0);
    global.setGlobalSco('t 0 60 4 90 2 120');
    expect(prepareRuntimeScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringMatching(/global.*order/i),
    });
  });

  it.each([
    [2, 4.5, 4],
    [0, 2, 1],
    [1, 3, 2],
    [2, -1, 4],
  ])(
    'routes a project tempo ramp clipped by [%s, %s) to whole-CSD playback',
    (start, end, note) => {
      const { data, roll } = fixture();
      addNote(roll, note, 0.25);
      const tempo = data.getScore().getTimeContext().getTempoMap();
      tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
      tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
      tempo.setEnabled(true);
      data.setRenderStartTime(start);
      data.setRenderEndTime(end);
      expect(prepareRuntimeScore(data)).toMatchObject({
        eligible: false,
        reason: expect.stringMatching(/linear project tempo ramp/i),
      });
    },
  );

  it('admits ranges at tempo points, within constant segments, and with an open end', () => {
    const { data, roll } = fixture();
    addNote(roll, 1, 0.25);
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    tempo.setTempoPoint(2, 8, 90, CurveType.CONSTANT);
    tempo.setEnabled(true);
    // The last note ends inside the ramp, but an open-ended CSD includes its full tempo table.
    expect(prepared(data).endBeat).toBe(1.25);
    for (const [start, end] of [
      [0, 4],
      [4, 6],
      [5, 7],
      [8, 9],
    ] as const) {
      data.setRenderStartTime(start);
      data.setRenderEndTime(end);
      expect(prepared(data)).toMatchObject({ startBeat: start, endBeat: end });
    }
    tempo.setTempoPoint(0, 0, 120, CurveType.LINEAR);
    data.setRenderStartTime(1);
    data.setRenderEndTime(3);
    expect(prepareRuntimeScore(data).eligible).toBe(true);
  });

  it('uses the CSD’s initial tempo for a serialized zero-end range with a project ramp', () => {
    const { data, roll } = fixture();
    addNote(roll, 2, 0.25);
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    tempo.setEnabled(true);
    const legacy = BlueData.loadFromString(
      data
        .saveToString()
        .replace('<renderEndTime>-1</renderEndTime>', '<renderEndTime>0</renderEndTime>'),
    );
    expect(legacy.toCSD()).toMatch(/^t 0 60\.0$/m);
    expect(prepared(legacy)).toMatchObject({
      startBeat: 0,
      endBeat: 2.25,
      tempo: [{ beat: 0, bpm: 60, linear: false }],
    });
  });

  it('resolves meter, seconds, and sample frames with the existing generation context and qualified tempo', () => {
    const { data, roll } = fixture();
    const context = data.getScore().getTimeContext();
    const tempo = context.getTempoMap();
    context.getMeterMap().add(new MeasureMeterPair(2, new Meter(3, 8)));
    roll.setStartTime(TimePosition.bbf(3, 2, 0));
    const secondsRoll = createPianoRoll();
    secondsRoll.setStartTime(TimePosition.seconds(1.75));
    addNote(secondsRoll, 0, 0.25);
    const frameRoll = createPianoRoll();
    frameRoll.setStartTime(TimePosition.frames(44100 * 3));
    addNote(frameRoll, 0, 0.25);
    (data.getScore()[0] as PolyObject)[0]!.push(secondsRoll, frameRoll);
    addNote(roll, 0, 0.25);

    expect(prepared(data).tempo).toEqual([{ beat: 0, bpm: 60, linear: false }]);
    data.getGlobalOrcSco().setGlobalSco('t 0 90 4 100');
    const global = prepared(data);
    expect(global.tempo).toEqual([
      { beat: 0, bpm: 90, linear: true },
      { beat: 4, bpm: 100, linear: true },
    ]);
    expect(global.events.map(({ startBeat }) => startBeat)).toEqual([1.75, 3, 6]);

    tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    tempo.setEnabled(true);
    data.getGlobalOrcSco().setGlobalSco('t 0 60 4 120');
    const project = prepared(data);
    expect(project.tempo).toEqual([
      { beat: 0, bpm: 60, linear: true },
      { beat: 4, bpm: 120, linear: false },
    ]);
    expect(project.events.map(({ startBeat }) => startBeat)).toEqual([2, 4, 6]);
    expect(project.events.map(({ pfields }) => pfields)).toEqual(
      numericEvents(data.toCSD()).sort((first, second) => first[1]! - second[1]!),
    );
    expect(project.startup.csdText).not.toMatch(/^t\s+0/m);
  });

  it('retains Track events behind saved Audio mute and solo gates and honors effective Event mode', () => {
    const data = new BlueData();
    const group = new TrackLayerGroup();
    data.getScore().push(group);
    const channels = [0, 1].map((index) => {
      const track = group.newLayerAt(index);
      const instrument = new GenericInstrument();
      instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
      track.setInstrument(instrument);
      const roll = createPianoRoll();
      addNote(roll, index, 4);
      track.push(roll);
      const channel = new Channel();
      channel.setName(`Track ${index + 1}`);
      channel.setAssociation(track.getUniqueId());
      data.getMixer().getChannels().push(channel);
      return channel;
    });
    const [first, second] = channels;
    first!.setMuted(true);
    const muted = prepared(data);
    const gateFor = (result: typeof muted, index: number) =>
      result.startup.mixerGateBindings?.gates.find(
        (gate) => gate.locator.association === group[index]!.getUniqueId(),
      );
    expect(muted.events.map((event) => event.startBeat)).toEqual([0, 1]);
    expect(gateFor(muted, 0)?.initial).toBe(0);
    expect(gateFor(muted, 1)?.initial).toBe(1);
    for (const bank of gateFor(muted, 0)!.bankSymbols) {
      expect(muted.startup.csdText).toContain(`${bank} init 0`);
    }

    first!.setMuted(false);
    first!.setSolo(true);
    const solo = prepared(data);
    expect(solo.events).toEqual(muted.events);
    expect(solo.startupDependencySignature).toBe(muted.startupDependencySignature);
    expect(gateFor(solo, 0)?.initial).toBe(1);
    expect(gateFor(solo, 1)?.initial).toBe(0);
    first!.setSolo(false);

    group[0]!.setMuted(true);
    second!.setMuted(true);
    expect(prepared(data).events).toEqual(muted.events);
    data.getScore().trackLayerMuteSoloMode = 'event';
    const eventMode = prepared(data);
    expect(eventMode.events).toEqual([muted.events[1]]);
    expect(gateFor(eventMode, 1)?.initial).toBe(0);
    group[0]!.setMuted(false);
    group[1]!.setSolo(true);
    expect(prepared(data).events).toEqual([muted.events[1]]);
    const legacy = BlueData.loadFromString(
      data.saveToString().replace(' trackLayerMuteSoloMode="event"', ''),
    );
    expect(legacy.getScore().trackLayerMuteSoloMode).toBe('event');
    expect(prepared(legacy).events.map((event) => event.startBeat)).toEqual([1]);

    data.getScore().trackLayerMuteSoloMode = 'audio';
    data.getMixer().setEnabled(false);
    const disabled = prepared(data);
    expect(disabled.events).toEqual([muted.events[1]]);
    expect(disabled.startup.mixerGateBindings).toBeUndefined();
  });

  it('keeps Track targeting and object, Track, then Score processor order', () => {
    const { data, roll, instrument } = fixture();
    addNote(roll, 0, 1);
    (data.getScore()[0] as PolyObject)[0]!.length = 0;
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    track.setInstrument(instrument);
    track.push(roll);
    data.getScore().push(group);

    const add = new AddProcessor();
    add.setVal('10');
    roll.getNoteProcessorChain().addProcessor(add);
    const multiply = new MultiplyProcessor();
    multiply.setVal('2');
    track.getNoteProcessorChain().addProcessor(multiply);
    const rootAdd = new AddProcessor();
    rootAdd.setVal('3');
    data.getScore().getNoteProcessorChain().addProcessor(rootAdd);

    const result = prepared(data);
    expect(result.events.map(({ pfields }) => pfields)).toEqual(numericEvents(data.toCSD()));
    expect(result.events[0]?.pfields[0]).toBe(2);
    const authored = roll.getScale().getFrequency(8, 0);
    expect(result.events[0]?.pfields[3]).toBe((authored + 10) * 2 + 3);
    expect(result.startup.csdText).toMatch(/\binstr 1\s/);
    expect(result.startup.csdText).toMatch(/\binstr 2\s/);
  });

  it.each([TimeBehavior.REPEAT, TimeBehavior.REPEAT_CLASSIC])(
    'identifies %s derivations across movement and independent note and placement copies',
    (behavior) => {
      const { data, roll } = fixture();
      const note = addNote(roll, 0.125, 0.25);
      roll.setTimeBehavior(behavior);
      roll.setSubjectiveDuration(TimeDuration.beats(2.5));
      roll.setRepeatPoint(TimeDuration.beats(1));

      const initial = prepared(data);
      const keys = initial.events.map(({ key }) => key);
      expect(initial.events.map(({ pfields }) => pfields)).toEqual(numericEvents(data.toCSD()));
      expect(keys).toHaveLength(3);
      expect(new Set(keys).size).toBe(3);

      note.start = 0.2;
      expect(prepared(data).events.map(({ key }) => key)).toEqual(keys);

      const duplicate = roll.deepCopy() as PianoRoll;
      (data.getScore()[0] as PolyObject)[0]!.push(duplicate);
      const duplicated = prepared(data);
      expect(duplicated.events).toHaveLength(6);
      expect(new Set(duplicated.events.map(({ key }) => key)).size).toBe(6);
      expect(duplicated.events.map(({ key }) => key)).toEqual(expect.arrayContaining(keys));

      roll.setNotes([new PianoNote(note)]);
      expect(
        prepared(data)
          .events.map(({ key }) => key)
          .some((key) => keys.includes(key)),
      ).toBe(false);
    },
  );

  it('preserves a supplied history identity across preparation of detached history copies', () => {
    const { data, roll } = fixture();
    const note = addNote(roll, 0, 1);
    const copy = data.historyCopy();
    const copiedRoll = (copy.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
    const ids = new Map<object, string>([
      [roll, 'placement'],
      [copiedRoll, 'placement'],
      [note, 'note'],
      [copiedRoll.getNotes()[0]!, 'note'],
    ]);
    const getSourceIdentity = (node: object) => ids.get(node)!;
    const initial = prepareRuntimeScore(data, { getSourceIdentity });

    copiedRoll.getNotes()[0]!.duration = 0.5;
    const restored = prepareRuntimeScore(copy, { getSourceIdentity });
    if (!initial.eligible || !restored.eligible)
      throw new Error('Expected qualified history copies');
    expect(restored.events[0]?.key).toBe(initial.events[0]?.key);
    expect(restored.events[0]?.endBeat).toBe(0.5);
  });

  it.each([
    ['named target', ({ roll }: ReturnType<typeof fixture>) => roll.setInstrumentId('voice')],
    [
      'named arrangement instrument',
      ({ data, instrument }: ReturnType<typeof fixture>) => {
        data.getArrangement().addInstrument(instrument.deepCopy(), 'voice');
      },
    ],
    [
      'string instrument template',
      ({ roll }: ReturnType<typeof fixture>) => {
        roll.setNoteTemplate('i "voice" <START> <DUR> <FREQ> 0.1');
      },
    ],
    [
      'negative duration (held note)',
      ({ roll }: ReturnType<typeof fixture>) => addNote(roll, 2, -1),
    ],
    [
      'held/tied template',
      ({ roll }: ReturnType<typeof fixture>) => {
        const note = addNote(roll, 0, 1);
        note.setNoteTemplate('i 1 <START> -1 <FREQ> 0.1');
      },
    ],
    ['zero duration', ({ roll }: ReturnType<typeof fixture>) => addNote(roll, 2, 0)],
    [
      'string field',
      ({ roll }: ReturnType<typeof fixture>) => {
        roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> "value"');
      },
    ],
    [
      'file-backed AudioClip',
      ({ data }: ReturnType<typeof fixture>) => {
        data.getMixer().setPanningEnabled(false);
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        const clip = new AudioClip();
        clip.setAudioFile('/tmp/kick.wav');
        clip.setStartTime(TimePosition.beats(0));
        clip.setSubjectiveDuration(TimeDuration.beats(2));
        track.push(clip);
        data.getScore().push(group);
      },
    ],
    [
      'file-backed AudioFile',
      ({ data }: ReturnType<typeof fixture>) => {
        const audioFile = new AudioFile();
        audioFile.setSoundFileName('/tmp/loop.wav');
        audioFile.setStartTime(TimePosition.beats(0));
        audioFile.setSubjectiveDuration(TimeDuration.beats(2));
        (data.getScore()[0] as PolyObject)[0]!.push(audioFile);
      },
    ],
    [
      'unqualified processor',
      ({ roll }: ReturnType<typeof fixture>) => {
        const processor = new AddProcessor();
        processor.setPfield('2');
        roll.getNoteProcessorChain().addProcessor(processor);
      },
    ],
    [
      'unqualified interpreter code',
      ({ instrument }: ReturnType<typeof fixture>) => {
        instrument.setText('print p2');
      },
    ],
    [
      'unqualified Score object',
      ({ data }: ReturnType<typeof fixture>) => {
        const score = new GenericScore();
        score.setScoreText('i 1 0 -1 440 0.01\ni 1 0 1 440 0.01');
        (data.getScore()[0] as PolyObject)[0]!.push(score);
      },
    ],
    [
      'unqualified global score',
      ({ data }: ReturnType<typeof fixture>) => {
        data.getGlobalOrcSco().setGlobalSco('i 1 0 1 440 0.01');
      },
    ],
  ] as const)(
    'rejects %s and leaves XML, history copy, and static CSD output intact',
    (_name, modify) => {
      const project = fixture();
      addNote(project.roll, 0, 1);
      modify(project);
      const xml = project.data.saveToString();
      const historyXml = project.data.historyCopy().saveToString();
      const csd = project.data.toCSD();
      const diskCsd = project.data.toDiskCSD();

      expect(prepareRuntimeScore(project.data)).toMatchObject({
        eligible: false,
        reason: expect.any(String),
      });
      expect(project.data.saveToString()).toBe(xml);
      expect(project.data.historyCopy().saveToString()).toBe(historyXml);
      expect(project.data.toCSD()).toBe(csd);
      expect(project.data.toDiskCSD()).toBe(diskCsd);
      for (const marker of ['runtimeScore', 'preparedRevision', 'trigger', 'runtimeStatus']) {
        expect(project.data.saveToString()).not.toContain(marker);
        expect(project.data.historyCopy().saveToString()).not.toContain(marker);
      }
    },
  );
});

describe('Runtime Score convergence guards and startup dependency signature', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  function mixerFixture() {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
    data.getArrangement().addInstrument(instrument, '1');
    const channel = new Channel();
    channel.setName('1');
    data.getMixer().getChannels().push(channel);
    const roll = createPianoRoll();
    addNote(roll, 0, 1);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);
    return { data, instrument, channel, roll };
  }

  it('preserves startupDependencySignature across metadata, beat-0 automation, and mixer fader/pan/mute edits while detecting structural changes', () => {
    const { data, instrument, channel } = mixerFixture();
    const initial = prepared(data);

    // Project metadata edits alter startup.csdText comments but preserve startupDependencySignature.
    data.getProjectProperties().title = 'Updated Title';
    data.getProjectProperties().author = 'Updated Author';
    data.getProjectProperties().notes = 'Updated Notes\nLine 2';
    const afterMetadata = prepared(data);
    expect(afterMetadata.startup.csdText).not.toBe(initial.startup.csdText);
    expect(afterMetadata.startupDependencySignature).toBe(initial.startupDependencySignature);

    // Mixer fader, pan, stereo pan mode, pan law/boost, and mute/solo edits preserve startupDependencySignature.
    channel.setLevel(-6);
    channel.setPan(0.25);
    channel.setPanWidth(0.5);
    channel.setDualPanLeft(0.2);
    channel.setDualPanRight(0.8);
    channel.setStereoPanMode('stereoPan');
    data.getMixer().setPanLawDb(-6);
    data.getMixer().setPanOffCenterBoost(true);
    channel.setMuted(true);
    channel.setSolo(true);
    const afterMixerEdits = prepared(data);
    expect(afterMixerEdits.startup.csdText).not.toBe(afterMetadata.startup.csdText);
    expect(afterMixerEdits.startupDependencySignature).toBe(initial.startupDependencySignature);

    // Beat-0 automation value edits alter init values in startup.csdText but preserve startupDependencySignature.
    const levelParam = channel.getLevelParameter();
    levelParam.setAutomationEnabled(true);
    levelParam.setPoints([
      { time: 0, value: -12 },
      { time: 2, value: -3 },
    ]);
    const afterAuto = prepared(data);
    expect(afterAuto.startupDependencySignature).toBe(initial.startupDependencySignature);

    levelParam.setPoints([
      { time: 0, value: -18 },
      { time: 2, value: 0 },
    ]);
    expect(prepared(data).startupDependencySignature).toBe(initial.startupDependencySignature);

    // Structural changes alter startupDependencySignature.
    const baselineSig = initial.startupDependencySignature;

    const headerChanged = mixerFixture();
    headerChanged.data.getProjectProperties().sampleRate = '48000';
    expect(prepared(headerChanged.data).startupDependencySignature).not.toBe(baselineSig);

    const ksmpsChanged = mixerFixture();
    ksmpsChanged.data.getProjectProperties().ksmps = '128';
    expect(prepared(ksmpsChanged.data).startupDependencySignature).not.toBe(baselineSig);

    const routeChanged = mixerFixture();
    const sub = new Channel();
    sub.setName('BusA');
    routeChanged.data.getMixer().getSubChannels().push(sub);
    routeChanged.channel.setOutChannel('BusA');
    expect(prepared(routeChanged.data).startupDependencySignature).not.toBe(baselineSig);

    const instrChanged = mixerFixture();
    instrChanged.instrument.setText('aout oscili p5, p4\nouts aout, aout');
    expect(prepared(instrChanged.data).startupDependencySignature).not.toBe(baselineSig);

    const meteringChanged = prepareRuntimeScore(data, { emitMetering: true });
    if (!meteringChanged.eligible) throw new Error(meteringChanged.reason);
    expect(meteringChanged.startupDependencySignature).not.toBe(baselineSig);

    expect(afterAuto.startup.csdText).toContain('gk_blue_auto');
    expect(data.toCSD()).toContain('<CsoundSynthesizer>');
    expect(data.toDiskCSD()).toContain('<CsoundSynthesizer>');
    expect(instrument.getText()).toContain('blueMixerOut');
  });

  it('validates active automation channel count, point count, channel names, resolutions, and point monotonicity', () => {
    // 256 active channels passes; 257 fails.
    const atLimit = fixture();
    atLimit.data.getMixer().setEnabled(true);
    atLimit.data.getMixer().setPanningEnabled(false);
    for (let i = 0; i < 255; i++) {
      const ch = new Channel();
      ch.setName(`ch${i}`);
      ch.getLevelParameter().setAutomationEnabled(true);
      ch.getLevelParameter().setPoints([
        { time: 0, value: 0 },
        { time: 1, value: -3 },
      ]);
      atLimit.data.getMixer().getChannels().push(ch);
    }
    atLimit.data.getMixer().getMaster().getLevelParameter().setAutomationEnabled(true);
    atLimit.data
      .getMixer()
      .getMaster()
      .getLevelParameter()
      .setPoints([
        { time: 0, value: 0 },
        { time: 1, value: -1 },
      ]);
    expect(prepareRuntimeScore(atLimit.data).eligible).toBe(true);

    const extraChannel = new Channel();
    extraChannel.setName('ch_overflow');
    extraChannel.getLevelParameter().setAutomationEnabled(true);
    extraChannel.getLevelParameter().setPoints([
      { time: 0, value: 0 },
      { time: 1, value: -3 },
    ]);
    atLimit.data.getMixer().getChannels().push(extraChannel);
    expect(prepareRuntimeScore(atLimit.data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('256'),
    });

    // Inactive or <2-point channels do not trigger active limits.
    extraChannel.getLevelParameter().setPoints([{ time: 0, value: -999 }]);
    expect(prepareRuntimeScore(atLimit.data).eligible).toBe(true);

    // 65,536 total points passes; 65,537 fails.
    const pointLimit = mixerFixture();
    const p1 = pointLimit.channel.getLevelParameter();
    p1.setAutomationEnabled(true);
    p1.setPoints(Array.from({ length: 65_536 }, (_, index) => ({ time: index * 0.01, value: 0 })));
    expect(prepareRuntimeScore(pointLimit.data).eligible).toBe(true);

    const p2 = pointLimit.channel.getPanParameter();
    p2.setAutomationEnabled(true);
    p2.setPoints([
      { time: 0, value: 0.5 },
      { time: 1, value: 0.5 },
    ]);
    expect(prepareRuntimeScore(pointLimit.data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('65536'),
    });

    // Non-increasing, negative, and non-finite point times/values fail.
    const badPoints = mixerFixture();
    const bp = badPoints.channel.getLevelParameter();
    bp.setAutomationEnabled(true);
    for (const invalidPoints of [
      [
        { time: 0, value: 0 },
        { time: 0, value: -3 },
      ],
      [
        { time: 2, value: 0 },
        { time: 1, value: -3 },
      ],
      [
        { time: -0.5, value: 0 },
        { time: 1, value: -3 },
      ],
      [
        { time: Number.NaN, value: 0 },
        { time: 1, value: -3 },
      ],
      [
        { time: 0, value: Number.POSITIVE_INFINITY },
        { time: 1, value: -3 },
      ],
    ]) {
      bp.setPoints(invalidPoints);
      expect(prepareRuntimeScore(badPoints.data)).toMatchObject({ eligible: false });
    }

    // Channel name boundaries (63 UTF-8 bytes passes; 64 bytes, empty, NUL, invalid UTF-8 fail).
    const nameCheck = mixerFixture();
    const np = nameCheck.channel.getLevelParameter();
    np.setAutomationEnabled(true);
    np.setPoints([
      { time: 0, value: 0 },
      { time: 1, value: -3 },
    ]);

    vi.spyOn(Parameter.prototype, 'getCompilationVarName').mockReturnValue('a'.repeat(63));
    expect(prepareRuntimeScore(nameCheck.data).eligible).toBe(true);
    vi.restoreAllMocks();

    vi.spyOn(Parameter.prototype, 'getCompilationVarName').mockReturnValue('調'.repeat(21));
    expect(prepareRuntimeScore(nameCheck.data).eligible).toBe(true);
    vi.restoreAllMocks();

    for (const invalidName of ['', 'a'.repeat(64), '調'.repeat(22), 'gk\0bad', 'gk_\uD800']) {
      vi.spyOn(Parameter.prototype, 'getCompilationVarName').mockReturnValue(invalidName);
      expect(prepareRuntimeScore(nameCheck.data)).toMatchObject({ eligible: false });
      vi.restoreAllMocks();
    }

    // Resolution text boundaries (256 canonical ASCII passes; 257 bytes or non-ASCII/non-canonical fails).
    vi.spyOn(Parameter.prototype, 'getResolutionText').mockReturnValue(`1${'0'.repeat(255)}`);
    expect(prepareRuntimeScore(nameCheck.data).eligible).toBe(true);
    vi.restoreAllMocks();

    for (const invalidRes of [`1${'0'.repeat(256)}`, '0.1µ', '1e-7', '']) {
      vi.spyOn(Parameter.prototype, 'getResolutionText').mockReturnValue(invalidRes);
      expect(prepareRuntimeScore(nameCheck.data)).toMatchObject({ eligible: false });
      vi.restoreAllMocks();
    }
  });

  it('validates PianoRoll note templates even when the PianoRoll has 0 notes', () => {
    const emptyValid = fixture();
    expect(prepareRuntimeScore(emptyValid.data).eligible).toBe(true);

    const invalidTemplates = [
      (roll: PianoRoll) => roll.setInstrumentId('voice'),
      (roll: PianoRoll) => roll.setNoteTemplate('i "voice" <START> <DUR> <FREQ> 0.1'),
      (roll: PianoRoll) => roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> "value"'),
      (roll: PianoRoll) => roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <MISSING>'),
    ];
    for (const mutate of invalidTemplates) {
      const emptyInvalid = fixture();
      mutate(emptyInvalid.roll);
      expect(prepareRuntimeScore(emptyInvalid.data)).toMatchObject({ eligible: false });
    }
  });

  it('requires integer sampleRate/ksmps, handles null arrangement instruments, and aligns open-ended render ranges', () => {
    // Reject float sampleRate/ksmps while keeping finite positive float zeroDbFS valid.
    const validFormat = fixture();
    validFormat.data.getProjectProperties().useZeroDbFS = true;
    validFormat.data.getProjectProperties().zeroDbFS = '0.5';
    expect(prepareRuntimeScore(validFormat.data).eligible).toBe(true);

    for (const [field, value] of [
      ['sampleRate', '44100.5'],
      ['ksmps', '64.5'],
      ['sampleRate', '0'],
      ['ksmps', '0'],
      ['zeroDbFS', '0'],
    ] as const) {
      const bad = fixture();
      bad.data.getProjectProperties().useZeroDbFS = true;
      bad.data.getProjectProperties()[field] = value;
      expect(prepareRuntimeScore(bad.data)).toMatchObject({ eligible: false });
    }

    const nullInstr = fixture();
    const assignment = nullInstr.data.getArrangement().getArrangement()[0]!;
    // @ts-expect-error Simulate an unresolved instrument from an untyped caller.
    assignment.instr = null;
    expect(prepareRuntimeScore(nullInstr.data)).toEqual({
      eligible: false,
      reason: 'Runtime Score requires an instrument for arrangement target "1".',
    });

    // Align renderStartTime === 0 && renderEndTime === 0 with open-ended extent.
    const openZero = fixture();
    addNote(openZero.roll, 1, 2.5);
    const openZeroXml = openZero.data
      .saveToString()
      .replace('<renderEndTime>-1</renderEndTime>', '<renderEndTime>0</renderEndTime>');
    const reloadedZero = BlueData.loadFromString(openZeroXml);
    expect(reloadedZero.getRenderStartTime()).toBe(0);
    expect(reloadedZero.getRenderEndTime()).toBe(0);
    expect(prepared(reloadedZero).endBeat).toBe(3.5);

    // Reject invalid finite ranges (renderEnd < startBeat).
    const invalidRange = fixture();
    addNote(invalidRange.roll, 0, 2);
    invalidRange.data.setRenderStartTime(4);
    (invalidRange.data as unknown as { renderEndTime: number }).renderEndTime = 2;
    expect(prepareRuntimeScore(invalidRange.data)).toMatchObject({ eligible: false });

    const invalidZeroEnd = fixture();
    addNote(invalidZeroEnd.roll, 0, 2);
    invalidZeroEnd.data.setRenderStartTime(4);
    (invalidZeroEnd.data as unknown as { renderEndTime: number }).renderEndTime = 0;
    expect(prepareRuntimeScore(invalidZeroEnd.data)).toMatchObject({ eligible: false });
  });
});
