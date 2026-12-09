import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { AudioClip } from '../score/audio/audio-clip';
import { createAudioLayoutManifest } from '../score/audio/audio-layout';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { PianoRoll } from '../sound-objects/piano-roll';
import { CurveType } from '../time/curve-type';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { prepareClipPlacement, previewClipPlacement } from './scene-placement';

function audio(duration: TimeDuration, file = 'media/cymbal.wav') {
  const item = new AudioClip();
  item.setAudioFile(file);
  item.setAudioDuration(12);
  item.setFileStartTime(1.5);
  item.setNumChannels(2);
  item.setSubjectiveDuration(duration);
  return item;
}

function fixture() {
  const data = new BlueData();
  const group = new TrackLayerGroup();
  group.setName('Band');
  data.getScore().push(group);
  const tracks = ['Drums', 'Bass', 'Cymbal', 'Stop', 'Empty'].map((name, index) => {
    const track = group.newLayerAt(index);
    track.setName(name);
    return track;
  });
  const clips = data.getClips();
  const scene = clips.addScene();
  function put(index: number, beats: number, mode: 'oneShot' | 'loop') {
    const item = new PianoRoll();
    item.setSubjectiveDuration(TimeDuration.beats(beats));
    clips.setCell(scene.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: tracks[index]!.getUniqueId(),
      id: `clip-${index}`,
      mode,
      item,
    });
    return item;
  }
  function setAudio(index: number, item: AudioClip, mode: 'oneShot' | 'loop') {
    clips.setCell(scene.id, {
      kind: 'clip',
      groupId: group.getUniqueId(),
      trackId: tracks[index]!.getUniqueId(),
      id: `clip-${index}`,
      mode,
      item,
    });
  }
  function preview(durationBeats?: number, startBeat = 16, clipId?: string) {
    return previewClipPlacement(data, { sceneId: scene.id, startBeat, durationBeats, clipId });
  }
  clips.setCell(scene.id, {
    kind: 'stop',
    groupId: group.getUniqueId(),
    trackId: tracks[3]!.getUniqueId(),
  });
  return { data, scene, tracks, put, setAudio, preview };
}

