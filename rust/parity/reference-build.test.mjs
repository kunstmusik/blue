import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { cachedBuild, digest } from './reference-build.mjs';

test('changes to sources, resources, dependencies and tool version invalidate a reference', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'blue-key-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const a = join(dir, 'a'),
    b = join(dir, 'b');
  writeFileSync(a, 'alpha');
  writeFileSync(b, 'beta');
  const key = digest([a, b], '1');
  assert.notEqual(key, digest([a], '1'));
  assert.notEqual(key, digest([a, b], '2'));
  writeFileSync(b, 'same size'.slice(0, 4));
  assert.notEqual(key, digest([a, b], '1'));
});
test('missing, corrupt and incomplete builds cannot pass as current', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'blue-reference-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const deps = join(dir, 'deps');
  mkdirSync(deps);
  let runs = 0;
  const compile = (out) => {
    runs++;
    writeFileSync(join(out, 'index.js'), 'index');
    writeFileSync(join(out, 'module.js'), 'payload');
  };
  const build = () => cachedBuild(dir, 'key', deps, compile);
  const file = join(build(), 'js', 'module.js');
  build();
  assert.equal(runs, 1);
  writeFileSync(file, 'damaged');
  build();
  assert.equal(runs, 2);
  rmSync(file);
  assert.throws(
    () =>
      cachedBuild(dir, 'key', deps, (out) => {
        compile(out);
        throw new Error('failed');
      }),
    /failed/,
  );
  build();
  assert.equal(runs, 4);
  writeFileSync(join(dir, 'key', 'package.json'), '{"type":"module"}');
  build();
  assert.equal(runs, 5);
  const replacement = join(dir, 'replacement');
  mkdirSync(replacement);
  cachedBuild(dir, 'key', replacement, compile);
  assert.equal(runs, 6);
  assert.equal(readFileSync(file, 'utf8'), 'payload');
  assert.throws(() => cachedBuild(dir, 'other', deps, () => {}), /index/);
  assert.equal(readFileSync(file, 'utf8'), 'payload');
});
