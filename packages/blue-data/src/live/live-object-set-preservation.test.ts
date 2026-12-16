import { describe, expect, it } from 'vite-plus/test';
import fs from 'node:fs';
import path from 'node:path';
import { BlueData } from '../blue-data';
import { LiveData } from '../live-data';
import { LiveObject } from './live-object';
import { LiveObjectBins } from './live-object-bins';
import { LiveObjectSet } from './live-object-set';
import { LiveObjectSetList } from './live-object-set-list';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PianoNote } from '../sound-objects/piano-roll/piano-note';
import { Scale } from '../sound-objects/piano-roll/scale';
import { loadSoundObjectFromXML } from '../sound-objects/sound-object-registry';
import { Element } from '../serialization/xml-reader';
import { prepareTriggerBatch } from './blue-live-trigger';

describe('LiveObjectSet legacy preservation', () => {
  function createBinsWithObjects(): LiveObjectBins {
    const bins = new LiveObjectBins(1, 4);
    const obj1 = new LiveObject();
    obj1.setUniqueId('keep-1');
    obj1.setEnabled(true);
    obj1.setSoundObject(new GenericScore());
    bins.setLiveObject(0, 0, obj1);

    const obj2 = new LiveObject();
    obj2.setUniqueId('keep-2');
    obj2.setEnabled(false);
    obj2.setSoundObject(new GenericScore());
    bins.setLiveObject(0, 1, obj2);
    return bins;
  }

  it('retains unresolved liveObjectRef identifiers in XML', () => {
    const set = new LiveObjectSet();
    set.setName('Mixed Set');
    set.setLiveObjectIds(['keep-1', 'gone-missing', 'keep-2']);

    const xml = set.saveAsXML();
    const diagnostics: string[] = [];
    expect(() => LiveObjectSet.loadFromXML(xml, createBinsWithObjects())).toThrow('report handler');
    const roundTripped = LiveObjectSet.loadFromXML(
      xml,
      createBinsWithObjects(),
      undefined,
      (report) => diagnostics.push(...report.map((item) => item.code)),
    );
    expect(diagnostics).toEqual(['P-LIVE-UNRESOLVED-REF']);

    // All three IDs are retained, including the missing one.
    expect(roundTripped.getLiveObjectIds()).toEqual(['keep-1', 'gone-missing', 'keep-2']);
  });

  it('resolves only existing objects when applying a set with missing references', () => {
    const bins = createBinsWithObjects();
    const set = new LiveObjectSet();
    set.setName('Mixed Set');
    set.setLiveObjectIds(['keep-1', 'gone-missing', 'keep-2']);

    const resolved = set.resolveLiveObjects(bins);
    // Only the two existing objects resolve; the missing ID is ignored safely.
    expect(resolved).toHaveLength(2);
    expect(resolved.map((o) => o.getUniqueId())).toEqual(['keep-1', 'keep-2']);
  });

  it('applying a set only changes the enabled mask', () => {
    const bins = createBinsWithObjects();
    const list = new LiveObjectSetList();
    const set = new LiveObjectSet();
    set.setName('Test');
    set.setLiveObjectIds(['keep-1']);
    list.add(set);

    // Before: keep-1 enabled, keep-2 disabled
    expect(bins.getLiveObject(0, 0)!.isEnabled()).toBe(true);
    expect(bins.getLiveObject(0, 1)!.isEnabled()).toBe(false);

    list.applySet(0, bins);

    // After applying {keep-1}: keep-1 enabled, keep-2 disabled (unchanged mask)
    expect(bins.getLiveObject(0, 0)!.isEnabled()).toBe(true);
    expect(bins.getLiveObject(0, 1)!.isEnabled()).toBe(false);
  });

  it('repeated application of the same set is a semantic no-op for the mask', () => {
    const bins = createBinsWithObjects();
    const list = new LiveObjectSetList();
    const set = new LiveObjectSet();
    set.setName('Test');
    set.setLiveObjectIds(['keep-1']);
    list.add(set);

    list.applySet(0, bins);
    const maskAfterFirst = bins.getEnabledLiveObjectSet().map((o) => o.getUniqueId());

    list.applySet(0, bins);
    const maskAfterSecond = bins.getEnabledLiveObjectSet().map((o) => o.getUniqueId());

    expect(maskAfterSecond).toEqual(maskAfterFirst);
  });
});

