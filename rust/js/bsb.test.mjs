import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';
import { builder, widget } from '../parity/project4.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const targetXml = new URL('../fixtures/targets.blue', import.meta.url);

test(
  'designer edits preserve nested targets, validate wire objects and round-trip authored sizes',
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
    assert.ok(doc.load(projectXml(), 'controls.blue', 'designer').ok);
    const target = doc.instrumentTargets()[1].id;
    const patch = (edit) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op: { type: 'bsb', target, edit } };
    };
    const apply = (edit) => doc.applyArrangement(patch(edit));
    const widget = 'gain-knob';
    const position = { widget, x: 17, y: 32 };
    const move = patch({ type: 'moveWidgets', positions: [position] });
    const before = doc.saveXml();
    const running = doc.compile();
    for (const edit of [
      { type: 'moveWidgets', positions: [[widget, 17, 32]] },
      { type: 'moveWidgets', positions: [{ ...position, inverse: true }] },
      { type: 'moveWidgets', positions: [position, position] },
      { type: 'setProperty', widget, property: { type: 'comment', value: 'draft', restore: [] } },
      { type: 'resize', widget, width: 0 },
      { type: 'restore', state: {} },
    ])
      assert.throws(() => apply(edit));
    assert.equal(doc.saveXml(), before);
    const original = await running;
    const superseded = doc.compile();
    assert.equal(doc.applyArrangement(move).action, 'bsb');
    await assert.rejects(superseded, { name: 'AbortError' });
    assert.throws(() => doc.applyArrangement(move), /stale/i);
    assert.equal(apply(move.op.edit), null);
    const grid = { style: 'LINE', width: 12, height: 16, snap: true };
    apply({ type: 'setGrid', ...grid });
    apply({ type: 'resize', widget, width: 81 });
    apply({ type: 'addWidget', parent: 'controls', widget: 'title', kind: 'label', x: 40, y: 120 });
    apply({
      type: 'setProperty',
      widget: 'title',
      property: { type: 'label', value: 'Level & range' },
    });
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'saved.blue', 'reopened').ok);
    const ui = doc.bsbInterface(doc.instrumentTargets()[1].id);
    assert.deepEqual(ui.grid, grid);
    const knob = nestedKnob(ui);
    assert.deepEqual([knob.x, knob.y, knob.kind.width], [17, 32, 81]);
    assert.equal(
      ui.widgets[0].kind.children.find((w) => w.id === 'title').kind.label,
      'Level & range',
    );
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), original);
    const fresh = doc.instrumentTargets()[1].id;
    const submit = (edit) =>
      doc.applyArrangement({ ...patch(edit), op: { type: 'bsb', target: fresh, edit } });
    submit({ type: 'makeGroup', group: 'rack', widgets: ['title', widget] });
    const xml = doc.copyBsbWidgets(fresh, ['rack']);
    const grouped = doc.saveXml();
    assert.throws(() => doc.copyBsbWidgets(target, ['rack']));
    assert.throws(() =>
      submit({ type: 'pasteWidgets', xml: '<unexpected/>', seed: 'copy', x: 4, y: 5 }),
    );
    assert.equal(doc.saveXml(), grouped);
    submit({ type: 'breakGroup', group: 'rack' });
    submit({ type: 'pasteWidgets', parent: 'controls', seed: 'copy', xml, x: 250, y: 100 });
    const children = doc.bsbInterface(fresh).widgets[0].kind.children;
    const pasted = children.at(-1);
    assert.deepEqual([pasted.x, pasted.y], [250, 100]);
    assert.equal(pasted.kind.children.length, 2);
    assert.notEqual(pasted.kind.children[0].id, widget);
    const finalXml = doc.saveXml();
    assert.ok(doc.load(finalXml, 'copy.blue', 'copied').ok);
    assert.equal(doc.saveXml(), finalXml);
    assert.deepEqual(
      doc.bsbInterface(doc.instrumentTargets()[1].id).widgets[0].kind.children,
      children,
    );
  },
);

