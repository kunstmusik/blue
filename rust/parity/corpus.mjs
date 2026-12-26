// Read-only XML inventory with optional host-free CSD and explicitly reviewed Java generation.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { referenceRequire } from './reference-build.mjs';
import { withChromium } from './chromium.mjs';
import { historicalReferenceCases, legacyAudioLayerCases } from './historical.mjs';
import { combinedCases, combinedFailures, assertCombinedSave } from './combined.mjs';
import { checkWriterStability } from './save-stability.mjs';
import { checkWidgetStability } from './widget-stability.mjs';
import { checkRetainedObjectTiming } from './retained-objects.mjs';
import { checkRhinoClasses } from './legacy-scripts.mjs';
import { checkProjectVersions } from './project-versions.mjs';
import { checkEarlyMixer } from './early-mixer.mjs';
import { inspectMixerEnabled } from './mixer-enabled.mjs';
import { visitExamples } from './examples.mjs';
import { equivalentSave } from './corpus-policy.mjs';
import { checkManifest, makeManifest } from './generation-policy.mjs';
import {
  sha256,
  desktopObservations,
  manifestRows,
  notRun,
  probePortable,
  xmlOutcome,
} from './compatibility-policy.mjs';
import { Project } from '../target/node/blue_data_wasm.js';

const { values } = parseArgs({
  options: {
    out: { type: 'string' },
    chromium: { type: 'boolean' },
    'issue-770': { type: 'string' },
    'compatibility-out': { type: 'string' },
    'desktop-evidence': { type: 'string' },
    'java-case': { type: 'string', multiple: true },
    'java-jar': { type: 'string' },
  },
});
const compatibility = values['compatibility-out'];
const javaIds = values['java-case'];
const javaJar = values['java-jar'];
assert.ok(
  compatibility || !(values['desktop-evidence'] || javaIds || javaJar),
  'Desktop evidence and Java cases require --compatibility-out',
);
assert.equal(Boolean(javaIds), Boolean(javaJar), 'Supply both --java-case and --java-jar');
const java = javaIds ? await import('./compatibility-java.mjs') : null;
const javaInputs = java?.approvedJavaInputs(javaIds) ?? [];
const { readProjectXml } = referenceRequire('index.js');
const root = fileURLToPath(new URL('../../', import.meta.url));
const native = join(
  root,
  'rust/target/debug/examples',
  process.platform === 'win32' ? 'corpus.exe' : 'corpus',
);

