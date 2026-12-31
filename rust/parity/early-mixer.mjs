// Only Rust accepts the old precision children. Construct an independent
// current parameter for the live Electron and Rust readers to compare.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

const raw = readFileSync(
  new URL('../fixtures/mixer-precision-0ecaf5ad3.xml', import.meta.url),
  'utf8',
);
const study = readFileSync(new URL('../fixtures/automation-gain.blue', import.meta.url), 'utf8');
const embed = (mixer) => study.replace(/<mixer>[\s\S]*?<\/mixer>/, mixer);

function expected(input, active) {
  const current = input.replace('<mixer enabled="true">', '<mixer><enabled>true</enabled>');
  return current.replace(/<parameter name="([^"]+)"[^>]*>[\s\S]*?<\/parameter>/g, (_, name) => {
    const channel = name === 'Volume';
    const [min, max, start, end] = channel ? [-96, 12, -6, -3] : [0, 1, 0.25, 0.75];
    const step = active ? '0' : '-1';
    const bounds = `min="${min}" max="${max}" bdresolution="${step}"`;
    return (
      `<parameter name="${name}" label="" ${bounds} automationEnabled="${active}" value="${start}" curve="${active ? 'STEP' : 'LINEAR'}">` +
      `<line version="2" ${bounds} rightBound="false"><linePoint x="0" y="${start}"/>` +
      (active ? '' : `<linePoint x="2" y="${end}"/>`) +
      '</line></parameter>'
    );
  });
}

// Executed in both Node and Chromium. Replay through the public load/edit API.
// Opaque native history inverses intentionally have no public WASM wire form.
async function exerciseAutomation({ manual, single, bypassed }, Binding) {
  const Model = Binding ?? (await import('/blue_data_wasm.js')).Project;
  const project = new Model();
  const load = (xml) => {
    const report = JSON.parse(project.loadXml(xml, 'study', 'corpus'));
    if (!report.ok) throw new Error(JSON.stringify(report.diagnostics));
  };
  const state = () => ({
    saved: project.saveXml(),
    realtime: project.toCSD(),
    disk: project.toDiskCSD(),
    live: JSON.parse(project.toBlueLiveCSD()).csdText,
    controls: JSON.parse(project.toRealtimePlaybackCSD())
      .parameters.slice(0, 2)
      .map(({ name, value, automationEnabled }) => [name, value, automationEnabled]),
  });
  const assign = () => {
    for (const name of ['Volume', 'Send Amount']) {
      const { document, revision, parameters, layers } = JSON.parse(project.automationSnapshot());
      const { owner, id } = parameters.find((p) => p.name === name && p.points.length === 2);
      const patch = {
        document,
        revision,
        layer: layers[0].id,
        op: { type: 'assign', owner, id, enable: true },
      };
      if (!project.applyAutomation(JSON.stringify(patch)))
        throw new Error('Assignment did not change the study');
    }
  };
  try {
    load(manual);
    const before = state();
    assign();
    const assigned = state();
    load(assigned.saved);
    const reopened = state();
    load(before.saved);
    assign();
    const replayed = state();
    load(single);
    const active = state();
    load(bypassed);
    return { before, assigned, reopened, replayed, active, bypass: state() };
  } finally {
    project.free();
  }
}

async function checkProfiles(page, Project, single) {
  const manual = embed(raw.replace('<level>-6', '<level>-9').replace('<level>0.25', '<level>0.5'));
  const inputs = {
    manual,
    single: embed(single),
    bypassed: manual.replace('<enabled>true</enabled>', '<enabled>false</enabled>'),
  };
  const result = await exerciseAutomation(inputs, Project);
  if (page) assert.deepEqual(await page.evaluate(exerciseAutomation, inputs), result);
  const { before, assigned, reopened, replayed, active, bypass } = result;
  assert.deepEqual(before.controls, [
    ['Send Amount', 0.5, false],
    ['Volume', -9, false],
  ]);
  assert.deepEqual(active.controls, [
    ['Send Amount', 0.25, true],
    ['Volume', -6, true],
  ]);
  assert.deepEqual(assigned.controls, active.controls);
  assert.deepEqual(reopened, assigned);
  assert.deepEqual(replayed, assigned);
  for (const profile of ['realtime', 'disk', 'live']) {
    assert.ok(before[profile].includes('gk_blue_auto0 init 0.5'));
    assert.ok(before[profile].includes('gk_blue_auto1 init -9'));
    assert.ok(active[profile].includes('gk_blue_auto0 init 0.25'));
    assert.ok(active[profile].includes('gk_blue_auto1 init -6'));
    const route = profile === 'disk' ? '* gk_blue_auto0)' : 'kMixSendGain = gk_blue_auto0 *';
    assert.ok(before[profile].includes(route));
    assert.ok(!bypass[profile].includes(route));
  }
}

