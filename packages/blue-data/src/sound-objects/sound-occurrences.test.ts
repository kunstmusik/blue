import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { prepareSharedScoreAsync } from '../score/runtime-score';
import { CompileData } from '../compile-data';
import { BSBKnob } from '../instruments/blue-synth-builder/bsb-knob';
import { AddProcessor } from '../note-processors/add-processor';
import { PythonProcessor } from '../note-processors/python-processor';
import { setJavaRuntimeClient, type JavaRuntimeClientContract } from '../java-runtime';
import { TimeContext } from '../time/time-context';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { getNotes } from '../utilities/score';
import { AudioFile } from './audio-file';
import { FrozenSoundObject } from './frozen-sound-object';
import { GenericScore } from './generic-score';
import { Instance } from './instance';
import { Machine } from './machine';
import { getExternalCommandExecutor, setExternalCommandExecutor } from './external';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { PatternLayer } from '../score/patterns/pattern-layer';
import { PatternsLayerGroup } from '../score/patterns/patterns-layer-group';
import { createTrackFixture } from '../score/track/track-test-fixtures';
import { PolyObject } from './poly-object';
import { Sound } from './sound';
import { SoundLayer } from './sound-layer';
import { TimeBehavior } from './time-behavior';

function createSound(): Sound {
  const sound = new Sound();
  sound.setSubjectiveDuration(TimeDuration.beats(4));
  const instrument = sound.getBlueSynthBuilder();
  instrument.setName('Occurrence Sound');
  instrument.setInstrumentText('aout oscili <freq>, 440\noutc aout, aout');
  const knob = new BSBKnob();
  knob.objectName = 'freq';
  knob.automationAllowed = true;
  instrument.getGraphicInterface().getRootGroup().addChild(knob);
  const parameter = instrument.getParameters()[0]!;
  parameter.setAutomationEnabled(true);
  parameter.setPoints([
    { time: 0, value: 0 },
    { time: 0.5, value: 0.5 },
    { time: 1, value: 1 },
  ]);
  return sound;
}

function createProject(behavior: TimeBehavior, duration: number) {
  const source = new PolyObject();
  source.setTimeBehavior(TimeBehavior.NONE);
  source.setSubjectiveDuration(TimeDuration.beats(4));
  const layer = new SoundLayer();
  layer.push(createSound());
  source.push(layer);
  const instance = new Instance();
  instance.setSoundObject(source);
  instance.setTimeBehavior(behavior);
  instance.setStartTime(TimePosition.beats(10));
  instance.setSubjectiveDuration(TimeDuration.beats(duration));
  const root = new PolyObject(true);
  const rootLayer = new SoundLayer();
  rootLayer.push(instance);
  root.push(rootLayer);
  const data = new BlueData();
  data.getMixer().setEnabled(false);
  data.getScore().length = 0;
  data.getScore().push(root);
  return { data, layer };
}

function createHybridProject(
  behavior: TimeBehavior,
  duration: number,
  text = 'i<MACHINE_ID> 0 2\ni<MACHINE_ID> 1 2\ni<MACHINE_ID> 2 2',
) {
  const { data, layer } = createProject(behavior, duration);
  const machine = new Machine();
  machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
  machine.setOutputMode('BOTH');
  machine.setScoreMode('CSOUND_SCORE');
  machine.setTimeBehavior(TimeBehavior.NONE);
  machine.setSubjectiveDuration(TimeDuration.beats(4));
  machine.setNoteText(text);
  layer[0] = machine;
  return data;
}

function scoreNotes(csd: string) {
  return getNotes(csd.match(/<CsScore>([\s\S]*?)<\/CsScore>/)![1]);
}

function notesForInstrumentText(csd: string, text: string) {
  const instrumentIds = new Set(
    [...csd.matchAll(/\tinstr ([^\t\n]+)\t;[^\n]*\n([\s\S]*?)\tendin/g)]
      .filter((match) => match[2].includes(text))
      .map((match) => match[1]),
  );
  return scoreNotes(csd)
    .map((note) => note)
    .filter((note) => instrumentIds.has(note.getPField(1)!));
}

