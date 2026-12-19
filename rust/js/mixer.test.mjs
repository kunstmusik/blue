import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url);

test(
  'mixer wrapper preserves same-name targets and cancels compilation only for committed edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const report = doc.load(readFileSync(fixture, 'utf8'), 'mixer.blue', 'mixer');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const master = () => doc.mixerSnapshot().channels.find(({ kind }) => kind === 'master');
    const snapshot = doc.mixerSnapshot();
    assert.equal(snapshot.enabled, true);
    assert.deepEqual(
      snapshot.channels.map(({ kind, name }) => [kind, name]),
      [
        ['source', '1'],
        ['submix', 'Bus'],
        ['master', 'Master'],
      ],
    );
    const [first] = master().pre;
    const [second] = master().post;
    assert.deepEqual([first.name, second.name], ['Gain', 'Gain']);
    assert.notEqual(first.id, second.id);
    snapshot.channels.at(-1).pre.length = 0;
    assert.deepEqual(master().pre, [first]);

    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const bypass = { type: 'setEntryEnabled', target: first.id, enabled: false };
    const originalXml = doc.saveXml();
    const originalRevision = doc.revision();
    const originalCsd = await doc.compile();
    const pending = doc.compile();
    assert.equal(apply({ ...bypass, enabled: true }), false);
    assert.throws(() => apply({ ...bypass, target: doc.instrumentTargets()[0].id }), /target/i);
    assert.throws(
      () => apply({ type: 'moveEntry', target: first.id, tap: 'post', index: 2 }),
      /valid position/i,
    );
    assert.equal(doc.revision(), originalRevision);
    assert.equal(doc.saveXml(), originalXml);
    assert.equal(await pending, originalCsd);

    const disabling = patch(bypass);
    const staleCompile = doc.compile();
    assert.equal(doc.applyMixer(disabling), true);
    await assert.rejects(staleCompile, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(disabling), /stale/i);
    assert.deepEqual(master().pre, [{ ...first, enabled: false }]);
    assert.deepEqual(master().post, [second]);
    assert.notEqual(await doc.compile(), originalCsd);

    const move = { type: 'moveEntry', target: first.id, tap: 'post', index: 1 };
    assert.equal(apply(move), true);
    assert.deepEqual(master().pre, []);
    assert.deepEqual(master().post, [second, { ...first, enabled: false }]);
    assert.equal(apply(move), false);
    assert.equal(apply({ ...move, index: 2 }), false);
    assert.equal(apply({ ...bypass, enabled: true }), true);
    assert.deepEqual(master().post, [second, first]);

    const remove = { type: 'removeEntry', target: second.id };
    assert.equal(apply(remove), true);
    assert.deepEqual(master().post, [first]);
    assert.throws(() => apply(remove), /no longer exists/i);
    const edited = doc.saveXml();
    const csd = await doc.compile();
    const disk = await doc.compile({ disk: true });
    assert.ok(doc.load(edited, 'mixer-saved.blue', 'reopen').ok);
    assert.equal(doc.saveXml(), edited);
    assert.equal(await doc.compile(), csd);
    assert.equal(await doc.compile({ disk: true }), disk);
    assert.deepEqual(
      master().post.map(({ id: _id, ...entry }) => entry),
      [{ kind: first.kind, name: first.name, enabled: first.enabled }],
    );
    assert.notEqual(master().post[0].id, first.id);
    assert.throws(() => doc.applyMixer(disabling), /wrong document/i);
    assert.throws(() => apply(bypass), /target/i);
  },
);
