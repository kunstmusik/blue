import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

function table(first, last = first) {
  return {
    min: 0,
    max: 1,
    interpolationType: 1,
    interpolation: 0,
    points: [
      { time: 0, value: first },
      { time: 1, value: last },
    ],
  };
}

function probabilityGenerators() {
  return [
    { kind: 'uniform' },
    { kind: 'linear', direction: 0 },
    { kind: 'triangle' },
    {
      kind: 'exponential',
      direction: 0,
      lambda: 0.5,
      lambdaTableEnabled: false,
      lambdaTable: { ...table(0.5), min: 0.0001 },
    },
    {
      kind: 'gaussian',
      sigma: 0.1,
      mu: 0.5,
      sigmaTableEnabled: true,
      muTableEnabled: true,
      sigmaTable: table(0),
      muTable: table(0.25),
    },
    {
      kind: 'cauchy',
      alpha: 0.1,
      mu: 0.5,
      alphaTableEnabled: false,
      muTableEnabled: false,
      alphaTable: table(0.125, 0.75),
      muTable: table(0.5),
    },
    {
      kind: 'beta',
      a: 0.1,
      b: 0.1,
      aTableEnabled: false,
      bTableEnabled: false,
      aTable: table(0.1),
      bTable: table(0.1),
    },
    {
      kind: 'weibull',
      s: 0.5,
      t: 2,
      sTableEnabled: false,
      tTableEnabled: false,
      sTable: table(0.5),
      tTable: { ...table(2), min: 0.001, max: 4 },
    },
  ];
}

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
    assert.ok(
      content.settings.parameters.every(
        ({ mask, quantizer, accumulator }) =>
          mask === undefined && quantizer === undefined && accumulator === undefined,
      ),
    );
    content.settings.seedUsed = true;
    content.settings.seed = '17';
    content.settings.parameters[1].generator = { kind: 'constant', value: 0.5 };
    content.settings.parameters.push(
      {
        name: 'Frequency',
        visible: true,
        generator: {
          kind: 'oscillator',
          oscillatorType: 0,
          phaseInit: 0,
          frequency: 1,
          freqTableEnabled: true,
          freqTable: { ...table(1), min: 0.001, max: 10 },
          exponent: 1,
        },
        mask: {
          high: 400,
          low: 200,
          mapValue: 2,
          highTableEnabled: false,
          lowTableEnabled: false,
          highTable: table(0.5),
          lowTable: table(0.5),
          enabled: true,
        },
        quantizer: {
          gridSize: 25,
          strength: 1,
          offset: 0,
          gridSizeTableEnabled: false,
          strengthTableEnabled: false,
          offsetTableEnabled: false,
          gridSizeTable: { ...table(1, 0.5), min: Number.MIN_VALUE },
          strengthTable: table(1, 0.5),
          offsetTable: table(0, 0.5),
          enabled: true,
        },
      },
      {
        name: 'Probability',
        visible: true,
        generator: {
          kind: 'probability',
          settings: { selectedIndex: 4, generators: probabilityGenerators() },
        },
      },
      {
        name: 'Envelope',
        visible: true,
        generator: { kind: 'segment', table: table(0.25, 0.75) },
        accumulator: {
          highTable: table(0.5),
          lowTable: table(0.5),
          highTableEnabled: false,
          lowTableEnabled: false,
          mode: 0,
          low: 0,
          high: 1,
          initialValue: 1,
          enabled: true,
        },
      },
      {
        name: 'Sequence',
        visible: true,
        generator: { kind: 'itemList', listType: 0, index: 0, direction: 0, listItems: [42, 43] },
      },
      {
        name: 'Random',
        visible: false,
        generator: { kind: 'random', min: 200, max: 400 },
      },
    );
    content.settings.parameters[5].quantizer = {
      ...content.settings.parameters[3].quantizer,
      strength: 0.25,
      enabled: false,
    };
    const change = edit(jmask, content);
    assert.equal(project.applySoundObject(change), true);
    assert.throws(() => project.applySoundObject(change), /stale/i);
    assert.deepEqual(project.soundObjectContent(jmask), content);

    const before = { xml: project.saveXml(), revision: project.revision() };
    const pending = project.compile();
    const invalidEdits = [
      [
        'incomplete oscillator',
        (fields) => {
          fields[3].generator = { kind: 'oscillator' };
        },
      ],
      [
        'missing Segment table',
        (fields) => {
          delete fields[5].generator.table;
        },
      ],
      [
        'out-of-range Item List index',
        (fields) => {
          fields[6].generator.index = 2;
        },
      ],
      [
        'positional frequency table',
        (fields) => {
          fields[3].generator.freqTable = [0, 1, 1, 0, [{ time: 0, value: 1 }]];
        },
      ],
      [
        'positional Segment table',
        (fields) => {
          fields[5].generator.table = Object.values(fields[5].generator.table);
        },
      ],
      [
        'positional optional modifier',
        (fields) => {
          fields[3].mask = Object.values(fields[3].mask);
        },
      ],
      [
        'positional Probability settings',
        (fields) => {
          fields[4].generator.settings = [4, probabilityGenerators()];
        },
      ],
      [
        'positional table points',
        (fields) => {
          fields[3].generator.freqTable.points = [
            [0, 1],
            [1, 1],
          ];
        },
      ],
      [
        'unknown nested table field',
        (fields) => {
          fields[3].generator.freqTable.runtime = false;
        },
      ],
      [
        'descending table coordinates',
        (fields) => {
          fields[5].generator.table.points.reverse();
        },
      ],
      [
        'missing Probability slot',
        (fields) => {
          fields[4].generator.settings.generators.pop();
        },
      ],
      [
        'unknown field on a stateless Probability slot',
        (fields) => {
          fields[4].generator.settings.generators[0].direction = 0;
        },
      ],
      [
        'unsupported mask',
        (fields) => {
          fields[1].mask = fields[3].mask;
        },
      ],
      [
        'unsupported quantizer',
        (fields) => {
          fields[6].quantizer = fields[3].quantizer;
        },
      ],
      [
        'runtime accumulator state',
        (fields) => {
          fields[5].accumulator.runningValue = 0;
        },
      ],
    ];
    for (const [label, mutate] of invalidEdits) {
      const attempted = structuredClone(content);
      mutate(attempted.settings.parameters);
      assert.throws(() => project.applySoundObject(edit(jmask, attempted)), undefined, label);
    }
    assert.equal(project.applySoundObject(edit(jmask, content)), false);
    assert.equal(project.revision(), before.revision);
    assert.equal(project.saveXml(), before.xml);
    const generated = await pending;
    assert.match(generated, /^i1\t2\.0\t[^\t]+\t250\t0\.25\t1\.25\t42\t/m);
    assert.equal(await project.compile(), generated);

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
