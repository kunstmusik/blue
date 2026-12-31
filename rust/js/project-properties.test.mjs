import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/project-udos.blue', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

test(
  'settings reject malformed batches atomically and keep render profiles independent',
  options,
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'settings.blue', 'settings').ok);
    const { document, revision } = project.patch(null, {});
    const before = project.projectProperties();
    const apply = (edit) => project.applyProjectProperties({ document, revision, edit });
    for (const bad of [
      { sampleRate: '-1' },
      { channels: '257' },
      { extra: undefined },
      { ksmps: null },
      { author: [] },
      { clojureDependencies: [['x', 'y']] },
      { notes: () => '' },
      {
        get sampleRate() {
          return '96000';
        },
      },
    ]) {
      const edit = Object.create(null, Object.getOwnPropertyDescriptors(bad));
      edit.title = 'should not commit';
      assert.throws(() => apply(edit));
      assert.deepEqual(project.projectProperties(), before);
    }
    assert.equal(apply({ sampleRate: before.sampleRate }), false);
    const edit = {
      author: 'new author',
      sampleRate: '88200',
      diskKsmps: '8',
      clojureDependencies: [{ coordinates: 'demo/math', version: '1.0' }],
    };
    assert.equal(apply(edit), true);
    assert.throws(() => apply({ title: 'later' }));
    assert.deepEqual(project.projectProperties(), { ...before, ...edit });
  },
);
