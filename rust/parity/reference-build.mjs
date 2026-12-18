// A build is immutable while in use. A new input digest gets its own directory.
// The editor and the normal TypeScript build remain free to replace dist/.
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const pkg = join(root, 'packages', 'blue-data');
const require = createRequire(join(pkg, 'package.json'));
const cache = join(root, 'rust', 'target', 'reference');

function files(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => join(e.parentPath, e.name))
    .sort();
}

export function digest(inputs, version) {
  const hash = createHash('sha256').update(JSON.stringify(version));
  for (const path of inputs) {
    const content = readFileSync(path);
    hash.update(JSON.stringify([path, content.length])).update(content);
  }
  return hash.digest('hex');
}

function inputs() {
  return digest(
    [
      ...files(join(pkg, 'src')),
      ...files(join(pkg, 'resources')),
      ...['package.json', 'tsconfig.cjs.json', 'tsconfig.esm.json'].map((p) => join(pkg, p)),
      ...['pnpm-lock.yaml', 'pnpm-workspace.yaml', 'package.json', 'tsconfig.base.json'].map((p) =>
        join(root, p),
      ),
      fileURLToPath(import.meta.url),
      require.resolve('typescript/package.json'),
      require.resolve('quickjs-emscripten'),
      require.resolve('@rgrove/parse-xml'),
    ],
    [process.version, process.platform, process.arch],
  );
}

function outputDigest(dir) {
  const hash = createHash('sha256');
  for (const file of files(join(dir, 'js'))) {
    const content = readFileSync(file);
    hash.update(JSON.stringify([file.slice(dir.length), content.length])).update(content);
  }
  return hash.digest('hex');
}

function valid(path, dependencies) {
  try {
    return (
      existsSync(join(path, 'js', 'index.js')) &&
      realpathSync(join(path, 'node_modules')) === realpathSync(dependencies) &&
      readFileSync(join(path, 'package.json'), 'utf8') === '{"type":"commonjs"}' &&
      readFileSync(join(path, 'complete'), 'utf8') === outputDigest(path)
    );
  } catch {
    return false;
  }
}

// Each builder owns only its temporary directory. If another process publishes
// first, use that result after checking its manifest.
export function cachedBuild(parent, key, dependencies, compile) {
  mkdirSync(parent, { recursive: true });
  const dest = join(parent, key);
  if (valid(dest, dependencies)) return dest;
  const temp = mkdtempSync(join(parent, '.tmp-'));
  try {
    const output = join(temp, 'js');
    mkdirSync(output);
    writeFileSync(join(temp, 'package.json'), '{"type":"commonjs"}');
    symlinkSync(
      dependencies,
      join(temp, 'node_modules'),
      process.platform === 'win32' ? 'junction' : 'dir',
    );
    compile(output);
    if (!existsSync(join(output, 'index.js'))) throw new Error('Missing reference index');
    writeFileSync(join(temp, 'complete'), outputDigest(temp));
    if (existsSync(dest) && !valid(dest, dependencies)) {
      // Preserve a damaged entry until its replacement has compiled successfully.
      try {
        renameSync(dest, temp + '-damaged');
      } catch (e) {
        if (e.code !== 'ENOENT') throw e;
      }
    }
    try {
      renameSync(temp, dest);
    } catch (e) {
      if (!valid(dest, dependencies)) throw e;
    }
    return dest;
  } finally {
    rmSync(temp, { recursive: true, force: true });
    rmSync(temp + '-damaged', { recursive: true, force: true });
  }
}

let active;
export function prepareReference(esm = false) {
  const start = performance.now();
  const key = inputs();
  const build = (mode) =>
    cachedBuild(cache, mode + '-' + key, join(pkg, 'node_modules'), (out) => {
      console.log('Building TypeScript reference', mode);
      execFileSync(
        process.execPath,
        [
          require.resolve('typescript/bin/tsc'),
          '-p',
          'tsconfig.' + mode + '.json',
          '--outDir',
          out,
        ],
        { cwd: pkg, stdio: 'inherit' },
      );
      if (inputs() !== key)
        throw new Error('Reference inputs changed during compilation. Retry the check.');
    });
  active = join(build('cjs'), 'js');
  if (esm) build('esm');
  console.log('TypeScript build and validation', Math.round(performance.now() - start) + ' ms');
  return active;
}
export function referenceRequire(file) {
  return require(resolve(active ?? prepareReference(), file));
}
