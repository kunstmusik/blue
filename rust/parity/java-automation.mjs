// Exercise the public document path with raw Java cases that survive XML
// normalization. The private Rust tests cover the complete input inventory.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { builder, widget } from './project4.mjs';
import { referenceRequire } from './reference-build.mjs';

const { readProjectXml } = referenceRequire('index.js');
const { appendParameterScoreJava } = referenceRequire('automation/csd-parameter-automation.js');
const number = (bits) => Buffer.from(bits, 'hex').readDoubleBE();

function corpus() {
  const read = (name) =>
    readFileSync(
      new URL('../../fixtures/java-blue-automation-parity/v1/' + name, import.meta.url),
      'utf8',
    );
  const { schemaVersion, counts } = JSON.parse(read('manifest.json'));
  assert.equal(schemaVersion, 1);
  const rows = new Map();
  const categories = {};
  for (const [section, count] of Object.entries(counts.bySection)) {
    const [header, ...lines] = read(section + '.tsv')
      .replace(/\n$/, '')
      .split('\n');
    assert.equal(lines.length, count, section);
    const keys = header.split('\t');
    for (const line of lines) {
      const fields = line.split('\t');
      assert.equal(fields.length, keys.length, fields[0]);
      const row = Object.fromEntries(keys.map((key, i) => [key, fields[i]]));
      assert.ok(!rows.has(row.caseId), row.caseId);
      rows.set(row.caseId, row);
      categories[row.category] = (categories[row.category] ?? 0) + 1;
    }
  }
  assert.equal(rows.size, counts.total);
  assert.deepEqual(categories, counts.byCategory);
  return rows;
}

export function javaAutomationCases({ add, canonical, replace }) {
  const cases = corpus();
  function voice(params) {
    const slider = widget(
      'HSlider',
      'slider',
      '<objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value>',
    );
    const instrument = builder(slider, 'a1 oscili &lt;level&gt;, 660&#10;outs a1, a1', params);
    return replace(
      canonical,
      '</arrangement>',
      `<instrumentAssignment arrangementId="2">${instrument}</instrumentAssignment></arrangement>`,
    );
  }
  function level(xml, row) {
    const report = readProjectXml(xml, { kind: 'project', label: row.caseId });
    assert.ok(report.ok, JSON.stringify(row));
    return report.value.getArrangement().getInstrument(1).getParameters()[0];
  }
  const attrs = (bd, legacy) =>
    (bd ? ` bdresolution="${bd}"` : '') + (legacy ? ` resolution="${legacy}"` : '');
  for (const row of cases.values()) {
    if (row.operation !== 'parameter-load-save' && row.caseId !== 'c-res-parse-9') continue;
    if (row.expectedKind === 'exception' || row.caseId === 'c-res-param-scale-19') continue;
    const xml = voice(
      `<parameterList><parameter uniqueId="level-id" name="level" min="0" max="1" value="0.5"${attrs(row.parameterBdText, row.parameterLegacyText)} automationEnabled="true"><line min="0" max="1" version="2"${attrs(row.lineBdText, row.lineLegacyText)}><linePoint x="0" y="0.13"/><linePoint x="0.5" y="0.47"/><linePoint x="1" y="0.91"/></line></parameter></parameterList>`,
    );
    const p = level(xml, row);
    assert.equal(p.getResolutionText(), row.expectedCanonicalText, JSON.stringify(row));
    assert.equal(p.getResolution(), number(row.expectedDoubleBits), JSON.stringify(row));
    add('Java automation ' + row.caseId, xml);
  }

  for (const id of [
    'c-rt-mgr-44100',
    'c-rt-mgr-48000',
    'c-rt-mgr-96000',
    'c-rt-mgr-unquantized',
    'c-rt-adjacent-below',
    'c-rt-adjacent-above',
    'c-off-line-path',
    'c-off-final-note',
    'c-off-render-clip-end',
    'c-off-render-clip-start-unquantized',
    'c-off-negative-resolution',
    'c-off-multi-segment',
    'c-off-stepped-flat',
    'c-off-tiny-values',
    'c-off-sentinel-open',
  ]) {
    const row = cases.get(id);
    assert.ok(row, id);
    const context = JSON.stringify(row);
    const start = number(row.evaluationTimeBits ?? row.renderStartBits);
    if (row.sampleRateBits)
      assert.equal(number(row.sampleNumberBits) / number(row.sampleRateBits), start, context);
    const points = row.pointsBits.split(';').map((pair) => pair.split(':').map(number));
    const line = points.map(([x, y]) => `<linePoint x="${x}" y="${y}"/>`).join('');
    const params = `<parameterList><parameter uniqueId="level-id" name="level" min="0" max="1" value="0.25" bdresolution="${row.resolutionText}" automationEnabled="true"><line min="0" max="1" version="2">${line}</line></parameter></parameterList>`;
    let xml = voice(params);
    if (start) xml = replace(xml, '<renderStartTime>0', `<renderStartTime>${start}`);
    if (row.renderEndBits && number(row.renderEndBits))
      xml = replace(xml, '<renderEndTime>-1', `<renderEndTime>${number(row.renderEndBits)}`);
    const parameter = level(xml, row);
    assert.deepEqual(
      parameter.getPoints().map(({ time, value }) => [time, value]),
      points,
      context,
    );
    assert.equal(
      parameter.getValue(start),
      number(row.expectedBits ?? row.expectedInitialBits),
      context,
    );
    if (row.renderEndBits) {
      const fragment = appendParameterScoreJava({
        parameter,
        instrumentId: Number(row.instrumentId),
        renderStart: start,
        renderEnd: number(row.renderEndBits),
      });
      assert.equal(Buffer.from(fragment).toString('base64'), row.expectedScoreBase64, context);
    }
    add('Java automation ' + id, xml);
  }
}
