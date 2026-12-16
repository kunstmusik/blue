import { describe, expect, it } from 'vite-plus/test';
import { PythonProcessor } from '../note-processors/python-processor';
import { BlueData } from '../blue-data';
import { AudioClip } from './audio/audio-clip';
import { PolyObject } from '../sound-objects/poly-object';
import { CurveType } from '../time/curve-type';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { GenericScore } from '../sound-objects/generic-score';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { TrackLayerGroup } from './track/track-layer-group';
import { GenericInstrument } from '../instruments/generic-instrument';
import { createAuditionProjectCopy } from './audition-project';
import {
  collectSharedAuditionAudioReaders,
  createSharedAuditionBase,
  prepareSharedAudition,
} from './shared-audition';
import { createNestedSharedAuditionFixture } from './shared-machine-fixtures.test-support';
import { prepareSharedScoreAsync } from './runtime-score';

function scoreAt(name: string, start: number, duration: number): GenericScore {
  const score = new GenericScore();
  score.setName(name);
  score.setScoreText(`i1 0 ${duration} 60`);
  score.setStartTime(TimePosition.beats(start));
  score.setSubjectiveDuration(TimeDuration.beats(duration));
  return score;
}

function repeatingPoly(
  behavior: TimeBehavior.REPEAT | TimeBehavior.REPEAT_CLASSIC,
  duration: number,
  period: number,
  ...children: (GenericScore | PolyObject)[]
): PolyObject {
  const poly = new PolyObject(false);
  poly.setTimeBehavior(behavior);
  poly.setSubjectiveDuration(TimeDuration.beats(duration));
  poly.setRepeatPoint(TimeDuration.beats(period));
  poly.newLayerAt(0).push(...children);
  return poly;
}

function createRepeatFixture(parent: PolyObject): { data: BlueData; group: PolyObject } {
  const data = new BlueData();
  const group = new PolyObject(true);
  group.newLayerAt(0).push(parent);
  data.getScore().splice(0, data.getScore().length, group);
  data.getMixer().setEnabled(false);
  return { data, group };
}

function selectedNoteTimings(csdText: string): number[][] {
  const score = csdText.split('<CsScore>')[1]!;
  return Array.from(score.matchAll(/^i1\s+([\d.]+)\s+([\d.]+)\s+60$/gm), (match) => [
    Number(match[1]),
    Number(match[2]),
  ]);
}

function clipAt(name: string, start: number, duration: number): AudioClip {
  const clip = new AudioClip();
  clip.setName(name);
  clip.setAudioFile('/fixtures/audition.wav');
  clip.setStartTime(TimePosition.beats(start));
  clip.setSubjectiveDuration(TimeDuration.beats(duration));
  return clip;
}

function createConventionalFixture(): {
  data: BlueData;
  selected: GenericScore;
  unselected: GenericScore;
} {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new PolyObject(true);
  const selectedLayer = group.newLayerAt(0);
  selectedLayer.setName('Selected Layer');
  selectedLayer.setMuted(true);
  selectedLayer.setSolo(true);
  const selected = scoreAt('Selected', 2, 3);
  const unselected = scoreAt('Unselected', 0, 1);
  selectedLayer.push(selected, unselected);
  const emptyLayer = group.newLayerAt(1);
  emptyLayer.push(scoreAt('Other Layer', 12, 1));
  data.getScore().push(group);
  data.getMixer().setEnabled(true);
  data.getMixer().setExtraRenderTime(0.5);
  return { data, selected, unselected };
}

