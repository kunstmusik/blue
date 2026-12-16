import { describe, it, expect } from 'vite-plus/test';
import { LiveObject } from './live-object';
import { Element } from '../serialization/xml-reader';
import { Machine } from '../sound-objects/machine';
import { Instance } from '../sound-objects/instance';
import { ObjRefLoadMap } from '../serialization/obj-ref-map';
import '../sound-objects/register-sound-object-types';

describe('LiveObject XML round-trip', () => {
  it('converts a nested legacy ObjectBuilder to a Score Machine', () => {
    const input = Element.parse(`<liveObject uniqueId="legacy">
      <keyTrigger>-1</keyTrigger><midiTrigger>-1</midiTrigger><enabled>true</enabled>
      <soundObject type="ObjectBuilder"><name>Live pattern</name><code>i1 0 1</code></soundObject>
    </liveObject>`);
    const live = LiveObject.loadFromXML(input);
    expect(live.getSoundObject()).toBeInstanceOf(Machine);
    expect((live.getSoundObject() as Machine).getOutputMode()).toBe('SCORE');
    expect(live.getSoundObject()?.getName()).toBe('Live pattern');
    expect(live.saveAsXML().toXml()).toContain('type="blue.soundObject.Machine"');
  });

  it.each(['AUDIO', 'BOTH'] as const)(
    'retains a %s Machine loaded through a shared Live reference',
    (mode) => {
      const machine = new Machine();
      machine.setOutputMode(mode);
      const instance = new Instance();
      instance.setLibraryId('shared');
      const live = new LiveObject();
      live.setSoundObject(instance);
      const references = new ObjRefLoadMap();
      references.register('shared', machine);

      const loaded = LiveObject.loadFromXML(Element.parse(live.saveAsXML().toXml()), references);
      expect((loaded.getSoundObject() as Instance).getSoundObject()).toBe(machine);
      expect(loaded.saveAsXML().toXml()).toContain('soundObjectLibraryID="shared"');
    },
  );

  it('diagnoses malformed nested Machine data before publishing a Live cell', () => {
    const malformed = new Element('liveObject');
    const machine = new Machine().saveAsXML();
    machine.getElement('outputMode')!.setText('UNKNOWN');
    malformed.addElement(machine);
    expect(() => LiveObject.loadFromXML(malformed)).toThrow(/outputMode.*AUDIO, SCORE, BOTH/);
  });

  it('saves and loads default LiveObject', () => {
    const original = new LiveObject();
    const xml = original.saveAsXML().toXml();
    const parsed = Element.parse(xml);
    const loaded = LiveObject.loadFromXML(parsed);

    expect(loaded.getKeyTrigger()).toBe(-1);
    expect(loaded.getMidiTrigger()).toBe(-1);
    expect(loaded.isEnabled()).toBe(false);
    expect(loaded.getSoundObject()).toBeNull();
  });

  it('preserves all fields through save/load', () => {
    const original = new LiveObject();
    original.setKeyTrigger(72);
    original.setMidiTrigger(60);
    original.setEnabled(true);

    const xml = original.saveAsXML().toXml();
    const parsed = Element.parse(xml);
    const loaded = LiveObject.loadFromXML(parsed);

    expect(loaded.getKeyTrigger()).toBe(72);
    expect(loaded.getMidiTrigger()).toBe(60);
    expect(loaded.isEnabled()).toBe(true);
    expect(loaded.getUniqueId()).toBe(original.getUniqueId());
  });

  it('preserves uniqueId through save/load', () => {
    const original = new LiveObject();
    const uid = original.getUniqueId();

    const xml = original.saveAsXML().toXml();
    const parsed = Element.parse(xml);
    const loaded = LiveObject.loadFromXML(parsed);

    expect(loaded.getUniqueId()).toBe(uid);
  });

  it('deep copies independently', () => {
    const original = new LiveObject();
    original.setEnabled(true);
    original.setKeyTrigger(50);

    const copy = original.deepCopy() as LiveObject;

    copy.setEnabled(false);
    copy.setKeyTrigger(99);

    expect(original.isEnabled()).toBe(true);
    expect(original.getKeyTrigger()).toBe(50);
  });

  it('reports displayName and soundObjectType correctly when no SoundObject', () => {
    const obj = new LiveObject();
    expect(obj.getDisplayName()).toBe('');
    expect(obj.getSoundObjectType()).toBe('');
    expect(obj.hasSoundObject).toBe(false);
  });

  it('preserves a nested genericScore SoundObject through save/load', () => {
    const original = new LiveObject();
    original.setEnabled(true);
    const xml = `<liveObject uniqueId="${original.getUniqueId()}">
      <keyTrigger>-1</keyTrigger>
      <midiTrigger>-1</midiTrigger>
      <enabled>true</enabled>
      <soundObject type="GenericScore">
        <name>TestSO</name>
        <scoreText>i1 0 1</scoreText>
      </soundObject>
    </liveObject>`;
    const parsed = Element.parse(xml);
    const loaded = LiveObject.loadFromXML(parsed);

    expect(loaded.isEnabled()).toBe(true);
    expect(loaded.getSoundObject()).not.toBeNull();
    expect(loaded.getDisplayName()).toBe('TestSO');
    expect(loaded.getSoundObjectType()).toBe('GenericScore');
    expect(loaded.hasSoundObject).toBe(true);
  });
});