test(
  'preset authoring uses captured tree indices and rekeys transferred values',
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
    assert.ok(doc.load(projectXml(), 'presets.blue', 'presets').ok);
    const target = doc.instrumentTargets()[1].id;
    const ui = () => doc.bsbInterface(target);
    const children = () => ui().presetTree.children;
    const submit = (edit) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyArrangement({ document, revision, op: { type: 'bsb', target, edit } });
    };
    const manage = (edit) => submit({ type: 'presets', edit });
    const before = await doc.compile();
    manage({ kind: 'addFolder', parent: [], name: 'New' });
    const folder = children().findIndex((node) => node.name === 'New');
    assert.deepEqual(children()[folder].children, []);
    manage({ kind: 'addPreset', parent: [folder], id: 'copy', name: 'Capture' });
    assert.equal(ui().selectedPresetId, 'copy');
    submit({ type: 'setValue', widget: 'gain-knob', value: 0.5 });
    manage({ kind: 'update', id: 'copy' });
    const exported = doc.exportBsbPreset(target, [folder, 0]);
    assert.match(exported, /0\.5/);
    manage({ kind: 'import', parent: [folder], xml: exported, seed: 'paste' });
    const pasted = children()[folder].children[1].presetId;
    assert.notEqual(pasted, 'copy');
    const xml = doc.saveXml();
    assert.throws(() => manage({ kind: 'synchronize', path: [folder] }));
    assert.throws(() => manage({ kind: 'move', path: [folder], parent: [folder], index: 0 }));
    assert.equal(doc.saveXml(), xml);
    manage({ kind: 'remove', path: [folder, 0] });
    assert.equal(ui().selectedPresetId, null);
    submit({ type: 'recall', preset: 'initial' });
    assert.equal(await doc.compile(), before);
    submit({ type: 'recall', preset: pasted });
    assert.notEqual(await doc.compile(), before);
    const saved = doc.saveXml(),
      state = ui();
    assert.ok(doc.load(saved, 'presets.blue', 'reload').ok);
    assert.deepEqual(doc.bsbInterface(doc.instrumentTargets()[1].id), state);
    assert.equal(doc.saveXml(), saved);
  },
);

function projectXml() {
  const knob = widget(
    'Knob',
    'gain-knob',
    '<objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum>' +
      '<value>0.25</value><automationAllowed>true</automationAllowed>',
    2,
  );
  const group = widget('Group', 'controls', '<groupName>Controls</groupName>' + knob);
  const parameters =
    '<bsbParameterList><parameter name="gain" uniqueId="gain-param" min="0" max="1" value="0.25"/></bsbParameterList>';
  const presets = `<presetGroup name="Presets" currentPresetUniqueId="initial">
  <preset name="Initial" uniqueId="initial"><setting name="gain">ver2:0.25</setting></preset>
  <presetGroup name="Scenes">
    <preset name="Quiet" uniqueId="quiet"><setting name="gain">ver2:0.125</setting></preset>
  </presetGroup>
</presetGroup>`;
  const instrument = builder(
    group,
    'a1 poscil &lt;gain&gt;, 660\nouts a1, a1',
    parameters + presets,
  );

  return readFileSync(targetXml, 'utf8').replace(
    '</arrangement>',
    '<instrumentAssignment arrangementId="2">' +
      instrument +
      '</instrumentAssignment></arrangement>',
  );
}

function nestedKnob(snapshot) {
  const group = snapshot.widgets.find(({ id }) => id === 'controls');
  assert.equal(group?.kind.type, 'group');
  const knob = group.kind.children.find(({ id }) => id === 'gain-knob');
  assert.equal(knob?.kind.type, 'knob');
  return knob;
}

