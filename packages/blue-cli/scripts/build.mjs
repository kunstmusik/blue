import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';
import { runJavaMaven } from '../../blue-java/scripts/maven.mjs';

const rootDir = path.resolve(fileURLToPath(new URL('..', import.meta.url)));
const outFile = path.join(rootDir, 'dist', 'blue-cli.cjs');

fs.rmSync(path.join(rootDir, 'dist'), { recursive: true, force: true });
fs.mkdirSync(path.dirname(outFile), { recursive: true });

await build({
  entryPoints: [path.join(rootDir, 'src', 'cli.ts')],
  bundle: true,
  // Track placement metadata is keyed by registered SoundObject class names.
  keepNames: true,
  platform: 'node',
  target: ['node22'],
  format: 'cjs',
  outfile: outFile,
  nodePaths: [
    path.resolve(rootDir, 'node_modules'),
    path.resolve(rootDir, '../blue-data/node_modules'),
    path.resolve(rootDir, '../../node_modules'),
  ],
  // quickjs-emscripten must be externalized from the bundle and listed in
  // package.json dependencies so standalone CLI installations can resolve it at runtime.
  external: ['quickjs-emscripten', 'zeromq'],
  banner: {
    js: '#!/usr/bin/env node',
  },
  sourcemap: true,
  tsconfig: path.join(rootDir, 'tsconfig.json'),
});

fs.chmodSync(outFile, 0o755);

const javaRoot = path.resolve(rootDir, '../blue-java');
runJavaMaven(['-q', '-DskipTests=false', '-Dmaven.test.skip=false', 'verify']);
fs.cpSync(path.join(javaRoot, 'target/distribution'), path.join(rootDir, 'dist/java'), {
  recursive: true,
});

const attributionRoot = path.join(rootDir, 'dist/attribution');
fs.mkdirSync(attributionRoot, { recursive: true });
const blueDataNotices = fs
  .readFileSync(path.resolve(rootDir, '../blue-data/THIRD_PARTY_NOTICES.md'), 'utf8')
  .replaceAll('resources/blue-x7-modern/ATTRIBUTION.md', 'blue-x7-msfa.md')
  .replaceAll('resources/blue-x7-modern/provenance.json', 'provenance.json')
  .replaceAll('LICENSES/Apache-2.0.txt', '../../LICENSES/Apache-2.0.txt')
  .replaceAll('(LICENSE)', '(../../LICENSE)');
fs.writeFileSync(path.join(attributionRoot, 'blue-data.md'), blueDataNotices);
fs.copyFileSync(
  path.resolve(rootDir, '../blue-data/resources/blue-x7-modern/ATTRIBUTION.md'),
  path.join(attributionRoot, 'blue-x7-msfa.md'),
);
fs.copyFileSync(
  path.resolve(rootDir, '../blue-data/resources/blue-x7-modern/provenance.json'),
  path.join(attributionRoot, 'provenance.json'),
);
