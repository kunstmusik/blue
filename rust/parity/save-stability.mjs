// Check two saves. A first save alone misses drift in the reference automation writer.
import assert from 'node:assert/strict';
import { builder, widget } from './project4.mjs';

const font = '<font><name>Roboto</name><size>0.25</size></font>';
const instrument = builder(
  widget('Group', 'tiny', font).replace('uniqueId=', 'id=') +
    widget('Label', 'fine', '<label>Fine</label>' + font, 2),
  '; inert',
);
const effect = (version, points) =>
  '<effect><bsbParameterList><parameter uniqueId="p" name="level" min="0" max="1.08" ' +
  'bdresolution="0.1" automationEnabled="true"><line min="0" max="1.08"' +
  version +
  '>' +
  points +
  '</line></parameter></bsbParameterList></effect>';
const absolute = effect(' version="2"', '<linePoint x="0" y="1.06"/>');
const stable = absolute.replace('1.06', '1.04');
const unstable = [
  absolute,
  effect(' version="1"', '<linePoint x="0" y="0.98"/>'),
  effect('', '<linePoint x="0" y="0.98"/>'),
  effect(' version="2"', '<points>0,1.06</points>'),
];

export const writerCases = new Set(unstable);
export const writerResources = [
  ['effect', stable],
  ['instrument', instrument],
  ...unstable.map((xml) => ['effect', xml]),
];

function checkAutomation(xml, first, second, report, prefix) {
  assert.match(first, /<linePoint x="0\.0" y="1\.1"\/>/);
  assert.match(second, /<linePoint x="0\.0" y="1\.08"\/>/);
  assert.equal(report.ok, false);
  const member = xml.includes('<points>') ? 'points' : 'linePoint';
  const errors = report.diagnostics.filter((d) => d.severity === 'error');
  assert.equal(errors.length, 1);
  const [error] = errors;
  assert.equal(error.code, 'unsupported');
  assert.equal(error.member, member);
  assert.equal(error.path, prefix + '/bsbParameterList[1]/parameter[1]/line[1]/' + member + '[1]');
  assert.match(error.message, /automation point that changes on reload/);
}

export function verifyWriterResource(xml, first, reopen, actual) {
  assert.ok(first.ok);
  checkAutomation(xml, first.xml, reopen(first.xml).xml, actual, '/effect');
}

export async function checkWriterStability({ page, inspect, rust, readProjectXml }) {
  const initial =
    '<blueData><arrangement><instrumentAssignment arrangementId="1">' +
    instrument +
    '</instrumentAssignment></arrangement></blueData>';
  await inspect(initial.replaceAll('<name>Roboto</name>', '<name/>'), page, false, (saved) =>
    assert.equal(saved.match(/<font>\s*<name(?:\s*\/>|><\/name>)/g)?.length, 2),
  );
  for (const [size, expected] of [
    ['0.25', '0.25'],
    ['0.5', '1.0'],
    ['1000000000000000100', '1000000000000000100.0'],
  ]) {
    const xml = initial.replaceAll('<size>0.25</size>', `<size>${size}</size>`);
    await inspect(xml, page, false, (saved) =>
      assert.equal(saved.split(`<size>${expected}</size>`).length - 1, 2),
    );
  }

  const project = (item) =>
    '<blueData version="2.10.1"><mixer><channel><name>Master</name><effectsChain bin="pre">' +
    item +
    '</effectsChain></channel></mixer></blueData>';
  await inspect(project(stable), page, false, (xml) =>
    assert.match(xml, /<linePoint x="0\.0" y="1\.0"\/>/),
  );
  const invalid = unstable.map(project);
  for (const xml of invalid) {
    const once = readProjectXml(xml).value.saveToString();
    const twice = readProjectXml(once).value.saveToString();
    const result = await rust(xml, undefined, page);
    checkAutomation(
      xml,
      once,
      twice,
      result.report,
      '/blueData/mixer[1]/channel[1]/effectsChain[1]/effect[1]',
    );
  }
  console.log('Repeat-save stability: 5 accepted, 4 rejected');
  return { initial, invalid };
}
