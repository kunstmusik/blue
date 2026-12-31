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
  'project code edits stay revision bound and cannot change fields during serialization',
  options,
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(readFileSync(fixture, 'utf8'), 'raw.blue', 'raw')).ok);
    const prior = raw.patch(null, '{}');
    const owner = JSON.parse(prior);
    assert.throws(() =>
      raw.applyProjectCode(
        JSON.stringify({
          document: owner.document,
          revision: owner.revision,
          field: { tables: null },
          text: 'malformed',
        }),
      ),
    );
    assert.equal(raw.patch(null, '{}'), prior);
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.throws(() => project.projectCode('tables'), /no project/i);
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'code.blue', 'code').ok);
    const { document, revision } = project.patch(null, {});
    const edit = { document, revision, field: 'globalOrchestra', text: '\tgiFreq init 880\n' };
    const before = project.projectCode('globalOrchestra');
    for (const patch of [
      null,
      [edit],
      { ...edit, text: null },
      { ...edit, field: 'globalOrc' },
      { ...edit, toJSON: () => edit },
      { ...edit, extra: undefined },
      { ...edit, text: '\0' },
    ]) {
      assert.throws(() => project.applyProjectCode(patch));
      assert.equal(project.projectCode('globalOrchestra'), before);
    }
    assert.equal(project.applyProjectCode({ ...edit, text: before }), false);
    assert.equal(project.applyProjectCode(edit), true);
    assert.throws(() => project.applyProjectCode({ ...edit, field: 'globalScore' }));
    assert.equal(project.projectCode(edit.field), edit.text);
  },
);