describe('finite scene placement', () => {
  it('blocks placement when later Score edits make a destination address ambiguous', () => {
    const { data, tracks, put, scene } = fixture();
    put(0, 2, 'oneShot');
    const group = data.getScore()[1] as TrackLayerGroup;
    group.newLayerAt(group.length).setUniqueId(tracks[0]!.getUniqueId());
    const result = prepareClipPlacement(data, { sceneId: scene.id, startBeat: 4 });
    expect(result.preview.blockers).toEqual(
      expect.arrayContaining([expect.stringContaining('ambiguous')]),
    );
    expect(result.placements).toEqual([]);
  });
  it('places beat and second durations on their own Tracks from the explicit scene beat', () => {
    const { data, preview, put, setAudio } = fixture();
    put(0, 4, 'loop');
    put(1, 16, 'oneShot');
    const seconds = TimeDuration.seconds(1);
    setAudio(2, audio(seconds), 'oneShot');
    const plan = preview(undefined, 16.25);
    expect(plan).toMatchObject({
      startBeat: 16.25,
      durationBeats: 16,
      endBeat: 32.25,
      blockers: [],
    });
    expect(
      plan.tracks.map((track) => [track.trackName, track.intervals.map((row) => row.startBeat)]),
    ).toEqual([
      ['Drums', [16.25, 20.25, 24.25, 28.25]],
      ['Bass', [16.25]],
      ['Cymbal', [16.25]],
    ]);
    expect(plan.tracks[2]?.intervals).toEqual([
      {
        startBeat: 16.25,
        endBeat: 16.25 + seconds.toBeats(data.getScore().getTimeContext()),
        partial: false,
      },
    ]);
    expect(preview(undefined, 16, 'clip-2').tracks.map((track) => track.trackName)).toEqual([
      'Cymbal',
    ]);
  });

  it('reports positive overlap on any Track and allows touching intervals or unused one-shot time', () => {
    const { data, scene, preview, put, tracks } = fixture();
    put(0, 4, 'loop');
    put(4, 1, 'oneShot');
    const existing = audio(TimeDuration.beats(2));
    existing.setStartTime(TimePosition.beats(17));
    tracks[4]!.push(existing);
    expect(preview(8).blockers).toEqual([]);
    existing.setStartTime(TimePosition.beats(16.5));
    const result = prepareClipPlacement(data, {
      sceneId: scene.id,
      startBeat: 16,
      durationBeats: 8,
    });
    expect(result.preview.blockers[0]).toMatch(/Empty.*overlap/i);
    expect(result.placements).toEqual([]);
    expect(tracks[0]).toHaveLength(0);
  });

  it('rejects arbitrary partials and writes an independent zero-fade audio prefix', () => {
    const { data, scene, preview, put, setAudio, tracks } = fixture();
    put(0, 3, 'loop').setName('Broken rhythm');
    expect(preview(4).blockers[0]).toMatch(/Band \/ Drums.*Broken rhythm.*beat 20.*6 beats/);
    const source = audio(TimeDuration.beats(3));
    source.setLooping(null, false);
    setAudio(0, source, 'loop');
    const result = prepareClipPlacement(data, {
      sceneId: scene.id,
      startBeat: 0,
      durationBeats: 4,
    });
    expect(result.preview.blockers).toEqual([]);
    const [first, last] = result.placements;
    expect(first?.track).toBe(tracks[0]);
    expect(first?.item).not.toBe(source);
    expect(first?.item.getSubjectiveDuration()).toBe(source.getSubjectiveDuration());
    const prefix = last!.item as AudioClip;
    const context = data.getScore().getTimeContext();
    expect(prefix.getStartTime().toBeats(context)).toBe(3);
    expect(prefix.getSubjectiveDuration().toBeats(context)).toBe(1);
    expect([
      prefix.getAudioFile(),
      prefix.getFileStartTime(),
      prefix.getAudioDuration(),
      prefix.getNumChannels(),
      prefix.isLooping(),
    ]).toEqual(['media/cymbal.wav', 1.5, 12, 2, false]);
    expect(source.getSubjectiveDuration().toBeats(context)).toBe(3);
    source.setFadeOut(0.1);
    expect(preview(4).blockers[0]).toMatch(/Drums.*partial/i);
  });

  it('identifies an unnamed reopened clip by its type and suggests a whole cycle', () => {
    const { data, scene, put } = fixture();
    put(0, 3, 'loop').setName('');
    const reopened = BlueData.loadFromString(data.saveToString());
    const clip = reopened
      .getClips()
      .getScene(scene.id)
      ?.cells.find((cell) => cell.kind === 'clip');
    expect(clip?.item.getName()).toBe('');

    const selection = { sceneId: scene.id, startBeat: 0 };
    const partial = previewClipPlacement(reopened, { ...selection, durationBeats: 4 });
    expect(partial.blockers).toEqual([
      expect.stringMatching(/Band \/ Drums.*“PianoRoll”.*beat 4\b.*6 beats/),
    ]);

    const whole = previewClipPlacement(reopened, { ...selection, durationBeats: 6 });
    expect(whole.blockers).toEqual([]);
    expect(whole.tracks[0]?.intervals).toEqual([
      { startBeat: 0, endBeat: 3, partial: false },
      { startBeat: 3, endBeat: 6, partial: false },
    ]);
    expect(clip?.item.getName()).toBe('');
  });

  it('uses Score duration conversions and excludes decimal roundoff tails', () => {
    const { data, preview, setAudio } = fixture();
    const context = data.getScore().getTimeContext();
    const tempo = context.getTempoMap();
    tempo.setEnabled(true);
    tempo.setTempoPoint(1, 2, 120, CurveType.CONSTANT);
    const units = [TimeDuration.seconds(3), TimeDuration.frames(24000), TimeDuration.bbt(1, 1, 0)];
    for (const [index, duration] of units.entries()) setAudio(index, audio(duration), 'oneShot');
    expect(preview(undefined, 14).tracks.map(({ intervals }) => intervals[0]!.endBeat)).toEqual(
      units.map((duration) => 14 + duration.toBeats(context)),
    );
    setAudio(0, audio(TimeDuration.beats(0.1)), 'loop');
    expect(preview(0.3, 0, 'clip-0').tracks[0]?.intervals).toHaveLength(3);
    expect(preview(0.3, 0, 'clip-0').tracks[0]?.intervals[2]?.partial).toBe(false);
  });

  it('reports empty selections and invalid or unrepresentable spans before expanding repeats', () => {
    const { put, preview } = fixture();
    expect(preview().blockers[0]).toMatch(/Stop and Keep Playing/);
    put(0, 0.25, 'loop');
    expect(preview(Infinity).blockers.length).toBeGreaterThan(0);
    expect(preview(1, NaN).blockers.length).toBeGreaterThan(0);
    expect(preview(0.5, 2 ** 52).blockers.length).toBeGreaterThan(0);
    expect(preview(1e12).blockers.length).toBeGreaterThan(0);
    expect(preview(1, 0, 'missing-clip').blockers.length).toBeGreaterThan(0);
  });

  it('rejects rounded gaps and overlaps at huge anchors while keeping a tiny eligible audio prefix', () => {
    const { preview, put, setAudio } = fixture();
    for (const duration of [3, 5]) {
      put(0, duration, 'loop');
      expect(preview(duration * 4, 2 ** 53, 'clip-0').blockers[0]).toMatch(/representable/);
    }
    setAudio(0, audio(TimeDuration.beats(1.5)), 'loop');
    expect(preview(1.2, 2 ** 53, 'clip-0').blockers[0]).toMatch(/representable/);
    setAudio(0, audio(TimeDuration.beats(1e300)), 'loop');
    expect(preview(1e-100, 0, 'clip-0')).toMatchObject({
      blockers: [],
      tracks: [{ intervals: [{ startBeat: 0, endBeat: 1e-100, partial: true }] }],
    });
  });

  it.each([false, true])(
    'places touching decimal intervals with later clip inserted first: %s',
    (laterFirst) => {
      const { data, scene, tracks, setAudio } = fixture();
      const duration = TimeDuration.beats(0.1);
      setAudio(0, audio(duration), 'loop');
      const afterScene = data.getClips().addScene();
      const [cell] = scene.cells.filter((candidate) => candidate.kind === 'clip');
      data
        .getClips()
        .setCell(afterScene.id, { ...cell!, id: 'after', item: audio(TimeDuration.beats(1)) });
      const repeats = { sceneId: scene.id, startBeat: 0, durationBeats: 0.3 };
      const after = { sceneId: afterScene.id, startBeat: 0.3 };
      for (const request of laterFirst ? [after, repeats] : [repeats, after]) {
        const result = prepareClipPlacement(data, request);
        expect(result.preview.blockers).toEqual([]);
        if (request === repeats) {
          expect(result.preview.tracks[0]?.intervals).toEqual([
            { startBeat: 0, endBeat: 0.1, partial: false },
            { startBeat: 0.1, endBeat: 0.2, partial: false },
            { startBeat: 0.2, endBeat: 0.3, partial: false },
          ]);
          expect(result.placements.map(({ item }) => item.getSubjectiveDuration())).toEqual([
            duration,
            duration,
            duration,
          ]);
        }
        for (const { track, item } of result.placements) track.push(item);
      }
      expect(tracks[0]).toHaveLength(4);
    },
  );

  it('blocks a real fractional overlap without preparing any Score items', () => {
    const { data, scene, tracks, setAudio } = fixture();
    setAudio(0, audio(TimeDuration.beats(0.1)), 'loop');
    setAudio(1, audio(TimeDuration.beats(0.1)), 'loop');
    const repeats = { sceneId: scene.id, startBeat: 0, durationBeats: 0.3 };
    for (const { track, item } of prepareClipPlacement(data, repeats).placements) track.push(item);
    const overlap = prepareClipPlacement(data, {
      ...repeats,
      startBeat: 0.299,
      durationBeats: 0.1,
    });
    expect(overlap.preview.blockers[0]).toMatch(/overlap/);
    expect(overlap.placements).toEqual([]);
    expect(tracks[0]).toHaveLength(3);
    expect(tracks[1]).toHaveLength(3);
  });

  it('distinguishes empty, Stop-only, and unavailable selections', () => {
    const { data, scene, preview, put, tracks } = fixture();
    const empty = data.getClips().addScene();
    const noPlacement = (sceneId: string, clipId?: string) =>
      prepareClipPlacement(data, { sceneId, clipId, startBeat: 0 });
    expect(noPlacement(empty.id)).toMatchObject({
      preview: { blockers: ['This scene is empty.'] },
      placements: [],
    });
    expect(preview().blockers).toEqual(['This scene contains only Stop and Keep Playing slots.']);
    put(0, 1, 'oneShot');
    expect(noPlacement(scene.id, 'missing-clip')).toMatchObject({
      preview: { blockers: ['The selected clip is no longer available.'] },
      placements: [],
    });
    data.getClips().removeScene(scene.id);
    expect(noPlacement(scene.id)).toMatchObject({
      preview: { blockers: ['The selected scene is no longer available.'] },
      placements: [],
    });
    expect(tracks.every((track) => track.length === 0)).toBe(true);
  });
});

