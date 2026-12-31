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
  'an inactive Machine only normalizes unsupported timing when activating score output',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const doc = new BlueProject(createRequire(import.meta.url)('../target/node/blue_data_wasm.js'));
    t.after(() => doc.close());
    const inactive = voice(0).replace(
      '<outputMode>',
      '<timeBehavior>-1</timeBehavior><repeatPoint>1.25</repeatPoint><outputMode>',
    );
    const xml = readFileSync(fixture, 'utf8').replace('</soundLayer>', inactive + '</soundLayer>');
    assert.ok(doc.load(xml, 'machine.blue', 'legacy').ok);
    const machine = doc.scoreObjectPropertiesTargets().find((row) => row.kind === 'machine');
    assert.equal(machine.timeBehavior, 'NOT_SUPPORTED');
    assert.equal(machine.repeatPoint.beats, 1.25);
    const { scoreMode, language, editEnabled } = doc.machineSound(machine.id);
    const configure = (output) => {
      const { document, revision } = doc.patch(null, {});
      return {
        document,
        revision,
        target: machine.id,
        op: {
          type: 'machine',
          edit: {
            type: 'setConfiguration',
            output,
            scoreMode,
            language,
            editEnabled: !editEnabled,
          },
        },
      };
    };
    const stale = configure('SCORE');
    assert.ok(doc.applySoundObject(configure('AUDIO')));
    assert.throws(() => doc.applySoundObject(stale));
    assert.deepEqual(doc.scoreObjectProperties(machine.id), machine);
    assert.ok(doc.applySoundObject(configure('SCORE')));
    assert.deepEqual(doc.scoreObjectProperties(machine.id), { ...machine, timeBehavior: 'SCALE' });
  },
);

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
    assert.equal(original.interfaceEditEnabled, true);
    assert.ok(apply(first, { type: 'setInterfaceEditEnabled', enabled: false }));
    assert.equal(doc.machineSound(first).interfaceEditEnabled, false);
    assert.equal(doc.machineSound(first).editEnabled, original.editEnabled);
    assert.deepEqual(doc.machineSound(second), sibling);
    assert.equal(await doc.compile({ disk: true }), originalCsd);
    const layoutXml = doc.saveXml();
    const version = doc.revision();
    assert.equal(apply(first, { type: 'setInterfaceEditEnabled', enabled: false }), false);
    assert.throws(() => apply(first, { type: 'setInterfaceEditEnabled', enabled: 'false' }));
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
    assert.equal(doc.saveXml(), layoutXml);
    assert.ok(apply(first, automation));
    assert.equal(doc.machineSound(first).parameters[0].points[1].y, 0.2);
    const snappedRevision = doc.revision();
    assert.equal(apply(first, automation), false);
    assert.equal(doc.revision(), snappedRevision);
    assert.deepEqual(doc.machineSound(second), sibling);
    assert.notEqual(await doc.compile({ disk: true }), originalCsd);
    const point = {
      type: 'bsb',
      edit: { type: 'setValue', widget: 'slider', value: 0.7 },
      phase: 0.75,
    };
    for (const phase of [-1, 2, '0.5', null]) {
      assert.throws(() => apply(first, { ...point, phase }));
    }
    assert.equal(doc.revision(), snappedRevision);
    assert.ok(apply(first, { ...automation, resolution: '0.25' }));
    assert.ok(apply(first, point));
    assert.equal(apply(first, point), false);
    assert.deepEqual(doc.machineSound(first).parameters[0].points[2], { x: 0.75, y: 0.5 });
    assert.deepEqual(doc.machineSound(second), sibling);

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