function createTrackFixture(): {
  data: BlueData;
  group: TrackLayerGroup;
  selectedScore: GenericScore;
  selectedClip: AudioClip;
} {
  const data = new BlueData();
  data.getMixer().setPanningEnabled(false);
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  const selectedTrack = group.newLayerAt(0);
  selectedTrack.setName('Selected Track');
  selectedTrack.setMuted(true);
  selectedTrack.setSolo(true);
  const instrument = new GenericInstrument();
  instrument.setName('Track-owned audition instrument');
  selectedTrack.setInstrument(instrument);
  const selectedScore = scoreAt('Selected Track Score', 1, 1);
  selectedScore.setScoreText('i7 0 1 61');
  const selectedClip = clipAt('Selected Track Clip', 4, 2);
  const unselectedSibling = scoreAt('Unselected Sibling', 7, 1);
  unselectedSibling.setScoreText('i8 0 1 62');
  selectedTrack.push(selectedScore, selectedClip, unselectedSibling);
  const unselectedTrack = group.newLayerAt(1);
  unselectedTrack.push(scoreAt('Unselected Track Score', 0, 1));
  data.getScore().push(group);
  return { data, group, selectedScore, selectedClip };
}

describe('createAuditionProjectCopy', () => {
  it('keeps selected conventional score objects and derives a one-shot render window', () => {
    const { data, selected, unselected } = createConventionalFixture();
    const sourceXml = data.saveToString();

    const audition = createAuditionProjectCopy(data, [selected]);
    const group = audition.getScore()[0] as PolyObject;

    expect(group).toHaveLength(1);
    expect(group[0]).toHaveLength(1);
    expect(group[0]![0]!.getName()).toBe('Selected');
    expect(group[0]!.isMuted()).toBe(false);
    expect(group[0]!.isSolo()).toBe(false);
    expect(audition.isLoopRendering()).toBe(false);
    expect(audition.getRenderStartTime()).toBe(2);
    expect(audition.getRenderEndTime()).toBe(5.5);
    const render = audition.toRealtimePlaybackCSD();
    expect(render.csdText).toMatch(/i1\s+0(?:\.0)?\s+3\s+60/);
    expect(render.csdText).not.toMatch(/i1\s+0(?:\.0)?\s+1\s+60/);
    expect(unselected.getName()).toBe('Unselected');
    expect(data.saveToString()).toBe(sourceXml);
  });

  it('keeps selected Track sound objects and audio clips while removing unrelated tracks/items', () => {
    const { data, group, selectedScore, selectedClip } = createTrackFixture();

    const audition = createAuditionProjectCopy(data, [selectedScore, selectedClip]);
    const auditionGroup = audition.getScore()[0] as TrackLayerGroup;

    expect(auditionGroup).toHaveLength(1);
    expect(auditionGroup[0]).toHaveLength(2);
    expect(auditionGroup[0]!.map((item) => item.getName())).toEqual([
      'Selected Track Score',
      'Selected Track Clip',
    ]);
    expect(auditionGroup[0]!.isMuted()).toBe(false);
    expect(auditionGroup[0]!.isSolo()).toBe(false);
    expect(auditionGroup[0]!.getInstrument()?.getName()).toBe('Track-owned audition instrument');
    const render = audition.toRealtimePlaybackCSD();
    expect(render.csdText).toMatch(/i\d+\s+0(?:\.0)?\s+1\s+61/);
    expect(render.csdText).not.toMatch(/i\d+\s+0(?:\.0)?\s+1\s+62/);
    expect(group[0]).toHaveLength(3);
  });

  it.each([
    [TimeBehavior.NONE, 10, 11],
    [TimeBehavior.SCALE, 12, 14],
    [TimeBehavior.REPEAT, 10, 19],
  ] as const)(
    'auditions nested %s in project beats without playing siblings',
    (behavior, start, end) => {
      const { data, selected } = createConventionalFixture();
      data.getMixer().setEnabled(false);
      selected.setSubjectiveDuration(TimeDuration.beats(1));
      selected.setScoreText('i1 0 1 60');
      const parent = new PolyObject(false);
      parent.setStartTime(TimePosition.beats(8));
      parent.setSubjectiveDuration(TimeDuration.beats(12));
      parent.setTimeBehavior(behavior);
      if (behavior === TimeBehavior.REPEAT) parent.setRepeatPoint(TimeDuration.beats(4));
      const sibling = scoreAt('Sibling', 5, 1);
      sibling.setScoreText('i1 0 1 62');
      parent.newLayerAt(0).push(selected, sibling);
      (data.getScore()[0] as PolyObject)[0]!.splice(0, 1, parent);
      const audition = createAuditionProjectCopy(data, [selected]);
      expect(audition.getRenderStartTime()).toBe(start);
      expect(audition.getRenderEndTime()).toBe(end);
      const score = audition.toRealtimePlaybackCSD().csdText.split('<CsScore>')[1]!;
      expect(score).toMatch(/i1\s+0(?:\.0)?\s+[12]\s+60/);
      expect(score).not.toMatch(/i1.* 62/);
      if (behavior === TimeBehavior.REPEAT)
        expect(score).toMatch(/i1\s+4\.0\s+1\s+60\s+i1\s+8\.0\s+1\s+60/);
    },
  );

  it.each([
    { behavior: TimeBehavior.REPEAT, start: 4, length: 1, duration: 8 },
    { behavior: TimeBehavior.REPEAT, start: 5, length: 1, duration: 8 },
    { behavior: TimeBehavior.REPEAT, start: 3, length: 1, duration: 3 },
    { behavior: TimeBehavior.REPEAT, start: 3.5, length: 1, duration: 3 },
    { behavior: TimeBehavior.REPEAT, start: 0, length: 1, duration: 0 },
    { behavior: TimeBehavior.REPEAT_CLASSIC, start: 1, length: 5, duration: 4 },
  ] as const)(
    'excludes $behavior child at $start when no cycle plays it',
    ({ behavior, start, length, duration }) => {
      const selected = scoreAt('Excluded', start, length);
      const parent = repeatingPoly(behavior, duration, 4, selected);
      const { data, group } = createRepeatFixture(parent);
      expect(() => createAuditionProjectCopy(data, [selected])).toThrow('no playable render range');

      const audible = scoreAt('Audible', 20, 1);
      group[0]!.push(audible);
      const audition = createAuditionProjectCopy(data, [selected, audible]);
      expect(audition.getRenderStartTime()).toBe(20);
      expect(audition.getRenderEndTime()).toBe(21);
      expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual([[0, 1]]);
    },
  );

  it('auditions clipped repeat cycles through the last playable portion', () => {
    const selected = scoreAt('Overhang', 0.5, 5);
    const parent = repeatingPoly(TimeBehavior.REPEAT, 9, 4, selected);
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(0.5);
    expect(audition.getRenderEndTime()).toBe(9);
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual([
      [0, 3.5],
      [4, 3.5],
      [8, 0.5],
    ]);
  });

  it.each([
    { duration: 9, length: 5, end: 10, starts: [0, 4] },
    { duration: 8, length: 5, end: 6, starts: [0] },
    { duration: 10, length: 2, end: 7, starts: [0, 4] },
    { duration: 11, length: 2, end: 11, starts: [0, 4, 8] },
  ])(
    'auditions classic repetitions of a $length-beat child in $duration beats ending at $end',
    ({ duration, length, end, starts }) => {
      const selected = scoreAt('Selected', 1, length);
      const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, duration, 4, selected);
      const { data } = createRepeatFixture(parent);

      const audition = createAuditionProjectCopy(data, [selected]);
      expect(audition.getRenderStartTime()).toBe(1);
      expect(audition.getRenderEndTime()).toBe(end);
      expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual(
        starts.map((start) => [start, length]),
      );
    },
  );

  it('uses individual inner occurrences when auditioning an enclosing classic tail', () => {
    const selected = scoreAt('Selected', 0, 1);
    const inner = repeatingPoly(TimeBehavior.REPEAT, 6, 2, selected);
    const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, 7, 4, inner);
    parent.setStartTime(TimePosition.beats(8));
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(8);
    expect(audition.getRenderEndTime()).toBe(15);
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual(
      [0, 2, 4, 4, 6].map((start) => [start, 1]),
    );
  });

  it('ends a classic tail at the first selected child that does not fit', () => {
    const first = scoreAt('First', 0.5, 3.5);
    const second = scoreAt('Second', 1, 1);
    const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, 7, 4, first, second);
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [first, second]);
    expect(audition.getRenderStartTime()).toBe(0.5);
    expect(audition.getRenderEndTime()).toBe(4);
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual([
      [0, 3.5],
      [0.5, 1],
    ]);
  });

  it('uses the renderer’s accumulated offsets for fractional classic cycles', () => {
    const selected = scoreAt('Selected', 0, 0.2);
    const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, 1, 0.1, selected);
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderEndTime()).toBeCloseTo(1.1);
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toHaveLength(10);
  });

  it('retains the last whole classic cycle after many fractional offsets', () => {
    const selected = scoreAt('Selected', 0, 0.2);
    const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, 110, 0.1, selected);
    const { data } = createRepeatFixture(parent);

    // The renderer adds 0.1 repeatedly. Its 1100th boundary falls just below 110,
    // so the last whole cycle starts at about 109.9 and overhangs by 0.1.
    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderEndTime()).toBeCloseTo(110.1);
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toHaveLength(1100);
  });

  it('auditions classic notes that all start after their enclosing objects end', async () => {
    const selected = scoreAt('Late', 10, 1);
    const inner = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, 9, 4, selected);
    const outer = new PolyObject(false);
    outer.setTimeBehavior(TimeBehavior.NONE);
    outer.setStartTime(TimePosition.beats(6));
    outer.setSubjectiveDuration(TimeDuration.beats(9));
    outer.newLayerAt(0).push(inner);
    const { data } = createRepeatFixture(outer);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(16);
    expect(audition.getRenderEndTime()).toBe(21);
    const timings = [
      [0, 1],
      [4, 1],
    ];
    expect(selectedNoteTimings(audition.toRealtimePlaybackCSD().csdText)).toEqual(timings);
    expect(selectedNoteTimings((await audition.toRealtimePlaybackCSDAsync()).csdText)).toEqual(
      timings,
    );

    data.setRenderStartTime(16);
    data.setRenderEndTime(21);
    expect(selectedNoteTimings(data.toRealtimePlaybackCSD().csdText)).toEqual([]);
  });

  it('derives a large classic window without visiting intermediate full cycles', () => {
    const selected = scoreAt('Selected', 1, 5);
    const duration = 2 ** 40 + 1;
    const parent = repeatingPoly(TimeBehavior.REPEAT_CLASSIC, duration, 4, selected);
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(1);
    expect(audition.getRenderEndTime()).toBe(duration + 1);
  });

  it('only projects inner cycles whose starts can survive an enclosing clipped repeat', () => {
    const selected = scoreAt('Selected', 0, 1);
    const inner = repeatingPoly(TimeBehavior.REPEAT, 2 ** 40, 2, selected);
    const parent = repeatingPoly(TimeBehavior.REPEAT, 9, 4, inner);
    const { data } = createRepeatFixture(parent);

    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(0);
    expect(audition.getRenderEndTime()).toBe(9);
  });

  it('rejects cycle counts beyond the available numeric precision', () => {
    const selected = scoreAt('Selected', 0, 1);
    const parent = repeatingPoly(TimeBehavior.REPEAT, 1, Number.EPSILON / 4, selected);
    const { data } = createRepeatFixture(parent);

    expect(() => createAuditionProjectCopy(data, [selected])).toThrow('repeat period too small');
  });

  it('auditions a nested selection with a seconds-based parent in project tempo', () => {
    const { data, selected } = createConventionalFixture();
    const group = data.getScore()[0] as PolyObject;
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setTempoPoint(0, 0, 120, CurveType.CONSTANT);
    tempo.setEnabled(true);
    const parent = new PolyObject(false);
    parent.setStartTime(TimePosition.seconds(4));
    parent.setSubjectiveDuration(TimeDuration.beats(6));
    parent.setTimeBehavior(TimeBehavior.NONE);
    parent.newLayerAt(0).push(selected);
    group[0]!.splice(0, 1, parent);
    const audition = createAuditionProjectCopy(data, [selected]);
    expect(audition.getRenderStartTime()).toBe(10);
    expect(audition.toRealtimePlaybackCSD().csdText).toMatch(/i\d+\s+0(?:\.0)?\s+3\s+60/);
  });

  it('creates independent disposable copies that remain serializable', () => {
    const { data, selected } = createConventionalFixture();
    const first = createAuditionProjectCopy(data, [selected]);
    const second = createAuditionProjectCopy(data, [selected]);
    const firstSelected = (first.getScore()[0] as PolyObject)[0]![0]!;

    firstSelected.setName('Changed only in first audition');
    expect((second.getScore()[0] as PolyObject)[0]![0]!.getName()).toBe('Selected');
    expect(selected.getName()).toBe('Selected');
    expect(first.saveToString()).toContain('Changed only in first audition');
    expect(data.saveToString()).not.toContain('Changed only in first audition');
  });

  it('keeps auditions of Track audio clips audible when the mixer is disabled', () => {
    const { data, selectedClip } = createTrackFixture();
    data.getMixer().setEnabled(false);

    const audition = createAuditionProjectCopy(data, [selectedClip]);
    const csd = audition.toRealtimePlaybackCSD().csdText;

    expect(csd).toMatch(/i\d+\s+0(?:\.0)?\s+2\s+"\/fixtures\/audition\.wav"/);
    expect(csd).toContain('outc aDirectL, aDirectR');
    expect(csd).not.toContain('ga_bluemix_');
    expect(csd).not.toContain('ga_bluesub_');
    expect(csd).not.toContain('BlueMixer');
  });

  it('routes auditioned Track audio clips to the Master sub-channel when the track has no mixer channel', () => {
    const { data, selectedClip } = createTrackFixture();
    data.getMixer().setEnabled(true);

    const audition = createAuditionProjectCopy(data, [selectedClip]);
    const csd = audition.toRealtimePlaybackCSD().csdText;

    expect(csd).toMatch(/i\d+\s+0(?:\.0)?\s+2\s+"\/fixtures\/audition\.wav"/);
    expect(csd).toContain('ga_bluesub_Master_0');
    expect(csd).toContain('ga_bluesub_Master_1');
    expect(csd).not.toMatch(/ga_bluemix_\d+_\d/);
    expect(csd).toContain('BlueMixer');
  });
});

