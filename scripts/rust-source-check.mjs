// Verify the standalone Rust source tree on macOS with no checkout fallback.
import { spawnSync } from 'node:child_process';
import {
  accessSync,
  constants,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  renameSync,
  rmSync,
  statfsSync,
  writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { delimiter, dirname, isAbsolute, join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { checkBundleContents } from './check-desktop-dependencies.mjs';

const checkout = realpathSync(fileURLToPath(new URL('../', import.meta.url)));
const fixture = 'rust/fixtures/sine.blue';
// This Rust module shares Cargo's output directory name. Only its tracked
// test source belongs in a fresh export.
const blueX7Target = 'rust/crates/blue-data/src/project/blue_x7/target';
const marker = 'blue-rust-source-export-v1';
const exportInputs = [
  'AGENTS.md',
  'LICENSE',
  'LICENSING.md',
  'LICENSES/',
  'THIRD_PARTY_NOTICES.md',
  'apps/blue/',
  'examples/',
  'fixtures/java-blue-automation-parity/v1/',
  'native/blue-engine/LICENSE.txt',
  'native/blue-engine/tests/fixtures/project-performance-v1.tsv',
  'native/blue-engine/tests/fixtures/shared-playback-wire.tsv',
  'native/blue-engine/THIRD_PARTY_NOTICES.md',
  'native/blue-engine/scripts/artifact.mjs',
  'native/blue-engine/scripts/target.mjs',
  'native/blue-engine/scripts/verify-artifact.mjs',
  'rust/',
];
const excluded = new Set(['.git', '.cargo', 'node_modules', 'packages', 'skills']);
const gib = 1024 ** 3;
const systemPath = ['/usr/bin', '/bin', '/usr/sbin', '/sbin'];

function invoke(command, args, options) {
  const child = spawnSync(command, args, { encoding: 'utf8', ...options });
  if (child.error) throw child.error;
  return child;
}

function capture(command, args, options) {
  const child = invoke(command, args, options);
  if (child.status !== 0)
    throw new Error(child.stderr.trim() || command + ' failed (' + child.status + ')');
  return child.stdout;
}

function git(...args) {
  return capture('/usr/bin/git', args, {
    cwd: checkout,
    env: { PATH: systemPath.join(delimiter), GIT_CONFIG_NOSYSTEM: '1' },
    maxBuffer: 16 * 1024 * 1024,
  });
}

function inside(path, dir) {
  const suffix = relative(dir, path);
  return (
    suffix === '' || (suffix !== '..' && !suffix.startsWith('..' + sep) && !isAbsolute(suffix))
  );
}

function inspectTree(dir, freshSource) {
  const moduleDir = freshSource && join(freshSource, blueX7Target);
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (
      excluded.has(entry.name) ||
      (freshSource && entry.name === 'target' && (path !== moduleDir || !entry.isDirectory())) ||
      (dir === moduleDir && (entry.name !== 'tests.rs' || !entry.isFile()))
    )
      throw new Error('Unexpected path in source export: ' + path);
    if (entry.isDirectory()) inspectTree(path, freshSource);
    else if (!entry.isFile())
      throw new Error('Unexpected non-regular file in source export: ' + path);
  }
}

function requireFixture(source) {
  const path = join(source, fixture);
  if (!lstatSync(path, { throwIfNoEntry: false })?.isFile())
    throw new Error('Missing required source fixture: ' + fixture);
}

function exportSource(source) {
  const indexed = new Set();
  for (const entry of git('ls-files', '--cached', '--stage', '-z', '--', ...exportInputs)
    .split('\0')
    .filter(Boolean)) {
    const tab = entry.indexOf('\t');
    const [mode, , stage] = entry.slice(0, tab).split(' ');
    const path = entry.slice(tab + 1);
    if (!['100644', '100755'].includes(mode) || stage !== '0' || indexed.has(path))
      throw new Error('Expected one regular Git index entry for ' + path);
    if (
      path !== blueX7Target + '/tests.rs' &&
      path.split('/').some((part) => excluded.has(part) || part === 'target')
    )
      throw new Error('Forbidden Git index path in source export: ' + path);
    indexed.add(path);
    const from = join(checkout, path);
    if (!lstatSync(from, { throwIfNoEntry: false })?.isFile() || realpathSync(from) !== from)
      throw new Error('Missing or linked working file in source export: ' + path);
    const to = join(source, path);
    mkdirSync(dirname(to), { recursive: true });
    copyFileSync(from, to);
  }
  for (const required of [
    fixture,
    'rust/toolchain.mjs',
    'rust/bindings.mjs',
    'rust/rust-toolchain.toml',
    'apps/blue/rust-toolchain.toml',
  ]) {
    if (!indexed.has(required))
      throw new Error('Missing source export input from the Git index: ' + required);
  }
  inspectTree(source, source);
  console.log('Exported ' + indexed.size + ' tracked working files');
}

function guardAncestors(path) {
  for (let dir = path; ; dir = dirname(dir)) {
    for (const name of ['.git', 'node_modules', '.cargo/config', '.cargo/config.toml']) {
      if (lstatSync(join(dir, name), { throwIfNoEntry: false }))
        throw new Error('Unexpected ancestor input: ' + join(dir, name));
    }
    if (dirname(dir) === dir) return;
  }
}

function buildEnvironment(work, denied) {
  const external = (path) => {
    const real = realpathSync(path);
    if (denied.some((dir) => inside(real, dir)))
      throw new Error('Tool or cache inside the blocked checkout: ' + path);
    return real;
  };
  const cargo = external(process.env.CARGO_HOME || join(homedir(), '.cargo'));
  const rustup = external(process.env.RUSTUP_HOME || join(homedir(), '.rustup'));
  for (const config of ['config', 'config.toml']) {
    if (lstatSync(join(cargo, config), { throwIfNoEntry: false }))
      throw new Error('Use a provisioned CARGO_HOME without config: ' + join(cargo, config));
  }
  // Build tools may use HOME and TMPDIR. Only the Rust toolchain and download
  // caches come from the caller. Compiler, target, SDK and wrapper overrides
  // cannot reach the isolated subprocesses.
  const home = join(work, 'home');
  const temp = join(work, 'tmp');
  mkdirSync(home, { recursive: true });
  mkdirSync(temp, { recursive: true });
  const paths = (process.env.PATH ?? '')
    .split(delimiter)
    .filter((path) => isAbsolute(path) && existsSync(path))
    .map((path) => realpathSync(path))
    .filter((path) => !denied.some((dir) => inside(path, dir)));
  return {
    HOME: home,
    CFFIXED_USER_HOME: home,
    TMPDIR: temp,
    LC_ALL: 'C',
    CARGO_HOME: cargo,
    RUSTUP_HOME: rustup,
    CARGO_NET_OFFLINE: 'true',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: '/dev/null',
    PATH: [
      ...new Set([
        ...systemPath,
        join(work, 'inputs'),
        dirname(external(process.execPath)),
        ...paths,
      ]),
    ].join(delimiter),
  };
}

function isolate(source, env, denied) {
  const rules = denied.map((path) => '(subpath ' + JSON.stringify(path) + ')').join(' ');
  const profile =
    '(version 1)(allow default)(deny file-read* ' + rules + ')(deny file-write* ' + rules + ')';
  const options = { cwd: source, env };
  const sandbox = '/usr/bin/sandbox-exec';
  const run = (command, args, overrides) =>
    invoke(sandbox, ['-p', profile, command, ...args], { ...options, ...overrides });
  const verify = run(process.execPath, [
    '--input-type=module',
    '-e',
    "import { readFileSync } from 'node:fs'; for (const path of process.argv.slice(1)) { try { readFileSync(path); } catch (error) { if (['EACCES', 'EPERM'].includes(error.code)) continue; throw error; } throw new Error('Checkout is readable: ' + path); }",
    ...[checkout, ...denied].flatMap((path) => {
      const probe = ['AGENTS.md', 'HEAD'].map((name) => join(path, name)).find(existsSync);
      return probe ? [probe] : [];
    }),
  ]);
  if (verify.status !== 0)
    throw new Error('Cannot enforce macOS source isolation:\n' + verify.stderr.trim());
  return {
    command(command, args, extraEnv = {}) {
      console.log('\n> ' + [command, ...args].join(' '));
      const child = run(command, args, { env: { ...env, ...extraEnv }, stdio: 'inherit' });
      if (child.status !== 0)
        throw new Error(command + ' failed (' + (child.signal || child.status) + ')');
    },
    output(command, args) {
      const child = run(command, args);
      if (child.status !== 0) throw new Error(child.stderr.trim() || command + ' failed');
      return child.stdout;
    },
    expectFailure(command, args, diagnostic, extraEnv = {}) {
      const child = run(command, args, {
        env: { ...env, ...extraEnv },
        maxBuffer: 8 * 1024 * 1024,
      });
      const output = child.stdout + child.stderr;
      if (child.status !== 1 || !output.includes(diagnostic))
        throw new Error('Expected failure naming ' + diagnostic + ':\n' + output);
      console.log('Confirmed expected failure: ' + diagnostic);
    },
  };
}

function provision(work, env, denied) {
  const inputs = join(work, 'inputs');
  mkdirSync(inputs, { recursive: true });
  const engine = process.env.BLUE_ENGINE_PATH;
  if (!engine || !isAbsolute(engine) || !lstatSync(engine, { throwIfNoEntry: false })?.isFile())
    throw new Error('Set BLUE_ENGINE_PATH to an absolute, verified blue-engine executable');
  if (engine !== join(dirname(engine), 'blue-engine'))
    throw new Error('BLUE_ENGINE_PATH must name the verified artifact blue-engine');
  accessSync(engine, constants.X_OK);
  copyFileSync(engine, join(inputs, 'blue-engine'));
  copyFileSync(join(dirname(engine), 'artifact.json'), join(inputs, 'artifact.json'));

  const cli =
    process.env.WASM_BINDGEN ??
    env.PATH.split(delimiter)
      .map((path) => join(path, 'wasm-bindgen'))
      .find((path) => existsSync(path));
  if (!cli || !isAbsolute(cli))
    throw new Error('Provide a pinned wasm-bindgen on PATH or as absolute WASM_BINDGEN');
  if (denied.some((dir) => inside(realpathSync(cli), dir)))
    throw new Error('wasm-bindgen must be provisioned outside the checkout: ' + cli);
  accessSync(cli, constants.X_OK);
  copyFileSync(cli, join(inputs, 'wasm-bindgen'));
}

// A separate cold rehearsal. The usual binding, reference and bundle checks
// retain their existing tool selection and do not depend on the trial.
function verifyLauncher(source, isolated) {
  const input = 'rust/blue-dev.rs';
  if (!existsSync(join(source, input)))
    throw new Error('Missing source export input from the Git index: ' + input);
  const pin = isolated
    .output(process.execPath, ['rust/toolchain.mjs', 'portable', '--version'])
    .trim();
  const compiler = ['rustup', 'run', pin, 'rustc', '--edition=2024', '-Dwarnings', input];
  const launcher = join(source, 'rust/target/blue-dev');
  isolated.command('/usr/bin/env', [...compiler, '--out-dir', 'rust/target']);
  isolated.command('/usr/bin/env', [...compiler, '--test', '-o', launcher + '-test']);
  isolated.command(launcher + '-test', []);
  isolated.command(launcher, ['--help']);
  for (const key of [
    'RUSTC',
    'CARGO_BUILD_RUSTDOC',
    'CARGO_BUILD_BUILD_DIR',
    'CARGO_BUILD_TARGET_DIR',
    'CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER',
    'Cargo_Target_X86_64_Apple_Darwin_Runner',
  ]) {
    isolated.expectFailure(launcher, ['gpui', 'check'], 'Unset ' + key, { [key]: 'wrong' });
  }
  for (const [project, name] of [
    ['portable', 'every_suite_is_listed'],
    ['gpui', 'reject_ambiguous_grants_and_compile_options_before_loading'],
  ]) {
    isolated.command(launcher, [project, 'check']);
    const output = isolated.output(launcher, [project, 'test', name]);
    const result = output.split(/\r?\n/).find((line) => line.endsWith(name + ' ... ok'));
    if (!result)
      throw new Error('Expected a passing ' + project + ' test: ' + name + '\n' + output);
    console.log(result);
  }
}

function verifyPortable(source, isolated) {
  const cargo = (...args) =>
    isolated.command(process.execPath, ['rust/toolchain.mjs', 'portable', ...args]);
  cargo('build', '--locked', '-p', 'blue-data', '-p', 'blue-host');

  const sine = join(source, fixture);
  renameSync(sine, sine + '.held');
  try {
    isolated.expectFailure(
      process.execPath,
      ['rust/toolchain.mjs', 'portable', 'check', '--locked', '-p', 'blue-data', '--test', 'all'],
      'fixtures/sine.blue',
    );
  } finally {
    renameSync(sine + '.held', sine);
  }
  cargo('test', '--locked', '--workspace');
  isolated.command(process.execPath, ['rust/bindings.mjs']);
  for (const bindings of ['node/blue_data_wasm.js', 'web/blue_data_wasm.js'])
    accessSync(join(source, 'rust', 'target', bindings), constants.R_OK);
  isolated.command(process.execPath, [
    '-e',
    "const b = require('./rust/target/node/blue_data_wasm.js'); if (!Object.keys(b).length) throw new Error('Empty Blue WASM API');",
  ]);
}

function verifyEngine(work, isolated) {
  const engine = join(work, 'inputs', 'blue-engine');
  const report = isolated
    .output(process.execPath, [
      '--input-type=module',
      '-e',
      "import { verifyArtifact } from './native/blue-engine/scripts/verify-artifact.mjs'; const { manifest } = await verifyArtifact({ artifactDir: process.argv[1], ci: false }); console.log(manifest.sourceRevision, manifest.sha256);",
      dirname(engine),
    ])
    .trim();
  console.log('Verified engine revision and SHA-256: ' + report);
  return engine;
}

function verifyDesktop(work, source, engine, isolated) {
  isolated.command(process.execPath, ['rust/dev.mjs', 'ui-verify']);
  const script = 'apps/blue/macos.sh';
  const absent = join(work, 'inputs', 'missing-engine');
  isolated.expectFailure('/bin/sh', [script], 'Missing executable ' + absent, {
    BLUE_ENGINE_PATH: absent,
  });
  isolated.command('/bin/sh', [script], { BLUE_ENGINE_PATH: engine });

  const app = join(source, 'apps/blue/target/Blue.app/Contents');
  const boundaryProblems = checkBundleContents(app);
  if (boundaryProblems.length) throw new Error(boundaryProblems.join('\n'));
  const target = join(source, 'apps/blue/target/debug');
  const plist = join(app, 'Info.plist');
  const plistValues = {
    CFBundleIdentifier: 'com.kunstmusik.blue',
    CFBundleExecutable: 'Blue',
    CFBundleIconFile: 'blue.icns',
    CFBundleName: 'Blue',
  };
  for (const [key, expected] of Object.entries(plistValues)) {
    const value = isolated.output('/usr/bin/plutil', ['-extract', key, 'raw', '-o', '-', plist]);
    if (value.trim() !== expected) throw new Error('Unexpected Info.plist value for ' + key);
  }
  for (const [actual, original, executable] of [
    [join(app, 'MacOS/Blue'), join(target, 'Blue'), true],
    [join(app, 'MacOS/blue-engine'), engine, true],
    [join(target, 'blue-engine'), engine, true],
    [join(app, 'Resources/blue.icns'), join(source, 'apps/blue/assets/blue.icns'), false],
  ]) {
    accessSync(actual, executable ? constants.X_OK : constants.R_OK);
    const staged = readFileSync(actual);
    const input = readFileSync(original);
    if (!staged.length || !staged.equals(input))
      throw new Error('Missing or changed bundle input: ' + actual);
  }
  const notices = join(app, 'Resources/licenses');
  const check = ['apps/blue/notices.sh', 'check', notices];
  isolated.command('/bin/sh', check);
  const notice = join(notices, 'GPL-3.0.txt');
  const original = readFileSync(notice);
  try {
    writeFileSync(notice, 'damaged notice fixture\n');
    isolated.expectFailure('/bin/sh', check, 'Missing or changed notice: ' + notice);
  } finally {
    writeFileSync(notice, original);
  }
  isolated.command('/bin/sh', check);
}

function parse(args) {
  const config = { keep: false, tempDir: tmpdir() };
  for (let index = 0; index < args.length; index++) {
    switch (args[index]) {
      case '--launcher':
        config.launcher = true;
        break;
      case '--keep':
        config.keep = true;
        break;
      case '--temp-dir':
        config.tempDir = args[++index];
        if (!config.tempDir) throw new Error('--temp-dir requires a directory');
        break;
      case '--desktop':
        config.desktop = args[++index];
        if (!config.desktop) throw new Error('--desktop requires a retained export directory');
        break;
      default:
        throw new Error(
          'Usage: node scripts/rust-source-check.mjs [--launcher] [--keep] [--temp-dir DIR] | --desktop DIR',
        );
    }
  }
  if (config.launcher && config.desktop) throw new Error('Use --launcher with a fresh export');
  return config;
}

function main() {
  if (process.platform !== 'darwin') throw new Error('The isolated source check requires macOS');
  const { keep, tempDir, desktop, launcher } = parse(process.argv.slice(2));
  const gitDir = realpathSync(git('rev-parse', '--absolute-git-dir').trim());
  const common = realpathSync(
    git('rev-parse', '--path-format=absolute', '--git-common-dir').trim(),
  );
  const denied = [...new Set([checkout, gitDir, common, dirname(common)])];
  const parent = realpathSync(desktop ?? tempDir);
  if (denied.some((dir) => inside(parent, dir)))
    throw new Error('Select a temp directory outside the checkout: ' + parent);
  guardAncestors(parent);
  const { bavail, bsize } = statfsSync(parent);
  const available = (bavail * bsize) / gib;
  const minimum = desktop ? 2 : 12;
  if (available < minimum)
    throw new Error(available.toFixed(1) + ' GiB free at ' + parent + ', need ' + minimum + ' GiB');
  const work = desktop ? parent : mkdtempSync(join(parent, 'blue-rust-source-'));
  console.log('Isolated export: ' + work);
  const source = join(work, 'source');
  try {
    if (!desktop) {
      exportSource(source);
      if (!launcher) writeFileSync(join(work, marker), marker);
    } else if (readFileSync(join(work, marker), 'utf8') !== marker) {
      throw new Error('Expected a retained Blue Rust source export: ' + work);
    }
    inspectTree(work, desktop ? undefined : source);
    requireFixture(source);
    const env = buildEnvironment(work, denied);
    const isolated = isolate(source, env, denied);
    if (launcher) {
      verifyLauncher(source, isolated);
      inspectTree(work);
      console.log('Isolated native launcher checks passed');
      return;
    }
    if (!desktop) provision(work, env, denied);
    const engine = verifyEngine(work, isolated);
    if (!desktop) verifyPortable(source, isolated);
    verifyDesktop(work, source, engine, isolated);
    inspectTree(work);
    console.log(
      desktop
        ? 'Desktop-only rerun passed on the retained export'
        : 'Isolated Rust source build and bundle checks passed',
    );
  } finally {
    if (!desktop && !keep) rmSync(work, { recursive: true, force: true });
  }
}

try {
  main();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