it('materializes only the source prefix at the existing sync calibration', () => {
  const { data, scene, tracks, setAudio, preview } = fixture();
  const clip = audio(TimeDuration.beats(4));
  const context = data.getScore().getTimeContext();
  clip.editTiming(context, { kind: 'fitBeats', startSeconds: 6, endSeconds: 8, beats: 4 });
  setAudio(0, clip, 'loop');
  const request = { sceneId: scene.id, startBeat: 16, durationBeats: 6 };
  const result = prepareClipPlacement(data, request);
  expect(result.preview.blockers).toEqual([]);
  const items = result.placements.map(({ item }) => item as AudioClip);
  expect(
    items.map((item) => [
      item.getStartTime().toBeats(context),
      item.getFileStartTime(),
      item.getExcerpt()?.endSeconds,
      item.getExcerpt()?.sourceBpm,
      item.getSubjectiveDuration().toBeats(context),
    ]),
  ).toEqual([
    [16, 6, 8, 120, 4],
    [20, 6, 7, 120, 2],
  ]);
  expect(items.every((item) => item !== clip && item.getAudioFile() === clip.getAudioFile())).toBe(
    true,
  );
  expect(items[0]).not.toBe(items[1]);
  clip.setFadeIn(0.125);
  expect(preview(6).blockers[0]).toContain('partial clip');
  expect(prepareClipPlacement(data, request).placements).toHaveLength(0);
  expect(tracks[0]).toHaveLength(0);
});

