import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'edits scoped processor chains and detached named presets through WASM',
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
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(project.load(xml, 'processors.blue', 'processors').ok);
    const [group] = project.keyedScoreTimeline();
    const [layer] = group.layers;
    const [outer, nested] = layer.objects;
    const target = { kind: 'placement', target: outer.key };
    const other = { kind: 'placement', target: nested.layers[0].objects[0].key };
    const patch = (processors, savePreset) => {
      const { document, revision } = project.patch(null, {});
      return { document, revision, target, op: { type: 'replace', processors, savePreset } };
    };
    assert.deepEqual(project.noteProcessorChain({ kind: 'group', target: group.key }), []);
    assert.equal(project.noteProcessorCount({ kind: 'layer', target: layer.key }), 0);
    const processors = [
      { kind: 'multiply', field: 4, value: 2 },
      { kind: 'add', field: 4, value: 10 },
    ];
    const change = patch(processors, 'Layer A');
    const pending = project.compile();
    assert.equal(project.applyNoteProcessors(change), true);
    await assert.rejects(pending, { name: 'AbortError' });
    assert.equal(project.noteProcessorCount(target), 2);
    assert.deepEqual(project.noteProcessorChain(target), processors);
    assert.deepEqual(project.noteProcessorChain(other), []);
    assert.deepEqual(project.noteProcessorPresets(), [{ name: 'Layer A', processors }]);
    const detached = project.noteProcessorPresets();
    detached[0].processors[0].field = 1;
    assert.deepEqual(project.noteProcessorPresets(), [{ name: 'Layer A', processors }]);
    assert.throws(() => project.applyNoteProcessors(change), /stale/i);

    const revision = project.revision();
    const beforeInvalid = project.saveXml();
    const unchanged = project.compile();
    for (const baseFrequency of [NaN, Infinity, -Infinity]) {
      const tuning = { kind: 'external', filename: 'Scale.scl', baseFrequency };
      assert.throws(
        () => project.applyNoteProcessors(patch([{ kind: 'tuning', field: 4, tuning }])),
        { name: 'TypeError', message: 'Note processor edits require finite numbers' },
      );
      assert.equal(project.revision(), revision);
      assert.equal(project.saveXml(), beforeInvalid);
    }
    assert.equal(project.applyNoteProcessors(patch(processors, 'Layer A')), false);
    assert.throws(
      () => project.applyNoteProcessors(patch([{ kind: 'add', field: 0, value: 1 }])),
      /invalid fields/i,
    );
    assert.throws(() => project.applyNoteProcessors(patch([['add', 4, 1]])));
    const csd = await unchanged;
    assert.match(csd, /\t890\t0\.2/);
    const motion = [
      { kind: 'randomAdd', field: 4, min: 0, max: 1, seedUsed: true, seed: '-9223372036854775808' },
      { kind: 'randomMultiply', field: 4, min: 0, max: 1, seedUsed: false, seed: '42' },
      { kind: 'lineAdd', field: 4, line: '0 1' },
      { kind: 'lineMultiply', field: 4, line: '0 2' },
      { kind: 'timeWarp', line: '0 120' },
    ];
    const save = (rows) =>
      project.applyNoteProcessors({
        ...patch([]),
        op: { type: 'savePreset', name: 'Motion', processors: rows },
      });
    assert.throws(() => save([]));
    assert.throws(() => save([{ ...motion[0], seed: '9223372036854775808' }]));
    assert.equal(save(motion), true);
    assert.equal(save(motion), false);
    assert.equal(
      save([motion[0], { ...motion[1], seed: '\uFEFF+0042' }, ...motion.slice(2)]),
      false,
    );
    assert.throws(() => save([{ ...motion[0], seed: '\u00857' }]));
    assert.deepEqual(project.noteProcessorChain(target), processors);
    const saved = project.saveXml();
    assert.ok(project.load(saved, 'reopened.blue', 'reopened').ok);
    assert.deepEqual(project.noteProcessorPresets(), [
      { name: 'Layer A', processors },
      { name: 'Motion', processors: motion },
    ]);
    assert.equal(project.saveXml(), saved);
    assert.equal(await project.compile(), csd);
  },
);

test(
  'retains imported processor payloads across edits and presets until numeric correction',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const project = new BlueProject(
      createRequire(import.meta.url)('../target/node/blue_data_wasm.js'),
    );
    t.after(() => project.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8').replace(
      '<score>',
      `<score><noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.SubListProcessor"><start>-2</start><end>1</end></noteProcessor>
        <noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>5</pfield><value>&quot;Flute&quot;&#13;&#10;second line</value></noteProcessor>
      </noteProcessorChain>`,
    );
    assert.ok(project.load(xml, 'historical.blue', 'historical').ok);
    const target = { kind: 'score' };
    const apply = (op) => {
      const { document, revision } = project.patch(null, {});
      return project.applyNoteProcessors({ document, revision, target, op });
    };
    const replace = (processors) => apply({ type: 'replace', processors });
    const range = { kind: 'subList', start: -2, end: 1 };
    const literal = { kind: 'equals', field: 5, value: '"Flute"\r\nsecond line' };
    const add = { kind: 'add', field: 4, value: 10 };
    const imported = [range, literal];
    assert.deepEqual(project.noteProcessorChain(target), imported);
    const rows = [...imported, add];
    assert.equal(replace(rows), true);
    const preset = { name: 'Historical', processors: rows };
    assert.equal(apply({ type: 'savePreset', ...preset }), true);
    assert.equal(apply({ type: 'savePreset', ...preset }), false);
    const saved = project.saveXml();
    assert.ok(project.load(saved, 'reopened.blue', 'reopened').ok);
    assert.deepEqual(project.noteProcessorChain(target), rows);
    assert.deepEqual(project.noteProcessorPresets(), [preset]);
    assert.equal(project.saveXml(), saved);
    const revision = project.revision();
    for (const invalid of [
      [{ ...range, start: 0 }, literal],
      [{ ...range, end: 2 }, literal],
      [range, { ...literal, field: 4 }],
      [range, { ...literal, value: 'N/A' }],
      [range, { ...literal, value: '2\n3' }],
    ]) {
      assert.throws(
        () => apply({ type: 'replace', processors: invalid, savePreset: preset.name }),
        /invalid fields/i,
      );
      assert.equal(project.revision(), revision);
      assert.equal(project.saveXml(), saved);
      assert.deepEqual(project.noteProcessorPresets(), [preset]);
    }
    for (const disk of [false, true]) {
      await assert.rejects(project.compile({ disk }), /processor|equals/i);
    }
    assert.equal(project.revision(), revision);
    assert.equal(project.saveXml(), saved);

    const corrected = [range, { ...literal, value: '\t0.5\r\n' }, add];
    assert.equal(replace(corrected), true);
    assert.equal(project.revision(), revision + 1);
    const fixed = project.saveXml();
    assert.ok(project.load(fixed, 'fixed.blue', 'fixed').ok);
    assert.deepEqual(project.noteProcessorChain(target), corrected);
    assert.deepEqual(project.noteProcessorPresets(), [preset]);
    // The imported preset is dormant. Only the corrected chain sounds.
    for (const disk of [false, true]) {
      const csd = await project.compile({ disk });
      assert.match(csd, /^i1\t0\.0\t2\t450\t0\.5$/m);
      assert.doesNotMatch(csd, /Flute|second line/);
    }
    assert.equal(project.saveXml(), fixed);
    assert.equal(replace(project.noteProcessorPresets()[0].processors), true);
    assert.deepEqual(project.noteProcessorChain(target), rows);
    await assert.rejects(project.compile(), /processor|equals/i);
  },
);
