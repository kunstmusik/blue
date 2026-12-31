import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/mixer-insert-study.blue', import.meta.url);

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

test(
  'project effect transfers create independent instances and reject malformed payloads atomically',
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
    const xml = readFileSync(fixture, 'utf8').replace(
      '<bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="pre-knob"',
      `<bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown" uniqueId="route">
        <objectName>route</objectName><channelOutput>Bus</channelOutput>
      </bsbObject>
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="pre-knob"`,
    );
    assert.ok(doc.load(xml, 'mixer.blue', 'effect-transfer').ok);
    const channel = (kind) => doc.mixerSnapshot().channels.find((item) => item.kind === kind);
    const { id: master } = channel('master');
    const { id: bus } = channel('submix');
    const [{ id: first }] = channel('master').pre;
    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => doc.applyMixer(patch(op));
    const before = doc.saveXml();
    const revision = doc.revision();
    const effect = doc.copyEffect(first);
    assert.deepEqual(effect, {
      version: 1,
      document: patch({}).document,
      effectXml: effect.effectXml,
      channelTargets: [{ name: 'Bus', target: bus }],
    });
    assert.match(effect.effectXml.trimEnd(), /^<effect>[\s\S]*<\/effect>$/);
    assert.match(effect.effectXml, /<opcodeName>PreScale<\/opcodeName>/);
    const zeroFont = effect.effectXml.replace('<size>12.0</size>', '<size>0.0</size>');
    assert.notEqual(zeroFont, effect.effectXml);
    const altered = doc.copyEffect(first);
    altered.channelTargets.pop();
    assert.deepEqual(doc.copyEffect(first), effect);
    assert.throws(() => doc.copyEffect(master), /mixer entry target/i);
    const paste = { type: 'pasteEffect', channel: bus, tap: 'pre', effect };
    const add = { type: 'addEffect', channel: bus, tap: 'pre', edits: [] };
    const definition = {
      type: 'definition',
      name: 'Invalid ports',
      modern: true,
      inputs: 257,
      outputs: 2,
      code: '',
      comments: '',
    };
    const pending = doc.compile();
    assert.throws(() => apply({ ...add, edits: [definition] }), /counts.*256/i);
    assert.throws(() => apply({ ...paste, after: first }), /valid position/i);
    assert.throws(
      () => apply({ ...paste, effect: { ...effect, document: 'other' } }),
      /wrong document/i,
    );
    for (const invalid of [
      { ...add, edits: [['definition']] },
      { ...add, tap: 'tail' },
      { ...paste, type: 'pasteEffectBefore' },
      { ...paste, type: 'pasteEffectBefore', before: null },
      { ...paste, type: 'pasteEffectBefore', channel: master, before: first, after: first },
      { ...paste, after: Symbol('anchor') },
      { ...paste, after: () => first },
      { ...add, target: first },
      { ...add, edits: [{ type: 'restore' }] },
      { type: 'duplicateEffect', target: first, after: first },
      ['duplicateEffect', first],
      { type: 'detach', key: first },
      ...[
        Object.values(effect),
        { ...effect, version: 2 },
        { ...effect, effectXml: '<effect/>' },
        { ...effect, effectXml: zeroFont },
        { ...effect, effectXml: effect.effectXml.replace('<enabled>true</enabled>', '<unknown/>') },
        { ...effect, channelTargets: [] },
        { ...effect, channelTargets: [['Bus', bus]] },
        { ...effect, channelTargets: [{ name: 'Bus', target: bus, extra: 1 }] },
        { ...effect, channelTargets: [{ name: 'Bus', target: master }] },
        {
          ...effect,
          channelTargets: [
            { name: 'Bus', target: bus },
            { name: 'Bus', target: bus },
          ],
        },
        { ...effect, history: true },
      ].map((invalidEffect) => ({ ...paste, effect: invalidEffect })),
    ])
      assert.throws(() => apply(invalid));
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    const unchangedCsd = await pending;
    assert.equal(await doc.compile(), unchangedCsd);

    const obsolete = patch(paste);
    const superseded = doc.compile();
    assert.ok(apply(add));
    await assert.rejects(superseded, { name: 'AbortError' });
    assert.throws(() => doc.applyMixer(obsolete), /stale/i);
    const [{ id: created, enabled }] = channel('submix').pre;
    assert.ok(enabled);
    const blank = doc.effectSnapshot(created);
    assert.deepEqual(
      [
        blank.name,
        blank.inputs,
        blank.outputs,
        blank.modern,
        blank.code,
        blank.comments,
        blank.udoCode,
      ],
      ['New Effect', 2, 2, true, '', '', ''],
    );
    assert.deepEqual(blank.interface.grid, { style: 'DOT', width: 10, height: 10, snap: true });
    assert.deepEqual(blank.interface.widgets, []);
    // Keep the blank instance for persistence and make it inert during compilation.
    assert.ok(apply({ type: 'setEntryEnabled', target: created, enabled: false }));

    assert.ok(apply({ type: 'duplicateEffect', target: first }));
    const [sourceEntry, duplicate] = channel('master').pre;
    assert.equal(sourceEntry.id, first);
    assert.ok(apply({ ...paste, after: created }));
    const [, pasted] = channel('submix').pre;
    const findKnob = (id) =>
      doc.effectSnapshot(id).interface.widgets.find((widget) => widget.kind.type === 'knob');
    const changeGain = (target, value) =>
      apply({
        type: 'editEffect',
        target,
        edits: [{ type: 'widget', edit: { type: 'setValue', widget: findKnob(target).id, value } }],
      });
    assert.ok(changeGain(first, 0.375));
    assert.ok(changeGain(duplicate.id, 0.625));
    assert.ok(changeGain(pasted.id, 0.875));
    assert.ok(apply({ ...paste, after: null }));
    const [, , pastedAgain] = channel('submix').pre;
    const tinyFont = effect.effectXml.replace('<size>12.0</size>', '<size>0.25</size>');
    assert.ok(apply({ ...paste, after: pasted.id, effect: { ...effect, effectXml: tinyFont } }));
    const [, preceding, middle, trailing] = channel('submix').pre;
    assert.equal(preceding.id, pasted.id);
    assert.equal(trailing.id, pastedAgain.id);
    assert.ok(![pasted.id, pastedAgain.id].includes(middle.id));
    const all = [first, duplicate.id, pasted.id, pastedAgain.id];
    const knobs = all.map(findKnob);
    assert.equal(new Set(all).size, all.length);
    assert.equal(new Set(knobs.map(({ id }) => id)).size, all.length);
    assert.equal(new Set(knobs.map(({ kind }) => kind.binding.parameterId)).size, all.length);
    assert.deepEqual(
      knobs.map(({ kind }) => kind.value),
      [0.375, 0.625, 0.875, 0.25],
    );

    const saved = doc.saveXml();
    assert.equal(saved.split('<size>0.25</size>').length - 1, 1);
    const csd = await doc.compile();
    const disk = await doc.compile({ disk: true });
    assert.notEqual(csd, unchangedCsd);
    assert.ok(doc.load(saved, 'saved.blue', 'effect-transfer-reopened').ok);
    assert.throws(() => apply({ ...paste, channel: channel('submix').id }), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);
    assert.equal(await doc.compile({ disk: true }), disk);

    // A numeric replacement without a parameter can use its literal value.
    const unbound = xml.replace(/<parameter name="gain" uniqueId="master-pre-gain"[^>]*\/>/, '');
    assert.notEqual(unbound, xml);
    assert.ok(doc.load(unbound, 'literal.blue', 'literal-knob').ok);
    const from = channel('master').pre[0].id;
    assert.ok(apply({ ...paste, channel: channel('master').id, effect: doc.copyEffect(from) }));
    const literal = channel('master').pre[1].id;
    assert.equal(findKnob(literal).kind.binding.parameterId ?? null, null);
    const previous = await doc.compile({ disk: true });
    assert.ok(changeGain(literal, 0.625));
    assert.notEqual(await doc.compile({ disk: true }), previous);
    assert.equal(findKnob(from).kind.value, 0.25);

    const prepend = {
      type: 'pasteEffectBefore',
      channel: channel('master').id,
      tap: 'pre',
      before: from,
      effect: doc.copyEffect(literal),
    };
    const start = doc.revision();
    assert.ok(apply(prepend));
    assert.equal(doc.revision(), start + 1);
    const [copy, oldFirst, oldSecond] = channel('master').pre;
    assert.deepEqual([oldFirst.id, oldSecond.id], [from, literal]);
    assert.ok(copy.id !== from && copy.id !== literal);
    assert.equal(findKnob(copy.id).kind.value, 0.625);
  },
);