async function rust(input, reference, page, observeGeneration, expectedRustSave) {
  const { report, saved } = JSON.parse(
    execFileSync(native, [], {
      input,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  if (page) {
    const result = await page.evaluate(async (xml) => {
      const wasm = await import('/blue_data_wasm.js');
      const project = new wasm.Project();
      try {
        const report = JSON.parse(project.loadXml(xml, 'example', 'corpus'));
        if (!report.ok) return { report, saved: null };
        const saved = project.saveXml();
        if (
          !JSON.parse(project.loadXml(saved, 'saved', 'reload')).ok ||
          project.saveXml() !== saved
        ) {
          throw new Error('Unstable Chromium WASM save');
        }
        return { report, saved };
      } finally {
        project.free();
      }
    }, input);
    assert.deepEqual(result.report, report, 'native/Chromium diagnostics mismatch');
    assert.ok(result.saved === saved, 'native/Chromium save mismatch');
  }
  const wasm = new Project();
  try {
    assert.deepEqual(JSON.parse(wasm.loadXml(input, 'example', 'corpus')), report);
    if (report.ok) {
      assert.ok(wasm.saveXml() === saved, 'native/WASM save mismatch');
      if (expectedRustSave !== undefined) {
        assert.ok(saved === expectedRustSave, 'Rust compatibility case changed on reload');
      } else if (reference === undefined) {
        assert.ok(saved === input, 'Rust changed canonical TypeScript XML');
      } else {
        const second = readProjectXml(input).value.saveToString();
        assert.ok(equivalentSave(reference, second, saved), 'Rust changed content on migration');
        const crossRead = readProjectXml(saved);
        assert.ok(
          crossRead.ok && crossRead.value.saveToString() === saved,
          'TypeScript cannot reopen the Rust save unchanged',
        );
      }
      const original = observeGeneration ? probePortable(wasm) : undefined;
      if (observeGeneration) assert.ok(wasm.saveXml() === saved, 'generation changed the project');
      const reload = JSON.parse(wasm.loadXml(saved, 'saved', 'reload'));
      assert.ok(reload.ok, 'WASM reopen failed');
      assert.ok(wasm.saveXml() === saved, 'unstable WASM save');
      if (observeGeneration) {
        const canonicalReload = probePortable(wasm);
        assert.ok(wasm.saveXml() === saved, 'generation changed the reloaded project');
        return {
          report,
          canonicalReload: { ...xmlOutcome(reload.ok, reload.diagnostics), sha256: sha256(saved) },
          portableGeneration: { original, canonicalReload },
        };
      }
    }
    return { report, saved };
  } finally {
    wasm.free();
  }
}

async function inspect(xml, page, observeGeneration = false, checkSave) {
  const ts = readProjectXml(xml);
  assert.ok(ts.ok, JSON.stringify(ts.diagnostics));
  const saved = ts.value.saveToString();
  assert.ok(ts.value.historyCopy().saveToString() === saved, 'unstable TypeScript history copy');
  const reopened = readProjectXml(saved);
  assert.ok(reopened.ok && reopened.value.saveToString() === saved, 'unstable TypeScript save');
  const {
    report: original,
    saved: rustSave,
    canonicalReload,
    portableGeneration,
  } = await rust(xml, saved, page, observeGeneration);
  if (checkSave) checkSave(rustSave);
  const { report: canonical } = await rust(saved, undefined, page);
  const reports = { typescript: ts.diagnostics, original, canonical };
  return observeGeneration ? { ...reports, canonicalReload, portableGeneration } : reports;
}

// This callback also runs inside Chromium, without Node globals.
async function assertAtomicMigration({ initial, invalid }, Binding) {
  const Model = Binding ?? (await import('/blue_data_wasm.js')).Project;
  const model = new Model();
  try {
    if (!JSON.parse(model.loadXml(initial, 'initial', 'legacy')).ok)
      throw new Error('Initial migration fixture failed');
    const saved = model.saveXml();
    const identity = () => JSON.parse(model.patch(null, '{}')).document;
    const original = identity();
    const keys = model.keyedScoreTimeline();
    const revision = model.revision();
    for (const [index, xml] of invalid.entries()) {
      if (
        JSON.parse(model.loadXml(xml, 'invalid', 'invalid-' + index)).ok ||
        identity() !== original ||
        keys !== model.keyedScoreTimeline() ||
        model.revision() !== revision ||
        model.saveXml() !== saved
      )
        throw new Error('Rejected migration changed the project at case ' + index);
    }
    if (
      !JSON.parse(model.loadXml(saved, 'recovery', 'reloaded')).ok ||
      identity() === original ||
      model.saveXml() !== saved
    )
      throw new Error('Migration did not recover after rejected replacements');
  } finally {
    model.free();
  }
}

async function inspectTrackResolution(kind, initial, page) {
  const withResolution = (attributes) => initial.replace('min="-96"', `${attributes} min="-96"`);
  const exact = withResolution('resolution="0.5"');
  for (const [xml, resolution] of [
    [exact, '0.5'],
    [withResolution('resolution="2" bdresolution="0.500"'), '0.500'],
  ]) {
    await inspect(xml, page, false, (saved) => assertCombinedSave(kind, saved, resolution));
  }

  for (const [attr, expected, midpoint] of [
    ['resolution', '1E+1', -100],
    ['bdresolution', '10', -90],
  ]) {
    const coarse = withResolution(`${attr}="10"`)
      .replace('value="-12"', 'value="-96"')
      .replace('value="-3"', 'value="-86"');
    const atOne = (xml) =>
      readProjectXml(xml)
        .value.getMixer()
        .getAllSourceChannels()[0]
        .getLevelParameter()
        .getValue(1);
    assert.equal(atOne(coarse), midpoint);
    await inspect(coarse, page, false, (saved) => {
      assert.equal(saved.split(`bdresolution="${expected}"`).length - 1, 2);
      assert.equal(atOne(saved), midpoint);
    });
  }
  // TypeScript preserves raw points once but snaps or clamps the new Line on
  // reload. Rust rejects these replacements before changing the open project.
  const invalid = [];
  for (const [value, changed] of [
    ['-3.25', '-3.5'],
    ['-96.5', '-96.0'],
    ['12.5', '12.0'],
  ]) {
    const xml = exact.replace('time="2" value="-3"', `time="2" value="${value}"`);
    const original = readProjectXml(xml);
    assert.ok(original.ok);
    const saved = original.value.saveToString();
    assert.ok(saved.includes(`<linePoint x="2.0" y="${value}"/>`));
    const reopened = readProjectXml(saved);
    assert.ok(reopened.ok);
    assert.ok(reopened.value.saveToString().includes(`<linePoint x="2.0" y="${changed}"/>`));
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(
      report.diagnostics.at(-1).path,
      '/blueData/mixer[1]/channelListGroups[1]/channelList[1]/channel[1]/parameter[1]/points[1]/point[2]',
    );
    invalid.push(xml);
  }
  return invalid;
}

async function inspectAudioLayers(page) {
  const fixture = (kind) =>
    readFileSync(
      join(
        root,
        'packages/blue-data/src/migration/fixtures/track-layer',
        `legacy-${kind}-audio-layers.blue.xml`,
      ),
      'utf8',
    );
  for (const kind of ['java', 'typescript']) {
    let first;
    for (const initial of combinedCases(kind, fixture(kind))) {
      const { original, canonical } = await inspect(initial, page, false, (saved) => {
        assertCombinedSave(kind, saved);
        if (first !== undefined)
          assert.equal(saved, first, kind + ' migration depends on sibling order');
        first = saved;
      });
      assert.ok(original.ok && canonical.ok);
      const invalid = await inspectTrackResolution(kind, initial, page);
      for (const [xml, path, tsPath] of combinedFailures(initial)) {
        const reference = readProjectXml(xml);
        assert.equal(reference.ok, false);
        assert.equal(reference.diagnostics.at(-1).path, tsPath);
        const { report } = await rust(xml, undefined, page);
        assert.equal(report.ok, false);
        assert.equal(report.diagnostics.at(-1).path, path);
        invalid.push(xml);
      }
      execFileSync(native, ['--replacements'], { input: JSON.stringify([initial, invalid]) });
      await assertAtomicMigration({ initial, invalid }, Project);
      if (page) await page.evaluate(assertAtomicMigration, { initial, invalid });
    }
  }
  console.log('Combined Audio Layer upgrades passed in both root orders');
  const initial = fixture('java');
  const { valid, invalid } = legacyAudioLayerCases(initial, fixture('typescript'));
  for (const [name, xml, fields] of valid) {
    const reports = await inspect(xml, page);
    assert.ok(reports.original.ok && reports.canonical.ok, name + JSON.stringify(reports));
    const saved = readProjectXml(xml).value.saveToString();
    assert.doesNotMatch(saved, /<(?:audioLayerGroup|audioLayers|audioLayer|layer)\b/);
    let offset = 0;
    for (const field of fields) {
      const index = saved.indexOf(field, offset);
      assert.ok(index !== -1, name + ' dropped or reordered ' + field);
      offset = index + field.length;
    }
  }
  for (const xml of invalid) {
    const reference = readProjectXml(xml);
    assert.equal(reference.ok, false, xml);
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false, xml);
    assert.equal(report.diagnostics.at(-1).path, reference.diagnostics.at(-1).path);
  }
  // TypeScript trims these Java identities into existing mixer links.
  // Rust refuses the new association at the original ID before publication.
  for (const [id, suffix] of [
    ['java-group-1', ''],
    ['java-track-1', '/audioLayers[1]/audioLayer[1]'],
  ]) {
    const xml = initial.replace(`uniqueId="${id}"`, `uniqueId=" ${id} "`);
    const reference = readProjectXml(xml);
    assert.ok(reference.ok);
    const saved = reference.value.saveToString();
    assert.ok(saved.includes(`uniqueId="${id}"`) && saved.includes(`association="${id}"`));
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(
      report.diagnostics.at(-1).path,
      `/blueData/score[1]/audioLayerGroup[1]${suffix}/@uniqueId`,
    );
    invalid.push(xml);
  }
  for (const kind of ['AudioFile', 'PolyObject']) {
    const input = `<blueData><score><audioLayerGroup><tracks><track><soundObject type="blue.soundObject.${kind}"/></track></tracks></audioLayerGroup></score></blueData>`;
    await retainedTrackPlacement(input, page, 'type', 'TRACK-ELECTRON-PLACEMENT', (saved) =>
      assert.ok(saved.includes('type="blue.soundObject.' + kind + '"')),
    );
  }
  async function checkRustReload(xml) {
    const project = new Project();
    try {
      assert.ok(JSON.parse(project.loadXml(xml, 'example', 'corpus')).ok);
      const saved = project.saveXml();
      for (const source of [xml, saved]) {
        const { report } = await rust(source, undefined, page, false, saved);
        assert.ok(report.ok, JSON.stringify(report));
      }
      return saved;
    } finally {
      project.free();
    }
  }
  const sentinel =
    '<blueData><score><audioLayerGroup uniqueId=" null "><audioLayer uniqueId="t"/></audioLayerGroup></score><mixer><channelListGroups><channelList association="null"/></channelListGroups></mixer></blueData>';
  const sentinelSaved = await checkRustReload(sentinel);
  assert.ok(sentinelSaved.includes('uniqueId="null"'));
  // Exercise both alternative reference sources without an attribute-form
  // mixer link that could mask a missed child association or Clips target.
  for (const owner of [
    '<mixer><channelListGroups><channelList association="g"><channel><association>t</association><name>Other</name></channel></channelList></channelListGroups></mixer>',
    '<clips version="1"><scene id="s" name="S" color="#ffffff"><stop groupId="g" trackId="t"/></scene></clips>',
  ]) {
    const exact = `<blueData><score><audioLayerGroup uniqueId="g"><audioLayer uniqueId="t"/></audioLayerGroup></score>${owner}</blueData>`;
    const saved = await checkRustReload(exact);
    assert.ok(saved.includes('uniqueId="t"'));
    assert.ok(saved.includes(owner.startsWith('<clips') ? 'trackId="t"' : 'association="t"'));
    const padded = exact.replace('uniqueId="t"', 'uniqueId=" t "');
    const { report } = await rust(padded, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(
      report.diagnostics.at(-1).path,
      '/blueData/score[1]/audioLayerGroup[1]/audioLayer[1]/@uniqueId',
    );
    invalid.push(padded);
  }
  const cases = { initial, invalid };
  execFileSync(native, ['--replacements'], { input: JSON.stringify([initial, invalid]) });
  await assertAtomicMigration(cases, Project);
  if (page) await page.evaluate(assertAtomicMigration, cases);
  console.log('Historical Audio Layer XML:', valid.length, 'accepted,', invalid.length, 'rejected');
}

async function retainedTrackPlacement(xml, page, error, code, checkSave) {
  const model = new Project();
  try {
    const result = JSON.parse(model.loadXml(xml, 'example', 'corpus'));
    assert.ok(result.ok);
    const canonical = model.saveXml();
    checkSave(canonical);
    for (const source of [xml, canonical]) {
      const { report } = await rust(source, undefined, page, false, canonical);
      assert.ok(report.ok);
      const warnings = report.diagnostics.filter((d) => d.code === code);
      assert.equal(warnings.length, 1);
      assert.equal(warnings[0].severity, 'warning');
      const reference = readProjectXml(source);
      assert.equal(reference.ok, false);
      assert.equal(reference.diagnostics.at(-1).code, error);
      assert.equal(warnings[0].path, reference.diagnostics.at(-1).path);
    }
  } finally {
    model.free();
  }
}

// Compare the original traversal and both applications' canonical saves.
// Older Electron versions rejected a signed segment before the first save.
async function inspectJavaEnvelope(page) {
  const points =
    '<linePoint x="0" y="0"/><linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/><linePoint x="1" y="0"/>';
  const xml = readFileSync(join(root, 'rust/fixtures/bsb-controls.blue'), 'utf8')
    .replace('0x68cba6ff', '0x12345601')
    .replace('<points>0,0 0.25,1 1,0</points>', points);
  await retainedTraversal(xml, page, (canonical) => {
    assert.ok(canonical.includes(`color="${0x01123456}"`));
    assert.ok(canonical.replace(/>\s+</g, '><').includes(points));
  });
}

async function retainedTraversal(xml, page, checkSave) {
  let saved;
  const reports = await inspect(xml, page, false, (canonical) => {
    checkSave(canonical);
    saved = canonical;
  });
  const warning = (diagnostics) => {
    const found = diagnostics.filter((d) => d.code === 'BSB-LINE-ORDER');
    assert.equal(found.length, 1);
    const { severity, path, member, value, message, recovery } = found[0];
    assert.equal(severity, 'warning');
    return { severity, path, member, value, message, recovery };
  };
  assert.deepEqual(warning(reports.original.diagnostics), warning(reports.typescript));
  const electron = readProjectXml(saved);
  assert.ok(electron.ok);
  assert.deepEqual(warning(reports.canonical.diagnostics), warning(electron.diagnostics));
  assert.equal(electron.value.historyCopy().saveToString(), saved);
}

async function inspectHistoricalReferences(page) {
  const { positive, wrap, physical, javaOnly, invalid, conflicts, nested } =
    historicalReferenceCases();
  for (const xml of positive) {
    const { original, canonical } = await inspect(xml, page, false, (saved) => {
      if (xml === wrap) {
        assert.ok(saved.includes('objRefId="lib_9007199254740990"'));
        assert.ok(saved.includes('soundObjectLibraryID="lib_1"'));
      }
    });
    assert.ok(original.ok && canonical.ok);
  }

  // A save map could mask a stale ID. Check the live Instance and the
  // independent history copy before a save has a chance to repair it.
  for (const xml of [javaOnly, physical, wrap, nested]) {
    const data = readProjectXml(xml).value;
    for (const doc of [data, data.historyCopy()]) {
      const library = doc.getSoundObjectLibrary();
      const group = xml === nested ? library.getObjectById('nest') : doc.getScore()[0];
      const instance = group[0][0];
      const expected = xml === wrap ? 'lib_1' : 'lib_0';
      assert.equal(instance.getLibraryId(), expected);
      assert.equal(library.findIdForObject(instance.getSoundObject()), expected);
      assert.ok(
        instance
          .saveAsXML()
          .toXml()
          .includes('soundObjectLibraryID="' + expected + '"'),
      );
    }
  }
  // The Java-only ordinal and the unique physical ordinal select the same
  // definition. Cross-read the permanent IDs after migration.
  const checked = await inspect(javaOnly, page);
  assert.ok(checked.original.ok && checked.canonical.ok);
  const model = new Project();
  try {
    assert.ok(JSON.parse(model.loadXml(javaOnly, 'example', 'corpus')).ok);
    const saved = model.saveXml();
    assert.ok(saved.includes('soundObjectLibraryID="lib_0"'));
    const electronSave = () => readProjectXml(physical).value.saveToString();
    assert.ok(equivalentSave(electronSave(), electronSave(), saved));
    for (const source of [javaOnly, saved]) {
      const { report } = await rust(source, undefined, page, false, saved);
      assert.ok(report.ok);
    }
    assert.equal(readProjectXml(saved).value.saveToString(), saved);
  } finally {
    model.free();
  }

  for (const xml of invalid) {
    const ts = readProjectXml(xml);
    assert.equal(ts.ok, false);
    assert.equal(ts.diagnostics.at(-1).code, 'reference');
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    const diagnostic = report.diagnostics.at(-1);
    assert.equal(diagnostic.code, 'reference');
    assert.match(diagnostic.path, /\/soundObjectReference\[1\](?:\/@soundObjectLibraryID)?$/);
  }
  for (const [xml, slot] of conflicts) {
    const ts = readProjectXml(xml);
    const { report } = await rust(xml, undefined, page);
    for (const result of [ts, report]) {
      assert.equal(result.ok, false);
      const diagnostic = result.diagnostics.at(-1);
      assert.equal(diagnostic.code, 'reference');
      assert.equal(diagnostic.path, '/blueData/soundObjectLibrary[1]/soundObject[' + slot + ']');
    }
    invalid.push(xml);
  }
  const cases = { initial: javaOnly, invalid };
  execFileSync(native, ['--replacements'], {
    input: JSON.stringify([cases.initial, cases.invalid]),
  });
  await assertAtomicMigration(cases, Project);
  if (page) await page.evaluate(assertAtomicMigration, cases);
  console.log(
    'Historical library references:',
    positive.length + 1,
    'accepted,',
    invalid.length,
    'rejected',
  );
}

async function inventory(page) {
  if (page) {
    await page.evaluate(async () => {
      const wasm = await import('/blue_data_wasm.js');
      await wasm.default();
    });
  }
  // Keep the issue attachment local and outside all generation and execution paths.
  if (values['issue-770'] !== undefined) {
    assert.ok(!compatibility && !values.out, 'Run the attachment probe separately from reports');
    const original = readFileSync(values['issue-770']);
    assert.equal(
      sha256(original),
      '900d559801538f9462ee53a9c57398e1a3f48763c04cc301e166ad34115c1294',
      'Expected the original unzipped issue 770 project',
    );
    await retainedTraversal(original.toString('utf8'), page, (saved) => {
      assert.equal(
        sha256(saved),
        'a6bce49b086128aeac47acf4b18ab2d43460266bb39e982a965786d5abf7eda8',
      );
    });
    console.log(
      'Issue 770 original and canonical XML passed',
      page ? 'native, Node and Chromium WASM' : 'native and Node WASM',
    );
    return;
  }
  for (const check of [
    checkProjectVersions,
    checkRhinoClasses,
    checkWidgetStability,
    checkWriterStability,
    checkRetainedObjectTiming,
    inspectMixerEnabled,
    checkEarlyMixer,
  ]) {
    const cases = await check({ page, inspect, rust, readProjectXml, Project });
    execFileSync(native, ['--replacements'], {
      input: JSON.stringify([cases.initial, cases.invalid]),
    });
    await assertAtomicMigration(cases, Project);
    if (page) await page.evaluate(assertAtomicMigration, cases);
  }
  await inspectAudioLayers(page);
  await inspectHistoricalReferences(page);
  await inspectJavaEnvelope(page);
  // A historical TypeScript writer emitted two PianoRoll scales. Keep this
  // regression separate from the bundled examples and their published counts.
  const smoke = await inspect(readFileSync(join(root, 'fixtures/smoke-test.blue'), 'utf8'), page);
  assert.ok(smoke.original.ok && smoke.canonical.ok, JSON.stringify(smoke));
  assert.deepEqual(
    smoke.original.diagnostics.map((d) => d.code),
    ['SL-H10'],
  );
  assert.deepEqual(smoke.canonical.diagnostics, []);
  const { rows, unique } = await visitExamples((xml) => inspect(xml, page, Boolean(compatibility)));
  for (const row of rows) {
    for (const key of ['original', 'canonical']) {
      if (!row[key].ok) {
        console.error(row.path, key, row[key].diagnostics);
        process.exitCode = 1;
      }
    }
  }
  console.log(
    'TypeScript stable save/reopen and history copy',
    rows.length,
    'paths,',
    unique.size,
    'unique',
  );
  for (const key of ['original', 'canonical']) {
    const counts = new Map();
    for (const row of rows) {
      const report = row[key];
      const issue = report.diagnostics.find((item) => item.severity === 'error');
      const reason = report.ok ? 'accepted' : (issue?.message ?? 'missing diagnostic');
      counts.set(reason, (counts.get(reason) ?? 0) + 1);
    }
    const accepted = [...unique.values()].filter((item) => item[key].ok).length;
    console.log(
      page ? 'Rust native, Node and Chromium WASM' : 'Rust native and Node WASM',
      key,
      accepted + '/' + unique.size,
      'unique accepted,',
      (counts.get('accepted') ?? 0) + '/' + rows.length,
      'paths accepted, first results by path',
      Object.fromEntries(counts),
    );
  }
  if (values.out) {
    const xmlRows = rows.map(({ path, sha256, typescript, original, canonical }) => ({
      path,
      sha256,
      typescript,
      original,
      canonical,
    }));
    writeFileSync(values.out, JSON.stringify(xmlRows, null, 2) + '\n', { flag: 'wx' });
  }
  assert.ok(rows.length >= 134 && unique.size >= 77, 'example coverage decreased');
  if (compatibility) await reportCompatibility(rows, page);
}
async function reportCompatibility(rows, page) {
  const baseline = JSON.parse(
    readFileSync(new URL('./generation-manifest.json', import.meta.url), 'utf8'),
  );
  checkManifest(baseline, makeManifest(manifestRows(rows)));
  const byPath = new Map(rows.map((row) => [row.path, row]));
  const controlled = [];
  const caseIds = new Map();
  for (const { id, path, sha256, bytes } of javaInputs) {
    caseIds.set(path, id);
    if (byPath.has(path)) {
      assert.equal(byPath.get(path).sha256, sha256, path + ': source changed during scan');
    } else {
      const result = await inspect(bytes.toString('utf8'), page, true);
      assert.ok(result.original.ok && result.canonical.ok, path + ': approved XML must load');
      controlled.push({ path, sha256, ...result });
    }
  }
  const input = values['desktop-evidence']
    ? JSON.parse(readFileSync(values['desktop-evidence'], 'utf8'))
    : undefined;
  const desktop = desktopObservations([...rows, ...controlled], input);
  const measurement = java?.measureJava(javaIds, javaJar);
  const project = (row) => {
    const { path, sha256, typescript, original, canonical, canonicalReload, portableGeneration } =
      row;
    return {
      path,
      sha256,
      xml: {
        typescript: {
          original: xmlOutcome(true, typescript),
          canonicalReload: { status: 'verified' },
        },
        rust: {
          original: xmlOutcome(original.ok, original.diagnostics),
          fromTypescriptSave: xmlOutcome(canonical.ok, canonical.diagnostics),
          canonicalReload,
        },
      },
      portableGeneration,
      ...(caseIds.has(path) && { javaCase: caseIds.get(path) }),
      javaGeneration: measurement?.results.get(path) ?? { realtime: notRun, disk: notRun },
      desktop: desktop.get(path),
    };
  };
  const report = {
    schemaVersion: 1,
    xmlTargets: ['typescript', 'native-rust', 'node-wasm', ...(page ? ['chromium-wasm'] : [])],
    portableGenerationTarget: 'node-wasm',
    javaHost: measurement?.runtime ?? null,
    projects: rows.map(project),
    controlledProjects: controlled.map(project),
  };
  writeFileSync(compatibility, JSON.stringify(report, null, 2) + '\n', { flag: 'wx' });
}

if (values.chromium) await withChromium(inventory);
else await inventory();
