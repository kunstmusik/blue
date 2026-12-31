import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { validateCli } from '../rust/bindings.mjs';
import { toolchain } from '../rust/toolchain.mjs';

const rust = fileURLToPath(new URL('../rust/', import.meta.url));

test('standalone bindings check the declared CLI before generating output', () => {
  const version = readFileSync(join(rust, 'crates/blue-data-wasm/Cargo.toml'), 'utf8').match(
    /^wasm-bindgen = "=(.+)"$/m,
  )[1];
  validateCli('wasm-bindgen ' + version);
  assert.throws(() => validateCli('wasm-bindgen 0.0.1'), /Expected wasm-bindgen .*--setup/);
});
test('check a missing compiler and target before Cargo can fall back to the shell', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'blue-toolchain-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const cwd = join(dir, 'rust');
  mkdirSync(cwd);
  for (const file of ['toolchain.mjs', 'rust-toolchain.toml', 'Cargo.lock'])
    cpSync(join(rust, file), join(cwd, file));
  const run = (overrides) =>
    spawnSync(
      process.execPath,
      ['rust/toolchain.mjs', 'portable', 'check', '--locked', '--target', 'wasm32-unknown-unknown'],
      { cwd: dir, env: { PATH: cwd, ...overrides }, encoding: 'utf8' },
    );
  const absent = run({});
  assert.notEqual(absent.status, 0);
  assert.match(absent.stderr, /rustup toolchain install/);
  const wrong = run({ CARGO_BUILD_TARGET: 'wrong-architecture' });
  assert.notEqual(wrong.status, 0);
  assert.match(wrong.stderr, /Unset CARGO_BUILD_TARGET/);
  if (process.platform === 'win32') return;
  for (const cmd of ['rustc', 'cargo'])
    writeFileSync(join(cwd, cmd), '#!/bin/sh\necho "' + cmd + ' 1.0.0"\n', { mode: 0o755 });
  const mismatch = run({});
  assert.notEqual(mismatch.status, 0);
  assert.match(mismatch.stderr, /expected [\d.]+, got rustc 1\.0\.0/);
  const version = readFileSync(join(cwd, 'rust-toolchain.toml'), 'utf8').match(
    /^channel = "(.+)"$/m,
  )[1];
  writeFileSync(join(cwd, 'cargo'), '#!/bin/sh\necho cargo ' + version + '\n');
  writeFileSync(
    join(cwd, 'rustc'),
    '#!/bin/sh\ncase "$1" in\n--version) echo rustc ' +
      version +
      ';;\n-vV) echo host: example;;\n--print) echo missing;;\nesac\n',
  );
  const prerelease = readFileSync(join(cwd, 'rustc'), 'utf8');
  writeFileSync(join(cwd, 'rustc'), prerelease.replace(version, version + '-nightly'));
  assert.match(run({}).stderr, /expected .*nightly/);
  writeFileSync(join(cwd, 'rustc'), prerelease);
  const missing = run({});
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /lacks wasm32-unknown-unknown/);
  mkdirSync(join(cwd, 'target', 'debug'), { recursive: true });
  writeFileSync(join(cwd, 'target', 'debug', 'blue-host'), 'stale');
  mkdirSync(join(dir, '.cargo'));
  const config = join(dir, '.cargo', 'config.toml');
  for (const content of [
    '[build]\ntarget = "example"',
    'build.rustc="alternate"',
    '[build]\nrustc-wrapper = "wrapper"',
  ]) {
    writeFileSync(config, content);
    assert.match(run({}).stderr, /overrides .*config.toml/);
  }
});
test('unknown workspaces fail before tool discovery', () =>
  assert.throws(() => toolchain('other'), /portable or gpui/));