test(
  'effect transfer cannot attach a Csound bus writer to a replacement return',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8').replace(
      '; Master Pre gain',
      'ga_bluesub_Bus_0 += ain1',
    );
    const report = doc.load(xml, 'writer.blue', 'effect-writer-transfer');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));
    const channel = (kind) => doc.mixerSnapshot().channels.find((item) => item.kind === kind);
    const bus = channel('submix').id;
    const first = channel('master').pre[0].id;
    const effect = doc.copyEffect(first);
    assert.deepEqual(effect.channelTargets, [{ name: 'Bus', target: bus }]);
    const apply = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyMixer({ document, revision, op });
    };
    const paste = { type: 'pasteEffect', channel: channel('source').id, tap: 'pre', effect };
    assert.throws(
      () => apply({ ...paste, effect: { ...effect, channelTargets: [] } }),
      /invalid project effect transfer/i,
    );
    assert.ok(apply({ type: 'removeEntry', target: first }));
    assert.ok(apply({ type: 'removeSubchannel', target: bus }));
    assert.ok(apply({ type: 'addSubchannel' }));
    const replacement = channel('submix').id;
    assert.notEqual(replacement, bus);
    assert.ok(apply({ type: 'renameSubchannel', target: replacement, name: 'Bus' }));
    const previous = doc.saveXml();
    const revision = doc.revision();
    assert.throws(() => apply(paste), /invalid project effect transfer/i);
    assert.equal(doc.saveXml(), previous);
    assert.equal(doc.revision(), revision);
  },
);
