// Host-only entry point. Native checks never need a browser or wasm-bindgen.
import { execFileSync } from 'node:child_process';
import { bindings } from '../bindings.mjs';
import { toolchain } from '../toolchain.mjs';
import { selection } from './selection.mjs';
import { prepareReference } from './reference-build.mjs';

const args = process.argv.slice(2);
const corpus = args[0] === '--corpus';
const options = selection(
  corpus ? ['--target', args.includes('--chromium') ? 'all' : 'node'] : args,
);
const hosts = options.targets.filter((t) => t !== 'native');
const selected = toolchain('portable', { wasm: hosts.length > 0, job: 'parity' });
const { cwd, env } = selected;
const run = (cmd, ...parameters) => execFileSync(cmd, parameters, { cwd, env, stdio: 'inherit' });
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
if (hosts.length) bindings(selected, hosts, options.dev);
console.log('Rust builds and bindings', Math.round(performance.now() - since) + ' ms');
prepareReference(options.full);
if (!corpus) await import('./compare.mjs');
console.log('Total parity time', Math.round(performance.now() - since) + ' ms');
