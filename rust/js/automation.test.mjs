import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const bindings = '../target/node/blue_data_wasm.js';

test(
  'Score automation addresses owners, protects curves and rejects stale and internal commands',
  {
    skip:
      !existsSync(new URL(bindings, import.meta.url)) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const project = new BlueProject(createRequire(import.meta.url)(bindings));
    t.after(() => project.close());
    const xml = readFileSync(new URL('../fixtures/automation-gain.blue', import.meta.url), 'utf8');
    assert.ok(project.load(xml, 'gain', 'gain').ok);
    const snapshot = () => project.automationSnapshot();
    const gain = () => snapshot().parameters.find((p) => p.id === 'study-gain');
    const { owner, id } = gain();
    const [a, b] = snapshot().layers;
    const patch = (op, layer = a.id) => ({
      document: snapshot().document,
      revision: project.revision(),
      layer,
      op,
    });
    const apply = (type, extra = {}, layer) =>
      project.applyAutomation(patch({ type, id, owner, ...extra }, layer));
    const bad = patch({ type: 'assign', owner, id, enable: true });
    const initial = project.saveXml();
    for (const op of [
      ['clear'],
      ['assign', owner, id, true],
      ['color', owner, id, 5],
      ['remove', owner, id],
      { type: 'restore' },
      { type: 'assign', owner, id, enable: true, unknown: true },
      { type: 'clear', id },
      { type: 'assign', owner: 'bad', id, enable: true },
    ]) {
      assert.throws(() => project.applyAutomation(patch(op)));
    }
    assert.equal(project.saveXml(), initial);
    assert.ok(apply('assign', { enable: false }));
    assert.equal(gain().enabled, false);
    assert.ok(apply('assign', { enable: true }));
    assert.throws(() => project.applyAutomation(bad), /stale/i);
    assert.equal(gain().enabled, true);
    assert.equal(apply('select'), false);
    assert.ok(apply('color', { color: 12345 }));
    assert.ok(apply('move', { from: a.id }, b.id));
    assert.equal(gain().color, 12345);
    assert.deepEqual(snapshot().layers[1].ids, [id]);
    assert.ok(apply('remove', {}, b.id));
    assert.equal(gain().enabled, false);
    assert.equal(gain().points.length, 4);
    assert.ok(apply('assign', { enable: true }));
    assert.ok(project.applyAutomation(patch({ type: 'clear' })));
    assert.equal(project.applyAutomation(patch({ type: 'cleanup' })), false);
  },
);
