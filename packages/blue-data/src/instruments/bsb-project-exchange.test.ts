import { describe, expect, it } from 'vite-plus/test';
import { readLineXml } from '../automation/line-xml';
import { readProjectXml } from '../blue-data/xml-policy';
import { Effect } from '../mixer/effect';
import { readResourceXml } from '../resource-xml-policy';
import { Element } from '../serialization/xml-reader';
import { BlueSynthBuilder } from './blue-synth-builder';

import { BSBLabel } from './blue-synth-builder/bsb-label';
import { decodeBsbColorToCss, encodeCssColorToJavaHex } from './blue-synth-builder/bsb-color';

const source = { kind: 'library', label: 'Envelope' } as const;
const points = '<linePoint x="1" y="0"/><linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/>';
const line = `<line version="2" name="env" min="0" max="1">${points}</line>`;
const graphic = `<graphicInterface>
  <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject" uniqueId="curve">
    <objectName>curve</objectName><xMax>2</xMax>
    <lines><line name="first" min="0" max="1"/>${line}</lines>
  </bsbObject>
</graphicInterface>`;
const instrument = `<instrument type="blue.orchestra.BlueSynthBuilder">
  <instrumentText>&lt;curve_env&gt;</instrumentText>${graphic}
</instrument>`;

describe('BlueSynthBuilder project exchange', () => {
  it('keeps signed traversal through history and two project saves, warning once per line', () => {
    let xml = `<blueData><arrangement><instrumentAssignment arrangementId="1">${instrument}</instrumentAssignment></arrangement></blueData>`;
    for (let pass = 0; pass < 3; pass++) {
      const report = readProjectXml(xml);
      if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
      expect(report.diagnostics.filter((d) => d.code === 'BSB-LINE-ORDER')).toEqual([
        expect.objectContaining({
          severity: 'warning',
          path:
            '/blueData/arrangement[1]/instrumentAssignment[1]/instrument[1]/graphicInterface[1]/bsbObject[1]' +
            (pass ? '/bsbObject[1]' : '') +
            '/lines[1]/line[2]',
          member: 'linePoint',
          value: '0.75',
          recovery:
            'Review the descending segment before playback. Older Electron builds may reject this envelope.',
        }),
      ]);
      const copy = report.value.historyCopy();
      const builder = copy.getArrangement().getInstrument(0) as BlueSynthBuilder;
      expect(builder.generateInstrument()).toContain('0.0 0 -0.5 1 -0.5 0');
      xml = copy.saveToString();
    }
  });

  it.each(['instrument', 'effect'] as const)('warns on each detached %s read', (kind) => {
    let xml = kind === 'instrument' ? instrument : `<effect>${graphic}</effect>`;
    for (let pass = 0; pass < 3; pass++) {
      const result = readResourceXml(kind, xml, source);
      if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
      expect(result.diagnostics).toEqual([
        expect.objectContaining({ code: 'BSB-LINE-ORDER', source }),
      ]);
      xml = (result.value as BlueSynthBuilder | Effect).saveAsXML().toXml();
    }
  });

  it.each([
    line.replace('version="2"', 'version="1"'),
    line.replace('version="2"', ''),
    line.replace(points, '<points>1,0 0.75,1</points>'),
    line.replace(points, points + '<points/>'),
    line.replace('0.75', 'NaN'),
    line.replace('0.75', '1e308'),
    line.replace(points, '<linePoint x="8e307" y="0"/><linePoint x="-8e307" y="0"/>'),
  ])('rejects invalid or historical descending data in %s', (invalid) => {
    const report = readResourceXml('instrument', instrument.replace(line, invalid), source);
    expect(report.ok).toBe(false);
    expect(report.diagnostics.at(-1)?.path).toContain('/lines[1]/line[2]');
  });

  it('keeps other Line owners strict and accepts equal x without warning', () => {
    expect(() => readLineXml(Element.parse(line))).toThrow('not ordered');
    const report = readResourceXml(
      'instrument',
      instrument.replace(points, '<linePoint x="1" y="0"/><linePoint x="1" y="1"/>'),
      source,
    );
    expect(report).toMatchObject({ ok: true, diagnostics: [] });
  });

  it.each(['&lt;b&gt;text&lt;/b&gt;', 'size="3"', '&amp;nbsp;'])(
    'rejects a competing legacy label font in %s',
    (label) => {
      const xml = `<instrument type="blue.orchestra.BlueSynthBuilder"><graphicInterface>
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel">
        <label>${label}</label><font><size>0.25</size></font>
      </bsbObject>
    </graphicInterface></instrument>`;
      const report = readResourceXml('instrument', xml, source);
      expect(report).toMatchObject({
        ok: false,
        diagnostics: [
          { code: 'conflict', path: '/instrument/graphicInterface[1]/bsbObject[1]/font[1]' },
        ],
      });
    },
  );

  it('retains every Java color alpha through the CSS form', () => {
    for (let a = 0; a <= 255; a++) {
      const hex = '0x123456' + a.toString(16).padStart(2, '0');
      expect(encodeCssColorToJavaHex(decodeBsbColorToCss(hex))).toBe(hex);
    }
  });

  it('keeps the previous label when legacy formatting and a font conflict', () => {
    const label = new BSBLabel();
    const before = { ...label };
    const raw = Element.parse(
      '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="new"><x>9</x><label>&lt;b&gt;x&lt;/b&gt;</label><font><size>0.25</size></font></bsbObject>',
    );
    expect(() => label.loadFromXML(raw)).toThrow('Legacy label markup');
    expect({ ...label }).toEqual(before);
  });

  it('keeps every tiny widget font readable while retaining ordinary integral rounding', () => {
    const font = '<font><size>0.25</size></font>';
    let xml = `<instrument type="blue.orchestra.BlueSynthBuilder"><graphicInterface>
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup"><font><size>12.75</size></font>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">${font}
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel"><label>plain</label>${font}</bsbObject>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob">${font}</bsbObject>
        </bsbObject>
      </bsbObject>
    </graphicInterface></instrument>`;
    expect(readResourceXml('instrument', xml.replace('0.25', '0'), source).ok).toBe(false);
    for (let pass = 0; pass < 3; pass++) {
      const report = readResourceXml('instrument', xml, source);
      if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
      xml = (report.value as BlueSynthBuilder).saveAsXML().toXml();
      expect(xml.match(/<size>0\.25<\/size>/g)).toHaveLength(3);
      expect(xml).toContain('<size>13.0</size>');
    }
  });
});
