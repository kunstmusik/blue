import { describe, expect, it } from 'vite-plus/test';
import { Element } from '../serialization/xml-reader';
import { TimeDuration } from '../time/time-duration';
import { Machine } from './machine';
import { Instance } from './instance';
import { containsSound } from './sound-occurrences';
import { getTrackPlacementForSoundObject } from './sound-object-registry';
import './register-sound-object-types';
import { ObjectBuilder } from './object-builder';
import { Sound } from './sound';
import { TimeBehavior } from './time-behavior';

describe('legacy Machine constructor adapters', () => {
  it('keeps Sound defaults, instrument-text methods and authored timing in canonical output', () => {
    const sound = new Sound();
    expect(sound).toBeInstanceOf(Machine);
    expect(sound.getName()).toBe('Sound');
    expect(sound.getOutputMode()).toBe('AUDIO');
    sound.setBSBInstrumentText('  out 0\n');
    sound.setTimeBehavior(TimeBehavior.REPEAT);
    sound.setRepeatPoint(TimeDuration.beats(1.25));
    sound.setComment(' clip ');
    expect(sound.getBSBInstrumentText()).toContain('<instrumentText>  out 0\n</instrumentText>');
    const saved = sound.saveAsXML();
    expect(saved.getAttribute('type')).toBe('blue.soundObject.Machine');
    const restored = Sound.loadFromXML(Element.parse(saved.toXml()));
    expect(restored.getOutputMode()).toBe('AUDIO');
    expect(restored.getAuthoredTimeBehavior()).toBe(TimeBehavior.REPEAT);
    expect(restored.getRepeatPoint()?.equals(TimeDuration.beats(1.25))).toBe(true);
    expect(restored.getComment()).toBe(' clip ');
    expect(restored.getBlueSynthBuilder().getInstrumentText()).toBe('  out 0\n');
  });

  it('keeps ObjectBuilder defaults, method normalization and canonical round trips', () => {
    const builder = new ObjectBuilder();
    expect(builder).toBeInstanceOf(Machine);
    expect(builder.getName()).toBe('ObjectBuilder');
    expect(builder.getOutputMode()).toBe('SCORE');
    expect(builder.getScoreMode()).toBe('SCRIPT');
    expect(builder.isPythonLanguage()).toBe(true);
    builder.setLanguageType(' javascript ');
    expect(builder.getLanguageType()).toBe('JAVASCRIPT');
    builder.setCode(' score = "i1 0 1";\n');
    builder.setCommandLine(' run ');
    builder.setEditEnabled(false);
    builder.getGraphicInterface().setEditEnabled(true);
    const saved = builder.saveAsXML();
    expect(saved.getAttribute('type')).toBe('blue.soundObject.Machine');
    const restored = ObjectBuilder.loadFromXML(Element.parse(saved.toXml()));
    expect(restored.getOutputMode()).toBe('SCORE');
    expect(restored.getLanguageType()).toBe('JAVASCRIPT');
    expect(restored.getCode()).toBe(' score = "i1 0 1";\n');
    expect(restored.getCommandLine()).toBe(' run ');
    expect(restored.isEditEnabled()).toBe(false);
    expect(restored.getGraphicInterface().isEditEnabled()).toBe(true);
    restored.setLanguageType('unexpected');
    expect(restored.getLanguageType()).toBe('PYTHON');
  });

  it('reads historical Sound and ObjectBuilder inputs and writes their canonical Machine form', () => {
    const sound = Sound.loadFromXML(
      Element.parse(
        '<soundObject type="Sound"><instrumentText> old instrument </instrumentText></soundObject>',
      ),
    );
    const builder = ObjectBuilder.loadFromXML(
      Element.parse(
        '<soundObject type="ObjectBuilder"><isExternal>true</isExternal><code> old score </code></soundObject>',
      ),
    );
    expect(sound.getOutputMode()).toBe('AUDIO');
    expect(sound.getBlueSynthBuilder().getInstrumentText()).toBe(' old instrument ');
    expect(sound.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
    expect(builder.getOutputMode()).toBe('SCORE');
    expect(builder.getLanguageType()).toBe('EXTERNAL');
    expect(builder.getCode()).toBe(' old score ');
    expect(builder.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
  });

  it('uses active Machine capabilities for legacy adapters and nested Instances', () => {
    const sound = new Sound();
    const instance = new Instance();
    instance.setSoundObject(sound);
    expect(containsSound(instance)).toBe(true);
    expect(getTrackPlacementForSoundObject(sound).descriptor?.instrumentTargetBehavior).toBe(
      'preserve',
    );
    sound.setOutputMode('SCORE');
    expect(containsSound(instance)).toBe(false);
    expect(getTrackPlacementForSoundObject(sound).descriptor?.instrumentTargetBehavior).toBe(
      'assignable',
    );
    sound.setOutputMode('BOTH');
    expect(containsSound(instance)).toBe(true);
    expect(getTrackPlacementForSoundObject(sound).descriptor?.instrumentTargetBehavior).toBe(
      'assignable',
    );

    const builder = new ObjectBuilder();
    expect(containsSound(builder)).toBe(false);
    builder.setOutputMode('AUDIO');
    expect(containsSound(builder)).toBe(true);
    expect(getTrackPlacementForSoundObject(builder).descriptor?.instrumentTargetBehavior).toBe(
      'preserve',
    );
  });
});
