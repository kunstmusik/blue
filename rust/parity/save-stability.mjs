// A live Electron first save is an unsafe oracle for these exact inputs.
// Check both reference saves and require Rust to preserve or refuse up front.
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

export const writerCases = new Map([
  [instrument, 'instrument'],
  ...unstable.map((xml) => [xml, 'effect']),
]);
export const writerResources = [
  ['effect', stable],
  ...Array.from(writerCases, ([xml, kind]) => [kind, xml]),
];

function readableFontSave(first, reopen) {
  assert.equal(first.match(/<size>0\.0<\/size>/g)?.length, 2);
  assert.equal(reopen(first).ok, false);
  const preserved = first.replaceAll('<size>0.0</size>', '<size>0.25</size>');
  assert.ok(reopen(preserved).ok);
  return preserved;
}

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
  if (xml === instrument) {
    assert.deepEqual(actual, {
      ok: true,
      diagnostics: [],
      xml: readableFontSave(first.xml, reopen),
      reopen: [],
    });
    assert.equal(reopen(actual.xml).xml, first.xml);
  } else {
    checkAutomation(xml, first.xml, reopen(first.xml).xml, actual, '/effect');
  }
}

export async function checkWriterStability({ page, inspect, rust, readProjectXml }) {
  // Allocate the default mixer's parameter IDs once, so the reference
  // and Rust must agree on every byte other than the two font sizes.
  const empty = readProjectXml('<blueData version="2.10.1"/>').value.saveToString();
  const initial = empty.replace(
    '<arrangement/>',
    '<arrangement><instrumentAssignment arrangementId="1">' +
      instrument +
      '</instrumentAssignment></arrangement>',
  );
  await inspect(initial.replaceAll('<size>0.25</size>', '<size>0.5</size>'), page, false, (xml) =>
    assert.equal(xml.match(/<size>1\.0<\/size>/g)?.length, 2),
  );
  const first = readProjectXml(initial).value.saveToString();
  const expected = readableFontSave(first, readProjectXml);
  const { report, saved } = await rust(initial, undefined, page, false, expected);
  assert.ok(report.ok);
  assert.equal(readProjectXml(saved).value.saveToString(), first);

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
  console.log('Repeat-save stability: 3 accepted, 4 rejected');
  return { initial, invalid };
}
