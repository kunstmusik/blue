// Probe portable CSD generation separately from the XML inventory. This API
// has no host callbacks. Never run Csound or interpret project code here.
import assert from 'node:assert/strict';
import { Project } from '../target/node/blue_data_wasm.js';
import { visitExamples } from './examples.mjs';

const expected = [
  'blue.soundObject.PythonObject requires an external score runtime.',
  'blue.clojure.soundObject.ClojureObject requires an external score runtime.',
  'blue.soundObject.External requires an external score runtime.',
  'Machine requires the PYTHON runtime.',
  'PythonProcessor requires a Python host.',
  'Machine private voices require a nonempty body without parameter bindings, local opcodes or always-on helpers.',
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
assert.ok(counts.get('generated') >= 25 && paths >= 44, 'Generation coverage decreased');
