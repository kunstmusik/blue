// Opt-in model-only timings. Only SHA-reviewed projects may be generated.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { cpus, arch, platform, release } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { prepareReference, referenceRequire } from './parity/reference-build.mjs';

const cases = [
  [
    'examples/general/patternsLayerGroupExample.blue',
    '0cfe2d0b432f694b8d01c0a4e00a8f8a22d5670728f585fc644acf336a578104',
  ],
  [
    'examples/techniques/pvoc2.blue',
    '4729df6eee9e8b9b5fb80a172cd7e00ca63c5e41e80c58a0c86a30b5df53f81a',
  ],
  [
    'packages/blue-app/assets/examples/techniques/pvoc2_audio_machine.blue',
    '684deaa0614aabfccb2a31979f05c66be2996b4b9b258b703193df7b4e6fe5f9',
  ],
];
const [output, roundsArg = '20', warmupsArg = '3'] = process.argv.slice(2);
const rounds = Number(roundsArg),
  warmups = Number(warmupsArg);
assert.ok(
  output &&
    Number.isSafeInteger(rounds) &&
    rounds > 0 &&
    Number.isSafeInteger(warmups) &&
    warmups >= 0,
  'Usage: node rust/model-measure.mjs NEW_REPORT.json [rounds] [warmups]',
);
const root = new URL('../', import.meta.url);
const toolchain = fileURLToPath(new URL('toolchain.mjs', import.meta.url));
const buildArgs = [
  'portable',
  'build',
  '--locked',
  '--release',
  '-p',
  'blue-data',
  '--example',
  'model_measure',
];
execFileSync(process.execPath, [toolchain, ...buildArgs], { cwd: root, stdio: 'inherit' });
const reference = prepareReference();
const { readProjectXml } = referenceRequire('index.js');
const nativeBinary = fileURLToPath(
  new URL(
    `target/release/examples/model_measure${process.platform === 'win32' ? '.exe' : ''}`,
    import.meta.url,
  ),
);
const hash = (v) => createHash('sha256').update(v).digest('hex');
const report = {
  collectedAt: new Date().toISOString(),
  nativeBuild: `node rust/toolchain.mjs ${buildArgs.join(' ')}`,
  nativeBinarySha256: hash(readFileSync(nativeBinary)),
  portableToolchain: execFileSync(process.execPath, [toolchain, 'portable', '--version'], {
    cwd: root,
    encoding: 'utf8',
  }).trim(),
  nativeHarnessSha256: hash(
    readFileSync(new URL('crates/blue-data/examples/model_measure.rs', import.meta.url)),
  ),
  runnerSha256: hash(readFileSync(new URL(import.meta.url))),
  typescriptReferenceSha256: readFileSync(join(dirname(reference), 'complete'), 'utf8').trim(),
  revision: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).trim(),
  machine: {
    platform: platform(),
    release: release(),
    arch: arch(),
    cpu: cpus()[0]?.model,
    node: process.version,
  },
  rounds,
  warmups,
  cases: [],
};
for (const [path, digest] of cases) {
  // A change to a reviewed digest requires reviewing the replacement project.
  const input = readFileSync(new URL(path, root));
  assert.equal(hash(input), digest, `Unreviewed input ${path}`);
  const xml = input.toString('utf8');
  const initial = JSON.parse(
    execFileSync(nativeBinary, [], {
      input: JSON.stringify({ xml, rounds: 1, warmups: 0 }),
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  const canonical = initial.saved;
  const result = JSON.parse(
    execFileSync(nativeBinary, [], {
      input: JSON.stringify({ xml: canonical, rounds, warmups }),
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  const samples = [];
  let previous;
  for (let i = 0; i < warmups + rounds; i++) {
    let t = performance.now();
    const loaded = readProjectXml(canonical, { kind: 'project', label: path });
    assert.ok(loaded.ok);
    const loadMs = performance.now() - t;
    t = performance.now();
    const saved = loaded.value.saveToString();
    const saveMs = performance.now() - t;
    t = performance.now();
    const csd = loaded.value.toCSD();
    const csdMs = performance.now() - t;
    if (i >= warmups) samples.push({ loadMs, saveMs, csdMs });
    if (previous && (saved !== previous.saved || csd !== previous.csd))
      throw new Error(
        `TypeScript output changed: XML ${saved === previous.saved}, CSD ${csd === previous.csd}`,
      );
    previous = { saved, csd };
  }
  assert.equal(hash(previous.csd), hash(result.csd), `${path}: realtime CSD mismatch`);
  assert.equal(hash(previous.saved), hash(result.saved), `${path}: canonical XML mismatch`);
  assert.ok(readProjectXml(result.saved).ok);
  report.cases.push({
    path,
    sha256: digest,
    canonicalSha256: hash(canonical),
    native: {
      samples: result.samples,
      savedSha256: hash(result.saved),
      csdSha256: hash(result.csd),
    },
    typescript: { samples, savedSha256: hash(previous.saved), csdSha256: hash(previous.csd) },
  });
}
writeFileSync(output, JSON.stringify(report, null, 2) + '\n', { flag: 'wx' });
console.log(`Wrote ${output}`);