test(
  'Machine UDO edits enforce the private row and edit-code scope through WASM',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const doc = new BlueProject(createRequire(import.meta.url)('../target/node/blue_data_wasm.js'));
    t.after(() => doc.close());
    const definition = (multiplier) => `<udo><style>CLASSIC</style><opcodeName>Gain</opcodeName>
      <outTypes>k</outTypes><inTypes>k</inTypes><codeBody>kIn xin
      xout kIn * ${multiplier}</codeBody><comments/></udo>`;
    const withUdo = (at, multiplier, enabled) =>
      voice(at)
        .replace('<instrument type=', `<instrument editEnabled="${enabled}" type=`)
        .replace('kGain = &lt;gain&gt;', 'kGain Gain &lt;gain&gt;')
        .replace(
          '</instrument>',
          `<opcodeList>${definition(multiplier)}</opcodeList></instrument>`,
        );
    const xml = readFileSync(fixture, 'utf8')
      .replace('</soundLayer>', withUdo(0, 2, false) + withUdo(1, 3, true) + '</soundLayer>')
      .replace('</blueData>', `<opcodeList>${definition(1)}</opcodeList></blueData>`);
    assert.ok(doc.load(xml, 'private-udos.blue', 'private-udos').ok);
    const targets = () =>
      doc
        .scoreObjectPropertiesTargets()
        .filter(({ kind }) => kind === 'machine')
        .map(({ id }) => id);
    const [first, second] = targets();
    const patch = (target, edit) => {
      const { document, revision } = doc.patch(null, {});
      return {
        document,
        revision,
        target,
        op: { type: 'machine', edit: { type: 'opcode', edit } },
      };
    };
    const apply = (target, edit) => doc.applySoundObject(patch(target, edit));
    const [local] = doc.machineSound(first).opcodes;
    const originalSibling = doc.machineSound(second).opcodes;
    const projectOpcodes = doc.projectOpcodeState().opcodes;
    const firstEdit = { kind: 'edit', id: local.id, code: 'kIn xin\nxout kIn * 4' };
    const baseline = doc.saveXml();
    assert.throws(() => apply(first, firstEdit), /enable edit code/i);
    assert.equal(doc.saveXml(), baseline);
    {
      const { document, revision } = doc.patch(null, {});
      assert.equal(
        doc.applySoundObject({
          document,
          revision,
          target: first,
          op: {
            type: 'machine',
            edit: {
              type: 'setConfiguration',
              output: 'AUDIO',
              scoreMode: 'CSOUND_SCORE',
              language: 'PYTHON',
              editEnabled: true,
            },
          },
        }),
        true,
      );
    }
    const before = doc.saveXml();
    assert.throws(() => apply(first, ['remove', local.id]));
    assert.throws(
      () => apply(first, { kind: 'edit', id: originalSibling[0].id, code: 'xout 0' }),
      /missing udo in this machine/i,
    );
    assert.throws(() => apply(first, { kind: 'remove', id: local.id }), /refers to this UDO name/i);
    assert.equal(doc.saveXml(), before);
    assert.ok(apply(first, { kind: 'add' }));
    assert.ok(apply(first, { kind: 'add' }));
    const added = doc.machineSound(first).opcodes.slice(1);
    const ids = added.map((row) => row.id);
    for (const invalid of [
      [{ toJSON: () => ids[0] }],
      Object.assign([...ids], { toJSON: () => ids }),
      Object.defineProperty([...ids], 0, {
        get() {
          throw new Error('unexpected getter');
        },
      }),
    ]) {
      assert.throws(() => apply(first, { kind: 'removeMany', ids: invalid }), TypeError);
    }
    const removal = patch(first, { kind: 'removeMany', ids });
    assert.throws(() => doc.applySoundObject({ toJSON: () => removal }), TypeError);
    assert.throws(() => apply(first, { kind: 'removeMany', ids: [ids[0], originalSibling[0].id] }));
    assert.deepEqual(doc.machineSound(first).opcodes.slice(1), added);
    assert.ok(apply(first, { kind: 'moveMany', ids, direction: 'up' }));
    assert.deepEqual(doc.machineSound(first).opcodes.slice(0, 2), added);
    assert.ok(apply(first, { kind: 'removeMany', ids }));
    assert.equal(doc.saveXml(), before);
    const change = patch(first, firstEdit);
    assert.equal(doc.applySoundObject(change), true);
    assert.throws(() => doc.applySoundObject(change), /stale/i);
    assert.equal(apply(first, firstEdit), false);
    assert.equal(doc.machineSound(first).opcodes[0].id, local.id);
    assert.deepEqual(doc.machineSound(second).opcodes, originalSibling);
    assert.deepEqual(doc.projectOpcodeState().opcodes, projectOpcodes);
    const csd = await doc.compile();
    assert.match(csd, /xout kIn \* 4/);
    assert.match(csd, /xout kIn \* 3/);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'reopened.blue', 'private-udos-reopened').ok);
    assert.equal(doc.machineSound(targets()[0]).opcodes[0].code, firstEdit.code);
    assert.notEqual(doc.machineSound(targets()[0]).opcodes[0].id, local.id);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);
  },
);
