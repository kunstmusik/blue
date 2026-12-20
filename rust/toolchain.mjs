// No workspace packages. Also used from a standalone source export.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { homedir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const workspace = { portable: 'rust', gpui: 'apps/blue-gpui' };
const binary = (dir, cmd) => join(dir, process.platform === 'win32' ? cmd + '.exe' : cmd);
const output = (cmd, args, env) => {
  const child = spawnSync(cmd, args, { cwd: root, encoding: 'utf8', env });
  return child.status === 0 ? child.stdout.trim() : '';
};

function definition(name) {
  if (!Object.hasOwn(workspace, name)) throw new Error('Choose portable or gpui');
  const cwd = join(root, workspace[name]);
  const config = readFileSync(join(cwd, 'rust-toolchain.toml'), 'utf8');
  const channel = config.match(/^channel = "(\d+\.\d+\.\d+)"$/m)?.[1];
  const fmt = config.match(/^# rustfmt (\d+\.\d+\.\d+)$/m)?.[1];
  if (!channel || !fmt) throw new Error('Check ' + join(cwd, 'rust-toolchain.toml'));
  return { cwd, channel, fmt };
}

// Prefer an installed exact rustup release. Accept an equivalent distribution
// (e.g. Homebrew) or rustup alias only after checking the actual binaries.
function* candidates(env, channel) {
  const installed = output('rustup', ['toolchain', 'list'], env)
    .split('\n')
    .map((line) => line.split(' ')[0])
    .filter(Boolean);
  const direct = installed.find((name) => name.startsWith(channel + '-'));
  function* rustup(name) {
    const path = output('rustup', ['which', '--toolchain', name, 'rustc'], env);
    if (path) yield [dirname(path), name];
  }
  if (direct) yield* rustup(direct);
  for (const dir of env.PATH.split(delimiter)) {
    const compiler = binary(dir, 'rustc');
    if (!dir || !existsSync(compiler)) continue;
    // A proxy would resolve relative to the caller and could install a new compiler.
    if (existsSync(binary(dir, 'rustup')) || /rustup(\.exe)?$/.test(realpathSync(compiler)))
      continue;
    yield [resolve(dir), null];
  }
  for (const name of installed) if (name !== direct) yield* rustup(name);
}

// Cargo discovers config relative to the command cwd, even with --manifest-path.
// Reject build redirection before a consumer can pick up yesterday's binary from
// the default target. Registry, networking, job and linker settings still work.
function checkCargoConfig(cwd, env) {
  const locations = new Set([env.CARGO_HOME || join(homedir(), '.cargo')]);
  for (let dir = cwd; ; dir = dirname(dir)) {
    locations.add(join(dir, '.cargo'));
    if (dirname(dir) === dir) break;
  }
  for (const dir of locations) {
    for (const file of ['config', 'config.toml']) {
      const path = join(dir, file);
      if (!existsSync(path)) continue;
      const lines = readFileSync(path, 'utf8').split(/\r?\n/);
      let section = '';
      for (const line of lines) {
        const text = line.split('#')[0].replace(/['"\s]/g, '');
        if (text.startsWith('[')) section = text.slice(1, -1);
        const key = section ? section + '.' + text : text;
        if (
          /^(include|build\.(target|rustc|rustc-wrapper|rustc-workspace-wrapper)|env\.(RUSTC|RUSTC_WRAPPER|RUSTC_WORKSPACE_WRAPPER|CARGO_BUILD_TARGET))=/.test(
            key,
          ) ||
          /^build=\{.*(target|rustc|rustc-wrapper|rustc-workspace-wrapper)=/.test(key)
        ) {
          throw new Error(
            'Remove compiler/target overrides or includes from ' +
              path +
              ' for a reproducible Blue build',
          );
        }
      }
    }
  }
}

export function toolchain(name, { verify = false, wasm = false, job = 'cargo' } = {}) {
  const { cwd, channel, fmt } = definition(name);
  const base = { ...process.env };
  // Node exposes a case-insensitive process.env on Windows. A spread copy
  // is case sensitive, and duplicate spellings cause ambiguous child PATHs.
  const searchPath = process.env.PATH ?? process.env.Path ?? '';
  for (const key of Object.keys(base)) if (key.toUpperCase() === 'PATH') delete base[key];
  base.PATH = searchPath;
  checkCargoConfig(cwd, base);
  for (const key of [
    'RUSTC',
    'RUSTC_WRAPPER',
    'RUSTC_WORKSPACE_WRAPPER',
    'CARGO_BUILD_RUSTC',
    'CARGO_BUILD_RUSTC_WRAPPER',
    'CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER',
    'CARGO_BUILD_TARGET',
    'RUSTFMT',
  ]) {
    if (process.env[key])
      throw new Error('Unset ' + key + ' to verify the locked ' + name + ' workspace');
  }
  const expected = { rustc: channel, cargo: channel };
  if (verify)
    Object.assign(expected, { rustfmt: fmt, 'cargo-clippy': '0.1.' + channel.split('.')[1] });
  const observed = [];
  const recovery =
    'rustup toolchain install ' + channel + ' --profile minimal --component rustfmt,clippy';
  for (const [bin, alias] of candidates(base, channel)) {
    const env = { ...base };
    const tools = [];
    for (const [cmd, version] of Object.entries(expected)) {
      const path = binary(bin, cmd);
      const actual = output(path, ['--version'], env);
      const token = actual.split(/\s+/)[1];
      if (token !== version && !(cmd === 'rustfmt' && token === version + '-stable')) {
        observed.push(path + ' expected ' + version + ', got ' + (actual || 'missing'));
        break;
      }
      tools.push(path + ' ' + version);
    }
    if (tools.length !== Object.keys(expected).length) continue;
    if (alias) env.RUSTUP_TOOLCHAIN = alias;
    env.PATH = [bin, join(cwd, 'target/tools/bin'), env.PATH].join(delimiter);
    env.CARGO_TARGET_DIR = join(cwd, 'target');
    const compiler = binary(bin, 'rustc');
    const host = output(compiler, ['-vV'], env).match(/^host: (.+)$/m)?.[1];
    if (!host) throw new Error('Cannot determine compiler host for ' + compiler);
    if (wasm) {
      const lib = output(
        compiler,
        ['--print', 'target-libdir', '--target', 'wasm32-unknown-unknown'],
        env,
      );
      if (
        !lib ||
        !existsSync(lib) ||
        !readdirSync(lib).some((file) => /^libstd-.*\.rlib$/.test(file))
      ) {
        observed.push(compiler + ' lacks wasm32-unknown-unknown');
        continue;
      }
    }
    const lock = createHash('sha256')
      .update(readFileSync(join(cwd, 'Cargo.lock')))
      .digest('hex');
    console.error(
      `[${name} ${job}] ${host}${wasm ? ' + wasm32-unknown-unknown' : ''} ${tools.join(', ')} Cargo.lock sha256=${lock}`,
    );
    return { cwd, env, channel, alias, compiler };
  }
  throw new Error(
    [
      name + ' needs Rust ' + channel,
      ...observed,
      'Run ' + recovery + (wasm ? ' --target wasm32-unknown-unknown' : ''),
    ].join('\n'),
  );
}

if (import.meta.main) {
  const [name, ...args] = process.argv.slice(2);
  if (args[0] === '--version') console.log(definition(name).channel);
  else {
    if (!args.length)
      throw new Error('Usage: node rust/toolchain.mjs portable|gpui <cargo arguments>');
    const { cwd, env } = toolchain(name, {
      verify: ['clippy', 'fmt'].includes(args[0]),
      wasm: args.includes('wasm32-unknown-unknown'),
      job: args.join(' '),
    });
    execFileSync('cargo', args, { cwd, env, stdio: 'inherit' });
  }
}
