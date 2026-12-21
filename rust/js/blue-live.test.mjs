import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const bindingsUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const options = {
  skip:
    !existsSync(bindingsUrl) &&
    process.env.BLUE_WASM_REQUIRED !== '1' &&
    'Build Node bindings first',
};

test(
  'Blue Live authors a stable cell and rejects malformed or stale edits atomically',
  options,
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const fixture = new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url);
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'live.blue', 'live').ok);
    const patch = (edit) => {
      const { document, revision } = project.blueLive();
      return { document, revision, edit };
    };
    const before = project.saveXml();
    for (const edit of [
      { kind: 'create', slot: [0, 0] },
      { kind: 'create', slot: { column: 0, row: 0, extra: true } },
      { kind: 'setTempo', tempo: 0 },
      { kind: 'moveSet', from: 0, to: 0 },
      { kind: 'setLiveCode', text: '\0' },
      { kind: 'restoreGrid' },
    ]) {
      assert.throws(() => project.applyBlueLive(patch(edit)));
      assert.equal(project.saveXml(), before);
    }
    const created = patch({ kind: 'create', slot: { column: 0, row: 0 } });
    assert.ok(project.applyBlueLive(created));
    assert.throws(() => project.applyBlueLive(created), /stale/i);
    const [cell] = project.blueLive().cells;
    assert.ok(
      project.applyBlueLive(
        patch({ kind: 'setScoreText', id: cell.id, text: 'i1 0.5 1 440 0.12' }),
      ),
    );
    assert.ok(project.applyBlueLive(patch({ kind: 'setTempo', tempo: 120 })));
    assert.deepEqual(project.prepareBlueLiveTrigger({ kind: 'enabled' }).notes, []);
    assert.deepEqual(project.prepareBlueLiveTrigger({ kind: 'selected', id: cell.id }).notes, [
      { instrument: 1, onsetSeconds: 0.25, durationSeconds: 0.5, pfields: [440, 0.12] },
    ]);
    for (const request of [
      { kind: 'selected', id: 'stale' },
      { kind: 'selected', row: 0 },
      { kind: 'enabled', extra: true },
      ['enabled'],
    ]) {
      assert.throws(() => project.prepareBlueLiveTrigger(request));
    }
    const saved = project.saveXml();
    assert.ok(project.load(saved, 'live.blue', 'reopened').ok);
    assert.equal(project.blueLive().cells[0].id, cell.id);
    assert.equal(project.saveXml(), saved);
  },
);

test('Blue Live script source survives save and rejects invalid edits', options, (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  t.after(() => project.close());
  const fixture = new URL('../fixtures/scheduled-piano-roll.blue', import.meta.url);
  assert.ok(project.load(readFileSync(fixture, 'utf8'), 'live.blue', 'live').ok);
  const patch = (edit) => {
    const { document, revision } = project.blueLive();
    return { document, revision, edit };
  };
  for (const [row, objectType] of ['pythonObject', 'javaScriptObject'].entries()) {
    const slot = { column: 0, row };
    assert.ok(project.applyBlueLive(patch({ kind: 'createSoundObject', slot, objectType })));
    const cell = project.blueLive().cells.find((cell) => cell.slot.row === row);
    const text = 'line 1\n\tline 2 & more';
    const stale = patch({ kind: 'setScriptText', id: cell.id, text });
    assert.ok(project.applyBlueLive(stale));
    assert.throws(() => project.applyBlueLive(stale), /stale/i);
    const before = project.saveXml();
    assert.throws(() =>
      project.applyBlueLive(patch({ kind: 'setScriptText', id: cell.id, text: '\0' })),
    );
    assert.equal(project.saveXml(), before);
    assert.equal(project.blueLive().cells.find((item) => item.id === cell.id).scriptText, text);
  }
  const saved = project.saveXml();
  assert.ok(project.load(saved, 'live.blue', 'reopened').ok);
  assert.equal(project.saveXml(), saved);
});
