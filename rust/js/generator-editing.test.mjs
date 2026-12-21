import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'JMask and Tracker use typed placement edits in WASM and reload their authored state',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const source = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(project.load(source, 'generators.blue', 'generators').ok);
    const [{ id: layer }] = project.editableScoreLayers();
    const revision = () => {
      const { document, revision } = project.patch(null, {});
      return { document, revision };
    };
    const find = (kind) =>
      project.scoreObjectPropertiesTargets().find((target) => target.kind === kind).id;
    const create = (type) =>
      project.applyStructure({
        ...revision(),
        op: { type, layer, start: 2 },
      });
    const edit = (target, content) => ({
      ...revision(),
      target,
      op: { type: 'setContent', content },
    });

    assert.equal(create('createJMask'), true);
    const jmask = find('jMask');
    const content = project.soundObjectContent(jmask);
    assert.equal(content.kind, 'jMask');
    assert.equal(content.settings.generationMode, 'current');
    assert.equal(content.settings.seed, '0');
    content.settings.seedUsed = true;
    content.settings.seed = '17';
    content.settings.parameters[1].generator = { kind: 'constant', value: 0.5 };
    content.settings.parameters.push({
      name: 'Frequency',
      visible: true,
      generator: { kind: 'random', min: 200, max: 400 },
    });
    const change = edit(jmask, content);
    assert.equal(project.applySoundObject(change), true);
    assert.throws(() => project.applySoundObject(change), /stale/i);
    assert.deepEqual(project.soundObjectContent(jmask), content);
    const partial = structuredClone(content);
    partial.settings.parameters[1] = {
      name: 'Start',
      visible: true,
      generator: { kind: 'oscillator' },
    };
    const before = project.saveXml();
    const pending = project.compile();
    assert.throws(() => project.applySoundObject(edit(jmask, partial)));
    assert.equal(project.applySoundObject(edit(jmask, content)), false);
    assert.equal(project.saveXml(), before);
    await pending;

    assert.equal(create('createTrackerObject'), true);
    const tracker = find('trackerObject');
    assert.deepEqual(project.soundObjectContent(tracker), {
      kind: 'trackerObject',
      grid: { stepsPerBeat: 4, steps: 64, tracks: [] },
    });
    const column = {
      name: 'db',
      kind: 'numeric',
      rangeMin: 0,
      rangeMax: 90,
      restrictedToInteger: true,
      usingRange: true,
      outputFrequency: true,
      scale: { name: 'Two degree', baseFrequency: 261.625, octave: 2, ratios: [1, 1.5] },
    };
    const authored = {
      kind: 'trackerObject',
      grid: {
        steps: 2,
        stepsPerBeat: 4,
        tracks: [
          {
            name: 'Notes',
            instrumentId: '1',
            noteTemplate: 'i <INSTR_ID> <START> <DUR> 8.00 <db>',
            columns: [column],
            notes: [
              { tied: true, off: false, cells: ['70'] },
              { tied: false, off: true, cells: [''] },
            ],
          },
        ],
      },
    };
    assert.equal(project.applySoundObject(edit(tracker, authored)), true);
    const invalid = structuredClone(authored);
    invalid.grid.tracks[0].notes[0].cells[0] = '90.5';
    assert.throws(() => project.applySoundObject(edit(tracker, invalid)), /Invalid Tracker value/i);
    assert.deepEqual(project.soundObjectContent(tracker), authored);
    const saved = project.saveXml();
    const csd = await project.compile();
    assert.match(csd, /\t8\.00\t70/);
    assert.ok(project.load(saved, 'reopened.blue', 'reopened').ok);
    assert.deepEqual(project.soundObjectContent(find('trackerObject')), authored);
    assert.deepEqual(project.soundObjectContent(find('jMask')), content);
    assert.equal(project.saveXml(), saved);
    assert.equal(await project.compile(), csd);
  },
);
