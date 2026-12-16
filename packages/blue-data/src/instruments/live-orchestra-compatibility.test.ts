import { describe, expect, it } from 'vite-plus/test';
import { BlueData } from '../blue-data';
import { readProjectXml } from '../blue-data/xml-policy';
import { readResourceXml } from '../resource-xml-policy';
import type { XmlSource } from '../serialization/xml-load';
import { Element } from '../serialization/xml-reader';
import { GenericInstrument } from './generic-instrument';
import { InstrumentLibrary } from './instrument-library';
import { PythonInstrument } from './python-instrument';

// Behavioral reference: Java Blue 3ca3f40579c48a023299a68130d8ab6b9e950974.
// Arrangement loads and writes rows in document order and skips disabled bodies.
// InstrumentAssignment defaults an absent isEnabled to true. GenericInstrument
// round-trips instrumentText without trimming. Keep Blue's stricter validators.
const text = '\n  aSound = 0.125  \n\tblueMixerOut aSound, aSound\n\n';
const sources: XmlSource[] = [
  { kind: 'instrument', label: 'disk fixture', nativePath: 'C:\\Music\\Source.blueInstr' },
  { kind: 'library', label: 'Library fixture', libraryItemId: 'instrument-source' },
  { kind: 'instrument', label: 'BlueShare fixture' },
];

function makeProject() {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setName('Written source');
  instrument.setText(text);
  const retained = new PythonInstrument();
  retained.setName('Retained host-backed instrument');
  retained.setText('\n  # original host code\n  instrument = "out 0"\n');
  const arrangement = data.getArrangement();
  arrangement.addInstrumentWithId(instrument, '2');
  arrangement.addInstrumentWithId(retained, '100');
  arrangement.getArrangement()[1]!.enabled = false;
  return { data, instrument, retained };
}

describe('live Orchestra preserves Java-compatible authored resources', () => {
  it('keeps missing Use, disabled type/content, ordinary score, disk CSD and canonical XML', () => {
    const { data, retained } = makeProject();
    data.getGlobalOrcSco().setGlobalSco('i 2.125 0 0.5');
    const canonical = data.saveToString();
    const historical = canonical.replace('arrangementId="2" isEnabled="true"', 'arrangementId="2"');
    expect(historical).not.toBe(canonical);
    const reload = BlueData.loadFromString(historical);
    expect(reload.getArrangement().getArrangement()).toMatchObject([
      { arrangementId: '2', enabled: true, instr: expect.any(GenericInstrument) },
      { arrangementId: '100', enabled: false, instr: expect.any(PythonInstrument) },
    ]);
    expect((reload.getArrangement().getInstrumentById('2') as GenericInstrument).getText()).toBe(
      text,
    );
    expect((reload.getArrangement().getInstrumentById('100') as PythonInstrument).getText()).toBe(
      retained.getText(),
    );
    expect(reload.saveToString()).toBe(canonical);
    const csd = reload.toDiskCSD();
    expect(csd).toBe(data.toDiskCSD());
    expect(csd).toContain('i 2.125 0 0.5');
    expect(csd).not.toContain('Retained host-backed instrument');
    expect(csd).not.toContain('@blue-live-orchestra');
  });

  it('produces independent standalone, Library and BlueShare copies, including retained body types', () => {
    const { instrument, retained } = makeProject();
    const library = new InstrumentLibrary();
    for (const authored of [instrument, retained]) {
      const xml = authored.saveAsXML().toXml();
      for (const source of sources) {
        const result = readResourceXml('instrument', xml, source);
        expect(result).toMatchObject({ ok: true, diagnostics: [] });
        if (
          result.ok &&
          (result.value instanceof GenericInstrument || result.value instanceof PythonInstrument)
        ) {
          expect(result.value).not.toBe(authored);
          expect(result.value.getText()).toBe(authored.getText());
          expect(result.value.saveAsXML().toXml()).toBe(xml);
          result.value.setText('independent edit');
          expect(authored.saveAsXML().toXml()).toBe(xml);
        }
      }
      library.addInstrument(authored.deepCopy());
    }
    const xml = library.saveAsXML().toXml();
    const copy = InstrumentLibrary.loadFromXML(Element.parse(xml));
    expect(copy.saveAsXML().toXml()).toBe(xml);
    expect(copy.getAllInstruments()).toMatchObject([
      expect.any(GenericInstrument),
      expect.any(PythonInstrument),
    ]);
    (copy.getAllInstruments()[0] as GenericInstrument).setText('other copy');
    expect(library.saveAsXML().toXml()).toBe(xml);
  });

  it('reports unexpected or invalid payloads before replacing a project or installing a resource', () => {
    const { data, instrument } = makeProject();
    const canonical = data.saveToString();
    for (const [invalid, member] of [
      [canonical.replace('isEnabled="true"', 'isEnabled="sometimes"'), '@isEnabled'],
      [canonical.replace('arrangementId="2"', 'arrangementId="2" unknown="1"'), '@unknown'],
    ]) {
      const result = readProjectXml(invalid!);
      expect(result).toMatchObject({
        ok: false,
        diagnostics: [
          { severity: 'error', member, path: expect.stringMatching(/instrumentAssignment/) },
        ],
      });
      expect(result).not.toHaveProperty('value');
      expect(data.saveToString()).toBe(canonical);
    }
    const xml = instrument.saveAsXML().toXml();
    for (const source of sources) {
      const result = readResourceXml(
        'instrument',
        xml.replace('blue.orchestra.GenericInstrument', 'blue.orchestra.Unknown'),
        source,
      );
      expect(result).toMatchObject({
        ok: false,
        diagnostics: [{ severity: 'error', source, member: '@type' }],
      });
      expect(result).not.toHaveProperty('value');
    }
    expect(instrument.saveAsXML().toXml()).toBe(xml);
  });
});
