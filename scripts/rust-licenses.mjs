// Capture declarations for the entire locked dependency graph, including
// build and platform-specific crates. The release review selects shipped code.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { toolchain } from '../rust/toolchain.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const manifests = new Map([
  ['portable', 'rust/Cargo.toml'],
  ['gpui', 'apps/blue-gpui/Cargo.toml'],
]);
const cratesIo = 'registry+https://github.com/rust-lang/crates.io-index';

export function inventory(packages, base) {
  const entries = new Map();
  for (const pkg of packages) {
    const license = pkg.license?.trim() ?? '';
    const terms = license.split(/[\s()/+]+/);
    if (!license || terms.some((term) => /^(?:NONE|NOASSERTION|UNKNOWN|UNLICENSED)$/i.test(term))) {
      const file = pkg.license_file ? ' Review ' + pkg.license_file + ' manually.' : '';
      throw new Error(`${pkg.name}@${pkg.version} has no identified license expression.${file}`);
    }
    const source =
      pkg.source === cratesIo
        ? 'crates.io'
        : (pkg.source ?? relative(base, pkg.manifest_path).split(sep).join('/'));
    const key = `${pkg.name}@${pkg.version} ${source}`;
    if (entries.has(key)) throw new Error('Duplicate package ' + key);
    entries.set(key, license);
  }
  if (!entries.size) throw new Error('Empty Cargo dependency inventory');
  return Object.fromEntries([...entries.keys()].sort().map((key) => [key, entries.get(key)]));
}

export function differences(expected, actual) {
  const changes = [];
  for (const key of new Set([...Object.keys(expected), ...Object.keys(actual)])) {
    if (expected[key] !== actual[key])
      changes.push(`${key}: ${expected[key] ?? '(new)'} -> ${actual[key] ?? '(removed)'}`);
  }
  return changes;
}

function metadata(name) {
  const manifest = manifests.get(name);
  const { env } = toolchain(name, { job: 'licenses' });
  return JSON.parse(
    execFileSync(
      'cargo',
      [
        'metadata',
        '--format-version',
        '1',
        '--locked',
        '--all-features',
        '--manifest-path',
        manifest,
      ],
      {
        cwd: root,
        env,
        encoding: 'utf8',
        maxBuffer: 32 * 1024 * 1024,
        stdio: ['ignore', 'pipe', 'inherit'],
      },
    ),
  );
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const print = args[0] === '--print';
  if (print) args.shift();
  if (args.length > 1 || (print && !args.length) || (args.length && !manifests.has(args[0])))
    throw new Error('Usage: node scripts/rust-licenses.mjs [--print] [portable|gpui]');
  for (const name of args.length ? args : manifests.keys()) {
    const { packages } = metadata(name);
    const actual = inventory(packages, root);
    if (print) {
      console.log(JSON.stringify(actual, null, 2));
      continue;
    }
    const path = 'rust/licenses/' + name + '.json';
    const changes = differences(JSON.parse(readFileSync(join(root, path), 'utf8')), actual);
    if (changes.length) {
      console.error(
        `${path} needs review:\n${changes.join('\n')}\nSee LICENSING.md before changing the inventory.`,
      );
      process.exitCode = 1;
    } else console.log(`${name}: ${packages.length} Cargo license declarations match.`);
  }
}
