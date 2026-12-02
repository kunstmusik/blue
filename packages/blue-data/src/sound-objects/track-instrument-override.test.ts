import { describe, expect, it } from 'vite-plus/test';
import './register-sound-object-types';
import {
  createSoundObject,
  getAllSoundObjectTypeDescriptors,
  getTrackPlacementForSoundObject,
} from './sound-object-registry';
import { Track } from '../score/track/track';
import { CompileData } from '../compile-data';
import { TimeContext } from '../time/time-context';
import { TimeDuration } from '../time/time-duration';
import { GenericScore } from './generic-score';
import { Instance } from './instance';
import { Sound } from './sound';
import { Machine } from './machine';
import { TimeBehavior } from './time-behavior';
import { NoteProcessor } from '../note-processors/note-processor';
import { NoteList } from './note-list';
import { Element } from '../serialization/xml-reader';

describe('Track instrument target policy', () => {
  it('keeps self-directed hybrid notes private while assigning ordinary notes to the Track', () => {
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setSubjectiveDuration(TimeDuration.beats(4));
    machine.setNoteText(
      'i<MACHINE_ID> 0 1 10\ni<MACHINE_ID> 1 1 20\ni<MACHINE_ID> 2 1 30\ni1 0 2 40',
    );
    const track = new Track();
    track.setUniqueId('machine-track');
    track.push(machine);
    const compileData = new CompileData();
    compileData.setTrackInstrumentId(track.getUniqueId(), 99);
    const notes = track.generateForCSD(new TimeContext(), compileData, 0, -1);
    expect(notes).toHaveLength(4);
    expect(notes.map((note) => note.getPField(1))).toEqual(['1', '1', '1', '99']);
    expect(notes.map((note) => note.getTrackInstrumentTarget())).toEqual([
      'preserve',
      'preserve',
      'preserve',
      'assignable',
    ]);
    expect(compileData.getArrangement().getArrangement()).toHaveLength(1);
    const instrument = compileData
      .getArrangement()
      .getInstrumentById(notes.getNote(0).getPField(1)!);
    expect(instrument).toBeDefined();
    expect(compileData.getInstrSourceId(instrument!)).toBe('machine-track');
  });

  it('preserves a processor retarget while a matching ordinary number remains assignable', () => {
    class Retarget extends NoteProcessor {
      override process(notes: NoteList): NoteList {
        notes.getNote(0).setPField('-1.25', 1);
        notes.getNote(1).setPField('7', 1);
        return notes;
      }
      override getDisplayName(): string {
        return 'Retarget';
      }
      override deepCopy(): Retarget {
        return new Retarget();
      }
      override saveAsXML(): Element {
        return new Element('noteProcessor');
      }
    }
    const machine = new Machine();
    machine.setOutputMode('BOTH');
    machine.setScoreMode('CSOUND_SCORE');
    machine.setTimeBehavior(TimeBehavior.NONE);
    machine.setNoteText('i<MACHINE_ID> 0 1\ni<MACHINE_ID> 1 1\ni1 2 1');
    machine.getNoteProcessorChain().addProcessor(new Retarget());
    const track = new Track();
    track.setUniqueId('retarget-track');
    track.push(machine);
    const compileData = new CompileData();
    compileData.setTrackInstrumentId(track.getUniqueId(), 99);
    const notes = track.generateForCSD(new TimeContext(), compileData, 0, -1);
    expect(notes.map((note) => note.getPField(1))).toEqual(['-1.25', '7', '99']);
    expect(notes.map((note) => note.getTrackInstrumentTarget())).toEqual([
      'preserve',
      'preserve',
      'assignable',
    ]);
    expect(compileData.getArrangement().getArrangement()).toHaveLength(1);
  });

  it('keeps ordinary fractional, negative, and named targets on a layer and applies Track rules', () => {
    const makeMachine = () => {
      const machine = new Machine();
      machine.setOutputMode('BOTH');
      machine.setScoreMode('CSOUND_SCORE');
      machine.setTimeBehavior(TimeBehavior.NONE);
      machine.setNoteText('i-3.5 0 1\ni"lead" 1 1\ni<MACHINE_ID> 2 1');
      return machine;
    };
    const layerData = new CompileData();
    const layer = makeMachine().generateForCSD(new TimeContext(), layerData, 0, -1);
    expect(layer.map((note) => note.getPField(1))).toEqual(['-3.5', '"lead"', '1']);

    const track = new Track();
    track.setUniqueId('named-target-track');
    track.push(makeMachine());
    const trackData = new CompileData();
    trackData.setTrackInstrumentId(track.getUniqueId(), 99);
    const result = track.generateForCSD(new TimeContext(), trackData, 0, -1);
    expect(result.map((note) => note.getPField(1))).toEqual(['-99.5', '99', '1']);
  });

  it('covers every built-in registration with an explicit target behavior', () => {
    const descriptors = new Map(
      getAllSoundObjectTypeDescriptors().map((descriptor) => [descriptor.typeName, descriptor]),
    );

    const expected: Record<string, string> = {
      GenericScore: 'assignable',
      PolyObject: 'none',
      PythonObject: 'assignable',
      ClojureObject: 'assignable',
      JavaScriptObject: 'assignable',
      CSDSoundObject: 'preserve',
      Comment: 'none',
      AudioFile: 'none',
      Sound: 'preserve',
      External: 'assignable',
      Instance: 'propagated',
      LineObject: 'assignable',
      ZakLineObject: 'assignable',
      PatternObject: 'assignable',
      PianoRoll: 'assignable',
      JMask: 'assignable',
      TrackerObject: 'assignable',
      FrozenSoundObject: 'preserve',
      ObjectBuilder: 'assignable',
    };

    for (const [typeName, behavior] of Object.entries(expected)) {
      expect(descriptors.get(typeName)?.instrumentTargetBehavior).toBe(behavior);
      expect(createSoundObject(typeName)).not.toBeNull();
    }
  });

  it('rejects PolyObject placement while keeping supported container and special-event policies explicit', () => {
    const track = new Track();
    const polyObject = createSoundObject('PolyObject');
    const instance = createSoundObject('Instance');
    const frozen = createSoundObject('FrozenSoundObject');
    const audioFile = createSoundObject('AudioFile');

    expect(polyObject && track.accepts(polyObject)).toBe(false);
    expect(instance && track.accepts(instance)).toBe(true);
    expect(getTrackPlacementForSoundObject(polyObject!).reason).toContain('PolyObject');
    expect(getTrackPlacementForSoundObject(instance!).descriptor?.instrumentTargetBehavior).toBe(
      'propagated',
    );
    expect(getTrackPlacementForSoundObject(frozen!).descriptor?.instrumentTargetBehavior).toBe(
      'preserve',
    );
    expect(audioFile && track.accepts(audioFile)).toBe(false);
  });

  it('rejects an Instance that indirectly references a PolyObject', () => {
    const track = new Track();
    const instance = new Instance();
    instance.setSoundObject(createSoundObject('PolyObject')!);

    expect(track.accepts(instance)).toBe(false);
    expect(getTrackPlacementForSoundObject(instance).reason).toContain('PolyObject');
  });

  it('propagates Instance descendant ownership without retargeting self-instrumented Sound events', () => {
    const context = new TimeContext();
    const track = new Track();
    track.setUniqueId('instance-track');
    const compileData = new CompileData();
    compileData.setTrackInstrumentId(track.getUniqueId(), 99);

    const sound = new Sound();
    sound.setSubjectiveDuration(TimeDuration.beats(1));
    const soundInstance = new Instance();
    soundInstance.setSoundObject(sound);
    soundInstance.setSubjectiveDuration(TimeDuration.beats(1));
    track.push(soundInstance);

    const preserved = track.generateForCSD(context, compileData, 0, -1).getNote(0);
    expect(preserved.getPField(1)).not.toBe('99');
    expect(preserved.getTrackInstrumentTarget()).toBe('preserve');

    track.length = 0;
    const score = new GenericScore();
    score.setScoreText('i1 0 1 60');
    score.setSubjectiveDuration(TimeDuration.beats(1));
    const scoreInstance = new Instance();
    scoreInstance.setSoundObject(score);
    scoreInstance.setSubjectiveDuration(TimeDuration.beats(1));
    track.push(scoreInstance);

    const assigned = track.generateForCSD(context, compileData, 0, -1).getNote(0);
    expect(assigned.getPField(1)).toBe('99');
    expect(assigned.getTrackInstrumentTarget()).toBe('assignable');
  });
});
