import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { inventory, differences } from './rust-licenses.mjs';

const local = {
  name: 'app',
  version: '1',
  license: 'GPL-3.0-or-later',
  manifest_path: join('app', 'Cargo.toml'),
};
const dep = {
  name: 'dep',
  version: '2',
  license: 'MIT OR Apache-2.0',
  source: 'git+https://example.test/dep#abc',
};
const scan = (...packages) => inventory(packages, '.');

test('inventories use stable project paths and preserve the complete license expression', () => {
  assert.deepEqual(scan(dep, local), {
    'app@1 app/Cargo.toml': local.license,
    'dep@2 git+https://example.test/dep#abc': dep.license,
  });
  assert.equal(JSON.stringify(scan(dep, local)), JSON.stringify(scan(local, dep)));
  assert.deepEqual(differences(scan(local), scan(local)), []);
  const license = '(MIT OR Apache-2.0) AND LicenseRef-NoAssertion-Example';
  assert.deepEqual(scan({ ...dep, license }), {
    'dep@2 git+https://example.test/dep#abc': license,
  });
});

test('new, removed, upgraded, retargeted and relicensed packages surface for review', () => {
  const baseline = scan(local, dep);
  assert.match(differences(baseline, scan(local)).join(), /removed/);
  assert.match(differences(scan(local), baseline).join(), /new/);
  for (const patch of [
    { version: '3' },
    { source: 'git+https://example.test/dep#def' },
    { license: 'BSD-2-Clause' },
  ])
    assert.match(differences(baseline, scan(local, { ...dep, ...patch })).join(), /dep@2/);
  assert.deepEqual(baseline, scan(local, dep));
});

test('unidentified terms, license-file-only declarations and duplicate keys fail closed', () => {
  for (const license of [
    null,
    '',
    'NONE',
    'NOASSERTION',
    'Unknown',
    'UNLICENSED',
    'NOASSERTION OR UNKNOWN',
    '(NOASSERTION)',
    'MIT AND (Apache-2.0 OR (NONE))',
    '(Unknown+ OR MIT) AND BSD-2-Clause',
    'MIT/UNLICENSED',
  ])
    assert.throws(() => scan({ ...dep, license, license_file: 'COPYING' }), /dep@2.*COPYING/);
  assert.throws(() => scan(dep, dep), /Duplicate/);
  assert.throws(() => scan(), /Empty/);
});

test('a symlinked script path still runs the command-line entry point', (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'blue license link '));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const scripts = join(folder, 'scripts');
  symlinkSync(fileURLToPath(new URL('.', import.meta.url)), scripts, 'junction');
  assert.throws(
    () =>
      execFileSync(process.execPath, [join(scripts, 'rust-licenses.mjs'), 'invalid'], {
        stdio: 'pipe',
      }),
    /Usage: node scripts\/rust-licenses\.mjs/,
  );
});

