import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';

import { checkBundleContents, checkDesktopDependencies } from './check-desktop-dependencies.mjs';

const app = 'apps/blue-gpui';
const host = 'rust/crates/blue-host';
const helper = 'rust/libraries';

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
  write(helper + '/helper.ts');
  write('rust/dev.mjs');
  write('rust/toolchain.mjs');
  write('package.json', '{"scripts": {}}');
  return { root, write, problems: () => checkDesktopDependencies(root) };
}

test('the checked-in desktop and library helper use only the reviewed boundary', () => {
  assert.deepEqual(checkDesktopDependencies(), []);
});

test('maintenance of existing library operations and parity cases can use existing tooling', (t) => {
  const { write, problems } = sourceFixture(t);
  write(
    helper + '/helper.ts',
    "import { stdin } from 'node:process';\nswitch (operation) { case 'getNode': return getNode(); }",
  );
  write(helper + '/storage.test.mjs', "import { spawn } from 'node:child_process';");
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

test('new desktop and host launch sites fail, including a duplicate launch in the existing file', (t) => {
  const { write, problems } = sourceFixture(t);
  write(app + '/src/service.rs', 'std::process::Command::new("/opt/bin/node");');
  write(host + '/src/lib.rs', 'let runtime = Runtime::discover()?;');
  const approvedLaunch = 'let mut command = Command::new(&runtime.node);';
  write(host + '/src/libraries.rs', approvedLaunch + '\n' + approvedLaunch);
  assert.deepEqual(
    problems().map((problem) => problem.split(': desktop')[0]),
    [app + '/src/service.rs:1', host + '/src/lib.rs:1', host + '/src/libraries.rs:2'],
  );
});

test('a new service behind the existing library executable is rejected', (t) => {
  const { write, problems } = sourceFixture(t);
  write(helper + '/helper.ts', "if (operation === 'scanPlugins') { return scanPlugins(); }");
  write(helper + '/share.ts', "switch (request.type) { case 'newService': return newService(); }");
  assert.deepEqual(problems(), [
    helper + '/helper.ts: unreviewed helper operation: scanPlugins',
    helper + '/share.ts: unreviewed helper operation: newService',
  ]);
});

test('only the library resource decoder accepts resource type case labels', (t) => {
  const { write, problems } = sourceFixture(t);
  write(
    helper + '/helper.ts',
    'function libraryType(value: unknown): LibraryType {\n' +
      "  switch (value) { case 'instrument': return value; }\n" +
      '}\n' +
      "switch (operation) { case 'instrument': return instruments(); }\n",
  );
  assert.deepEqual(problems(), [helper + '/helper.ts: unreviewed helper operation: instrument']);
});

test('the host-side Share branch accepts only reviewed Share request types', (t) => {
  const { write, problems } = sourceFixture(t);
  write(
    helper + '/helper.ts',
    "if (operation === 'share') {\n" +
      "  if (input.type === 'import') return importShare();\n" +
      "  if (input.type === 'scanPlugins') return scanPlugins();\n" +
      '}\n',
  );
  assert.deepEqual(problems(), [helper + '/helper.ts: unreviewed helper operation: scanPlugins']);
});

test('new helper modules, entry points and Electron imports are rejected', (t) => {
  const { write, problems } = sourceFixture(t);
  write(helper + '/new-service.ts');
  write(helper + '/build.mjs', "    entryPoints: [join(here, 'helper.ts'), anotherInput],");
  write(
    helper + '/helper.ts',
    "import {\n  add\n} from '../../packages/blue-app/src/main/new-service';",
  );
  write(
    app + '/src/service.rs',
    'const JS: &str = include_str!("../../packages/blue-app/src/foo.ts");',
  );
  write(app + '/assets/desktop-view.mjs');
  assert.match(problems().join('\n'), /desktop-view\.mjs: unexpected desktop JavaScript input/);
  assert.match(problems().join('\n'), /service\.rs:1: desktop Node or JavaScript dependency/);
  assert.match(problems().join('\n'), /build\.mjs: unreviewed helper entry point/);
  assert.match(problems().join('\n'), /helper\.ts: unreviewed helper import: .*new-service/);
  assert.match(problems().join('\n'), /new-service\.ts: unreviewed library helper entry point/);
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

test('inspect staged Contents with or without the optional helper', (t) => {
  const { root, write } = sourceFixture(t);
  const contents = join(root, 'Contents');
  write('Contents/MacOS/blue-gpui');
  write('Contents/MacOS/blue-engine');
  write('Contents/Resources/licenses/bundled-dependencies.json');
  assert.deepEqual(checkBundleContents(contents), []);
  write('Contents/Resources/libraries/blue-libraries.cjs');
  assert.deepEqual(checkBundleContents(contents), []);

  write('Contents/MacOS/node');
  write('Contents/Resources/libraries/second-helper.js');
  write('Contents/Resources/panel.asar');
  assert.deepEqual(checkBundleContents(contents), [
    'MacOS/node: unexpected packaged JavaScript or Node artifact',
    'Resources/libraries/second-helper.js: unexpected packaged JavaScript or Node artifact',
    'Resources/panel.asar: unexpected packaged JavaScript or Node artifact',
  ]);
});
