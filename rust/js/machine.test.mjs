import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/sine.blue', import.meta.url);

function voice(at) {
  return `<soundObject type="Machine"><startTime>${at}</startTime>
    <subjectiveDuration>2</subjectiveDuration><outputMode>AUDIO</outputMode>
    <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private voice</name>
      <instrumentText>kGain = &lt;gain&gt;</instrumentText>
      <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
          <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
        </bsbObject>
      </bsbObject></graphicInterface>
      <parameterList><parameter uniqueId="same" name="gain" min="0" max="1" value="0.25" automationEnabled="true">
        <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
      </parameter></parameterList>
    </instrument>
    <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON">
      <code>inactive</code><noteText/><commandLine/>
    </scoreGeneration><comment/>
  </soundObject>`;
}

test(
  'Machine authoring and private automation keep same-ID placements independent',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const doc = new BlueProject(createRequire(import.meta.url)('../target/node/blue_data_wasm.js'));
    t.after(() => doc.close());
    const xml = readFileSync(fixture, 'utf8').replace(
      '</soundLayer>',
      voice(0) + voice(1) + '</soundLayer>',
    );
    assert.ok(doc.load(xml, 'machine.blue', 'machine-source').ok);
    const keys = () =>
      doc
        .scoreObjectPropertiesTargets()
        .filter(({ kind }) => kind === 'machine')
        .map(({ id }) => id);
    const [first, second] = keys();
    const apply = (target, edit) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applySoundObject({ document, revision, target, op: { type: 'machine', edit } });
    };
    const original = doc.machineSound(first);
    const sibling = doc.machineSound(second);
    assert.equal(original.parameters[0].id, sibling.parameters[0].id);
    const originalCsd = await doc.compile({ disk: true });
    const baseline = doc.saveXml();
    const version = doc.revision();
    const automation = {
      type: 'setAutomation',
      parameter: 'same',
      enabled: true,
      curve: 'STEP',
      resolution: '0.10',
      points: [
        { x: 0, y: 0 },
        { x: 0.5, y: 0.25 },
        { x: 1, y: 0 },
      ],
    };
    assert.throws(() => apply(first, { ...automation, points: [[0, 0]] }));
    assert.throws(() => apply(first, { ...automation, points: [{ x: 2, y: 0 }] }));
    assert.throws(() => apply(first, { type: 'restore' }));
    assert.equal(doc.revision(), version);
    assert.equal(doc.saveXml(), baseline);
    assert.ok(apply(first, automation));
    assert.equal(doc.machineSound(first).parameters[0].points[1].y, 0.2);
    const snappedRevision = doc.revision();
    assert.equal(apply(first, automation), false);
    assert.equal(doc.revision(), snappedRevision);
    assert.deepEqual(doc.machineSound(second), sibling);
    assert.notEqual(await doc.compile({ disk: true }), originalCsd);
    assert.ok(
      apply(first, {
        type: 'setTexts',
        changes: [{ field: 'comment', value: 'Here only' }],
      }),
    );
    assert.equal(doc.machineSound(first).comment, 'Here only');
    assert.equal(doc.machineSound(first).code, 'inactive');
    const saved = doc.saveXml();
    const edited = doc.machineSound(first);
    assert.ok(doc.load(saved, 'machine.blue', 'machine-reopened').ok);
    assert.deepEqual(doc.machineSound(keys()[0]), edited);
    assert.deepEqual(doc.machineSound(keys()[1]), sibling);
    assert.throws(() => doc.machineSound(first), /invalid soundobject target/i);
    const { document, revision } = doc.patch(null, {});
    const [{ id: layer }] = doc.editableScoreLayers();
    assert.ok(
      doc.applyStructure({ document, revision, op: { type: 'createMachine', layer, start: 2 } }),
    );
    assert.equal(doc.machineSound(keys()[2]).output, 'AUDIO');
  },
);
