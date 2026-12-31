import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'authors a nested score through the JS project wrapper',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    assert.ok(project.load(xml, 'authoring.blue', 'authoring').ok);

    const patch = (op) => {
      const { document, revision } = project.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => assert.equal(project.applyStructure(patch(op)), true);
    apply({ type: 'addGroup', groupType: 'polyObject', index: 1 });
    const [, group] = project.keyedScoreTimeline();
    apply({ type: 'renameGroup', group: group.key, name: 'Study' });
    apply({ type: 'addLayer', group: group.key, index: 1 });
    const [, extraLayer] = project.keyedScoreTimeline()[1].layers;
    apply({ type: 'createPolyObject', layer: extraLayer.key, start: 1.25 });
    const [poly] = project.keyedScoreTimeline()[1].layers[1].objects;
    const [child] = poly.layers;

    const stale = patch({ type: 'createPatternObject', layer: child.key, start: 0 });
    apply({ type: 'createPianoRoll', layer: child.key, start: 1 });
    const [{ id: piano }] = project.pianoRollTargets();
    assert.equal(project.pianoRoll(piano).fieldDefinitions[0].fieldName, 'AMP');
    const beforeStale = project.saveXml();
    assert.throws(() => project.applyStructure(stale), /stale project revision/i);
    assert.equal(project.saveXml(), beforeStale);
    apply(stale.op);
    const [{ id: pattern }] = project.patternGridTargets();
    assert.deepEqual(project.patternGrid(pattern).rows, []);
    assert.equal(
      project.applyStructure(patch({ type: 'moveLayer', layer: extraLayer.key, index: 1 })),
      false,
    );
    apply({ type: 'moveLayer', layer: extraLayer.key, index: 0 });
    apply({ type: 'moveGroup', group: group.key, index: 0 });
    assert.equal(project.keyedScoreTimeline()[0].layers[0].objects[0].key, poly.key);
    const children = () => project.keyedScoreTimeline()[0].layers[0].objects[0].layers;
    const editHeight = (target, op) => project.applyLayer({ ...patch(op), target });
    const preset = { type: 'setDefaultHeight', index: 8 };
    assert.equal(editHeight(poly.key, preset), true);
    assert.equal(editHeight(poly.key, preset), false);
    assert.equal(children()[0].height, child.height);
    apply({ type: 'addLayer', group: poly.key, index: 0 });
    const [inserted] = children();
    assert.notEqual(inserted.key, child.key);
    assert.equal(inserted.height, 198);
    const updates = [
      { target: child.key, height: 55 },
      { target: inserted.key, height: 660 },
    ];
    const batch = { type: 'setHeights', updates };
    const staleHeights = { ...patch(batch), target: child.key };
    assert.throws(() => editHeight(extraLayer.key, batch));
    assert.equal(editHeight(inserted.key, batch), true);
    assert.throws(() => project.applyLayer(staleHeights), /stale/i);
    assert.equal(editHeight(child.key, batch), false);
    assert.deepEqual(
      children().map((row) => row.height),
      [660, 55],
    );
    assert.equal(
      editHeight(child.key, { type: 'resetHeights', layers: [child.key, inserted.key] }),
      true,
    );
    assert.deepEqual(
      children().map((row) => row.height),
      [198, 198],
    );
    apply({ type: 'moveLayer', layer: child.key, index: 0 });
    assert.deepEqual(
      children().map((row) => row.key),
      [child.key, inserted.key],
    );
    const color = (op) => project.applyLayer({ ...patch(op), target: child.key });
    assert.equal(color({ type: 'setColor', color: 0x123456 }), true);
    assert.equal(color({ type: 'applyColorToAllClips' }), true);
    assert.equal(color({ type: 'applyColorToAllClips' }), false);
    const [colored] = children();
    assert.deepEqual(
      colored.objects.map((item) => item.color),
      [colored.backgroundColor, colored.backgroundColor],
    );
    const remove = { type: 'removeLayers', layers: [inserted.key], removeEmptyGroups: false };
    assert.throws(() => project.applyStructure(patch({ ...remove, removeEmptyGroups: true })));
    apply(remove);
    const beforeRejected = project.patch(null, {});
    assert.throws(() => editHeight(child.key, batch));
    assert.throws(() =>
      project.applyStructure(patch({ ...remove, layers: [child.key, inserted.key] })),
    );
    assert.deepEqual(project.patch(null, {}), beforeRejected);
    assert.deepEqual(children(), [colored]);
    const saved = project.saveXml();

    apply({ type: 'delete', target: poly.key });
    assert.deepEqual(project.pianoRollTargets(), []);
    assert.deepEqual(project.patternGridTargets(), []);
    apply({ type: 'removeLayer', layer: extraLayer.key });
    apply({ type: 'removeGroup', group: group.key });
    assert.ok(project.load(saved, 'saved.blue', 'reload').ok);
    assert.equal(project.saveXml(), saved);
    assert.notEqual(project.keyedScoreTimeline()[0].layers[0].objects[0].key, poly.key);
  },
);

test(
  'paints and clears pattern cells without changing their source',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    assert.ok(project.load(xml, 'authoring.blue', 'authoring').ok);

    const patch = (op) => {
      const { document, revision } = project.patch(null, {});
      return { document, revision, op };
    };
    const apply = (op) => assert.equal(project.applyStructure(patch(op)), true);
    apply({ type: 'addGroup', groupType: 'patterns', index: 1 });
    const patternGroup = () => project.keyedScoreTimeline()[1];
    const {
      key,
      layers: [source],
    } = patternGroup();
    const editPattern = (op) => project.applyLayer({ ...patch(op), target: key });
    assert.equal(patternGroup().patternBeatsLength, 4);
    assert.equal(source.activeSteps, undefined);
    assert.equal(source.patternEndBeat, undefined);
    const cell = { layer: source.key, active: true, index: 16 };
    const paint = { type: 'setPatternCells', updates: [cell] };
    assert.equal(editPattern(paint), true);
    assert.equal(editPattern(paint), false);
    assert.equal(editPattern({ type: 'setPatternBeatsLength', length: 3 }), true);
    const painted = patternGroup();
    assert.deepEqual(painted.layers[0].activeSteps, [16]);
    assert.equal(painted.layers[0].patternEndBeat, 51);
    assert.deepEqual(painted.layers[0].objects, source.objects);
    const authority = project.patch(null, {});
    const clear = { ...cell, active: false };
    assert.throws(() =>
      editPattern({
        ...paint,
        updates: [clear, { ...cell, layer: project.keyedScoreTimeline()[0].layers[0].key }],
      }),
    );
    assert.deepEqual(project.patch(null, {}), authority);
    assert.deepEqual(patternGroup(), painted);
    assert.equal(editPattern({ ...paint, updates: [clear] }), true);
    assert.deepEqual(patternGroup().layers[0], source);
    const xmlAfterClear = project.saveXml();
    assert.ok(project.load(xmlAfterClear, 'patterns.blue', 'reopen').ok);
    assert.equal(patternGroup().patternBeatsLength, 3);
    assert.equal(patternGroup().layers[0].activeSteps, undefined);
  },
);
