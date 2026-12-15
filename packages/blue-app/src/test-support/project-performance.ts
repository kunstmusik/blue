import {
  BlueData,
  Channel,
  CurveType,
  Effect,
  GenericInstrument,
  GenericScore,
  Instance,
  LiveObject,
  LiveObjectBins,
  LiveObjectSet,
  PianoNote,
  PianoRoll,
  Scale,
  Send,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  ScoreTrack,
  TrackLayerGroup,
  UDOStyle,
  type PolyObject,
} from '@blue/data';
import { reconcileMixerWithArrangement } from '../shared/project-editor';

export type ProjectPerformanceFixtureKind = 'zero-track' | 'shared' | 'stock-only' | 'tuned-roll';
export type ProjectPerformancePitchEncoding = 'frequency' | 'pch' | 'midi';

interface FixtureOptions {
  kind?: ProjectPerformanceFixtureKind;
  sampleRate?: number;
  ksmps?: number;
  pitchEncoding?: ProjectPerformancePitchEncoding;
}

function phrase(name: string, scoreText: string, beats: number): GenericScore {
  const item = new GenericScore();
  item.setName(name);
  item.setScoreText(scoreText);
  item.setTimeBehavior(TimeBehavior.NONE);
  item.setSubjectiveDuration(TimeDuration.beats(beats));
  return item;
}

