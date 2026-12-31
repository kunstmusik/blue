import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

test('Scratch Pad rejects malformed edits and returns detached values', options, (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  t.after(() => project.close());
  const fixture = new URL('../fixtures/sine.blue', import.meta.url);
  assert.ok(project.load(readFileSync(fixture, 'utf8'), 'notes.blue', 'notes').ok);
  const { document, revision } = project.patch(null, {});
  const apply = (edit) => project.applyScratchPad({ document, revision, edit });
  const before = project.scratchPad();
  for (const edit of [
    { text: 'bad\0text', wordWrapEnabled: !before.wordWrapEnabled },
    { text: '\ud800' },
    { text: 700 },
    { text: null },
    { wordWrapEnabled: 'false', text: 'rejected' },
    { unknown: 'field' },
    {
      get text() {
        return 'rejected';
      },
    },
    ['text', true],
  ]) {
    assert.throws(() => apply(edit));
    assert.deepEqual(project.scratchPad(), before);
    assert.equal(project.revision(), revision);
  }
  assert.equal(apply({ text: before.text }), false);
  const notes = '  🎵 & notes\n\t ';
  assert.equal(apply({ text: notes }), true);
  assert.equal(project.scratchPad().text, notes);
  before.text = 'Local copy';
  assert.equal(project.scratchPad().text, notes);
  assert.throws(() => apply({ wordWrapEnabled: false }));
});
