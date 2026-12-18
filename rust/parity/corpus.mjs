// Read-only compatibility inventory. Never compile a project or invoke scripts.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { referenceRequire } from './reference-build.mjs';
import { reviewed, equivalentSave } from './corpus-policy.mjs';
import { Project } from '../target/node/blue_data_wasm.js';

const { values } = parseArgs({ options: { out: { type: 'string' } } });
const { readProjectXml } = referenceRequire('index.js');
const root = fileURLToPath(new URL('../../', import.meta.url));
const native = join(
  root,
  'rust/target/debug/examples',
  process.platform === 'win32' ? 'corpus.exe' : 'corpus',
);

function rust(input, reference) {
  const { report, saved } = JSON.parse(
    execFileSync(native, [], {
      input,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  const wasm = new Project();
  try {
    assert.deepEqual(JSON.parse(wasm.loadXml(input, 'example', 'corpus')), report);
    if (report.ok) {
      assert.ok(wasm.saveXml() === saved, 'native/WASM save mismatch');
      if (reference === undefined) {
        assert.ok(saved === input, 'Rust changed canonical TypeScript XML');
      } else {
        const second = readProjectXml(input).value.saveToString();
        assert.ok(equivalentSave(reference, second, saved), 'Rust changed content on migration');
        const crossRead = readProjectXml(saved);
        assert.ok(
          crossRead.ok && crossRead.value.saveToString() === saved,
          'TypeScript cannot reopen the Rust save unchanged',
        );
      }
      assert.ok(JSON.parse(wasm.loadXml(saved, 'saved', 'reload')).ok, 'WASM reopen failed');
      assert.ok(wasm.saveXml() === saved, 'unstable WASM save');
    }
    return report;
  } finally {
    wasm.free();
  }
}

function inspect(xml) {
  const ts = readProjectXml(xml);
  assert.ok(ts.ok, JSON.stringify(ts.diagnostics));
  const saved = ts.value.saveToString();
  assert.ok(ts.value.historyCopy().saveToString() === saved, 'unstable TypeScript history copy');
  const reopened = readProjectXml(saved);
  assert.ok(reopened.ok && reopened.value.saveToString() === saved, 'unstable TypeScript save');
  return { typescript: ts.diagnostics, original: rust(xml, saved), canonical: rust(saved) };
}

const unique = new Map();
const rows = [];
for (const tree of ['examples', 'packages/blue-app/assets/examples']) {
  const directory = join(root, tree);
  const files = readdirSync(directory, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.blue'))
    .map((entry) => relative(directory, join(entry.parentPath, entry.name)).split(sep).join('/'))
    .sort();
  assert.ok(files.length >= 67, 'example coverage decreased in ' + tree);
  for (const name of files) {
    const path = tree + '/' + name;
    const bytes = readFileSync(join(root, path));
    const sha256 = createHash('sha256').update(bytes).digest('hex');
    if (!unique.has(sha256)) {
      try {
        unique.set(sha256, inspect(bytes.toString('utf8')));
      } catch (cause) {
        throw new Error(path, { cause });
      }
    }
    assert.ok(readFileSync(join(root, path)).equals(bytes), path + ' source changed');
    const result = unique.get(sha256);
    rows.push({ path, sha256, ...result });
    for (const key of ['original', 'canonical']) {
      if (!reviewed(name, result[key], key === 'canonical')) {
        console.error(path, key, result[key].diagnostics);
        process.exitCode = 1;
      }
    }
  }
}
console.log(
  'TypeScript stable save/reopen and history copy',
  rows.length,
  'paths,',
  unique.size,
  'unique',
);
for (const key of ['original', 'canonical']) {
  const counts = new Map();
  for (const row of rows) {
    const report = row[key];
    const issue = report.diagnostics.find((item) => item.severity === 'error');
    const reason = report.ok ? 'accepted' : (issue?.message ?? 'missing diagnostic');
    counts.set(reason, (counts.get(reason) ?? 0) + 1);
  }
  const accepted = [...unique.values()].filter((item) => item[key].ok).length;
  console.log(
    'Rust native and Node WASM',
    key,
    accepted + '/' + unique.size,
    'unique accepted,',
    (counts.get('accepted') ?? 0) + '/' + rows.length,
    'paths accepted, first results by path',
    Object.fromEntries(counts),
  );
}
if (values.out) writeFileSync(values.out, JSON.stringify(rows, null, 2) + '\n', { flag: 'wx' });
assert.ok(rows.length >= 134 && unique.size >= 77, 'example coverage decreased');
