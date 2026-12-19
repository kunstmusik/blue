import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../crates/blue-data/tests/mixer-insert-study.blue', import.meta.url);

function knob(snapshot, id) {
  const control = snapshot.interface.widgets.find((widget) => widget.id === id);
  assert.equal(control?.kind.type, 'knob');
  return control.kind;
}

test(
  'effect edits and clipboard stay bound to one mixer insert across moves and reload',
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
    const report = doc.load(readFileSync(fixture, 'utf8'), 'mixer.blue', 'effect');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const master = () => doc.mixerSnapshot().channels.find(({ kind }) => kind === 'master');
    const [{ id: first }] = master().pre;
    const [{ id: second }] = master().post;
    const original = doc.effectSnapshot(first);
    const sibling = doc.effectSnapshot(second);
    assert.equal(original.name, sibling.name);
    assert.deepEqual([original.inputs, original.outputs, original.modern], [2, 2, false]);
    assert.match(original.udoCode, /PreScale/);
    assert.match(sibling.udoCode, /PostScale/);
    assert.equal(knob(original, 'pre-knob').binding.parameterId, 'master-pre-gain');
    assert.equal(knob(original, 'pre-knob').value, 0.25);
    doc.effectSnapshot(first).interface.widgets.length = 0;
    assert.deepEqual(doc.effectSnapshot(first), original);

    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const edit = (...edits) => ({ type: 'editEffect', target: first, edits });
    const value = (value) => ({
      type: 'widget',
      edit: { type: 'setValue', widget: 'pre-knob', value },
    });
    const definition = {
      type: 'definition',
      name: 'Gain trimmed',
      inputs: 2,
      outputs: 2,
      modern: true,
      code: 'aout1 = ain1 * <gain> * 0.5\naout2 = ain2 * <gain> * 0.5',
      comments: '  Left & right\n\ttrim  ',
    };

    const beforeXml = doc.saveXml();
    const beforeRevision = doc.revision();
    const clipboard = doc.copyEffectWidgets(first, ['pre-knob']);
    assert.match(clipboard, /<bsbClipboard version="1">/);
    assert.match(clipboard, /uniqueId="pre-knob"/);
    assert.throws(() => doc.copyEffectWidgets(second, ['pre-knob']));
    assert.throws(() => doc.copyEffectWidgets(first, 'pre-knob'));
    const pending = doc.compile();
    assert.equal(apply(edit(value(0.25))), false);
    for (const invalid of [
      edit(value(Infinity)),
      edit({
        type: 'widget',
        edit: { type: 'setProperty', widget: 'pre-knob', property: ['label', 'foo'] },
      }),
      edit(value(0.5), { ...definition, inputs: -1 }),
      edit({ ...definition, inputs: 1.5 }),
      edit({ ...definition, udoCode: 'must stay untouched' }),
      edit({ type: 'widget', edit: ['setValue', 'pre-knob', 0.5] }),
      edit({ type: 'widget', edit: { ...value(0.5).edit, extra: true } }),
      edit({ type: 'restore' }),
      { ...edit(value(0.5)), target: doc.instrumentTargets()[0].id },
    ])
      assert.throws(() => apply(invalid));
    assert.equal(doc.revision(), beforeRevision);
    assert.equal(doc.saveXml(), beforeXml);
    assert.deepEqual(doc.effectSnapshot(first), original);
    const beforeCsd = await pending;
    assert.equal(beforeCsd, await doc.compile());

    const stale = patch(edit(definition, value(0.5)));
    assert.equal(apply({ type: 'moveEntry', target: first, tap: 'post', index: 1 }), true);
    assert.throws(() => doc.applyMixer(stale), /stale/i);
    assert.deepEqual(
      master().post.map(({ id }) => id),
      [second, first],
    );
    assert.deepEqual(doc.effectSnapshot(first), original);

    const committing = patch(edit(definition, value(0.5)));
    const superseded = doc.compile();
    assert.equal(doc.applyMixer(committing), true);
    await assert.rejects(superseded, { name: 'AbortError' });
    assert.equal(doc.revision(), committing.revision + 1);
    const edited = doc.effectSnapshot(first);
    const { type: _type, ...fields } = definition;
    for (const [key, value] of Object.entries(fields)) assert.equal(edited[key], value);
    assert.equal(edited.udoCode, original.udoCode);
    const binding = knob(edited, 'pre-knob').binding;
    assert.equal(binding.fixedValue, 0.5);
    assert.equal(binding.parameterId, 'master-pre-gain');
    assert.equal(knob(edited, 'pre-knob').value, 0.5);
    assert.deepEqual(doc.effectSnapshot(second), sibling);
    assert.equal(apply(edit(definition, value(0.5))), false);

    const xml = doc.saveXml();
    const csd = await doc.compile();
    const disk = await doc.compile({ disk: true });
    assert.notEqual(csd, beforeCsd);
    assert.match(csd, /\* 0\.5/);
    assert.ok(doc.load(xml, 'saved.blue', 'reopen').ok);
    const [reopenedSibling, reopenedEffect] = master().post;
    assert.notEqual(reopenedEffect.id, first);
    assert.throws(() => doc.effectSnapshot(first));
    assert.throws(() => doc.copyEffectWidgets(first, ['pre-knob']));
    assert.throws(() => doc.applyMixer(committing), /wrong document/i);
    assert.deepEqual(doc.effectSnapshot(reopenedEffect.id), edited);
    assert.deepEqual(doc.effectSnapshot(reopenedSibling.id), sibling);
    assert.equal(doc.saveXml(), xml);
    assert.equal(await doc.compile(), csd);
    assert.equal(await doc.compile({ disk: true }), disk);
  },
);