export async function checkEarlyMixer({ page, inspect, rust, readProjectXml, Project }) {
  assert.equal(
    createHash('sha256').update(raw).digest('hex'),
    '768b06adacdf0d1bf0460f7b79119091e8e5562eb97eb2ebaa761ab2e5028bf3',
  );
  const single = raw
    .replaceAll('curve="LINEAR" enabled="false"', 'curve="STEP" enabled="true"')
    .replaceAll('<resolution>-1', '<resolution>0')
    .replace(/<point time="2"[^>]*\/>/g, '')
    .replace('<level>-6', '<level>-9')
    .replace('<level>0.25', '<level>0.5');
  await checkProfiles(page, Project, single);
  const empty = raw
    .replaceAll(/<points>[\s\S]*?<\/points>/g, '<points/>')
    .replace('<mixer enabled="true">', '<mixer enabled="false">');
  const model = new Project();
  try {
    // Even a missing reference that resembles a generated ID is authored
    // data. Nothing may silently attach it to a newly migrated parameter.
    const dangling = ['corpus-5', 'corpus-10', 'corpus-5-0'];
    const layer = '<soundLayer name="Layer 1">';
    const inputWithRefs = embed(raw).replace(
      layer,
      layer + dangling.map((id) => '<parameterId>' + id + '</parameterId>').join(''),
    );
    const load = JSON.parse(model.loadXml(inputWithRefs, 'example', 'corpus'));
    assert.ok(load.ok, JSON.stringify(load.diagnostics));
    const snapshot = JSON.parse(model.automationSnapshot());
    assert.deepEqual(snapshot.layers[0].ids, dangling.toSorted());
    for (const [name, id] of [
      ['Volume', 'corpus-5-1'],
      ['Send Amount', 'corpus-10-0'],
    ]) {
      assert.ok(
        snapshot.parameters.some((p) => p.name === name && p.id === id && p.points.length === 2),
      );
    }
    assert.ok(snapshot.parameters.every((p) => !dangling.includes(p.id)));
    const saved = model.saveXml();
    assert.ok((await rust(inputWithRefs, undefined, page, false, saved)).report.ok);
    await inspect(saved, page);

    for (const [input, active] of [
      [raw, false],
      [single, true],
      [empty, false],
    ]) {
      const source = embed(input);
      const current = expected(input, active);
      const reference = embed(
        input === empty
          ? current
              .replace('<mixer enabled="false">', '<mixer><enabled>false</enabled>')
              .replaceAll(/<linePoint [^>]*\/>/g, '')
          : current,
      );
      assert.equal(readProjectXml(source).ok, false);
      await inspect(reference, page);
      const loaded = JSON.parse(model.loadXml(reference, 'example', 'corpus'));
      assert.ok(loaded.ok, JSON.stringify(loaded.diagnostics));
      const canonical = model.saveXml();
      const { report } = await rust(source, undefined, page, false, canonical);
      assert.ok(report.ok, JSON.stringify(report.diagnostics));
      const warnings = report.diagnostics.filter((d) => d.code === 'P-MIXER-PRECISION');
      assert.equal(warnings.length, 2);
      assert.ok(
        warnings.every((d) => d.severity === 'warning' && d.path.endsWith('/parameter[1]')),
      );
      assert.equal(warnings.filter((d) => d.path.includes('/send[1]/')).length, 1);
      if (active) {
        const electron = readProjectXml(canonical).value.toBlueLiveCSD();
        assert.match(electron.csdText, /gk_blue_auto0 init 0\.25/);
        assert.match(electron.csdText, /gk_blue_auto1 init -6/);
      }
      const reloaded = await inspect(canonical, page);
      assert.ok(!reloaded.original.diagnostics.some((d) => d.code === 'P-MIXER-PRECISION'));
    }
  } finally {
    model.free();
  }
  const invalid = [
    raw.replace(' enabled="true"', ''),
    raw.replace('<resolution>-1', '<resolution>0.2'),
    raw.replace('<resolutionScale>1', '<resolutionScale>10'),
    raw.replace('<highPrecision>false', '<highPrecision>true'),
    raw.replace('name="Send Amount"', 'name="Volume"'),
    raw.replace('name="Volume"', 'name="Pan"'),
    raw.replace('<level>0.25</level>', ''),
    raw.replace('curve="LINEAR"', 'curve="STEP"'),
    raw.replace('enabled="false"', 'enabled="true"'),
    raw.replace('value="0.75"', 'value="1.1"'),
    raw.replace('<resolution>-1</resolution>', '<resolution>-1</resolution><line/>'),
    single.replace('time="0"', 'time="0.1"'),
  ].map(embed);
  for (const xml of invalid) {
    assert.notEqual(xml, embed(raw));
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.match(report.diagnostics.at(-1).path, /\/channel\[1\]\//);
  }
  return { initial: embed(raw), invalid };
}
