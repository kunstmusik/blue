import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { AddProcessor } from '../note-processors/add-processor';
import { JMask } from '../sound-objects/j-mask';
import { Constant, Random } from '../sound-objects/jmask-support';
import { PatternObject } from '../sound-objects/pattern-object';
import { Pattern } from '../sound-objects/pattern/pattern';
import { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TrackerObject } from '../sound-objects/tracker-object';
import { Track } from '../sound-objects/tracker/track';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { prepareSharedScore } from './runtime-score';
import { MAX_RUNTIME_SCORE_EVENTS } from './runtime-score-provenance';
import { Track as ScoreTrack } from './track/track';
import { TrackLayerGroup } from './track/track-layer-group';
import '../sound-objects/register-sound-object-types';

function fixture() {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setText('aSignal oscili p5, p4\nouts aSignal, aSignal');
  data.getArrangement().addInstrument(instrument, '1');
  data.getMixer().setEnabled(false);
  const layer = (data.getScore()[0] as PolyObject)[0]!;
  return { data, layer };
}

function patternObject(): PatternObject {
  const object = new PatternObject();
  object.setTime(1, 4);
  const row = new Pattern(4);
  row.values[1] = true;
  row.patternScore = 'i1 0 0.25 440 0.1';
  object.addPattern(row);
  object.setStartTime(TimePosition.beats(2));
  object.setSubjectiveDuration(TimeDuration.beats(2));
  return object;
}

function trackerObject(): TrackerObject {
  const object = new TrackerObject();
  const track = new Track();
  track.setInstrumentId('1');
  object.getTracks().setSteps(4);
  object.getTracks().addTrack(track);
  track.getTrackerNote(2).setValue(1, '660');
  track.getTrackerNote(2).setValue(2, '0.25');
  object.setStartTime(TimePosition.beats(2));
  object.setSubjectiveDuration(TimeDuration.beats(2));
  object.setRepeatPoint(TimeDuration.beats(1));
  return object;
}

describe('Generated SoundObjects in shared playback', () => {
  it.each([
    [
      'PatternObject',
      patternObject,
      [
        [1, 2.25, 0.25, 441, 0.1],
        [1, 3.25, 0.25, 441, 0.1],
      ],
    ],
    [
      'TrackerObject',
      trackerObject,
      [
        [1, 2.5, 0.5, 661, 0.25],
        [1, 3.5, 0.5, 661, 0.25],
      ],
    ],
  ] as const)('matches ordinary Csound playback for %s', (_name, makeObject, expected) => {
    const { data, layer } = fixture();
    const object = makeObject();
    const add = new AddProcessor();
    add.setPfield('4');
    add.setVal('1');
    object.getNoteProcessorChain().addProcessor(add);
    layer.push(object);

    const before = data.saveToString();
    const ordinary = data.toRealtimePlaybackCSD().csdText;
    const ordinaryScore = ordinary.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
    const expectedFromCsd = Array.from(ordinaryScore.matchAll(/^i\s*(1\s+[^\n]+)$/gm), ([, row]) =>
      row!.split(/\s+/).map(Number),
    );
    expect(expectedFromCsd).toEqual(expected);

    const shared = prepareSharedScore(data);
    if (!shared.eligible) throw new Error(shared.reason);
    expect(shared.events.map(({ pfields }) => pfields)).toEqual(expectedFromCsd);
    expect(shared.events.map(({ trackId }) => trackId)).toEqual([null, null]);
    expect(new Set(shared.events.map(({ key }) => key)).size).toBe(2);
    expect(data.saveToString()).toBe(before);
  });

  it('prepares seeded JMask notes in ordinary generation order and bounds dense output', () => {
    const { data, layer } = fixture();
    const mask = new JMask();
    mask.setTimeBehavior(TimeBehavior.NONE);
    mask.setSubjectiveDuration(TimeDuration.beats(4));
    mask.setSeedUsed(true);
    mask.setSeed(42);
    const field = mask.getField();
    const step = new Random();
    step.min = 0.5;
    step.max = 1;
    field.getParameter(1).setGenerator(step);
    layer.push(mask);
    const original = data.saveToString();
    const ordinary =
      data.toRealtimePlaybackCSD().csdText.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
    const expected = Array.from(ordinary.matchAll(/^i\s*(1\s+[^\n]+)$/gm), ([, row]) =>
      row!.split(/\s+/).map(Number),
    );
    expect(expected.length).toBeGreaterThan(3);
    const result = prepareSharedScore(data);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.events.map((event) => event.pfields)).toEqual(expected);
    expect(data.saveToString()).toBe(original);
    const dense = new Constant();
    dense.value = 0.000001;
    field.getParameter(1).setGenerator(dense);
    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('event capacity'),
    });
  });

  it('limits generated Pattern repetitions before materializing the occurrences', () => {
    const { data, layer } = fixture();
    const object = patternObject();
    object.setTimeBehavior(TimeBehavior.REPEAT_CLASSIC);
    object.setRepeatPoint(TimeDuration.beats(1 / MAX_RUNTIME_SCORE_EVENTS));
    layer.push(object);

    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('repetition exceeds'),
    });
  });

  it('retargets generated notes to the owning Track instrument', () => {
    const { data } = fixture();
    const track = new ScoreTrack();
    track.setUniqueId('pattern-and-tracker');
    const instrument = new GenericInstrument();
    instrument.setText('aSignal oscili p5, p4\nblueMixerOut aSignal, aSignal');
    track.setInstrument(instrument);
    const group = new TrackLayerGroup();
    group.push(track);
    data.getScore().push(group);
    track.push(patternObject(), trackerObject());

    const shared = prepareSharedScore(data, { liveOrchestra: {} });
    if (!shared.eligible) throw new Error(shared.reason);
    expect(shared.events).toHaveLength(4);
    for (const event of shared.events) {
      expect(event).toMatchObject({
        trackId: 'pattern-and-tracker',
        reader: false,
        trackTarget: { originalP1: '1', assignable: true },
      });
      expect(event.pfields[0]).toBe(2);
    }
  });

  it('limits notes expanded from active Pattern steps before applying time behavior', () => {
    const { data, layer } = fixture();
    const object = new PatternObject();
    object.setTime(1, MAX_RUNTIME_SCORE_EVENTS + 1);
    object.setTimeBehavior(TimeBehavior.NONE);
    const row = new Pattern(MAX_RUNTIME_SCORE_EVENTS + 1);
    row.values.fill(true);
    row.patternScore = 'i1 0 0.25 440 0.1';
    object.addPattern(row);
    layer.push(object);

    expect(prepareSharedScore(data)).toMatchObject({
      eligible: false,
      reason: expect.stringContaining('exceed the available event capacity'),
    });
  });
});
