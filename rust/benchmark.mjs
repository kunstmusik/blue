// Diagnostics only. A synthetic edit is applied exclusively to a throwaway copy.
import { spawnSync, execFileSync } from 'node:child_process';
import {
  cpSync,
  symlinkSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { arch, cpus, platform, release, tmpdir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { toolchain } from './toolchain.mjs';
import { parseArgs } from 'node:util';

const root = fileURLToPath(new URL('../', import.meta.url));
const { values } = parseArgs({
  options: {
    scenario: { type: 'string', default: 'check,test,parity,wasm' },
    mode: { type: 'string', default: 'edit' },
    rounds: { type: 'string', default: '20' },
    warmups: { type: 'string', default: '3' },
    out: { type: 'string' },
  },
});
const flags = {
  check: ['check'],
  test: ['test', '--test', 'all', 'project4::'],
  parity: ['parity', '--category', 'midi'],
  wasm: ['wasm', '--category', 'midi'],
  native: ['parity'],
  node: ['wasm'],
  verify: ['verify'],
};
const selected = values.scenario.split(',');
const rounds = Number(values.rounds),
  warmups = Number(values.warmups);
if (
  !selected.every((n) => Object.hasOwn(flags, n)) ||
  !['clean', 'unchanged', 'edit'].includes(values.mode) ||
  !Number.isSafeInteger(rounds) ||
  rounds < 1 ||
  !Number.isSafeInteger(warmups) ||
  warmups < 0
)
  throw new Error(
    'Use --scenario ' +
      Object.keys(flags).join(',') +
      ' --mode edit|unchanged|clean --rounds N --warmups N',
  );
const out = resolve(values.out ?? join(root, 'rust', 'target', 'benchmarks', Date.now() + '.json'));
mkdirSync(dirname(out), { recursive: true });
if (existsSync(out)) throw new Error('Choose a new --out file to keep previous observations');
const command = (program, ...args) =>
  execFileSync(program, args, { cwd: root, encoding: 'utf8' }).trim();
const { compiler } = toolchain('portable', { job: 'benchmark' });
const report = {
  mode: values.mode,
  rounds,
  warmups,
  runtime: {
    platform: platform(),
    release: release(),
    arch: arch(),
    cpu: cpus()[0]?.model,
    node: process.version,
    rust: command(compiler, '--version'),
    wasmDevOptLevel: process.env.CARGO_PROFILE_WASM_DEV_OPT_LEVEL ?? '0',
    revision: command('git', 'rev-parse', 'HEAD'),
    timestamp: new Date().toISOString(),
  },
  samples: [],
  summary: {},
};
function copy() {
  const dir = mkdtempSync(join(tmpdir(), 'blue-development-'));
  try {
    for (const name of [
      'rust/crates',
      'rust/parity',
      'rust/js',
      'rust/Cargo.toml',
      'rust/Cargo.lock',
      'rust/dev.mjs',
      'rust/fixtures',
      'rust/toolchain.mjs',
      'rust/rust-toolchain.toml',
      'rust/bindings.mjs',
      'package.json',
      'pnpm-lock.yaml',
      'pnpm-workspace.yaml',
      'tsconfig.base.json',
    ]) {
      if (existsSync(join(root, name)))
        cpSync(join(root, name), join(dir, name), { recursive: true });
    }
    return dir;
  } catch (error) {
    rmSync(dir, { recursive: true, force: true });
    throw error;
  }
}
function bytes(dir) {
  if (!existsSync(dir)) return 0;
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .reduce((n, f) => n + statSync(join(f.parentPath, f.name)).size, 0);
}
function sample(scenario, i, cwd) {
  if (values.mode === 'edit') {
    const path = join(cwd, 'rust', 'crates', 'blue-data', 'src', 'project', 'midi.rs');
    const before = readFileSync(
      join(root, 'rust', 'crates', 'blue-data', 'src', 'project', 'midi.rs'),
      'utf8',
    );
    const after = before.replace('if value <= 0.0 {', 'if value == 0.0 || value < 0.0 {');
    if (before === after)
      throw new Error('Update the benchmark edit to match the MIDI validation code');
    writeFileSync(path, i % 2 ? after : before);
  }
  const start = performance.now();
  const child = spawnSync(process.execPath, ['rust/dev.mjs', ...flags[scenario]], {
    cwd,
    encoding: 'utf8',
    maxBuffer: 4 * 1024 * 1024,
    env: {
      ...process.env,
      PATH: join(root, 'rust', 'target', 'tools', 'bin') + delimiter + process.env.PATH,
    },
  });
  const ms = performance.now() - start;
  const log = (child.stdout ?? '') + '\n' + (child.stderr ?? '');
  report.samples.push({
    scenario,
    i,
    warmup: i < 0,
    ms,
    status: child.status,
    stages: log.split('\n').filter((line) => line.endsWith(' ms') || line.includes('Finished `')),
    ...(child.status !== 0 && { error: child.error?.message ?? log.slice(-2000) }),
  });
  writeFileSync(out, JSON.stringify(report, null, 2) + '\n');
  if (child.status !== 0) throw new Error('Benchmark failed, see ' + out + '\n' + log.slice(-1000));
  return ms;
}

function projectCopy() {
  const dir = copy();
  try {
    for (const name of ['packages', 'node_modules', 'examples', 'fixtures']) {
      if (existsSync(join(root, name)))
        symlinkSync(
          join(root, name),
          join(dir, name),
          process.platform === 'win32' ? 'junction' : 'dir',
        );
    }
    return dir;
  } catch (error) {
    rmSync(dir, { recursive: true, force: true });
    throw error;
  }
}
for (const scenario of selected) {
  const working = values.mode === 'edit' ? projectCopy() : root;
  const measured = [];
  let diskBytes;
  try {
    for (let i = -warmups; i < rounds; i++) {
      const cwd = values.mode === 'clean' ? projectCopy() : working;
      try {
        const ms = sample(scenario, i, cwd);
        if (i >= 0) measured.push(ms);
        if (i === rounds - 1) diskBytes = bytes(join(cwd, 'rust', 'target'));
      } finally {
        if (values.mode === 'clean') rmSync(cwd, { recursive: true, force: true });
      }
    }
  } finally {
    if (working !== root) rmSync(working, { recursive: true, force: true });
  }
  measured.sort((a, b) => a - b);
  const median = (measured[Math.floor((rounds - 1) / 2)] + measured[Math.floor(rounds / 2)]) / 2;
  report.summary[scenario] = {
    medianMs: median,
    p95Ms: rounds >= 20 ? measured[Math.ceil(rounds * 0.95) - 1] : null,
    diskBytes,
  };
  console.log(scenario, report.summary[scenario]);
  writeFileSync(out, JSON.stringify(report, null, 2) + '\n');
}
console.log('Raw samples', out);
