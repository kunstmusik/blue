import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';

import { checkBundleContents, checkDesktopDependencies } from './check-desktop-dependencies.mjs';

const app = 'apps/blue';
const host = 'rust/crates/blue-host';

function sourceFixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'blue-desktop-dependencies-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const write = (path, content = '') => {
    const file = join(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, content);
  };
  write(app + '/src/main.rs', 'fn main() {}');
  write(host + '/src/lib.rs');
  write('rust/dev.mjs');
  write('rust/toolchain.mjs');
  write('package.json', '{"scripts": {}}');
  return { root, write, problems: () => checkDesktopDependencies(root) };
}

test('the checked-in desktop has zero Node library helper dependencies', () => {
  assert.deepEqual(checkDesktopDependencies(), []);
});

test('non-desktop parity harnesses and tests can still use Node tooling', (t) => {
  const { write, problems } = sourceFixture(t);
  write('rust/js/browser.test.mjs', "import { chromium } from 'playwright';");
  write(
    'rust/parity/host.mjs',
    "import { runReference } from '../../packages/blue-data/reference';",
  );
  write(
    'rust/dev.mjs',
    "switch (task) {\n  case 'verify':\n    run(node, 'rust/parity/additional-test.mjs');\n}\n",
  );
  write(host + '/tests/library.rs', 'Command::new("node");');
  write(app + '/macos.sh', 'node ../../rust/toolchain.mjs gpui build --locked\n');
  assert.deepEqual(problems(), []);
});

test('new desktop and host launch sites fail', (t) => {
  const { write, problems } = sourceFixture(t);
  write(app + '/src/service.rs', 'std::process::Command::new("/opt/bin/node");');
  write(host + '/src/lib.rs', 'let runtime = Runtime::discover()?;');
  write(host + '/src/libraries.rs', 'let mut command = Command::new(&runtime.node);');
  assert.deepEqual(
    problems().map((problem) => problem.split(': desktop')[0]),
    [app + '/src/service.rs:1', host + '/src/lib.rs:1', host + '/src/libraries.rs:1'],
  );
});

test('reintroducing rust/libraries or library-bundle.sh fails', (t) => {
  const { write, problems } = sourceFixture(t);
  write('rust/libraries/helper.ts', '');
  write('apps/blue/library-bundle.sh', '#!/bin/sh\n');
  assert.deepEqual(problems(), [
    'rust/libraries: removed Node library helper must not exist',
    'apps/blue/library-bundle.sh: removed Node library helper must not exist',
  ]);
});

test('Electron imports and unexpected JavaScript assets in desktop code are rejected', (t) => {
  const { write, problems } = sourceFixture(t);
  write(
    app + '/src/service.rs',
    'const JS: &str = include_str!("../../packages/blue-app/src/foo.ts");',
  );
  write(app + '/assets/desktop-view.mjs');
  assert.match(problems().join('\n'), /desktop-view\.mjs: unexpected desktop JavaScript input/);
  assert.match(problems().join('\n'), /service\.rs:1: desktop Node or JavaScript dependency/);
});

test('the developer Java distribution allowance is exact and scoped', (t) => {
  const { write, problems } = sourceFixture(t);
  const jar = '.join("../../packages/blue-java/target/distribution/blue-java.jar"),';
  write(app + '/src/script_permission/helper.rs', jar);
  assert.deepEqual(problems(), []);
  write(app + '/src/script_permission/helper.rs', jar.replace('.jar', '.js'));
  write(app + '/src/other.rs', jar);
  assert.equal(problems().length, 2);
});

test('desktop package commands match the exact app directory across path separators', (t) => {
  const { write, problems } = sourceFixture(t);
  const scripts = {
    build: 'node apps/blue/build.mjs',
    windows: 'node ".\\apps\\blue\\assets.mjs"',
    root: 'node helper.mjs --root=apps/blue',
    output: 'node tools/build.mjs >apps/blue/assets/catalog.json',
    input: 'node tools/prep.mjs <apps/blue/Cargo.toml',
    grouped: 'node tools/build.mjs && (apps/blue)',
    sibling: 'node apps/blue-tools/build.mjs',
    unrelated: 'node otherapps/blue/build.mjs',
  };
  write('package.json', JSON.stringify({ scripts }));
  assert.deepEqual(
    problems().map((problem) => problem.split(': desktop')[0]),
    ['build', 'windows', 'root', 'output', 'input', 'grouped'].map(
      (name) => 'package.json scripts.' + name,
    ),
  );
});

test('a build-only Node dependency fails even without a shipped script', (t) => {
  const { write, problems } = sourceFixture(t);
  write(
    app + '/macos.sh',
    'node ../../rust/toolchain.mjs gpui build --locked\nnode --eval "$GENERATOR"\n',
  );
  write(host + '/build.rs', 'Command::new("sh").args(["-c", "node --eval generator"]);');
  write(
    'package.json',
    JSON.stringify({ scripts: { 'rust:ui:assets': 'node ./scripts/generate-assets.mjs' } }),
  );
  write(
    'rust/dev.mjs',
    "const parity = (...opts) => run(node, 'rust/parity/build.mjs', ...opts);\n" +
      "run(node, 'scripts/shared-generator.mjs');\n" +
      "switch (task) {\n  case 'ui-build':\n    run(node, 'scripts/generate-assets.mjs');\n}\n",
  );
  assert.deepEqual(
    problems().map((problem) => problem.split(': desktop')[0]),
    [
      app + '/macos.sh:2',
      host + '/build.rs:1',
      'rust/dev.mjs:2',
      'rust/dev.mjs:5',
      'package.json scripts.rust:ui:assets',
    ],
  );
});

test('only the known Quarto assets can ship as manual scripts', (t) => {
  const { root, write } = sourceFixture(t);
  const contents = join(root, 'Contents');
  write('Contents/Resources/manual/site_libs/bootstrap/bootstrap.min.js');
  write('Contents/manual/site_libs/quarto-html/quarto.js');
  assert.deepEqual(checkBundleContents(contents), []);
  write('Contents/manual/site_libs/quarto-html/helper.js');
  write('Contents/bootstrap/bootstrap.min.js');
  assert.equal(checkBundleContents(contents).length, 2);
});

test('packaged app Contents rejects application JavaScript and Node artifacts', (t) => {
  const { root, write } = sourceFixture(t);
  const contents = join(root, 'Contents');
  write('Contents/MacOS/Blue');
  write('Contents/MacOS/blue-engine');
  write('Contents/Resources/licenses/bundled-dependencies.json');
  assert.deepEqual(checkBundleContents(contents), []);

  write('Contents/MacOS/node');
  write('Contents/Resources/libraries/blue-libraries.cjs');
  write('Contents/Resources/panel.asar');
  assert.deepEqual(checkBundleContents(contents), [
    'MacOS/node: unexpected packaged JavaScript or Node artifact',
    'Resources/libraries/blue-libraries.cjs: unexpected packaged JavaScript or Node artifact',
    'Resources/panel.asar: unexpected packaged JavaScript or Node artifact',
  ]);
});
