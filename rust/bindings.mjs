// Standalone Rust bindings. The live TypeScript reference belongs in parity/.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { toolchain } from './toolchain.mjs';

const version = readFileSync(
  new URL('./crates/blue-data-wasm/Cargo.toml', import.meta.url),
  'utf8',
).match(/^wasm-bindgen = "=(.+)"$/m)[1];
const target = 'wasm32-unknown-unknown';
export function validateCli(actual) {
  if (actual !== 'wasm-bindgen ' + version)
    throw new Error(
      'Expected wasm-bindgen ' +
        version +
        ', got ' +
        actual +
        '. Run node rust/bindings.mjs --setup',
    );
}

export function bindings({ cwd, env }, targets, dev = false) {
  const run = (cmd, ...args) => execFileSync(cmd, args, { cwd, env, stdio: 'inherit' });
  let cli;
  try {
    cli = execFileSync('wasm-bindgen', ['--version'], { cwd, env, encoding: 'utf8' }).trim();
  } catch (error) {
    throw new Error('Install wasm-bindgen with node rust/bindings.mjs --setup', { cause: error });
  }
  validateCli(cli);
  const profile = dev ? 'wasm-dev' : 'release';
  console.error(cli + ' / ' + profile + ' / ' + targets.join(', '));
  run(
    'cargo',
    'build',
    '--locked',
    '--profile',
    profile,
    '-p',
    'blue-data-wasm',
    '--target',
    target,
  );
  for (const host of targets) {
    const node = host === 'node';
    const dir = node ? (dev ? 'node-dev' : 'node') : 'web';
    run(
      'wasm-bindgen',
      '--target',
      node ? 'nodejs' : 'web',
      '--out-dir',
      join('target', dir),
      join('target', target, profile, 'blue_data_wasm.wasm'),
    );
  }
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (!args.length)
    bindings(toolchain('portable', { wasm: true, job: 'release bindings' }), ['node', 'web']);
  else if (args.length === 1 && args[0] === '--setup') {
    const { cwd, env, alias, channel } = toolchain('portable', { job: 'setup' });
    execFileSync('rustup', ['target', 'add', '--toolchain', alias ?? channel, target], {
      cwd,
      env,
      stdio: 'inherit',
    });
    execFileSync(
      'cargo',
      [
        'install',
        '--locked',
        'wasm-bindgen-cli',
        '--bin',
        'wasm-bindgen',
        '--version',
        version,
        '--root',
        'target/tools',
      ],
      { cwd, env, stdio: 'inherit' },
    );
  } else throw new Error('Usage: node rust/bindings.mjs [--setup]');
}