test(
  'BlueSynthBuilder WASM edits update a nested binding and the next CSD across reload',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    const raw = new bindings.Project();
    t.after(() => {
      raw.free();
      doc.close();
    });

    const xml = projectXml();
    const report = doc.load(xml, 'builder.blue', 'bsb');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));
    const [generic, instrument] = doc.instrumentTargets();
    const target = instrument.id;
    assert.throws(() => doc.bsbInterface(generic.id));
    const state = () => doc.bsbInterface(target);
    const start = state();
    assert.equal(start.selectedPresetId, 'initial');
    assert.equal(start.presetModified, false);
    assert.deepEqual(
      start.presets.find(({ id }) => id === 'quiet'),
      {
        id: 'quiet',
        name: 'Quiet',
        path: ['Scenes', 'Quiet'],
      },
    );

    const widget = nestedKnob(start).id;
    assert.equal(nestedKnob(start).kind.value, 0.25);
    assert.equal(nestedKnob(start).kind.binding.fixedValue, 0.25);
    assert.equal(nestedKnob(start).kind.binding.parameterId, 'gain-param');
    start.widgets.length = 0;
    assert.equal(nestedKnob(state()).id, widget);

    const setValue = (value) => ({ type: 'setValue', widget, value });
    const envelope = () => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision };
    };
    const patch = (edit) => ({ ...envelope(), op: { type: 'bsb', target, edit } });
    const submit = (edit) => doc.applyArrangement(patch(edit));
    const initialXml = doc.saveXml();
    const originalPatch = patch(setValue(0.75));
    const pending = doc.compile();

    assert.equal(submit(setValue(0.25)), null);
    assert.throws(() => submit({ ...setValue(0.75), widget: 'missing' }));
    for (const invalid of [
      setValue(NaN),
      { type: 'setXy', widget, x: Infinity, y: 0 },
      { type: 'setLine', widget, index: 0, points: [[0, -Infinity]] },
    ]) {
      assert.throws(() => submit(invalid), {
        name: 'TypeError',
        message: 'Arrangement edits require finite numbers',
      });
    }
    assert.equal(doc.revision(), originalPatch.revision);
    assert.equal(doc.saveXml(), initialXml);
    const initialCsd = await pending;
    assert.match(initialCsd, /gk_blue_auto0 init 0\.25\b/);

    const compiling = doc.compile();
    assert.deepEqual(doc.applyArrangement(originalPatch), { target, action: 'bsb' });
    await assert.rejects(compiling, { name: 'AbortError' });
    assert.throws(() => doc.applyArrangement(originalPatch), /stale/i);
    assert.equal(doc.instrumentTargets()[1].id, target);
    assert.equal(nestedKnob(state()).kind.value, 0.75);
    assert.equal(nestedKnob(state()).kind.binding.fixedValue, 0.75);
    assert.equal(nestedKnob(state()).kind.binding.parameterId, 'gain-param');
    assert.equal(state().presetModified, true);
    assert.match(await doc.compile(), /gk_blue_auto0 init 0\.75\b/);

    assert.deepEqual(submit({ type: 'recall', preset: 'quiet' }), { target, action: 'bsb' });
    assert.equal(submit({ type: 'recall', preset: 'quiet' }), null);
    const recalled = state();
    assert.equal(recalled.selectedPresetId, 'quiet');
    assert.equal(recalled.presetModified, false);
    assert.equal(nestedKnob(recalled).kind.value, 0.125);
    assert.equal(nestedKnob(recalled).kind.binding.fixedValue, 0.125);
    const saved = doc.saveXml();
    const csd = await doc.compile();
    assert.match(csd, /gk_blue_auto0 init 0\.125\b/);
    assert.ok(doc.load(saved, 'reopened.blue', 'reopened').ok);
    const reopenedTarget = doc.instrumentTargets()[1].id;
    assert.notEqual(reopenedTarget, target);
    assert.throws(() => doc.bsbInterface(target));
    assert.throws(() => doc.applyArrangement(originalPatch), /wrong document/i);
    assert.deepEqual(doc.bsbInterface(reopenedTarget), recalled);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);

    const voice = doc.instrumentTargets()[1];
    assert.equal(voice.alwaysOn, '');
    const draft = {
      target: voice.id,
      text: voice.text.replace('660', '550'),
      alwaysOn: '; running <gain>',
      comment: 'A & B',
    };
    const undo = doc.applyPatch(doc.patch(null, { instrument: draft }));
    assert.deepEqual(doc.bsbInterface(voice.id), recalled);
    assert.equal(doc.instrumentTargets()[1].alwaysOn, draft.alwaysOn);
    assert.match(await doc.compile(), /; running gk_blue_auto0/);
    doc.applyPatch(undo);
    assert.equal(doc.saveXml(), saved);

    // A public inverse is revalidated like every other wire request. Reject
    // an edit that would strand an existing colliding helper on undo.
    const conflict = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8')
      .replace('arrangementId="1"', 'arrangementId="Lead"')
      .replace(
        '</instrument>',
        '<alwaysOnInstrumentText>kOne init 1</alwaysOnInstrumentText></instrument>',
      )
      .replace(
        '</arrangement>',
        '<instrumentAssignment arrangementId="Lead_alwaysOn" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"/></instrumentAssignment></arrangement>',
      );
    assert.ok(doc.load(conflict, 'conflict.blue', 'colliding').ok);
    const [lead] = doc.instrumentTargets();
    const prior = doc.saveXml();
    const repair = doc.patch(null, {
      title: 'Rejected',
      instrument: { target: lead.id, text: lead.text, alwaysOn: '' },
    });
    assert.throws(() => doc.applyPatch(repair), /collides/);
    assert.equal(doc.saveXml(), prior);
    assert.equal(doc.revision(), repair.revision);

    assert.ok(JSON.parse(raw.loadXml(xml, 'strict.blue', 'strict')).ok);
    const [, rawTarget] = JSON.parse(raw.instrumentTargets());
    assert.equal(nestedKnob(JSON.parse(raw.bsbInterface(rawTarget.id))).id, widget);
    const baseline = raw.saveXml();
    const { document, revision } = JSON.parse(raw.patch(undefined, '{}'));
    for (const edit of [
      ['setValue', widget, 0.75],
      { ...setValue(0.75), parameterId: 'gain-param' },
      { type: 'restore', widget },
      setValue(null),
    ]) {
      const op = { type: 'bsb', target: rawTarget.id, edit };
      assert.throws(() => raw.applyArrangement(JSON.stringify({ document, revision, op })));
      assert.equal(raw.revision(), revision);
      assert.equal(raw.saveXml(), baseline);
    }
  },
);

