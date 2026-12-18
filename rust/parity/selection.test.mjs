import assert from 'node:assert/strict';
import test from 'node:test';
import { checkCounts, selection, selectProjects, selectResources } from './selection.mjs';
import { exerciseSelected } from './exercise.mjs';

test('default and measurement runs keep every host and suite', () => {
  for (const args of [[], ['--measure']]) {
    const opts = selection(args);
    assert.deepEqual(opts.targets, ['native', 'node', 'chromium']);
    assert.ok(opts.full && opts.timing && opts.projects && opts.resources);
  }
});

test('focused hosts, development bindings and category options', () => {
  for (const target of ['native', 'node', 'chromium']) {
    const opts = selection(['--target', target, '--category', 'timing']);
    assert.deepEqual(opts.targets, [target]);
    assert.ok(opts.timing && !opts.full && !opts.projects && !opts.resources);
  }
  assert.ok(selection(['--dev', '--target=node']).dev);
  for (const category of ['project', 'score', 'orchestra', 'playback', 'blue-x7']) {
    const opts = selection(['--category', category]);
    assert.ok(opts.projects && !opts.resources && !opts.timing);
    assert.ok(opts.matches(category, 'fixture'));
    assert.ok(!opts.matches('resources', 'fixture'));
  }
});

test('reject unknown, duplicate, invalid and empty filters', () => {
  for (const args of [
    ['--target', 'web'],
    ['--category', 'missing'],
    ['--fixture', ' '],
    ['--fixture'],
    ['--fixture', 'a', '--fixture', 'b'],
    ['--dev'],
    ['--target', 'native', '--dev'],
    ['--foo'],
  ])
    assert.throws(() => selection(args));
  assert.throws(() => checkCounts({ timing: 0, projects: 0, resources: 0 }), /No fixtures/);
});

test('project selection preserves corpus order and prerequisites only on a match', () => {
  const fixtures = [
    'sparse',
    'canonical',
    'unrelated',
    'fresh sparse',
    'empty MIDI ratios',
    'MIDI tuning and mappings',
  ].map((name) => ({ name, family: 'project' }));
  fixtures.push({ name: 'piano roll MIDI pitch', family: 'score' });
  const all = selectProjects(fixtures, selection([]).matches);
  assert.deepEqual(all, fixtures);
  const focused = (query) =>
    selectProjects(fixtures, selection(['--category', 'midi', '--fixture', query]).matches);
  assert.deepEqual(focused('PITCH'), [all[0], all[1], all[3], all[6]]);
  assert.deepEqual(
    focused('midi'),
    all.filter((f) => f.name !== 'unrelated'),
  );
  assert.deepEqual(focused('sparse'), []);
});

test('standalone selection preserves full-run labels and stable prefixes', () => {
  const inputs = [
    ['instrument', 'a'],
    ['preset', 'b', true],
  ];
  const all = selectResources(inputs, selection([]).matches);
  const opts = selection(['--category', 'resources', '--fixture', 'LIBRARY preset']);
  assert.ok(!opts.timing && !opts.projects && opts.resources);
  assert.deepEqual(selectResources(inputs, opts.matches), [all[3]]);
  assert.equal(all[3].source.idPrefix, 'item-3');
  assert.equal(all[3].reject, true);
});

test('an omitted WASM suite never touches its bindings', () => {
  const wasm = new Proxy({}, { get: () => assert.fail('unselected binding') });
  assert.deepEqual(exerciseSelected(wasm, { cases: [], projectCases: [], resources: [] }), {
    results: [],
    projects: [],
    resources: [],
  });
});
