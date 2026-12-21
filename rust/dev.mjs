// Run from any working directory. Keep UI and engine builds independent.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, watch, readdirSync, statSync } from 'node:fs';
import { toolchain } from './toolchain.mjs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const cwd = fileURLToPath(new URL('../', import.meta.url));
const [task, ...args] = process.argv.slice(2);
const node = process.execPath;
const portable = !task.startsWith('ui');
const { env } = toolchain(portable ? 'portable' : 'gpui', {
  verify: task === 'verify' || task === 'ui-verify',
  wasm: task === 'verify' || task === 'wasm',
  job: task,
});
const run = (cmd, ...argv) => {
  const r = spawnSync(cmd, argv, { cwd, env, stdio: 'inherit' });
  if (r.error) throw r.error;
  if (r.status !== 0) process.exit(r.status ?? 1);
};
const cargo = (cmd, ...argv) =>
  run('cargo', cmd, '--manifest-path', 'rust/Cargo.toml', '--locked', ...argv);
const parity = (...opts) => run(node, 'rust/parity/build.mjs', ...opts);
const tests = (folder) =>
  run(
    node,
    '--test',
    ...readdirSync(join(cwd, folder))
      .filter((s) => s.endsWith('.test.mjs'))
      .sort()
      .map((s) => join(folder, s)),
  );
const check = [
  'check',
  '--locked',
  '--manifest-path',
  'rust/Cargo.toml',
  '-p',
  'blue-data',
  ...args,
];