/** Fresh deterministic project for the shared project audio scenarios. */
export function createProjectPerformanceFixture({
  kind = 'shared',
  sampleRate = 48000,
  ksmps = 64,
  pitchEncoding = 'frequency',
}: FixtureOptions = {}) {
  const data = new BlueData();
  const shared = kind === 'shared' || kind === 'tuned-roll';
  const stock = kind === 'stock-only';
  const settings = {
    sampleRate,
    ksmps,
    channels: 2,
    zeroDbFS: 1,
    tempo: 120,
    liveTempo: 120,
    repeatBeats: 2,
    renderEndBeat: 8,
    returnName: 'Performance Return',
    returnDelaySeconds: 0.125,
    sendLevel: 0.5,
  } as const;
  const properties = data.getProjectProperties();
  properties.title = `Project Performance (${kind})`;
  properties.sampleRate = properties.diskSampleRate = String(settings.sampleRate);
  properties.ksmps = properties.diskKsmps = String(settings.ksmps);
  properties.channels = properties.diskChannels = String(settings.channels);
  properties.zeroDbFS = properties.diskZeroDbFS = String(settings.zeroDbFS);
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  const tempo = data.getScore().getTimeContext().getTempoMap();
  tempo.setTempoPoint(0, 0, settings.tempo, CurveType.CONSTANT);
  tempo.setEnabled(true);
  data.setRenderEndTime(settings.renderEndBeat);
  data.getGlobalOrcSco().setGlobalOrc('chn_k "performance-startup-count", 3');
  if (stock) data.getGlobalOrcSco().setGlobalSco('i1 6 0.25 185 0.03125');

  const secondTarget = stock ? 'perf_named' : '2';
  for (const [id, name] of [
    ['1', 'Fractional Voice'],
    [secondTarget, 'Tuned Voice'],
  ]) {
    const source = new GenericInstrument();
    source.setName(name);
    // The audible oscillator changes if a private activation overwrites p1 or p3.
    source.setText(
      [
        'xtratim 0.0625',
        'aEnvelope linsegr 1, 0.0625, 0',
        'aTone oscili p5 * aEnvelope, p4 + p1 * 0.25 + p3 * 8',
        shared ? 'blueMixerOut aTone, aTone * 0.625' : 'outs aTone, aTone * 0.625',
      ].join('\n'),
    );
    if (id === '1') {
      source.setGlobalOrc(
        'iStartupCount chnget "performance-startup-count"\n' +
          'chnset iStartupCount + 1, "performance-startup-count"',
      );
    }
    data.getArrangement().addInstrumentWithId(source, id);
  }

  const mixer = data.getMixer();
  mixer.setEnabled(shared);
  if (shared) {
    mixer.setPanningEnabled(false);
    mixer.setExtraRenderTime(1);
    reconcileMixerWithArrangement(data);
    const returnChannel = new Channel();
    returnChannel.setName(settings.returnName);
    returnChannel.setOutChannel('Master');
    const delay = new Effect();
    delay.setName('Performance Delay');
    delay.setStyle(UDOStyle.CLASSIC);
    delay.setCode(['aout1 delay ain1, 0.125', 'aout2 delay ain2, 0.125'].join('\n'));
    returnChannel.getPreEffects().push(delay);
    mixer.getSubChannels().push(returnChannel);
    const send = new Send();
    send.setSendChannel(settings.returnName);
    send.setLevel(settings.sendLevel);
    mixer
      .getChannels()
      .find((channel) => channel.getAssociation() === '1')!
      .getPostEffects()
      .push(send);
  }

  const live = data.getLiveData();
  live.setTempo(settings.liveTempo);
  live.setRepeat(settings.repeatBeats);
  live.setRepeatEnabled(true);
  live.setCommandLine('-+rtaudio=legacy-fixture-unused -odac');
  live.setCommandLineEnabled(true);
  live.setCommandLineOverride(true);
  live.setLiveCodeText('  ; saved editor text, never part of startup\n');
  const bins = new LiveObjectBins(2, 4);
  live.setLiveObjectBins(bins);
  const addCell = (
    column: number,
    row: number,
    id: string,
    enabled: boolean,
    text: string,
  ): void => {
    const cell = new LiveObject();
    cell.setUniqueId(id);
    cell.setSoundObject(phrase(id, text, 2));
    cell.setEnabled(enabled);
    bins.setLiveObject(column, row, cell);
  };
  addCell(0, 2, 'performance-first', true, 'i1.125 0 0.5 220 0.0625\ni1.25 0.5 0.75 330 0.03125');
  addCell(
    1,
    0,
    'performance-second',
    true,
    stock ? 'i "perf_named" 0 1 277 0.0625' : 'i2 0 1 277 0.0625',
  );
  addCell(1, 3, 'performance-invalid', false, 'i999 0 0.5 440 0.0625');
  live.getLiveObjectSets().captureEnabledSet(bins, 'Enabled performance');
  const invalid = new LiveObjectSet();
  invalid.setName('Invalid target and unresolved cell');
  invalid.setLiveObjectIds(['performance-first', 'performance-invalid', 'performance-missing']);
  live.getLiveObjectSets().add(invalid);

  const roll = new PianoRoll();
  roll.setName('Five-degree Tuning');
  roll.setInstrumentId(secondTarget);
  roll.setTimeBehavior(TimeBehavior.NONE);
  roll.setSubjectiveDuration(TimeDuration.beats(2));
  const scale = new Scale();
  scale.scaleName = 'Performance Ratios';
  scale.baseFrequency = 200;
  scale.ratios = [1, 1.125, 1.25, 1.5, 1.75];
  roll.setScale(scale);
  roll.setPchGenerationMethod({ frequency: 0, pch: 1, midi: 2 }[pitchEncoding]);
  roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 17');
  const note = new PianoNote();
  note.scaleDegree = 3;
  note.duration = 0.75;
  note.initFields(roll.getFieldDefinitions());
  note.getFields()[0]!.setValue(0.0625);
  note.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 29');
  roll.addNote(note);

  const control = phrase('Score control voice', 'i1.125 0 2 220 0.125', 2);
  let trackIds: { groupId?: string; trackId?: string; sceneId?: string; clipId?: string } = {};
  if (shared) {
    const groupId = 'performance-tracks';
    const trackId = 'performance-track';
    const sceneId = 'performance-scene';
    const clipId = 'performance-clip';
    const group = new TrackLayerGroup();
    group.setName('Performance Tracks');
    group.setUniqueId(groupId);
    const track = new ScoreTrack();
    track.setName('Score and Clips');
    track.setUniqueId(trackId);
    track.push(control);
    if (kind === 'tuned-roll') {
      roll.setStartTime(TimePosition.beats(4));
      track.push(roll);
    }
    group.push(track);
    data.getScore().push(group);

    const clipPhrase = phrase('Clip control voice', 'i1.125 0 2 220 0.09375', 2);
    const clip = new Instance();
    clip.setSoundObject(clipPhrase);
    clip.setLibraryId(data.getSoundObjectLibrary().addObject(clipPhrase));
    clip.setTimeBehavior(TimeBehavior.NONE);
    clip.setSubjectiveDuration(TimeDuration.beats(2));
    const clips = data.getClips();
    clips.scenes.push({ id: sceneId, name: 'Performance', color: '#536e91', cells: [] });
    clips.setCell(sceneId, {
      kind: 'clip',
      id: clipId,
      groupId,
      trackId,
      mode: 'loop',
      item: clip,
    });
    trackIds = { groupId, trackId, sceneId, clipId };
  } else {
    (data.getScore()[0] as PolyObject)[0]!.push(control);
  }

  // Assertions can use these independently listed outcomes without reading generated notes.
  const expected = {
    enabledCellOrder: ['performance-first', 'performance-second'],
    liveNotesInPreparationOrder: [
      { instrument: 1.125, onsetSeconds: 0, durationSeconds: 0.25, fields: [220, 0.0625] },
      { instrument: 1.25, onsetSeconds: 0.25, durationSeconds: 0.375, fields: [330, 0.03125] },
      {
        instrument: stock ? 'perf_named' : 2,
        onsetSeconds: 0,
        durationSeconds: 0.5,
        fields: [277, 0.0625],
      },
    ],
    liveStartOrder: [0, 2, 1],
    controlNote: { instrument: 1.125, onsetSeconds: 0, durationSeconds: 1, fields: [220, 0.125] },
    clipNote: { instrument: 1.125, onsetSeconds: 0, durationSeconds: 1, fields: [220, 0.09375] },
    authoredRollFields: [{ frequency: 300, pch: 8.3, midi: 99 }[pitchEncoding], 0.0625, 29],
    defaultRollFields: [{ frequency: 300, pch: 8.3, midi: 99 }[pitchEncoding], 1, 17],
    missingSetCell: 'performance-missing',
  } as const;
  return { data, settings, expected, roll, ...trackIds };
}
