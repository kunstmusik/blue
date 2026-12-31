import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { visitExamples } from './examples.mjs';
import { checkManifest, generationResult, makeManifest } from './generation-policy.mjs';

const hash = (text) => createHash('sha256').update(text).digest('hex');
const realtime = '<CsScore>i1 0 1</CsScore>';
const disk = '<CsScore>i2 0 4</CsScore>';
const diagnostic =
  '/blueData/score/soundObject: blue.soundObject.PythonObject requires an external score runtime.';
const generated = { realtime: hash(realtime), disk: hash(disk) };
const first = { path: 'examples/first.blue', sha256: hash('first') };
const second = { path: 'examples/second.blue', sha256: hash('second') };
const copy = { ...first, path: 'packages/blue-app/assets/examples/first.blue' };
const baseline = [
  { paths: [first.path], sha256: first.sha256, ...generated },
  { paths: [second.path], sha256: second.sha256, diagnostic },
];

test('an offsetting improvement cannot hide a regression in a different project', () => {
  const swapped = makeManifest([
    { ...first, diagnostic },
    { ...second, ...generated },
  ]);
  assert.throws(() => checkManifest(baseline, swapped), /first\.blue[\s\S]*second\.blue/);
});

test('both complete CSD profiles are sensitive to note loss even with intact headers', () => {
  const render = (rt, file) => generationResult({ toCSD: () => rt, toDiskCSD: () => file });
  assert.deepEqual(render(realtime, disk), generated);
  const empty = '<CsScore></CsScore>';
  for (const [profile, result] of [
    ['realtime', render(empty, disk)],
    ['disk', render(realtime, empty)],
  ]) {
    const changed = makeManifest([
      { ...first, ...result },
      { ...second, diagnostic },
    ]);
    assert.throws(() => checkManifest(baseline, changed), new RegExp('first.blue.*' + profile));
  }
});

test('a missing host is pinned to the exact failing location and reason', () => {
  const reject = (message) => () => {
    throw new Error(message);
  };
  assert.deepEqual(generationResult({ toCSD: reject(diagnostic) }), { diagnostic });
  const moved = diagnostic.replace('/score/', '/score/layer/');
  const changed = makeManifest([
    { ...first, ...generated },
    { ...second, diagnostic: moved },
  ]);
  assert.throws(() => checkManifest(baseline, changed), /second\.blue.*diagnostic/);
  assert.throws(() => generationResult({ toCSD: reject('bad note') }), /bad note/);
  assert.throws(
    () => generationResult({ toCSD: () => realtime, toDiskCSD: reject(diagnostic) }),
    /PythonObject/,
  );
});

test('duplicates share one result while every source path and digest remains checked', () => {
  const actual = makeManifest([
    { ...first, ...generated },
    { ...copy, ...generated },
    { ...second, diagnostic },
  ]);
  assert.deepEqual(actual, [{ ...baseline[0], paths: [first.path, copy.path] }, baseline[1]]);
  checkManifest(baseline, [...baseline].reverse());
  assert.throws(() => checkManifest(actual, baseline), /assets\/examples\/first\.blue.*missing/);
  assert.throws(() => checkManifest(baseline, actual), /assets\/examples\/first\.blue.*unexpected/);
  const replaced = [{ ...baseline[0], sha256: hash('replacement') }, baseline[1]];
  assert.throws(() => checkManifest(baseline, replaced), /first\.blue.*sha256/);
  assert.throws(
    () => checkManifest([...baseline, baseline[0]], baseline),
    /duplicate.*first\.blue/,
  );
  assert.throws(() => checkManifest([...baseline, { paths: [] }], baseline), /empty/);
});

test('a short example inventory identifies the missing paths before inspecting projects', async (t) => {
  const root = mkdtempSync(join(tmpdir(), 'blue-example-inventory-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const manifest = JSON.parse(
    readFileSync(new URL('./generation-manifest.json', import.meta.url), 'utf8'),
  );
  const missing = [
    'examples/features/automation1.blue',
    'packages/blue-app/assets/examples/features/blueLiveMidi.blue',
  ];

  for (const path of manifest.flatMap(({ paths }) => paths)) {
    if (missing.includes(path)) continue;
    const file = join(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, '');
  }

  await assert.rejects(
    visitExamples(() => assert.fail('A short inventory should fail before inspection'), root),
    {
      message: [
        'example coverage decreased in examples (66/67 paths)',
        'example coverage decreased in packages/blue-app/assets/examples (66/67 paths)',
        ...missing.map((path) => path + ': missing example'),
      ].join('\n'),
    },
  );
});