describe('shared audition', () => {
  it('retains the Track catalog and original sibling geometry, and integrates both endpoints', async () => {
    const { data, selected, selectedTrack, otherTrack, leadingSilence } =
      createNestedSharedAuditionFixture();
    const result = await prepareSharedAudition(data, [leadingSilence, selected]);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.trackIds).toEqual([selectedTrack.getUniqueId(), otherTrack.getUniqueId()]);
    expect(result.startBeat).toBe(0);
    expect(result.endBeat).toBe(6);
    expect(result.durationSeconds).toBeCloseTo(4.875, 9);
    expect(result.tailSeconds).toBe(0.3046875);
    expect(result.events).toHaveLength(1);
    expect(result.events[0]).toMatchObject({
      trackId: selectedTrack.getUniqueId(),
      startBeat: 4,
      endBeat: 6,
    });
    expect(result.timedEvents[0]).toMatchObject({ startSeconds: 3.5, endSeconds: 4.875 });
    expect(selectedTrack.isMuted()).toBe(true);
    expect(otherTrack.isSolo()).toBe(true);
  });

  it('keeps an unselected Track route without evaluating its processors', async () => {
    const { data, selected, otherTrack } = createNestedSharedAuditionFixture();
    const processor = new PythonProcessor();
    otherTrack.getNoteProcessorChain().addProcessor(processor);
    const result = await prepareSharedAudition(data, [selected]);
    if (!result.eligible) throw new Error(result.reason);
    expect(result.trackIds).toContain(otherTrack.getUniqueId());
    expect(otherTrack.getNoteProcessorChain().getProcessors()).toEqual([processor]);
  });

  it('retains startup tables following a multiline comment on a tempo line', () => {
    const data = new BlueData();
    const score = 't 0 120 /* hide this text\n*/ f10 0 16 2 1';
    data.getGlobalOrcSco().setGlobalSco(score);
    const base = createSharedAuditionBase(data);
    expect(base.getGlobalOrcSco().getGlobalSco()).toBe('f10 0 16 2 1');
    expect(base.getScore().getTimeContext().getTempoMap().getTempo()).toBe(120);
    expect(data.getGlobalOrcSco().getGlobalSco()).toBe(score);
  });

  it('prepares a selected reader using the integrated tempo duration', async () => {
    const { data, selectedTrack } = createNestedSharedAuditionFixture();
    const clip = clipAt('Selected media', 2, 3);
    selectedTrack.push(clip);
    expect(collectSharedAuditionAudioReaders(data, [clip])).toEqual([clip]);
    const filePath = clip.getAudioFile();
    const result = await prepareSharedAudition(data, [clip], {
      layoutManifest: {
        observations: new Map([
          [filePath, { filePath, status: 'verified', channels: 2, duration: 6 }],
        ]),
        playbackPaths: new Map([[filePath, filePath]]),
      },
    });
    if (!result.eligible) throw new Error(result.reason);
    expect(result.durationSeconds).toBe(2.34375);
    expect(result.events).toMatchObject([
      {
        startBeat: 2,
        endBeat: 5,
        reader: true,
        readerEntry: { entryFrame: 0, renderedEnd: 103359 },
      },
    ]);
  });

  it('rejects stale and duplicate selections and completes a silent valid range', async () => {
    const { data, selected, leadingSilence } = createNestedSharedAuditionFixture();
    await expect(prepareSharedAudition(data, [selected, selected])).resolves.toMatchObject({
      eligible: false,
      reason: expect.stringContaining('duplicate'),
    });
    await expect(prepareSharedAudition(data, [selected.deepCopy()])).resolves.toMatchObject({
      eligible: false,
      reason: expect.stringContaining('current project'),
    });
    await expect(prepareSharedAudition(data, [leadingSilence])).resolves.toMatchObject({
      eligible: true,
      startBeat: 0,
      endBeat: 1,
      events: [],
      tailSeconds: 0.4609375,
    });
  });

  it('prepares a silent ramp-project base with the same startup and no Score scripts', async () => {
    const { data, selected } = createNestedSharedAuditionFixture();
    const base = await prepareSharedScoreAsync(createSharedAuditionBase(data));
    const audition = await prepareSharedAudition(data, [selected]);
    if (!base.eligible) throw new Error(base.reason);
    if (!audition.eligible) throw new Error(audition.reason);
    expect(base.events).toEqual([]);
    expect(base.startupDependencySignature).toEqual(audition.startupDependencySignature);
  });

  it('collapses a selected descendant under its selected ancestor', async () => {
    const { data, parent, selected, unselected } = createNestedSharedAuditionFixture();
    unselected.setJavaScriptCode('score = "";');
    const ancestor = await prepareSharedAudition(data, [parent]);
    const redundant = await prepareSharedAudition(data, [parent, selected]);
    if (!ancestor.eligible) throw new Error(ancestor.reason);
    if (!redundant.eligible) throw new Error(redundant.reason);
    expect(redundant.endBeat).toBe(ancestor.endBeat);
    expect(redundant.events).toEqual(ancestor.events);
  });
});
