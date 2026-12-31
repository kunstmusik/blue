// Opt-in only. Verify every exchange before running any reviewed disk CSD.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { reviewedExamples } from './bundled-exchange.mjs';
import { rate, runApproved, verifyEdits } from './exchange-measurements.mjs';
import { exerciseProjects } from './exercise.mjs';
import { renderPcm } from './offline-pcm.mjs';
import { projectSuite } from './project-suite.mjs';
import { referenceRequire } from './reference-build.mjs';

const engine = process.env.BLUE_ENGINE_PATH;
assert.ok(engine && isAbsolute(engine), 'Set BLUE_ENGINE_PATH to the absolute Blue Engine path.');
// Original, TypeScript edit, Rust edit, TypeScript return edit. Never refresh from the manifest.
const approved = {
  'mixer.blue': [
    '28846eb4a334e17d4ee3f0dea86e2b476bc7e9c688731ff427af08dea984af62',
    'eafcfc68bcb087a4c5a8905545cb0117514fe878025e8c5ef9bda5aa92ade5d6',
    '44d7deb7bf97e7ed6af7e03aa5ede21e0e148ee0b6d29c6109962088a5692ba7',
    'e947e2c7c724356ac7963340d7268a8c5aa46a566e8acd1dcb6ac9ea4805e873',
  ],
  'blueLiveMidi.blue': [
    '9601a7ded2eded12b6a31b84eaa6f5acccc4219081b6188223196807e1da6a20',
    '8fecbb235d509a68736f01b37082ab7e66ac9cb2e758ea2793cdf7e1e75f0d50',
    'd9961c907fbf8b0e23a69ed28c7839d974a11846856c70615b448296e583d679',
    '751c72623627c33ffa63c75aefeccf7975910f155682ca93ea06a7abe49a9fb2',
  ],
  'lineObject2.blue': [
    'dbb3cb41d1fca0c390819f81b40c5b9eb226e5e28119e20f99287f3a68abfb85',
    'f6c74fce0efa0b16f2d272b1c7202fc6fd8f6ae077009c331e5442ee36019635',
    'e06708b9273b6c66cade65616bd96d78d72fc584a909f0bed6fdaa46c662d296',
    'f142e56bfb689804b5231e3c5f6717706e23d64fdf03102cf265342d44f749fe',
  ],
  'pianoRoll.blue': [
    '47c3aa7212d443b44602bf802dec59ef59fbd69d833bbb46c1ff340dc6b58609',
    '68d6415c8c7575047d7833519464fe7eedcf1994097172e7c8a9af894d88cf1a',
    'e7c9adddac1ce572df7e4f2a622ec10856dfa8a8f87e9ff3226ae14bbceb5681',
    '105b986b7a9b8fbf3ef8d25565b987be16d0a3046169e677ad0366c8f84ead2b',
  ],
};

const framesByStage = {
  'mixer.blue': [176400, 176400, 176400, 176400],
  'blueLiveMidi.blue': [298364, 298364, 356188, 359329],
  'lineObject2.blue': [914386, 914386, 914386, 914386],
  'pianoRoll.blue': [705600, 705600, 705600, 705600],
};
const originals = reviewedExamples();
const names = originals.map(({ path }) => 'bundled exchange ' + path);
const suite = projectSuite((_family, name) => names.includes(name));
assert.equal(suite.matched, names.length);
const suffix = process.platform === 'win32' ? '.exe' : '';
const host = fileURLToPath(
  new URL('../target/debug/examples/project_xml' + suffix, import.meta.url),
);
const runNative = (cases) =>
  JSON.parse(
    execFileSync(host, [], {
      input: JSON.stringify(cases),
      maxBuffer: 32 * 1024 * 1024,
      encoding: 'utf8',
    }),
  );
const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
const runWasm = (cases) =>
  exerciseProjects(bindings.Project, cases, suite.setup, bindings.TimingContext, bindings);
const native = runNative(suite.cases);
const wasm = runWasm(suite.cases);
suite.verifyProjects('Native Rust', native);
suite.verifyProjects('Node WASM', wasm);
const nativeReturns = await suite.verifyReturns('Native Rust', native, runNative);
const wasmReturns = await suite.verifyReturns('Node WASM', wasm, runWasm);

const { readProjectXml } = referenceRequire('index.js');
function handoffs(result) {
  if (result.arrangement) return [result.arrangement.before, result.arrangement.reopened];
  return [
    { xml: result.before, csd: result.csd[1] },
    { xml: result.edited, csd: result.csd[3] },
  ];
}

const plans = originals.map(({ path, xml: original }) => {
  const file = path.split('/').at(-1);
  const i = suite.cases.findIndex(({ name }) => name === 'bundled exchange ' + path);
  assert.ok(i >= 0, path);
  // The second exchange starts with the return edit. Its final stage restores the Rust edit.
  const name = suite.cases[i].name;
  const edits = [...handoffs(native[i]), handoffs(nativeReturns.get(name))[0]];
  const nodeEdits = [...handoffs(wasm[i]), handoffs(wasmReturns.get(name))[0]];
  const scores = [original, ...edits.map(({ xml }) => xml)].map((xml, stage) => {
    const loaded = readProjectXml(xml);
    assert.ok(loaded.ok, path);
    const csd = loaded.value.toDiskCSD();
    if (!stage) return { ts: csd };
    const rust = edits[stage - 1].csd.toDiskCSD;
    const node = nodeEdits[stage - 1].csd.toDiskCSD;
    return { ts: csd, rust, node };
  });
  return { file, scores };
});

const dir = mkdtempSync(join(tmpdir(), 'blue-exchange-'));
try {
  runApproved(plans, approved, ({ file, scores }) => {
    const samples = scores.map(({ ts, rust, node }, stage) => {
      const frames = framesByStage[file][stage];
      const stem = file + '-' + stage;
      const pcm = renderPcm(engine, dir, stem + '-ts', ts, rate);
      assert.equal(pcm.length, frames * 4, stem);
      const energy = [0, 0];
      for (let offset = 0; offset < pcm.length; offset += 2)
        energy[(offset / 2) % 2] += pcm.readInt16LE(offset) ** 2;
      const rms = energy.map((sum) => Math.sqrt(sum / frames));
      assert.ok(
        rms.every((value) => value > 1),
        stem + ' inactive channel',
      );
      for (const [target, csd] of Object.entries(stage ? { rust, node } : {})) {
        assert.ok(
          renderPcm(engine, dir, stem + '-' + target, csd, rate).equals(pcm),
          stem + ' ' + target + ' PCM',
        );
      }
      console.log(stem, frames, 'frames, stereo RMS', rms);
      return pcm;
    });
    const metrics = verifyEdits(file, samples);
    if (metrics) console.log(file, metrics);
  });
} finally {
  rmSync(dir, { recursive: true, force: true });
}