it('places a bounded Original clip at the destination clock and blocks a late overlap', () => {
  const { data, scene, tracks, put, setAudio, preview } = fixture();
  const context = data.getScore().getTimeContext();
  const tempo = context.getTempoMap();
  tempo.setEnabled(true);
  tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
  const clip = audio(TimeDuration.seconds(2));
  clip.editTiming(context, { kind: 'excerpt', startSeconds: 6, endSeconds: 8 });
  put(0, 1, 'oneShot');
  setAudio(1, clip, 'oneShot');
  const selection = { sceneId: scene.id, startBeat: 8 };
  const result = prepareClipPlacement(data, selection);
  expect(result.preview).toMatchObject({ endBeat: 12, durationBeats: 4, blockers: [] });
  expect(result.preview.tracks[1]?.intervals).toEqual([
    { startBeat: 8, endBeat: 12, partial: false },
  ]);
  const placed = result.placements[1]?.item as AudioClip;
  expect(placed.getFileStartTime()).toBe(6);
  expect(placed.getExcerpt()).toEqual({ mode: 'original', endSeconds: 8 });
  expect(placed.getTimelineDurationBeats(context)).toBe(4);

  const existing = new PianoRoll();
  existing.setStartTime(TimePosition.beats(11));
  existing.setSubjectiveDuration(TimeDuration.beats(1));
  tracks[1]!.push(existing);
  expect(preview(undefined, 8).blockers).toEqual([expect.stringMatching(/Bass.*overlaps/)]);
  expect(prepareClipPlacement(data, selection).placements).toEqual([]);
  expect(tracks[0]).toHaveLength(0);
  expect([...tracks[1]!]).toEqual([existing]);
});