describe('LiveData legacy XML round-trip', () => {
  it(
    'preserves covered values from the Java-authored Blue Live MIDI example through trigger-only work',
    { timeout: 30_000 },
    async () => {
      const fixtureXml = fs.readFileSync(
        path.resolve(__dirname, '../../../../examples/features/blueLiveMidi.blue'),
        'utf8',
      );
      expect(() => BlueData.loadFromString(fixtureXml)).toThrow(/csladspaSettings/);
      // The complete historical example contains unsupported host settings.
      // Exercise its supported LiveData resource without accepting the project.
      const data = new BlueData();
      data.setLiveData(LiveData.loadFromXML(Element.parse(fixtureXml).getElement('liveData')!));
      const liveData = data.getLiveData();
      const target = liveData.getLiveObjectBins().getLiveObject(0, 0);

      expect(liveData.getCommandLine()).toBe('csound -Wdo devaudio -L stdin');
      expect(liveData.isCommandLineEnabled()).toBe(false);
      expect(liveData.isCommandLineOverride()).toBe(false);
      expect(target).not.toBeNull();
      expect(target!.getKeyTrigger()).toBe(-1);
      expect(target!.getMidiTrigger()).toBe(-1);

      const canonicalBefore = data.saveToString();
      const result = await prepareTriggerBatch(
        data.deepCopy() as BlueData,
        'selected',
        target!.getUniqueId(),
      );

      expect(result.kind).toBe('prepared');
      expect(data.saveToString()).toBe(canonicalBefore);

      const reloaded = BlueData.loadFromString(canonicalBefore);
      const reloadedTarget = reloaded.getLiveData().getLiveObjectBins().getLiveObject(0, 0);
      expect(reloaded.getLiveData().getCommandLine()).toBe('csound -Wdo devaudio -L stdin');
      expect(reloadedTarget?.getKeyTrigger()).toBe(-1);
      expect(reloadedTarget?.getMidiTrigger()).toBe(-1);
    },
  );

  it('round-trips sparse bins, key/MIDI metadata, and Repeat values', () => {
    const data = new BlueData();
    const ld = data.getLiveData();
    ld.setTempo(75);
    ld.setRepeat(8);
    ld.setRepeatEnabled(true);
    ld.setLiveCodeText('prints "test\\n"');

    const bins = ld.getLiveObjectBins();
    const obj = new LiveObject();
    obj.setUniqueId('legacy-cell');
    obj.setEnabled(true);
    obj.setKeyTrigger(60);
    obj.setMidiTrigger(1);
    obj.setSoundObject(new GenericScore());
    bins.setLiveObject(0, 3, obj);

    const xml = data.saveToString();
    const reloaded = BlueData.loadFromString(xml);

    const reloadedLd = reloaded.getLiveData();
    expect(reloadedLd.getTempo()).toBe(75);
    expect(reloadedLd.getRepeat()).toBe(8);
    expect(reloadedLd.isRepeatEnabled()).toBe(true);
    expect(reloadedLd.getLiveCodeText()).toBe('prints "test\\n"');

    const reloadedObj = reloadedLd.getLiveObjectBins().getLiveObject(0, 3);
    expect(reloadedObj).not.toBeNull();
    expect(reloadedObj!.getUniqueId()).toBe('legacy-cell');
    expect(reloadedObj!.isEnabled()).toBe(true);
    expect(reloadedObj!.getKeyTrigger()).toBe(60);
    expect(reloadedObj!.getMidiTrigger()).toBe(1);
  });

  it('preserves two sparse Live references to one tuned PianoRoll through safe save and copying', () => {
    const data = new BlueData();
    const roll = new PianoRoll();
    const scale = new Scale();
    scale.scaleName = 'Unequal';
    scale.baseFrequency = 220;
    scale.ratios = [1, 1.125, 1.5];
    roll.setScale(scale);
    roll.setTransposition(-2);
    roll.setInstrumentId('Bell');
    roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <amp>');
    const note = new PianoNote();
    const definition = roll.getFieldDefinitions()[0]!;
    note.initFields([definition]);
    note.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <amp> 7');
    note.getFields()[0]!.setValue(0.125);
    roll.addNote(note);
    data.getSoundObjectLibrary().addObject(roll);

    const live = data.getLiveData();
    live.setCommandLine('csound -o unsupported-legacy-device');
    live.setCommandLineEnabled(true);
    live.setCommandLineOverride(true);
    const bins = new LiveObjectBins(2, 4);
    for (const [column, row, id] of [
      [0, 3, 'first'],
      [1, 0, 'second'],
    ] as const) {
      const reference = new Instance();
      reference.setSoundObject(roll);
      const cell = new LiveObject();
      cell.setUniqueId(id);
      cell.setSoundObject(reference);
      bins.setLiveObject(column, row, cell);
    }
    live.setLiveObjectBins(bins);
    const set = new LiveObjectSet();
    set.setName('Sparse');
    set.setLiveObjectIds(['second', 'future-cell', 'first']);
    live.getLiveObjectSets().add(set);

    const before = data.saveToString();
    const diagnostics: string[] = [];
    const reloaded = BlueData.loadFromString(before, (report) =>
      diagnostics.push(...report.map((entry) => entry.code)),
    );
    expect(diagnostics).toEqual(['P-LIVE-UNRESOLVED-REF']);
    expect(reloaded.saveToString()).toBe(before);
    for (const graph of [reloaded, reloaded.deepCopy('history')]) {
      const loadedRoll = graph.getSoundObjectLibrary().getObject(0) as PianoRoll;
      const loadedLive = graph.getLiveData();
      expect(loadedLive.isCommandLineEnabled()).toBe(true);
      expect(loadedLive.isCommandLineOverride()).toBe(true);
      expect(loadedLive.getLiveObjectBins().getLiveObject(0, 0)).toBeNull();
      expect(loadedLive.getLiveObjectSets().getSets()[0]!.getLiveObjectIds()).toEqual([
        'second',
        'future-cell',
        'first',
      ]);
      const cells = loadedLive
        .getLiveObjectSets()
        .getSets()[0]!
        .resolveLiveObjects(loadedLive.getLiveObjectBins());
      expect(cells.map((cell) => cell.getUniqueId())).toEqual(['second', 'first']);
      for (const cell of cells) {
        expect((cell.getSoundObject() as Instance).getSoundObject()).toBe(loadedRoll);
      }
      expect(loadedRoll).not.toBe(roll);
      expect(loadedRoll.saveAsXML().toXml()).toBe(roll.saveAsXML().toXml());
    }

    const standalone = loadSoundObjectFromXML(Element.parse(roll.saveAsXML().toXml())) as PianoRoll;
    const pasted = standalone.deepCopy() as PianoRoll;
    expect(pasted.saveAsXML().toXml()).toBe(roll.saveAsXML().toXml());
    expect(pasted.getNotes()[0]!.getFields()[0]!.getFieldDef()).toBe(
      pasted.getFieldDefinitions()[0],
    );
    pasted.getScale().ratios[1] = 1.33;
    pasted.getNotes()[0]!.getFields()[0]!.setValue(0.875);
    expect(standalone.getScale().ratios[1]).toBe(1.125);
    expect(standalone.getNotes()[0]!.getFields()[0]!.getValue()).toBe(0.125);
    expect(() =>
      loadSoundObjectFromXML(
        Element.parse(roll.saveAsXML().toXml().replace('val="0.125"', 'val="unknown"')),
      ),
    ).toThrow(/field|numeric/i);
  });
  it('preserves trigger-only serialization invariance', () => {
    const data = new BlueData();
    const ld = data.getLiveData();
    const bins = ld.getLiveObjectBins();
    const obj = new LiveObject();
    obj.setUniqueId('trigger-cell');
    obj.setEnabled(true);
    obj.setSoundObject(new GenericScore());
    bins.setLiveObject(0, 0, obj);

    const xmlBefore = data.saveToString();
    const reloaded = BlueData.loadFromString(xmlBefore);
    const xmlAfter = reloaded.saveToString();

    expect(xmlAfter).toBe(xmlBefore);
  });
});
