// Probe portable CSD generation separately from the XML inventory. This API
// has no host callbacks. Never run Csound or interpret project code here.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { inspect, isDeepStrictEqual } from 'node:util';
import { Project } from '../target/node/blue_data_wasm.js';
import { visitExamples } from './examples.mjs';
import { playbackReference } from './playback4.mjs';
import { referenceRequire } from './reference-build.mjs';

// Only these reviewed legacy Sound scores may reach TypeScript generation.
// Check both before compiling either, and use the exact bytes checked here.
const reviewed = [
  [
    'examples/techniques/pvoc2.blue',
    '4729df6eee9e8b9b5fb80a172cd7e00ca63c5e41e80c58a0c86a30b5df53f81a',
  ],
  [
    'packages/blue-app/assets/examples/techniques/pvoc2_audio_machine.blue',
    '684deaa0614aabfccb2a31979f05c66be2996b4b9b258b703193df7b4e6fe5f9',
  ],
].map(([path, digest]) => {
  const bytes = readFileSync(new URL('../../' + path, import.meta.url));
  assert.equal(
    createHash('sha256').update(bytes).digest('hex'),
    digest,
    path + ' changed. Review for executable content before updating the digest.',
  );
  return { path, xml: bytes.toString('utf8') };
});

function compare(actual, expected, label) {
  if (isDeepStrictEqual(actual, expected)) return;
  const format = (value) =>
    typeof value === 'string'
      ? value
      : inspect(value, { sorted: true, depth: null, maxStringLength: null, maxArrayLength: null });
  const a = format(actual);
  const b = format(expected);
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  const excerpt = (text) => JSON.stringify(text.slice(Math.max(0, i - 40), i + 80));
  throw new Error(
    label + ' differs at offset ' + i + ': WASM ' + excerpt(a) + ', TypeScript ' + excerpt(b),
  );
}

function checkSound(path, xml) {
  const { readProjectXml } = referenceRequire('index.js');
  const report = readProjectXml(xml, { kind: 'project', label: path });
  assert.ok(report.ok, path + ' TypeScript load failed');
  const project = report.value;
  const realtime = project.toCSD();
  const disk = project.toDiskCSD();
  const { realtimePlayback, blueLive } = playbackReference(project);
  assert.equal(realtime.match(/opcode\s+pan_gm2\b/g)?.length, 1, path + ' shared pan UDO');
  assert.ok(realtime.includes('ga_bluesub_Master_0'), path + ' missing mixer');
  for (const name of ['timePointer', 'panning']) {
    assert.equal(realtimePlayback.parameters.filter((p) => p.name === name).length, 3, path);
  }

  let input = xml;
  for (const stage of ['original', 'canonical reload']) {
    const label = path + ' ' + stage;
    const doc = new Project();
    try {
      assert.ok(JSON.parse(doc.loadXml(input, 'example', 'probe')).ok, label);
      const saved = doc.saveXml();
      compare(doc.toCSD(), realtime, label + ' realtime');
      compare(doc.toDiskCSD(), disk, label + ' disk');
      compare(JSON.parse(doc.toRealtimePlaybackCSD()), realtimePlayback, label + ' playback');
      compare(JSON.parse(doc.toBlueLiveCSD()), blueLive, label + ' Blue Live');
      assert.ok(doc.saveXml() === saved, label + ' generation changed the project');
      input = saved;
    } finally {
      doc.free();
    }
  }
}

for (const { path, xml } of reviewed) checkSound(path, xml);

const expected = [
  'blue.soundObject.PythonObject requires an external score runtime.',
  'blue.clojure.soundObject.ClojureObject requires an external score runtime.',
  'blue.soundObject.External requires an external score runtime.',
  'Machine requires the PYTHON runtime.',
  'PythonProcessor requires a Python host.',
];

function generate(xml) {
  const doc = new Project();
  try {
    assert.ok(JSON.parse(doc.loadXml(xml, 'example', 'probe')).ok);
    const saved = doc.saveXml();
    const patch = doc.patch(undefined, JSON.stringify({ title: 'Probe' }));
    doc.applyPatch(doc.applyPatch(patch));
    assert.ok(doc.saveXml() === saved, 'Title edit did not undo cleanly');
    try {
      const realtime = doc.toCSD();
      const disk = doc.toDiskCSD();
      assert.ok(realtime.includes('<CsScore>') && disk.includes('<CsScore>'));
      return { result: 'generated' };
    } catch (error) {
      const reason = expected.find((text) => error.message?.endsWith(': ' + text));
      if (!reason) throw error;
      return { result: reason };
    } finally {
      assert.ok(doc.saveXml() === saved, 'CSD generation changed the project');
    }
  } finally {
    doc.free();
  }
}

const { rows, unique } = await visitExamples(generate);
const counts = new Map();
for (const { result } of unique.values()) {
  counts.set(result, 1 + (counts.get(result) ?? 0));
}
const paths = rows.filter(({ result }) => result === 'generated').length;
console.log(
  'Portable realtime and disk CSD without hosts',
  counts.get('generated') + '/' + unique.size,
  'distinct originals,',
  paths + '/' + rows.length,
  'paths. First results by distinct project',
  Object.fromEntries(counts),
);
assert.ok(counts.get('generated') >= 27 && paths >= 46, 'Generation coverage decreased');
