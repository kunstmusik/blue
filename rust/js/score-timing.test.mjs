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

test('timing patches keep separate documents, validate replacements and reopen', options, (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  const other = new BlueProject(bindings);
  t.after(() => {
    project.close();
    other.close();
  });

  const source = readFileSync(fixture, 'utf8');
  assert.throws(() => project.scoreTiming(), /no project/i);
  assert.ok(project.load(source, 'timing.blue', 'timing').ok);
  assert.ok(other.load(source, 'other.blue', 'other').ok);
  const scope = () => {
    const { document, revision } = project.patch(null, {});
    return { document, revision };
  };
  const raw = new bindings.Project();
  t.after(() => raw.free());
  assert.ok(JSON.parse(raw.loadXml(source, 'raw.blue', 'raw')).ok);
  const prior = raw.patch(null, '{}');
  const { document, revision } = JSON.parse(prior);
  for (const curve of [{ LINEAR: null }, { CONSTANT: {} }]) {
    assert.throws(() =>
      raw.applyScoreTiming(
        JSON.stringify({
          document,
          revision,
          edit: { type: 'replaceTempo', points: [{ beat: 0, bpm: 99, curve }] },
        }),
      ),
    );
    assert.equal(raw.patch(null, '{}'), prior);
  }
  const before = project.scoreTiming();
  const original = project.saveXml();
  const initial = scope();
  const tempo = {
    type: 'replaceTempo',
    points: [
      { beat: 0, bpm: 90, curve: 'CONSTANT' },
      { beat: 4, bpm: 120, curve: 'LINEAR' },
    ],
  };
  for (const bad of [
    { ...tempo, restore: true },
    { ...tempo, points: [[0, 80, 'CONSTANT']] },
    { ...tempo, points: [{ beat: 0, bpm: 100, curve: { LINEAR: {} } }] },
    { ...tempo, points: [{ beat: 0, bpm: NaN, curve: 'CONSTANT' }] },
    { ...tempo, points: [{ beat: 0, bpm: 0, curve: 'CONSTANT' }] },
    { ...tempo, points: [...tempo.points, { beat: 4, bpm: 75, curve: 'LINEAR' }] },
    { type: 'replaceMeters', entries: [{ bar: 4, numerator: 3, denominator: 4 }] },
    { type: 'replaceMeters', entries: [{ bar: 1, numerator: 0, denominator: 4 }] },
    { type: 'setTempoEnabled', enabled: 'true' },
  ]) {
    assert.throws(() => project.applyScoreTiming({ ...initial, edit: bad }));
    assert.equal(project.saveXml(), original);
    assert.deepEqual(project.scoreTiming(), before);
    assert.deepEqual(scope(), initial);
  }

  const detached = project.scoreTiming();
  detached.tempoPoints.length = 0;
  assert.deepEqual(project.scoreTiming(), before);
  let getterRead = false;
  assert.throws(() =>
    project.applyScoreTiming({
      ...initial,
      edit: {
        type: 'setTempoEnabled',
        get enabled() {
          getterRead = true;
          return true;
        },
      },
    }),
  );
  assert.equal(getterRead, false);
  assert.throws(() => other.applyScoreTiming({ ...initial, edit: tempo }));
  assert.equal(project.applyScoreTiming({ ...initial, edit: tempo }), true);
  assert.throws(() => project.applyScoreTiming({ ...initial, edit: tempo }), /stale/i);
  assert.deepEqual(scope(), { ...initial, revision: initial.revision + 1 });
  assert.equal(project.applyScoreTiming({ ...scope(), edit: tempo }), false);
  assert.deepEqual(scope(), { ...initial, revision: initial.revision + 1 });

  const meters = [
    { bar: 1, numerator: 7, denominator: 8 },
    { bar: 3, numerator: 3, denominator: 4 },
  ];
  assert.equal(
    project.applyScoreTiming({ ...scope(), edit: { type: 'replaceMeters', entries: meters } }),
    true,
  );
  assert.equal(
    project.applyScoreTiming({ ...scope(), edit: { type: 'setTempoEnabled', enabled: true } }),
    true,
  );
  const after = project.scoreTiming();
  assert.deepEqual(after, { ...before, tempoEnabled: true, tempoPoints: tempo.points, meters });
  assert.deepEqual(other.scoreTiming(), before);
  const saved = project.saveXml();
  const old = scope();
  assert.ok(project.load(saved, 'timing-reopened.blue', 'timing-reopened').ok);
  assert.deepEqual(project.scoreTiming(), after);
  assert.equal(project.saveXml(), saved);
  assert.throws(() => project.applyScoreTiming({ ...old, edit: tempo }));
});
