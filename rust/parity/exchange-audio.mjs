// Opt-in only. Verify both full exchanges before running any reviewed disk CSD.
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
const directory = 'packages/blue-app/assets/examples/features/';
// Original, TypeScript level edit, Rust timing edit. Never refresh from the manifest.
const approved = {
  'mixer.blue': [
    '28846eb4a334e17d4ee3f0dea86e2b476bc7e9c688731ff427af08dea984af62',
    'eafcfc68bcb087a4c5a8905545cb0117514fe878025e8c5ef9bda5aa92ade5d6',
    '44d7deb7bf97e7ed6af7e03aa5ede21e0e148ee0b6d29c6109962088a5692ba7',
  ],
  'blueLiveMidi.blue': [
    '9601a7ded2eded12b6a31b84eaa6f5acccc4219081b6188223196807e1da6a20',
    '8fecbb235d509a68736f01b37082ab7e66ac9cb2e758ea2793cdf7e1e75f0d50',
    'd9961c907fbf8b0e23a69ed28c7839d974a11846856c70615b448296e583d679',
  ],
};

const names = Object.keys(approved).map((file) => 'bundled exchange ' + directory + file);
const suite = projectSuite((_family, name) => names.includes(name));
assert.equal(suite.matched, names.length);
const suffix = process.platform === 'win32' ? '.exe' : '';
const host = fileURLToPath(
  new URL('../target/debug/examples/project_xml' + suffix, import.meta.url),
);
const native = JSON.parse(
  execFileSync(host, [], {
    input: JSON.stringify(suite.cases),
    maxBuffer: 32 * 1024 * 1024,
    encoding: 'utf8',
  }),
);
const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
const wasm = exerciseProjects(
  bindings.Project,
  suite.cases,
  suite.setup,
  bindings.TimingContext,
  bindings,
);
suite.verifyProjects('Native Rust', native);
suite.verifyProjects('Node WASM', wasm);

const { readProjectXml } = referenceRequire('index.js');
const originals = reviewedExamples();
const plans = Object.keys(approved).map((file) => {
  const path = directory + file;
  const i = suite.cases.findIndex(({ name }) => name === 'bundled exchange ' + path);
  assert.ok(i >= 0, path);
  const original = originals.find((item) => item.path === path);
  const scores = [original.xml, native[i].before, native[i].edited].map((xml, stage) => {
    const loaded = readProjectXml(xml);
    assert.ok(loaded.ok, path);
    const csd = loaded.value.toDiskCSD();
    if (!stage) return { ts: csd };
    const reload = stage === 1 ? 1 : 3;
    const rust = native[i].csd[reload].toDiskCSD;
    const node = wasm[i].csd[reload].toDiskCSD;
    return { ts: csd, rust, node };
  });
  return { file, scores };
});

const dir = mkdtempSync(join(tmpdir(), 'blue-exchange-'));
try {
  runApproved(plans, approved, ({ file, scores }) => {
    const mixer = file === 'mixer.blue';
    const samples = scores.map(({ ts, rust, node }, stage) => {
      const frames = mixer ? 176400 : stage === 2 ? 356188 : 298364;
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
    verifyEdits(file, samples);
  });
} finally {
  rmSync(dir, { recursive: true, force: true });
}