describe('Sound occurrence ranges in mixed source graphs', () => {
  it('gives each Pattern cell its own hybrid group in sync and async generation', async () => {
    const data = createHybridProject(TimeBehavior.NONE, 4);
    const root = data.getScore()[0] as PolyObject;
    const source = (root[0][0] as Instance).getSoundObject() as PolyObject;
    const pattern = new PatternLayer();
    pattern.setSoundObject(source[0][0]);
    for (let step = 0; step < 3; step++) pattern.getPatternData().setPattern(step, true);
    const group = new PatternsLayerGroup();
    group.push(pattern);
    data.getScore().length = 0;
    data.getScore().push(group);
    const result = data.toRealtimePlaybackCSD();
    const notes = notesForInstrumentText(result.csdText, 'oscili');
    expect(notes).toHaveLength(9);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(3);
    expect(result.parameters?.filter((parameter) => parameter.getName() === 'freq')).toHaveLength(
      3,
    );
    expect((await data.toRealtimePlaybackCSDAsync()).csdText).toBe(result.csdText);
  });

  it('runs a Pattern Machine Java source once before repeating its hybrid group', async () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setLanguageType('PYTHON');
    machine.setTimeBehavior(TimeBehavior.NONE);
    const evaluate = vi.fn(async () => ({
      ok: true as const,
      result: { scoreText: 'i<MACHINE_ID> 0 1\ni<MACHINE_ID> 1 1' },
    }));
    const compileData = new CompileData();
    setJavaRuntimeClient(compileData, {
      evaluateJythonObjectBuilder: evaluate,
    } as unknown as JavaRuntimeClientContract);
    const layer = new PatternLayer();
    layer.setSoundObject(machine);
    layer.getPatternData().setPattern(0, true);
    layer.getPatternData().setPattern(1, true);
    const group = new PatternsLayerGroup();
    group.push(layer);
    const notes = await group.generateForCSDAsync(new TimeContext(), compileData, 0, -1);
    expect(evaluate).toHaveBeenCalledOnce();
    expect(notes).toHaveLength(4);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(2);
    expect(compileData.getArrangement().size()).toBe(2);
  });

  it('keeps hybrid and file notes when an empty nested Instance prevents range-origin inference', () => {
    const data = createHybridProject(TimeBehavior.NONE, 4);
    const root = data.getScore()[0] as PolyObject;
    const source = (root[0][0] as Instance).getSoundObject() as PolyObject;
    const audio = new AudioFile();
    audio.setSoundFileName('samples/review.wav');
    audio.setCsoundPostCode('outc aChannel1, aChannel2');
    audio.setSubjectiveDuration(TimeDuration.beats(4));
    source[0].push(audio);
    const empty = new GenericScore();
    empty.setScoreText('');
    const nested = new Instance();
    nested.setSoundObject(empty);
    nested.setTimeBehavior(TimeBehavior.NONE);
    source[0].push(nested);
    data.setRenderStartTime(12);
    data.setRenderEndTime(14);
    const csd = data.toCSD();
    expect(
      notesForInstrumentText(csd, 'oscili').map((note) => [
        note.getStartTime(),
        note.getSubjectiveDuration(),
      ]),
    ).toEqual([
      [0, 1],
      [0, 2],
    ]);
    expect(
      notesForInstrumentText(csd, 'diskin2').map((note) => [
        note.getStartTime(),
        note.getSubjectiveDuration(),
        Number(note.getPField(4)),
      ]),
    ).toEqual([[0, 2, 2]]);
  });
  it.each(['layer', 'track'] as const)(
    'retains a NONE-mode hybrid tail when the selected %s range begins after the clip',
    (placement) => {
      const machine = new Machine();
      machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
      machine.setOutputMode('BOTH');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setSubjectiveDuration(TimeDuration.beats(4));
      machine.setNoteText('i<MACHINE_ID> 3 3');
      let data: BlueData;
      if (placement === 'track') {
        const fixture = createTrackFixture({ includeClip: false, includeSoundObject: false });
        data = fixture.data;
        fixture.track.push(machine);
      } else {
        data = new BlueData();
        const root = new PolyObject(true);
        const layer = new SoundLayer();
        layer.push(machine);
        root.push(layer);
        data.getScore().length = 0;
        data.getScore().push(root);
      }
      data.getMixer().setEnabled(false);
      data.setRenderStartTime(5);
      data.setRenderEndTime(6);
      const result = data.toRealtimePlaybackCSD();
      expect(
        notesForInstrumentText(result.csdText, 'oscili').map((note) => [
          note.getStartTime(),
          note.getSubjectiveDuration(),
        ]),
      ).toEqual([[0, 1]]);
      const parameter = result.parameters?.find((value) => value.getName() === 'freq');
      expect(parameter?.getPoints().map((point) => point.value)).toEqual([1, 1]);
    },
  );
  it('scales a shared envelope and preserves its phase during selected playback', async () => {
    const data = createHybridProject(TimeBehavior.SCALE, 8);
    const before = data.saveToString();
    data.setRenderStartTime(12);
    data.setRenderEndTime(16);
    const result = data.toRealtimePlaybackCSD();
    expect((await data.toRealtimePlaybackCSDAsync()).csdText).toBe(result.csdText);
    const notes = notesForInstrumentText(result.csdText, 'oscili');
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 2],
      [0, 4],
      [2, 2],
    ]);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(1);
    expect(
      result.parameters?.find((parameter) => parameter.getName() === 'freq')?.getPoints(),
    ).toEqual([
      { time: 12, value: 0.25 },
      { time: 14, value: 0.5 },
      { time: 16, value: 0.75 },
    ]);
    data.setRenderStartTime(0);
    data.setRenderEndTime(-1);
    expect(data.saveToString()).toBe(before);
  });

  it('keeps envelope phase and speed across partial repetitions and a selected range', () => {
    const data = createHybridProject(TimeBehavior.REPEAT, 10);
    data.setRenderStartTime(12);
    data.setRenderEndTime(19);
    const result = data.toRealtimePlaybackCSD();
    const notes = notesForInstrumentText(result.csdText, 'oscili');
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 1],
      [0, 2],
      [2, 2],
      [3, 2],
      [4, 2],
      [6, 1],
    ]);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(3);
    const curves = result.parameters?.filter((parameter) => parameter.getName() === 'freq') ?? [];
    expect(curves).toHaveLength(3);
    expect(
      curves.map((parameter) => [parameter.getPoints()[0], parameter.getPoints().at(-1)]),
    ).toEqual([
      [
        { time: 12, value: 0.5 },
        { time: 14, value: 1 },
      ],
      [
        { time: 14, value: 0 },
        { time: 18, value: 1 },
      ],
      [
        { time: 18, value: 0 },
        { time: 19, value: 0.25 },
      ],
    ]);
  });

  it('moves the clip envelope by the same normalization offset as a leading-silent Instance', () => {
    const data = createHybridProject(TimeBehavior.NONE, 4, 'i<MACHINE_ID> 1 1\ni<MACHINE_ID> 2 1');
    const result = data.toRealtimePlaybackCSD();
    const notes = notesForInstrumentText(result.csdText, 'oscili');
    expect(notes.map((note) => note.getStartTime())).toEqual([10, 11]);
    const points = result.parameters
      ?.find((parameter) => parameter.getName() === 'freq')
      ?.getPoints();
    expect(points?.[0]).toEqual({ time: 10, value: 0.25 });
    expect(points?.at(-1)).toEqual({ time: 12, value: 0.75 });
  });

  it('keeps classic overlapping repetitions and their partial last group independent', () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText('i<MACHINE_ID> 0 1\ni<MACHINE_ID> 1 3');
    const instance = new Instance();
    instance.setSoundObject(machine);
    instance.setTimeBehavior(TimeBehavior.REPEAT_CLASSIC);
    instance.setRepeatPoint(TimeDuration.beats(2));
    instance.setSubjectiveDuration(TimeDuration.beats(8));
    const compileData = new CompileData();
    const notes = instance.generateForCSD(new TimeContext(), compileData, 0, -1);
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 1],
      [1, 3],
      [2, 1],
      [3, 3],
      [4, 1],
      [5, 3],
      [6, 1],
    ]);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(4);
    const lastId = notes.getNote(6).getPField(1)!;
    const last = compileData.getArrangement().getInstrumentById(lastId) as ReturnType<
      Machine['getBlueSynthBuilder']
    >;
    expect(last.getParameters()[0].getPoints().at(-1)).toEqual({ time: 7, value: 0.25 });
  });

  it('composes nested repetition and scaling without changing group membership', () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText('i<MACHINE_ID> 0 2\ni<MACHINE_ID> 2 2');
    const repeated = new Instance();
    repeated.setSoundObject(machine);
    repeated.setTimeBehavior(TimeBehavior.REPEAT);
    repeated.setRepeatPoint(TimeDuration.beats(4));
    repeated.setSubjectiveDuration(TimeDuration.beats(8));
    const scaled = new Instance();
    scaled.setSoundObject(repeated);
    scaled.setTimeBehavior(TimeBehavior.SCALE);
    scaled.setSubjectiveDuration(TimeDuration.beats(16));
    const compileData = new CompileData();
    const notes = scaled.generateForCSD(new TimeContext(), compileData, 0, -1);
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 4],
      [4, 4],
      [8, 4],
      [12, 4],
    ]);
    expect(notes.getNote(0).getPField(1)).toBe(notes.getNote(1).getPField(1));
    expect(notes.getNote(2).getPField(1)).toBe(notes.getNote(3).getPField(1));
    expect(notes.getNote(0).getPField(1)).not.toBe(notes.getNote(2).getPField(1));
    const first = compileData
      .getArrangement()
      .getInstrumentById(notes.getNote(0).getPField(1)!) as ReturnType<
      Machine['getBlueSynthBuilder']
    >;
    const second = compileData
      .getArrangement()
      .getInstrumentById(notes.getNote(2).getPField(1)!) as ReturnType<
      Machine['getBlueSynthBuilder']
    >;
    expect(first.getParameters()[0].getPoints()).toEqual([
      { time: 0, value: 0 },
      { time: 4, value: 0.5 },
      { time: 8, value: 1 },
    ]);
    expect(second.getParameters()[0].getPoints()).toEqual([
      { time: 8, value: 0 },
      { time: 12, value: 0.5 },
      { time: 16, value: 1 },
    ]);
  });

  it('measures the processed source span before scaling a hybrid envelope', () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.SCALE);
    machine.setSubjectiveDuration(TimeDuration.beats(6));
    machine.setNoteText('i<MACHINE_ID> 0 1\ni<MACHINE_ID> 1 1');
    const processor = new AddProcessor();
    processor.setPfield('2');
    processor.setVal('1');
    machine.getNoteProcessorChain().addProcessor(processor);
    const data = new CompileData();
    const notes = machine.generateForCSD(new TimeContext(), data, 0, -1);
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [2, 2],
      [4, 2],
    ]);
    const instrument = data
      .getArrangement()
      .getInstrumentById(notes.getNote(0).getPField(1)!) as ReturnType<
      Machine['getBlueSynthBuilder']
    >;
    const points = instrument.getParameters()[0].getPoints();
    expect(points[0].time).toBe(2);
    expect(points[0].value).toBeCloseTo(1 / 3);
    expect(points.at(-1)).toEqual({ time: 6, value: 1 });
  });

  it('rejects a nonpositive private source span for scaling or repetition', () => {
    for (const behavior of [TimeBehavior.SCALE, TimeBehavior.REPEAT, TimeBehavior.REPEAT_CLASSIC]) {
      const machine = new Machine();
      machine.setOutputMode('BOTH');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(behavior);
      machine.setNoteText('i<MACHINE_ID> 0 0');
      expect(() => machine.generateForCSD(new TimeContext(), new CompileData(), 0, -1)).toThrow(
        /positive source span/i,
      );
    }
  });

  it('evaluates a generator once per source request even when repeated and range-selected', async () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('SCRIPT');
    machine.setLanguageType('EXTERNAL');
    machine.setCode('source');
    machine.setTimeBehavior(TimeBehavior.NONE);
    const instance = new Instance();
    instance.setSoundObject(machine);
    instance.setTimeBehavior(TimeBehavior.REPEAT);
    instance.setRepeatPoint(TimeDuration.beats(2));
    instance.setSubjectiveDuration(TimeDuration.beats(8));
    const previous = getExternalCommandExecutor();
    const execute = vi.fn(() => 'i<MACHINE_ID> 0 1');
    setExternalCommandExecutor({ execute });
    try {
      const sync = instance.generateForCSD(new TimeContext(), new CompileData(), 3, 7);
      expect(sync).toHaveLength(2);
      expect(execute).toHaveBeenCalledTimes(1);
      const asyncNotes = await instance.generateForCSDAsync(
        new TimeContext(),
        new CompileData(),
        3,
        7,
      );
      expect(asyncNotes.toScoreText()).toBe(sync.toScoreText());
      expect(execute).toHaveBeenCalledTimes(2);
    } finally {
      setExternalCommandExecutor(previous);
    }
  });

  it('keeps the legacy selected-range path for a Score-only Machine', () => {
    const machine = new Machine();
    machine.setOutputMode('SCORE');
    machine.setLanguageType('EXTERNAL');
    machine.setCode('source');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    const layer = new SoundLayer();
    layer.push(machine);
    const previous = getExternalCommandExecutor();
    const execute = vi.fn(() => 'i1 0 1');
    setExternalCommandExecutor({ execute });
    try {
      expect(layer.generateForCSD(new TimeContext(), new CompileData(), 5, 6)).toHaveLength(0);
      expect(execute).not.toHaveBeenCalled();
    } finally {
      setExternalCommandExecutor(previous);
    }
  });

  it('preserves one hybrid group through Python reorder, copy, filter and retarget', async () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText(
      'i<MACHINE_ID> 0 1 10\ni<MACHINE_ID> 1 1 20\ni<MACHINE_ID> 2 1 30\ni1 0 1 40',
    );
    machine.getNoteProcessorChain().addProcessor(new PythonProcessor());
    const process = vi.fn(
      async ({
        notes,
      }: {
        notes: Array<{
          pfields: string[];
          subjectiveDuration: number;
          tied: boolean;
          renderMetadataId?: string;
        }>;
      }) => ({
        ok: true,
        result: {
          notes: [
            notes[2],
            { ...notes[0], pfields: [notes[0].pfields[0], '1.5', '1', '10'] },
            { ...notes[0], pfields: [notes[0].pfields[0], '2.5', '1', '10'] },
            { ...notes[1], pfields: ['7', '1', '1', '20'] },
            notes[3],
          ],
        },
      }),
    );
    const data = new CompileData();
    setJavaRuntimeClient(data, {
      processJythonNoteList: process,
    } as unknown as JavaRuntimeClientContract);
    const group = new TrackLayerGroup();
    const track = group.newLayerAt(0);
    track.setUniqueId('python-track');
    track.push(machine);
    data.setTrackInstrumentId(track.getUniqueId(), 99);
    const notes = await group.generateForCSDAsync(new TimeContext(), data, 0, -1);
    expect(notes.map((note) => note.getPField(1))).toEqual(['1', '1', '1', '7', '99']);
    expect(notes.map((note) => note.getTrackInstrumentTarget())).toEqual([
      'preserve',
      'preserve',
      'preserve',
      'preserve',
      'assignable',
    ]);
    expect(process).toHaveBeenCalledOnce();
    expect(data.getArrangement().getArrangement()).toHaveLength(1);
    const instrument = data.getArrangement().getInstrumentById('1') as ReturnType<
      Machine['getBlueSynthBuilder']
    >;
    const points = instrument.getParameters()[0].getPoints();
    expect(points[0]).toEqual({ time: 1.5, value: 0.375 });
    expect(points.at(-1)).toEqual({ time: 3.5, value: 0.875 });

    const project = new BlueData();
    project.getScore().length = 0;
    project.getScore().push(group);
    project.getMixer().setEnabled(false);
    const ordinary = new GenericInstrument();
    ordinary.setText('outc 0, 0');
    project.getArrangement().addInstrument(ordinary, '1');
    project.getArrangement().addInstrument(ordinary.deepCopy(), '7');
    const prepared = await prepareSharedScoreAsync(project, {
      javaRuntimeClient: { processJythonNoteList: process } as unknown as JavaRuntimeClientContract,
    });
    if (!prepared.eligible) throw new Error(prepared.reason);
    expect(prepared.events).toHaveLength(5);
    expect(new Set(prepared.events.map(({ key }) => key)).size).toBe(5);
    const occurrence = prepared.privateMachinePlan?.occurrences[0];
    expect(prepared.privateMachinePlan?.occurrences).toHaveLength(1);
    expect(occurrence).toMatchObject({
      trackId: 'python-track',
      originBeat: 0,
      spanBeats: 4,
      controls: [
        {
          points: [
            { phase: 0, value: 0 },
            { phase: 0.5, value: 0.5 },
            { phase: 1, value: 1 },
          ],
        },
      ],
    });
    expect(
      prepared.events.filter(({ target }) => target.kind === 'self').map(({ target }) => target),
    ).toEqual(Array.from({ length: 3 }, () => ({ kind: 'self', occurrenceId: occurrence?.id })));
    expect(
      prepared.events
        .filter(({ target }) => target.kind === 'ordinary')
        .map(({ pfields }) => pfields[0]),
    ).toEqual([1, 7]);
  });

  it('forks one private group per repetition without compressing the partial envelope', () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText('i<MACHINE_ID> 0 2\ni<MACHINE_ID> 1 2');
    const instance = new Instance();
    instance.setSoundObject(machine);
    instance.setTimeBehavior(TimeBehavior.REPEAT);
    instance.setRepeatPoint(TimeDuration.beats(4));
    instance.setSubjectiveDuration(TimeDuration.beats(10));
    const data = new CompileData();
    const notes = instance.generateForCSD(new TimeContext(), data, 0, -1);
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 2],
      [1, 2],
      [4, 2],
      [5, 2],
      [8, 2],
      [9, 1],
    ]);
    const ids = notes.map((note) => note.getPField(1)!);
    expect(ids[0]).toBe(ids[1]);
    expect(ids[2]).toBe(ids[3]);
    expect(ids[4]).toBe(ids[5]);
    expect(new Set([ids[0], ids[2], ids[4]]).size).toBe(3);
    expect(data.getArrangement().getArrangement()).toHaveLength(3);
    const last = data.getArrangement().getInstrumentById(ids[4])!;
    const points = (last as ReturnType<Machine['getBlueSynthBuilder']>)
      .getParameters()[0]
      .getPoints();
    expect(points[0]).toEqual({ time: 8, value: 0 });
    expect(points.at(-1)).toEqual({ time: 10, value: 0.5 });
  });

  it('isolates two Track Instances with three repetitions and separate mixer associations', () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText('i<MACHINE_ID> 0 1 10\ni<MACHINE_ID> 1 1 20\ni1 0 1 30');
    const group = new TrackLayerGroup();
    for (const [index, trackId] of ['first-track', 'second-track'].entries()) {
      const track = group.newLayerAt(index);
      track.setUniqueId(trackId);
      const instance = new Instance();
      instance.setSoundObject(machine);
      instance.setTimeBehavior(TimeBehavior.REPEAT);
      instance.setRepeatPoint(TimeDuration.beats(4));
      instance.setSubjectiveDuration(TimeDuration.beats(10));
      track.push(instance);
    }
    const data = new CompileData();
    data.setTrackInstrumentId('first-track', 99);
    data.setTrackInstrumentId('second-track', 100);
    const notes = group.generateForCSD(new TimeContext(), data, 0, -1);
    const self = notes.map((note) => note).filter((note) => note.getPField(4) !== '30');
    const ordinary = notes.map((note) => note).filter((note) => note.getPField(4) === '30');
    expect(self).toHaveLength(12);
    expect(ordinary).toHaveLength(6);
    expect(new Set(self.map((note) => note.getPField(1))).size).toBe(6);
    expect(ordinary.slice(0, 3).map((note) => note.getPField(1))).toEqual(['99', '99', '99']);
    expect(ordinary.slice(3).map((note) => note.getPField(1))).toEqual(['100', '100', '100']);
    const associations = data
      .getArrangement()
      .getArrangement()
      .map(({ instr }) => data.getInstrSourceId(instr));
    expect(associations.filter((value) => value === 'first-track')).toHaveLength(3);
    expect(associations.filter((value) => value === 'second-track')).toHaveLength(3);
  });

  it('shares one private parameter set across overlapping notes in one hybrid occurrence', () => {
    const machine = new Machine();
    machine.setBlueSynthBuilder(createSound().getBlueSynthBuilder().deepCopy('history'));
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText('i<MACHINE_ID> 0 2\ni<MACHINE_ID> 1 2\ni<MACHINE_ID> 2 2');
    const root = new PolyObject(true);
    const layer = new SoundLayer();
    layer.push(machine);
    root.push(layer);
    const project = new BlueData();
    project.getMixer().setEnabled(false);
    project.getScore().length = 0;
    project.getScore().push(root);
    const before = project.saveToString();
    const result = project.toRealtimePlaybackCSD();
    const notes = notesForInstrumentText(result.csdText, 'oscili');
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 2],
      [1, 2],
      [2, 2],
    ]);
    expect(new Set(notes.map((note) => note.getPField(1))).size).toBe(1);
    const parameters = result.parameters?.filter((parameter) => parameter.getName() === 'freq');
    expect(parameters).toHaveLength(1);
    expect(parameters![0].getPoints()).toEqual([
      { time: 0, value: 0 },
      { time: 2, value: 0.5 },
      { time: 4, value: 1 },
    ]);
    expect(project.saveToString()).toBe(before);
  });

  it('does not allocate a private instrument after all self notes are retargeted', () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setNoteText('i<MACHINE_ID> 0 1');
    const processor = new AddProcessor();
    processor.setPfield('1');
    processor.setVal('1');
    machine.getNoteProcessorChain().addProcessor(processor);
    const data = new CompileData();
    const notes = machine.generateForCSD(new TimeContext(), data, 0, -1);
    expect(notes).toHaveLength(1);
    expect(notes.getNote(0).getPField(1)).toBe('2');
    expect(notes.getNote(0).getTrackInstrumentTarget()).toBe('preserve');
    expect(data.getArrangement().getArrangement()).toHaveLength(0);
  });

  it('retains an active Sound when a nested empty Instance prevents range-origin inference', async () => {
    const { data, layer } = createProject(TimeBehavior.NONE, 4);
    const empty = new GenericScore();
    empty.setScoreText('');
    const nested = new Instance();
    nested.setSoundObject(empty);
    nested.setTimeBehavior(TimeBehavior.NONE);
    layer.push(nested);
    data.setRenderStartTime(12);
    data.setRenderEndTime(14);

    const render = data.toRealtimePlaybackCSD();
    expect((await data.toRealtimePlaybackCSDAsync()).csdText).toBe(render.csdText);
    const notes = notesForInstrumentText(render.csdText, 'oscili');
    expect(notes.map((note) => [note.getStartTime(), note.getSubjectiveDuration()])).toEqual([
      [0, 2],
    ]);
    expect(
      render.parameters?.find((parameter) => parameter.getName() === 'freq')?.getPoints(),
    ).toEqual([
      { time: 12, value: 0.5 },
      { time: 14, value: 1 },
    ]);
  });

  it.each([
    { kind: 'audio', behavior: TimeBehavior.NONE, duration: 4, end: 14, expected: [[0, 2, 2]] },
    { kind: 'frozen', behavior: TimeBehavior.NONE, duration: 4, end: 14, expected: [[0, 2, 2]] },
    { kind: 'audio', behavior: TimeBehavior.SCALE, duration: 8, end: 16, expected: [[0, 4, 2]] },
    { kind: 'frozen', behavior: TimeBehavior.SCALE, duration: 8, end: 16, expected: [[0, 4, 2]] },
    {
      kind: 'audio',
      behavior: TimeBehavior.REPEAT,
      duration: 10,
      end: 19,
      expected: [
        [0, 2, 2],
        [2, 4, 0],
        [6, 1, 0],
      ],
    },
    {
      kind: 'frozen',
      behavior: TimeBehavior.REPEAT,
      duration: 10,
      end: 19,
      expected: [
        [0, 2, 2],
        [2, 4, 0],
        [6, 1, 0],
      ],
    },
  ])(
    'preserves mixed $kind seek and duration beside hybrid notes in $behavior',
    async ({ kind, behavior, duration, end, expected }) => {
      const data = createHybridProject(behavior, duration);
      const root = data.getScore()[0] as PolyObject;
      const instance = root[0][0] as Instance;
      const source = instance.getSoundObject() as PolyObject;
      let file: AudioFile | FrozenSoundObject;
      if (kind === 'audio') {
        const audio = new AudioFile();
        audio.setSoundFileName('samples/review.wav');
        audio.setCsoundPostCode('outc aChannel1, aChannel2');
        file = audio;
      } else {
        const frozen = new FrozenSoundObject();
        frozen.setFrozenWaveFileName('samples/review.wav');
        frozen.setNumChannels(2);
        file = frozen;
      }
      file.setSubjectiveDuration(TimeDuration.beats(4));
      source[0].push(file);
      const before = data.saveToString();
      data.setRenderStartTime(12);
      data.setRenderEndTime(end);
      const sync = data.toCSD();
      expect(await data.toCSDAsync()).toBe(sync);
      expect(
        notesForInstrumentText(sync, 'diskin2').map((note) => [
          note.getStartTime(),
          note.getSubjectiveDuration(),
          Number(note.getPField(kind === 'audio' ? 4 : 5)),
        ]),
      ).toEqual(expected);
      data.setRenderStartTime(0);
      data.setRenderEndTime(-1);
      expect(data.saveToString()).toBe(before);
    },
  );

  it.each([
    { kind: 'audio', behavior: TimeBehavior.NONE, duration: 4, end: 14, expected: [[0, 2, 2]] },
    { kind: 'frozen', behavior: TimeBehavior.NONE, duration: 4, end: 14, expected: [[0, 2, 2]] },
    { kind: 'audio', behavior: TimeBehavior.SCALE, duration: 8, end: 16, expected: [[0, 4, 2]] },
    { kind: 'frozen', behavior: TimeBehavior.SCALE, duration: 8, end: 16, expected: [[0, 4, 2]] },
    {
      kind: 'audio',
      behavior: TimeBehavior.REPEAT,
      duration: 10,
      end: 19,
      expected: [
        [0, 2, 2],
        [2, 4, 0],
        [6, 1, 0],
      ],
    },
    {
      kind: 'frozen',
      behavior: TimeBehavior.REPEAT,
      duration: 10,
      end: 19,
      expected: [
        [0, 2, 2],
        [2, 4, 0],
        [6, 1, 0],
      ],
    },
  ])(
    'preserves $kind playback and seek during $behavior Sound range generation',
    async ({ kind, behavior, duration, end, expected }) => {
      const { data, layer } = createProject(behavior, duration);
      let file: AudioFile | FrozenSoundObject;
      if (kind === 'audio') {
        const audio = new AudioFile();
        audio.setSoundFileName('samples/review.wav');
        audio.setCsoundPostCode('outc aChannel1, aChannel2');
        file = audio;
      } else {
        const frozen = new FrozenSoundObject();
        frozen.setFrozenWaveFileName('samples/review.wav');
        frozen.setNumChannels(2);
        file = frozen;
      }
      file.setSubjectiveDuration(TimeDuration.beats(4));
      layer.push(file);
      const original = data.saveToString();
      data.setRenderStartTime(12);
      data.setRenderEndTime(end);

      const sync = data.toCSD();
      const asynchronous = await data.toCSDAsync();
      expect(asynchronous).toBe(sync);
      const disk = data.toDiskCSD();
      expect(await data.toDiskCSDAsync()).toBe(disk);
      for (const csd of [sync, disk]) {
        expect(
          notesForInstrumentText(csd, 'diskin2').map((note) => [
            note.getStartTime(),
            note.getSubjectiveDuration(),
            Number(note.getPField(kind === 'audio' ? 4 : 5)),
          ]),
        ).toEqual(expected);
      }
      data.setRenderStartTime(0);
      data.setRenderEndTime(-1);
      expect(data.saveToString()).toBe(original);
    },
  );
});
