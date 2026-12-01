import { describe, it, expect } from 'vite-plus/test';
import {
  createSoundObject,
  getAllSoundObjectTypeDescriptors,
  getTrackPlacementForSoundObject,
  loadSoundObjectFromXML,
  normalizeClassName,
} from './sound-object-registry';
import { Element } from '../serialization/xml-reader';
import './register-sound-object-types';
import { GenericScore } from './generic-score';
import { Machine } from './machine';

describe('SoundObjectRegistry', () => {
  describe('normalizeClassName', () => {
    it('strips Java package prefix', () => {
      expect(normalizeClassName('blue.soundObject.GenericScore')).toBe('GenericScore');
    });

    it('handles nested packages', () => {
      expect(normalizeClassName('blue.soundObject.PolyObject')).toBe('PolyObject');
    });

    it('returns short name as-is', () => {
      expect(normalizeClassName('GenericScore')).toBe('GenericScore');
    });

    it('handles null', () => {
      expect(normalizeClassName(null)).toBe('');
    });

    it('handles empty string', () => {
      expect(normalizeClassName('')).toBe('');
    });
  });

  describe('loadSoundObjectFromXML', () => {
    it('loads GenericScore by short name', () => {
      const xml =
        '<soundObject type="GenericScore"><name>Test</name><scoreText>i1 0 1 440</scoreText></soundObject>';
      const elem = Element.parse(xml);
      const obj = loadSoundObjectFromXML(elem);
      expect(obj).not.toBeNull();
      expect(obj?.getName()).toBe('Test');
    });

    it('loads GenericScore by Java full class name', () => {
      const xml =
        '<soundObject type="blue.soundObject.GenericScore"><name>Test</name><scoreText>i1 0 1 440</scoreText></soundObject>';
      const elem = Element.parse(xml);
      const obj = loadSoundObjectFromXML(elem);
      expect(obj).not.toBeNull();
      expect(obj?.getName()).toBe('Test');
    });

    it('rejects unknown type', () => {
      const xml = '<soundObject type="UnknownType"><name>Test</name></soundObject>';
      const elem = Element.parse(xml);
      expect(() => loadSoundObjectFromXML(elem)).toThrow('Unsupported or missing SoundObject type');
    });

    it('rejects missing type', () => {
      const xml = '<soundObject><name>Test</name></soundObject>';
      const elem = Element.parse(xml);
      expect(() => loadSoundObjectFromXML(elem)).toThrow('Unsupported or missing SoundObject type');
    });
  });

  it('does not infer support from an arbitrary Java package suffix', () => {
    expect(() =>
      loadSoundObjectFromXML(Element.parse('<soundObject type="foreign.GenericScore"/>')),
    ).toThrow('Unsupported or missing SoundObject type');
  });

  it.each([
    ['Sound', 'AUDIO'],
    ['blue.soundObject.Sound', 'AUDIO'],
    ['ObjectBuilder', 'SCORE'],
    ['blue.soundObject.ObjectBuilder', 'SCORE'],
  ])('converts %s once through the resource dispatcher before publication', (type, output) => {
    const object = loadSoundObjectFromXML(
      Element.parse(`<soundObject type="${type}"><name>Original</name></soundObject>`),
    );
    expect(object).toBeInstanceOf(Machine);
    const machine = object as Machine;
    expect(machine.getName()).toBe('Original');
    expect(machine.getOutputMode()).toBe(output);
    expect(machine.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
  });

  it('registers the Machine factory and resolves target behavior from active output', () => {
    const object = createSoundObject('Machine');
    expect(object).toBeInstanceOf(Machine);
    const machine = object as Machine;
    expect(getTrackPlacementForSoundObject(machine).descriptor?.instrumentTargetBehavior).toBe(
      'preserve',
    );
    machine.setOutputMode('SCORE');
    expect(getTrackPlacementForSoundObject(machine).descriptor?.instrumentTargetBehavior).toBe(
      'assignable',
    );
    machine.setOutputMode('BOTH');
    expect(getTrackPlacementForSoundObject(machine).descriptor?.instrumentTargetBehavior).toBe(
      'assignable',
    );
  });

  describe('Track placement descriptors', () => {
    it('declares a complete descriptor for every built-in registration', () => {
      const descriptors = getAllSoundObjectTypeDescriptors();
      const names = new Set(descriptors.map((descriptor) => descriptor.typeName));
      const expected = [
        'GenericScore',
        'PolyObject',
        'PythonObject',
        'ClojureObject',
        'JavaScriptObject',
        'CSDSoundObject',
        'Comment',
        'AudioFile',
        'Sound',
        'External',
        'Instance',
        'LineObject',
        'ZakLineObject',
        'PatternObject',
        'PianoRoll',
        'JMask',
        'TrackerObject',
        'FrozenSoundObject',
        'ObjectBuilder',
      ];

      expect(expected.every((name) => names.has(name))).toBe(true);
      for (const descriptor of descriptors) {
        expect(['compatible', 'incompatible']).toContain(descriptor.trackPlacement);
        expect(['assignable', 'propagated', 'preserve', 'none']).toContain(
          descriptor.instrumentTargetBehavior,
        );
        if (descriptor.trackPlacement === 'incompatible') {
          expect(descriptor.trackPlacementReason).toBeTruthy();
        }
      }
    });

    it('denies unknown sound-object classes by default', () => {
      const unknown = {
        constructor: { name: 'UnregisteredSoundObject' },
      } as unknown as GenericScore;
      const placement = getTrackPlacementForSoundObject(unknown);
      expect(placement.compatible).toBe(false);
      expect(placement.reason).toContain('not registered');
    });

    it('returns the declared descriptor for a built-in object', () => {
      const placement = getTrackPlacementForSoundObject(new GenericScore());
      expect(placement.compatible).toBe(true);
      expect(placement.descriptor?.instrumentTargetBehavior).toBe('assignable');
    });
  });
});
