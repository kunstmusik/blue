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

test(
  'edits MIDI mappings through the public JS command and rejects malformed inputs',
  options,
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const fixture = new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url);
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'midi.blue', 'midi').ok);
    const before = project.midiInput();
    const { document, revision } = project.patch(null, {});
    const patch = (edit) => ({ document, revision, edit });
    assert.equal(project.midiInputTarget(), 1);
    assert.deepEqual(project.mapMidiInput(60, 90), [8, 90]);
    for (const edit of [
      { keyMapping: 'unsupported' },
      { velocityMapping: null },
      { scale: ['name', 1, 2, [1]] },
      { scale: { ...before.scale, ratios: [] } },
      { pitchConstant: 'bad\0text' },
      { extra: true },
    ]) {
      assert.throws(() => project.applyMidiInput(patch(edit)));
      assert.deepEqual(project.midiInput(), before);
    }
    for (const key of [null, -1, 256, 60.5, NaN, '60'])
      assert.throws(() => project.mapMidiInput(key, 90), /Expected a MIDI byte/);
    assert.equal(project.applyMidiInput(patch({ keyMapping: before.keyMapping })), false);
    assert.equal(
      project.applyMidiInput(
        patch({ keyMapping: 'MIDI', velocityMapping: 'CONSTANT', ampConstant: '.25' }),
      ),
      true,
    );
    assert.throws(() => project.applyMidiInput(patch({ keyMapping: 'OCT' })), /stale/i);
    assert.deepEqual(project.mapMidiInput(60, 90), [60, 0.25]);
    assert.equal(project.midiInput().ampConstant, '.25');
  },
);