it('recomputes each bounded Original repeat and a prefix across a tempo step', () => {
  const { data, scene, tracks, setAudio, preview } = fixture();
  const context = data.getScore().getTimeContext();
  const tempo = context.getTempoMap();
  tempo.setEnabled(true);
  tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
  const clip = audio(TimeDuration.seconds(2));
  clip.editTiming(context, { kind: 'excerpt', startSeconds: 6, endSeconds: 8 });
  setAudio(0, clip, 'loop');
  const request = { sceneId: scene.id, startBeat: 3, durationBeats: 9 };
  const result = prepareClipPlacement(data, request);
  expect(result.preview.blockers).toEqual([]);
  expect(result.preview.tracks[0]?.intervals).toEqual([
    { startBeat: 3, endBeat: 6, partial: false },
    { startBeat: 6, endBeat: 10, partial: false },
    { startBeat: 10, endBeat: 12, partial: true },
  ]);
  const copies = result.placements.map(({ item }) => item as AudioClip);
  expect(copies.map((item) => item.getTimelineDurationBeats(context))).toEqual([3, 4, 2]);
  expect(copies.map((item) => [item.getFileStartTime(), item.getExcerpt()?.endSeconds])).toEqual([
    [6, 8],
    [6, 8],
    [6, 7],
  ]);
  for (const { track, item } of result.placements) track.push(item);
  const filePath = clip.getAudioFile();
  const manifest = createAudioLayoutManifest({
    [filePath]: { filePath, status: 'verified', channels: 2, sampleRate: 48000, duration: 12 },
  });
  const scoreEvents = data
    .toDiskCSD(undefined, manifest)
    .split(/\r?\n/)
    .filter((line) => /^i\d+\t/.test(line))
    .map((line) => line.split('\t').map(Number))
    .filter((fields) => fields[4] === 6)
    .map((fields) => [fields[1], fields[2], fields[6]]);
  expect(scoreEvents).toEqual([
    [3, 3, 2],
    [6, 4, 2],
    [10, 2, 1],
  ]);
  tracks[0]!.length = 0;
  expect(preview(7, 3).tracks[0]?.intervals).toHaveLength(2);
  clip.setFadeIn(0.1);
  expect(prepareClipPlacement(data, request)).toMatchObject({
    preview: { blockers: [expect.stringMatching(/partial.*11 beats/)] },
    placements: [],
  });
});

it('uses the audible Global Score clock for bounded Original repeats and existing clips', () => {
  const { data, scene, tracks, setAudio, preview } = fixture();
  data.getGlobalOrcSco().setGlobalSco('t 0 90');
  const context = data.getScore().getTimeContext();
  const clip = audio(TimeDuration.seconds(2));
  clip.editTiming(context, { kind: 'excerpt', startSeconds: 6, endSeconds: 8 });
  setAudio(0, clip, 'loop');
  const result = prepareClipPlacement(data, { sceneId: scene.id, startBeat: 3, durationBeats: 8 });
  expect(result.preview.blockers).toEqual([]);
  expect(result.preview.tracks[0]?.intervals).toEqual([
    { startBeat: 3, endBeat: 6, partial: false },
    { startBeat: 6, endBeat: 9, partial: false },
    { startBeat: 9, endBeat: 11, partial: true },
  ]);
  const prefix = result.placements[2]!.item as AudioClip;
  expect(prefix.getExcerpt()?.endSeconds).toBeCloseTo(22 / 3);
  const first = result.placements[0]!;
  tracks[0]!.push(first.item);
  expect(preview(undefined, 5.5).blockers).toEqual([expect.stringMatching(/overlaps/)]);
});

it('keeps native loop periods in seconds across a ramp without a roundoff prefix', () => {
  const { data, setAudio, preview } = fixture();
  const context = data.getScore().getTimeContext();
  const tempo = context.getTempoMap();
  tempo.setEnabled(true);
  tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
  tempo.setTempoPoint(1, 8, 120, CurveType.CONSTANT);
  const clip = audio(TimeDuration.seconds(2));
  clip.editTiming(context, { kind: 'excerpt', startSeconds: 6, endSeconds: 8 });
  clip.setFadeIn(0.1);
  setAudio(0, clip, 'loop');
  const startBeat = 2.77;
  const startSeconds = context.beatsToSeconds(startBeat);
  const endBeat = context.secondsToBeats(startSeconds + 4);
  const result = preview(endBeat - startBeat, startBeat);
  expect(result.blockers).toEqual([]);
  const intervals = result.tracks[0]!.intervals;
  expect(intervals).toHaveLength(2);
  expect(intervals[0]!.endBeat).toBe(intervals[1]!.startBeat);
  expect(intervals[1]!.endBeat).toBe(endBeat);
  for (const interval of intervals) {
    expect(interval.partial).toBe(false);
    expect(
      context.beatsToSeconds(interval.endBeat) - context.beatsToSeconds(interval.startBeat),
    ).toBeCloseTo(2, 12);
  }
});