test(
  'single-axis BSB edits keep the other coordinate intact after reload',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const doc = new BlueProject(createRequire(import.meta.url)('../target/node/blue_data_wasm.js'));
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'xy.blue', 'xy').ok);
    const target = doc.instrumentTargets()[0].id;
    const submit = (edit) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyArrangement({ document, revision, op: { type: 'bsb', target, edit } });
    };
    const widget = 'pad';
    const axes = () => {
      const pad = doc
        .bsbInterface(doc.instrumentTargets()[0].id)
        .widgets.find((w) => w.id === widget);
      return [pad.kind.xAxis.value, pad.kind.yAxis.value];
    };
    assert.deepEqual(axes(), [0.3, 0.7]);
    assert.throws(() => submit({ type: 'setY', widget, value: 0.5, x: 0.9 }));
    assert.throws(() => submit({ type: 'setX', widget, value: NaN }));
    assert.ok(submit({ type: 'setX', widget, value: 0.6 }));
    assert.deepEqual(axes(), [0.6, 0.7]);
    assert.ok(submit({ type: 'setY', widget, value: 0.8 }));
    assert.deepEqual(axes(), [0.6, 0.8]);
    assert.ok(doc.load(doc.saveXml(), 'xy.blue', 'again').ok);
    assert.deepEqual(axes(), [0.6, 0.8]);
  },
);

test(
  'slider-bank count accepts typed edits and reopens the grown members',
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
    const xml = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'controls.blue', 'bank').ok);
    const target = doc.instrumentTargets()[0].id;
    const apply = (value) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyArrangement({
        document,
        revision,
        op: {
          type: 'bsb',
          target,
          edit: { type: 'setProperty', widget: 'V-bank', property: { type: 'sliderCount', value } },
        },
      });
    };
    assert.equal(apply(3).action, 'bsb');
    const saved = doc.saveXml();
    assert.throws(() => apply(0));
    assert.equal(doc.saveXml(), saved);
    assert.ok(doc.load(saved, 'saved.blue', 'reopened').ok);
    const bank = doc
      .bsbInterface(doc.instrumentTargets()[0].id)
      .widgets.find((w) => w.id === 'V-bank');
    assert.equal(bank.kind.sliders.length, 3);
    assert.equal(doc.saveXml(), saved);
  },
);