test(
  'the desktop notice checker rejects changed and missing staged bytes',
  { skip: process.platform === 'win32' },
  (t) => {
    const folder = mkdtempSync(join(tmpdir(), 'blue notices '));
    t.after(() => rmSync(folder, { recursive: true, force: true }));
    const script = fileURLToPath(new URL('../apps/blue/notices.sh', import.meta.url));
    const run = (mode) => execFileSync('sh', [script, mode, folder], { stdio: 'pipe' });
    run('stage');
    run('check');
    const blueX7 = 'rust/crates/blue-data/resources/blue-x7-modern';
    for (const [source, name] of [
      ['LICENSES/libsodium-ISC.txt', 'libsodium-ISC.txt'],
      ['rust/licenses/foldhash-Zlib.txt', 'foldhash-Zlib.txt'],
      ['rust/licenses/same-file-MIT.txt', 'same-file-MIT.txt'],
      ['rust/licenses/rfd-MIT.txt', 'rfd-MIT.txt'],
      ['rust/licenses/rquickjs-MIT.txt', 'rquickjs-MIT.txt'],
      ['rust/licenses/quickjs-ng-MIT.txt', 'quickjs-ng-MIT.txt'],
      ['rust/licenses/code-repository.txt', 'code-repository.txt'],
      ['rust/licenses/local-control.txt', 'local-control.txt'],
      ['rust/licenses/physical-midi-MIT.txt', 'physical-midi-MIT.txt'],
      [blueX7 + '/ATTRIBUTION.md', 'BlueX7-ATTRIBUTION.md'],
      [blueX7 + '/provenance.json', 'BlueX7-provenance.json'],
      [blueX7 + '/LICENSES/Apache-2.0.txt', 'LICENSES/Apache-2.0.txt'],
      [blueX7 + '/LICENSES/MIT.txt', 'Blue-data-MIT.txt'],
      ['apps/blue/assets/fonts/NOTICE.txt', 'Roboto-NOTICE.txt'],
      ['apps/blue/assets/fonts/Roboto-SemiBold-OFL.txt', 'Roboto-SemiBold-OFL.txt'],
      ['apps/blue/assets/tree-sitter-MIT.txt', 'tree-sitter-MIT.txt'],
      ['apps/blue/assets/tree-sitter-csound-MIT.txt', 'tree-sitter-csound-MIT.txt'],
      ['apps/blue/assets/tree-sitter-javascript-MIT.txt', 'tree-sitter-javascript-MIT.txt'],
      ['apps/blue/assets/tree-sitter-python-MIT.txt', 'tree-sitter-python-MIT.txt'],
      ['apps/blue/assets/csound-opcodes-NOTICE.txt', 'Csound-opcodes-NOTICE.txt'],
      ['examples/THIRD_PARTY_NOTICES.md', 'Examples-THIRD-PARTY-NOTICES.md'],
    ]) {
      assert.deepEqual(
        readFileSync(join(folder, name)),
        readFileSync(new URL('../' + source, import.meta.url)),
      );
    }
    for (const name of ['Roboto-NOTICE', 'Roboto-SemiBold-OFL']) {
      const notice = join(folder, name + '.txt');
      const original = readFileSync(notice);
      writeFileSync(notice, 'corrupted');
      assert.throws(() => run('check'), new RegExp(name));
      writeFileSync(notice, original);
    }
    rmSync(join(folder, 'LICENSE-LUCIDE'));
    assert.throws(() => run('check'), /LICENSE-LUCIDE/);
  },
);

test(
  'the example bundler stages the full catalog and notices as regular files',
  { skip: process.platform === 'win32' },
  async (t) => {
    const { lstatSync } = await import('node:fs');
    const folder = mkdtempSync(join(tmpdir(), 'blue examples '));
    t.after(() => rmSync(folder, { recursive: true, force: true }));
    const root = fileURLToPath(new URL('..', import.meta.url));
    const script = join(root, 'apps/blue/examples-bundle.sh');
    execFileSync('sh', [script, join(root, 'examples'), folder], { stdio: 'pipe' });
    const catalog = readFileSync(join(root, 'apps/blue/assets/examples.txt'), 'utf8')
      .split('\n')
      .filter((line) => line.length > 0);
    assert.equal(catalog.length, 107);
    for (const rel of [...catalog, 'THIRD_PARTY_NOTICES.md']) {
      const staged = join(folder, 'examples', rel);
      const stat = lstatSync(staged);
      assert.equal(stat.isFile(), true, `expected regular file: ${rel}`);
      assert.equal(stat.isSymbolicLink(), false, `unexpected symlink: ${rel}`);
    }
    const notices = readFileSync(join(folder, 'examples', 'THIRD_PARTY_NOTICES.md'), 'utf8');
    assert.match(notices, /Gyre/);
    assert.match(notices, /CC BY-NC 3\.0/);
    assert.match(notices, /Triune/);
    assert.match(notices, /CC BY-NC-SA 3\.0/);
  },
);
