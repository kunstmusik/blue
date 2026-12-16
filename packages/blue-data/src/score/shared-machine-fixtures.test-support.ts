import { BlueData } from '../blue-data';
import { GenericInstrument } from '../instruments/generic-instrument';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import { JavaScriptObject } from '../sound-objects/javascript-object';
import { Machine } from '../sound-objects/machine';
import { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { CurveType } from '../time/curve-type';
import { TimeDuration } from '../time/time-duration';
import { TimePosition } from '../time/time-position';
import { TrackLayerGroup } from './track/track-layer-group';

export function createSharedMachineFixture() {
  const data = new BlueData();
  data.getScore().length = 0;
  const instrument = new GenericInstrument();
  instrument.setText('aSignal oscili 0.03, p4\nouts aSignal, aSignal');
  data.getArrangement().addInstrument(instrument, '1');
  data.getArrangement().addInstrument(instrument.deepCopy(), '2');

  const group = new PolyObject(true);
  group.newLayerAt(0);
  data.getScore().push(group);
  const tracks = new TrackLayerGroup();
  const selectedTrack = tracks.newLayerAt(0);
  selectedTrack.setInstrument(instrument);
  const otherTrack = tracks.newLayerAt(1);
  otherTrack.setInstrument(instrument);
  data.getScore().push(tracks);

  const machine = new Machine();
  machine.setOutputMode('BOTH');
  machine.setTimeBehavior(TimeBehavior.NONE);
  machine.setSubjectiveDuration(TimeDuration.beats(3));
  machine.setScoreMode('CSOUND_SCORE');
  machine.setNoteText('i<MACHINE_ID>.1 0 1 220\ni1 1 1 330\ni<MACHINE_ID>.2 2 1 440');
  machine.getBlueSynthBuilder().setInstrumentText('aSignal oscili 0.04, p4\nouts aSignal, aSignal');
  data.getSoundObjectLibrary().addObject(machine);

  const linked = (start: number) => {
    const instance = new Instance();
    instance.setSoundObject(machine);
    instance.setTimeBehavior(TimeBehavior.NONE);
    instance.setStartTime(TimePosition.beats(start));
    instance.setSubjectiveDuration(TimeDuration.beats(3));
    return instance;
  };

  return { data, group, selectedTrack, otherTrack, machine, linked };
}

export function createNestedSharedAuditionFixture() {
  const { data, group, selectedTrack, otherTrack } = createSharedMachineFixture();
  const parent = new PolyObject(false);
  parent.setStartTime(TimePosition.beats(2));
  parent.setSubjectiveDuration(TimeDuration.beats(8));
  parent.setTimeBehavior(TimeBehavior.SCALE);
  const layer = parent.newLayerAt(0);
  layer.setMuted(true);
  const selected = new GenericScore();
  selected.setStartTime(TimePosition.beats(1));
  selected.setSubjectiveDuration(TimeDuration.beats(1));
  selected.setTimeBehavior(TimeBehavior.NONE);
  selected.setScoreText('i2 0 1 440');
  const unselected = new JavaScriptObject();
  unselected.setStartTime(TimePosition.beats(3));
  unselected.setSubjectiveDuration(TimeDuration.beats(1));
  unselected.setJavaScriptCode('throw new Error("unselected script executed");');
  layer.push(selected, unselected);
  selectedTrack.setMuted(true);
  selectedTrack.push(parent);
  otherTrack.setSolo(true);

  const leadingSilence = new GenericScore();
  leadingSilence.setScoreText('');
  leadingSilence.setSubjectiveDuration(TimeDuration.beats(1));
  group[0]!.push(leadingSilence);

  const tempo = data.getScore().getTimeContext().getTempoMap();
  tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
  tempo.setTempoPoint(1, 8, 120, CurveType.CONSTANT);
  tempo.setEnabled(true);
  data.getMixer().setExtraRenderTime(0.5);
  return { data, parent, selected, unselected, selectedTrack, otherTrack, leadingSilence };
}

export function numericFixtureScore(csd: string): number[][] {
  const score = csd.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1] ?? '';
  return Array.from(score.matchAll(/^i(\d+(?:\.\d+)?\s+[^\n]+)$/gm), ([, row]) =>
    row!.trim().split(/\s+/).map(Number),
  );
}
