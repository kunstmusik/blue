// Host-only entry point. Native checks never need a browser or wasm-bindgen.
import { execFileSync } from 'node:child_process';
import { delimiter, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { selection } from './selection.mjs';
import { prepareReference } from './reference-build.mjs';

const cwd = fileURLToPath(new URL('../', import.meta.url));
const args = process.argv.slice(2);
const setup = args.length === 1 && args[0] === '--setup';
const corpus = args[0] === '--corpus';
const options = selection(
  corpus ? ['--target', args.includes('--chromium') ? 'all' : 'node'] : setup ? [] : args,
);
const target = join(cwd, 'target');
const compiler = execFileSync('rustup', ['which', 'rustc'], { cwd, encoding: 'utf8' }).trim();
process.env.PATH = [dirname(compiler), join(target, 'tools', 'bin'), process.env.PATH].join(
  delimiter,
);
process.env.CARGO_TARGET_DIR = target;
const run = (cmd, ...parameters) => execFileSync(cmd, parameters, { cwd, stdio: 'inherit' });
const version = readFileSync(join(cwd, 'crates/blue-data-wasm/Cargo.toml'), 'utf8').match(
  /^wasm-bindgen = "=(.+)"$/m,
)[1];
if (setup) {
  run('rustup', 'target', 'add', 'wasm32-unknown-unknown');
  run(
    'cargo',
    'install',
    '--locked',
    'wasm-bindgen-cli',
    '--bin',
    'wasm-bindgen',
    '--version',
    version,
    '--root',
    'target/tools',
  );
  process.exit(0);
}
const since = performance.now();
if (corpus) {
  run('cargo', 'build', '--locked', '-p', 'blue-data', '--example', 'corpus');
} else if (options.targets.includes('native')) {
  const examples = options.full ? ['corpus'] : [];
  if (options.projects) examples.push('project_xml');
  if (options.resources) examples.push('resources');
  if (options.timing) examples.push('resolve');
  run(
    'cargo',
    'build',
    '--locked',
    '-p',
    'blue-data',
    ...examples.flatMap((n) => ['--example', n]),
  );
}
if (options.targets.some((n) => n !== 'native')) {
  const cli = execFileSync('wasm-bindgen', ['--version'], { encoding: 'utf8' }).trim();
  if (cli !== 'wasm-bindgen ' + version)
    throw new Error('Expected wasm-bindgen ' + version + ', got ' + cli);
  const profile = options.dev ? 'wasm-dev' : 'release';
  run(
    'cargo',
    'build',
    '--locked',
    '--profile',
    profile,
    '-p',
    'blue-data-wasm',
    '--target',
    'wasm32-unknown-unknown',
  );
  for (const host of options.targets.filter((h) => h !== 'native')) {
    const node = host === 'node';
    const dir = node ? (options.dev ? 'node-dev' : 'node') : 'web';
    run(
      'wasm-bindgen',
      '--target',
      node ? 'nodejs' : 'web',
      '--out-dir',
      'target/' + dir,
      'target/wasm32-unknown-unknown/' + profile + '/blue_data_wasm.wasm',
    );
  }
}
console.log('Rust builds and bindings', Math.round(performance.now() - since) + ' ms');
prepareReference(options.full);
if (!corpus) await import('./compare.mjs');
console.log('Total parity time', Math.round(performance.now() - since) + ' ms');