switch (task) {
  case 'check':
    run('cargo', ...check);
    break;
  case 'test':
    cargo('test', '-p', 'blue-data', ...args);
    break;
  case 'parity':
    parity(
      ...(args.some((a) => a === '--target' || a.startsWith('--target='))
        ? []
        : ['--target', 'native']),
      ...args,
    );
    break;
  case 'corpus':
    // Build the matching bindings and native reader before accessing the corpus.
    parity('--corpus', ...args.filter((arg) => arg === '--chromium'));
    run(node, 'rust/parity/corpus.mjs', ...args);
    break;
  case 'wasm':
    parity('--target', 'node', '--dev', ...args);
    break;
  case 'libraries':
    if (args.length) throw new Error('Library verification does not accept filters');
    run(node, 'rust/libraries/build.mjs');
    tests('rust/libraries');
    env.BLUE_LIBRARY_NODE = node;
    env.BLUE_LIBRARY_HELPER = join(cwd, 'rust/target/libraries/blue-libraries.cjs');
    cargo(
      'test',
      '-p',
      'blue-host',
      '--no-default-features',
      '--test',
      'libraries',
      '--',
      '--include-ignored',
    );
    break;
  case 'ui':
    if (
      !env.BLUE_LIBRARY_HELPER &&
      existsSync(join(cwd, 'packages/blue-cli/node_modules/esbuild'))
    ) {
      run(node, 'rust/libraries/build.mjs');
      env.BLUE_LIBRARY_HELPER = join(cwd, 'rust/target/libraries/blue-libraries.cjs');
    }
    env.BLUE_LIBRARY_NODE ??= node;
    run('cargo', 'run', '--locked', '--manifest-path', 'apps/blue-gpui/Cargo.toml', '--', ...args);
    break;
  case 'ui-test':
    run('cargo', 'test', '--locked', '--manifest-path', 'apps/blue-gpui/Cargo.toml', ...args);
    break;
  case 'ui-verify': {
    if (args.length) throw new Error('Desktop verification does not accept filters');
    const manifest = ['--manifest-path', 'apps/blue-gpui/Cargo.toml'];
    run('cargo', 'fmt', ...manifest, '--all', '--check');
    run('cargo', 'test', ...manifest, '--locked');
    for (const features of [[], ['--features', 'zoom-probe']]) {
      run(
        'cargo',
        'clippy',
        ...manifest,
        '--locked',
        '--all-targets',
        ...features,
        '--',
        '-D',
        'warnings',
      );
      run('cargo', 'build', ...manifest, '--locked', ...features);
    }
    break;
  }
  case 'host':
    cargo('run', '-p', 'blue-host', '--', ...args);
    break;
  case 'verify': {
    if (args.length) throw new Error('Full verification does not accept filters');
    run('cargo', 'fmt', '--manifest-path', 'rust/Cargo.toml', '--all', '--check');
    cargo(
      'clippy',
      '--workspace',
      '--all-targets',
      '--features',
      'blue-host/code-repository,blue-host/local-control',
      '--',
      '-D',
      'warnings',
    );
    cargo(
      'clippy',
      '-p',
      'blue-data-wasm',
      '--target',
      'wasm32-unknown-unknown',
      '--',
      '-D',
      'warnings',
    );
    cargo('test', '--workspace', '--features', 'blue-host/code-repository,blue-host/local-control');
    tests('rust/parity');
    parity();
    run(node, 'rust/parity/corpus.mjs', '--chromium');
    run(node, 'rust/parity/generation.mjs');
    // The optional consumer tests use the exact release bindings just built.
    env.BLUE_WASM_REQUIRED = '1';
    tests('rust/js');
    run(
      node,
      'node_modules/typescript/bin/tsc',
      '--strict',
      '--noEmit',
      '--target',
      'es2022',
      '--module',
      'nodenext',
      '--skipLibCheck',
      'rust/js/types.test.ts',
    );
    cargo('build', '-p', 'blue-host');
    cargo('build', '-p', 'blue-data', '--example', 'java_replay');
    run(node, 'rust/parity/host.mjs');
    break;
  }
  case 'watch': {
    let timer,
      child,
      pending = false,
      closed = false;
    const start = () => {
      if (closed) return;
      if (child) {
        pending = true;
        return;
      }
      console.log('Checking Rust data…');
      child = spawn('cargo', check, { cwd, env, stdio: 'inherit' });
      child.on('error', (e) => console.error(e.message));
      child.on('close', () => {
        child = null;
        if (pending) {
          pending = false;
          start();
        }
      });
    };
    const changed = () => {
      if (closed) return;
      clearTimeout(timer);
      timer = setTimeout(start, 120);
    };
    const crates = join(cwd, 'rust', 'crates');
    const manifests = ['Cargo.toml', 'Cargo.lock'];
    const listeners = [];
    let poll;
    // Some macOS sandboxes deny native file notifications. Only scan the
    // source trees in that case, keeping Cargo outputs out of the watch set.
    const snapshot = () => {
      const sources = manifests.map((name) => join(cwd, 'rust', name));
      const entries = readdirSync(crates, { recursive: true, withFileTypes: true });
      for (const e of entries) if (e.isFile()) sources.push(join(e.parentPath, e.name));
      return JSON.stringify(
        sources.sort().map((path) => [path, statSync(path, { throwIfNoEntry: false })?.mtimeMs]),
      );
    };
    const fallback = (error) => {
      if (closed || poll) return;
      for (const w of listeners) w.close();
      console.warn(
        'Native file notifications unavailable (' + error.code + '). Polling Rust inputs.',
      );
      let previous = snapshot();
      poll = setInterval(() => {
        const current = snapshot();
        if (previous !== current) changed();
        previous = current;
      }, 500);
    };
    try {
      listeners.push(watch(crates, { recursive: true }, changed).on('error', fallback));
      // Watch the containing directory to survive atomic manifest replacements.
      listeners.push(
        watch(join(cwd, 'rust'), (_event, name) => {
          if (!name || manifests.includes(name)) changed();
        }).on('error', fallback),
      );
    } catch (error) {
      fallback(error);
    }
    const close = () => {
      closed = true;
      clearInterval(poll);
      clearTimeout(timer);
      for (const w of listeners) w.close();
      child?.kill();
    };
    process.once('SIGINT', close);
    process.once('SIGTERM', close);
    start();
    break;
  }
  default:
    throw new Error('Unknown Rust task ' + task);
}
