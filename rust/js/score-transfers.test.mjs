import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = (name) =>
  readFileSync(new URL('../fixtures/' + name + '.blue', import.meta.url), 'utf8');
test(
  'SoundObject selection, replacement and conversions use checked detached values',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const doc = new BlueProject(createRequire(import.meta.url)('../target/node/blue_data_wasm.js'));
    t.after(() => doc.close());
    const load = (xml) => assert.ok(doc.load(xml, 'score.blue', 'score').ok);
    const apply = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applySelection({ document, revision, op });
    };
    load(fixture('targets').replace('i1 0 2 440', 'i1 0 1 440'));
    const [{ id: layer }] = doc.editableScoreLayers();
    const [{ id: first }] = doc.scoreTargets();
    const objective = { type: 'setSubjectiveDurationToObjective', targets: [first] };
    assert.deepEqual(apply(objective), { type: 'moved', targets: [first] });
    assert.equal(doc.scoreTimeline()[0].layers[0].objects[0].durationBeats, 1);
    assert.equal(apply(objective), null);
    const clipboard = doc.copyScoreSelection([first]);
    const group = { type: 'pasteAsPolyObject', clipboard, layer, start: 6 };
    const [parent] = apply(group).targets;
    const branch = doc.copyScoreSelection([parent]);
    const before = doc.saveXml();
    assert.throws(() => apply({ ...group, start: -1 }));
    assert.throws(() =>
      apply({ type: 'replaceWithBuffer', targets: [first, parent], clipboard: { entries: [] } }),
    );
    assert.throws(() => apply({ type: 'convertToMachine', target: first }));
    assert.equal(doc.saveXml(), before);
    const replace = { type: 'replaceWithBuffer', targets: [first], clipboard: branch };
    const [replacement] = apply(replace).targets;
    assert.notEqual(parent, replacement);
    assert.throws(() => apply(replace));
    const saved = doc.saveXml();
    const csd = await doc.compile();
    load(saved);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);
    load(fixture('bsb-controls'));
    const instrument = doc.copyLibraryInstrument(doc.instrumentTargets()[0].id);
    load(
      fixture('sine').replace(
        '</soundLayer>',
        '<soundObject type="blue.soundObject.External"><subjectiveDuration>1</subjectiveDuration><text>demo</text><commandLine>placeholder</commandLine></soundObject></soundLayer>',
      ),
    );
    const external = doc.scoreObjectPropertiesTargets().find((row) => row.kind === 'external').id;
    assert.deepEqual(apply({ type: 'convertToMachine', target: external }).targets, [external]);
    const paste = {
      type: 'pasteBsbAsMachine',
      layer: doc.editableScoreLayers()[0].id,
      start: 7,
      clipboard: instrument,
    };
    assert.throws(() => apply({ ...paste, clipboard }));
    const [voice] = apply(paste).targets;
    assert.notEqual(voice, external);
    const machines = doc.saveXml();
    load(machines);
    assert.equal(doc.saveXml(), machines);
    assert.equal(
      doc.scoreObjectPropertiesTargets().filter((row) => row.kind === 'machine').length,
      2,
    );
  },
);
