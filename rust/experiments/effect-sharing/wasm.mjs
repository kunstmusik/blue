import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [binding, inputs, warmupArg, sampleArg] = process.argv.slice(2);
const warmups = Number(warmupArg);
const samples = Number(sampleArg);
assert.ok(
  binding &&
    inputs &&
    Number.isSafeInteger(warmups) &&
    warmups >= 0 &&
    Number.isSafeInteger(samples) &&
    samples > 0,
  'usage: node wasm.mjs NODE_BINDING.js INPUT_DIR WARMUPS SAMPLES',
);
const { Project } = await import(pathToFileURL(resolve(binding)));
const sha256 = (content) => createHash('sha256').update(content).digest('hex');

function load(xml) {
  const project = new Project();
  const report = JSON.parse(project.loadXml(xml, 'effect-sharing', 'effect-sharing'));
  if (!report.ok) {
    project.free();
    assert.fail(JSON.stringify(report));
  }
  return project;
}

function target(project) {
  const { channels } = JSON.parse(project.mixerSnapshot());
  return (
    channels.flatMap((c) => [...c.pre, ...c.post]).find((entry) => entry.name === 'ReverbSC') ??
    channels.at(-1).pre[0]
  ).id;
}

function patch(project, op) {
  const { document, revision } = JSON.parse(project.patch(undefined, '{}'));
  return { document, revision, op: { ...op, target: target(project) } };
}

function timed(run) {
  const start = performance.now();
  const result = run();
  return [result, Math.round((performance.now() - start) * 1e6)];
}

function sample(input, operation, run) {
  const ns = [];
  for (let index = 0; index < warmups + samples; index += 1) {
    const elapsed = run();
    if (index >= warmups) ns.push(elapsed);
  }
  console.log(JSON.stringify({ input, operation, ns }));
}

for (const input of ['study', 'nested', 'patterns']) {
  const xml = readFileSync(resolve(inputs, `${input}.blue`), 'utf8');
  const manifest = readFileSync(resolve(inputs, `${input}.json`), 'utf8');
  const workload = JSON.parse(manifest);
  const baseline = load(xml);
  try {
    const baselineTarget = target(baseline);
    const canonical = baseline.saveXml();
    const csd = baseline.toCSD();
    console.log(
      JSON.stringify({
        input,
        xml_bytes: Buffer.byteLength(xml),
        xml_sha256: sha256(xml),
        manifest_sha256: sha256(manifest),
        canonical_xml_sha256: sha256(canonical),
        csd_sha256: sha256(csd),
        warmups,
        samples,
      }),
    );
    sample(input, 'effect_projection_wasm_json', () => {
      const [snapshot, elapsed] = timed(() => baseline.effectSnapshot(baselineTarget));
      assert.equal(JSON.parse(snapshot).name, input === 'patterns' ? 'ReverbSC' : 'Gain');
      return elapsed;
    });
    sample(input, 'generate_csd_wasm_string', () => {
      const [generated, elapsed] = timed(() => baseline.toCSD());
      assert.equal(generated, csd);
      return elapsed;
    });
    const reference = new Map();
    for (const { name, op, expected } of workload.cases) {
      sample(input, `${name}_wasm_with_wire`, () => {
        const project = load(xml);
        try {
          const encoded = JSON.stringify(patch(project, op));
          let result;
          let elapsed;
          if (expected === null) {
            const resultAndTime = timed(() => {
              try {
                return project.applyMixer(encoded);
              } catch (error) {
                return error;
              }
            });
            [result, elapsed] = resultAndTime;
            assert.match(result.message, /input and output counts/i);
          } else {
            [result, elapsed] = timed(() => project.applyMixer(encoded));
            assert.equal(result, expected);
          }
          assert.equal(project.revision(), expected === true ? 1 : 0);
          const current = project.saveXml();
          const output = project.toCSD();
          if (expected !== true) {
            assert.equal(current, canonical);
            assert.equal(output, csd);
          }
          const resultHashes = { xml_sha256: sha256(current), csd_sha256: sha256(output) };
          if (reference.has(name)) assert.deepEqual(resultHashes, reference.get(name));
          else reference.set(name, resultHashes);
          return elapsed;
        } finally {
          project.free();
        }
      });
      const baselinePatch = patch(baseline, op);
      const encoded = JSON.stringify(baselinePatch);
      sample(input, `${name}_js_encode`, () => {
        const [result, elapsed] = timed(() => JSON.stringify(baselinePatch));
        assert.equal(result, encoded);
        return elapsed;
      });
    }
    console.log(JSON.stringify({ input, verified_forward_results: Object.fromEntries(reference) }));
  } finally {
    baseline.free();
  }
}
