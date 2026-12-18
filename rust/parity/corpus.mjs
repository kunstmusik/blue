// Read-only compatibility inventory. Never compile a project or invoke scripts.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { referenceRequire } from './reference-build.mjs';
import { withChromium } from './chromium.mjs';
import { equivalentSave } from './corpus-policy.mjs';
import { Project } from '../target/node/blue_data_wasm.js';

const { values } = parseArgs({
  options: { out: { type: 'string' }, chromium: { type: 'boolean' } },
});
const { readProjectXml } = referenceRequire('index.js');
const root = fileURLToPath(new URL('../../', import.meta.url));
const native = join(
  root,
  'rust/target/debug/examples',
  process.platform === 'win32' ? 'corpus.exe' : 'corpus',
);

async function rust(input, reference, page) {
  const { report, saved } = JSON.parse(
    execFileSync(native, [], {
      input,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  if (page) {
    const result = await page.evaluate(async (xml) => {
      const wasm = await import('/blue_data_wasm.js');
      const project = new wasm.Project();
      try {
        const report = JSON.parse(project.loadXml(xml, 'example', 'corpus'));
        if (!report.ok) return { report, saved: null };
        const saved = project.saveXml();
        if (
          !JSON.parse(project.loadXml(saved, 'saved', 'reload')).ok ||
          project.saveXml() !== saved
        ) {
          throw new Error('Unstable Chromium WASM save');
        }
        return { report, saved };
      } finally {
        project.free();
      }
    }, input);
    assert.deepEqual(result.report, report, 'native/Chromium diagnostics mismatch');
    assert.ok(result.saved === saved, 'native/Chromium save mismatch');
  }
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

async function inspect(xml, page) {
  const ts = readProjectXml(xml);
  assert.ok(ts.ok, JSON.stringify(ts.diagnostics));
  const saved = ts.value.saveToString();
  assert.ok(ts.value.historyCopy().saveToString() === saved, 'unstable TypeScript history copy');
  const reopened = readProjectXml(saved);
  assert.ok(reopened.ok && reopened.value.saveToString() === saved, 'unstable TypeScript save');
  return {
    typescript: ts.diagnostics,
    original: await rust(xml, saved, page),
    canonical: await rust(saved, undefined, page),
  };
}

async function inventory(page) {
  if (page) {
    await page.evaluate(async () => {
      const wasm = await import('/blue_data_wasm.js');
      await wasm.default();
    });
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
          unique.set(sha256, await inspect(bytes.toString('utf8'), page));
        } catch (cause) {
          throw new Error(path, { cause });
        }
      }
      assert.ok(readFileSync(join(root, path)).equals(bytes), path + ' source changed');
      const result = unique.get(sha256);
      rows.push({ path, sha256, ...result });
      for (const key of ['original', 'canonical']) {
        if (!result[key].ok) {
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
      page ? 'Rust native, Node and Chromium WASM' : 'Rust native and Node WASM',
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
}
if (values.chromium) await withChromium(inventory);
else await inventory();
