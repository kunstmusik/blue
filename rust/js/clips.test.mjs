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

  assert.ok(apply({ type: 'createScene' }));
  const destination = { ...slot, sceneId: grid().scenes.at(-1).id };
  assert.ok(apply({ type: 'copyClip', source: slot, clipId, destination, expected }));
  const copy = grid().scenes.at(-1).cells[0].content.id;
  assert.notEqual(copy, clipId);
  assert.equal(project.clipsClipText(destination, copy), text);
  assert.ok(apply({ type: 'createScene' }));
  const imported = { ...slot, sceneId: grid().scenes.at(-1).id };
  const xml =
    '<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>2</subjectiveDuration><score>i1 0 1 330 0.1</score></soundObject>';
  assert.ok(
    apply({ type: 'pasteLibraryClip', slot: imported, expected, source: { type: 'xml', xml } }),
  );
  assert.throws(() => project.previewClipsPlacement([imported.sceneId, null, 4, null]));
  const copiedXml = project.copyClipXml(destination, copy);
  assert.ok(
    apply({ type: 'clearCell', slot: destination, expected: { kind: 'clip', clipId: copy } }),
  );
  assert.ok(
    apply({ type: 'pasteClip', slot: destination, expected, xml: copiedXml, mode: 'loop' }),
  );
  const pasted = grid().scenes.find((row) => row.id === destination.sceneId).cells[0].content;
  assert.equal(pasted.mode, 'loop');
  assert.notEqual(pasted.id, copy);
  assert.equal(project.clipsClipText(destination, pasted.id), text);
  const req = { sceneId: imported.sceneId, startBeat: 4 };
  const { patch: placement, placements, blockers } = project.previewClipsPlacement(req);
  assert.deepEqual(blockers, []);
  assert.equal(placements.length, 1);
  assert.ok(project.applyClipsPlacement(placement));
  assert.throws(() => project.applyClipsPlacement(placement));
  const blocked = project.previewClipsPlacement(req);
  assert.ok(blocked.blockers.length);
  const final = project.saveXml();
  assert.throws(() => project.applyClipsPlacement(blocked.patch));
  assert.equal(project.saveXml(), final);
});
