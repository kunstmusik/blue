import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/sine.blue', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

test('managed Clips operations preserve bin identity, guard occupancy and reopen', options, (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  t.after(() => project.close());
  const input = readFileSync(fixture, 'utf8').replace(
    '  </score>',
    '<trackLayerGroup name="Tracks" uniqueId="g"><tracks><track uniqueId="a"/></tracks></trackLayerGroup></score>',
  );
  const grid = () => project.clipsSnapshot();
  const patch = (op) => {
    const { document, revision } = grid();
    return { document, revision, op };
  };
  const apply = (op) => project.applyClips(patch(op));
  assert.throws(grid);
  assert.ok(project.load(input, 'clips.blue', 'grid').ok);
  const stale = patch({ type: 'createScene' });
  assert.ok(project.applyClips(stale));
  assert.throws(() => project.applyClips(stale));
  const sceneId = grid().scenes[0].id;
  const slot = { sceneId, groupId: 'g', trackId: 'a' };
  const expected = { kind: 'keep' };
  assert.ok(apply({ type: 'createClip', slot, expected, objectType: 'genericScore' }));
  const clipId = grid().scenes[0].cells[0].content.id;
  const text = 'i1 0 1 330 0.2\n; A & B';
  const op = { type: 'setClipText', slot, clipId, text };
  assert.ok(apply(op));
  assert.equal(apply(op), false);
  assert.equal(project.clipsClipText(slot, clipId), text);
  const before = grid();
  for (const invalid of [
    { type: 'clearCell', slot, expected },
    { ...op, clipId: 'old' },
    { ...op, restore: true },
    { type: 'setLaunchMode', value: 'bad' },
  ])
    assert.throws(() => apply(invalid));
  assert.deepEqual(grid(), before);
  assert.ok(apply({ type: 'duplicateScene', sceneId }));
  const rows = grid().scenes;
  assert.notEqual(rows[1].id, sceneId);
  assert.notEqual(rows[1].cells[0].content.id, clipId);
  assert.ok(apply({ type: 'moveScene', sceneId }));
  const saved = project.saveXml();
  const prior = patch(op);
  assert.ok(project.load(saved, 'again.blue', 'again').ok);
  assert.throws(() => project.applyClips(prior));
  assert.deepEqual(grid().scenes, rows.reverse());
  assert.equal(project.clipsClipText(slot, clipId), text);
});
