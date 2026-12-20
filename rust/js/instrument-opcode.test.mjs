import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/instrument-udos.blue', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

test(
  'instrument UDO edits retain the owning assignment and leave other lists independent',
  options,
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.ok(
      project.load(readFileSync(fixture, 'utf8'), 'instrument-udos.blue', 'instrument-udos').ok,
    );

    const [generic, bsb] = project.instrumentTargets();
    const root = project.projectOpcodeState();
    const initialGeneric = project.instrumentOpcodeState(generic.id);
    const initialBsb = project.instrumentOpcodeState(bsb.id);
    const [authored] = initialGeneric.opcodes;
    const [bsbOpcode] = initialBsb.opcodes;
    assert.deepEqual(
      [root.opcodes[0].name, authored.name, bsbOpcode.name],
      ['ToneGain', 'ToneGain', 'ToneGain'],
    );
    assert.equal(new Set([root.opcodes[0].id, authored.id, bsbOpcode.id]).size, 3);
    assert.equal(initialGeneric.document, root.document);
    assert.equal(initialBsb.revision, root.revision);

    const patch = (op) => ({
      document: root.document,
      revision: project.revision(),
      op,
    });
    const apply = (target, edit) =>
      project.applyArrangement(patch({ type: 'opcode', target, edit }));
    const xml = project.saveXml();
    const csd = await project.compile();
    const pending = project.compile();
    assert.equal(apply(generic.id, { kind: 'edit', id: authored.id, code: authored.code }), null);
    assert.throws(() => apply(generic.id, { kind: 'edit', id: bsbOpcode.id, code: 'xout 0' }));
    assert.throws(() => apply(generic.id, { kind: 'remove', id: root.opcodes[0].id }));
    assert.throws(
      () => apply(bsb.id, { kind: 'edit', id: bsbOpcode.id, code: { toJSON: () => 'xout 0' } }),
      TypeError,
    );
    const disguised = {
      type: 'opcode',
      target: bsb.id,
      edit: { kind: 'edit', id: bsbOpcode.id, code: { toJSON: () => 'xout 0' } },
    };
    for (const op of [
      { ...disguised, type: Object('opcode') },
      { toJSON: () => disguised },
      {
        ...disguised,
        get type() {
          return this.seen ? 'opcode' : ((this.seen = true), 'other');
        },
      },
    ]) {
      assert.throws(() => project.applyArrangement(patch(op)), TypeError);
    }
    let reads = 0;
    assert.throws(
      () =>
        project.applyArrangement(
          patch({
            target: bsb.id,
            get type() {
              return ++reads === 1 ? 'opcode' : 'remove';
            },
          }),
        ),
      TypeError,
    );
    assert.equal(project.revision(), root.revision);
    assert.throws(() => project.instrumentOpcodeState(1), TypeError);
    assert.throws(() => project.instrumentOpcodeState('1'));
    assert.deepEqual(project.instrumentOpcodeState(generic.id), initialGeneric);
    assert.equal(project.saveXml(), xml);
    assert.equal(await pending, csd);

    const interfaceBefore = project.bsbInterface(bsb.id);
    const command = patch({
      type: 'opcode',
      target: bsb.id,
      edit: { kind: 'edit', id: bsbOpcode.id, code: 'xout aSignal * 2' },
    });
    const superseded = project.compile();
    assert.deepEqual(project.applyArrangement(command), { action: 'opcode', target: bsb.id });
    await assert.rejects(superseded, { name: 'AbortError' });
    assert.throws(() => project.applyArrangement(command), /stale/i);
    assert.deepEqual(project.bsbInterface(bsb.id), interfaceBefore);
    assert.deepEqual(project.projectOpcodeState().opcodes, root.opcodes);
    assert.deepEqual(project.instrumentOpcodeState(generic.id).opcodes, [authored]);
    assert.deepEqual(project.instrumentOpcodeState(bsb.id).opcodes, [
      { ...bsbOpcode, code: 'xout aSignal * 2' },
    ]);

    const copied = project.applyArrangement(
      patch({
        type: 'paste',
        insertAfter: bsb.id,
        clipboard: project.copyInstrument(generic.id),
      }),
    );
    const [copiedOpcode] = project.instrumentOpcodeState(copied.target).opcodes;
    assert.notEqual(copiedOpcode.id, authored.id);
    assert.deepEqual(copiedOpcode, { ...authored, id: copiedOpcode.id });
    assert.deepEqual(
      apply(copied.target, { kind: 'edit', id: copiedOpcode.id, comments: 'Copy alone' }),
      { action: 'opcode', target: copied.target },
    );
    assert.deepEqual(project.instrumentOpcodeState(generic.id).opcodes, [authored]);
    assert.deepEqual(project.instrumentOpcodeState(copied.target).opcodes, [
      { ...copiedOpcode, comments: 'Copy alone' },
    ]);
  },
);

test(
  'raw instrument opcode binding rejects malformed commands and mismatched owners',
  options,
  (t) => {
    const { Project } = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const raw = new Project();
    t.after(() => raw.free());
    assert.ok(
      JSON.parse(
        raw.loadXml(readFileSync(fixture, 'utf8'), 'instrument-udos.blue', 'raw-local-udos'),
      ).ok,
    );
    const [generic, bsb] = JSON.parse(raw.instrumentTargets());
    const initial = raw.instrumentOpcodeState(generic.id);
    const {
      document,
      revision,
      opcodes: [opcode],
    } = JSON.parse(initial);
    const [foreign] = JSON.parse(raw.instrumentOpcodeState(bsb.id)).opcodes;
    const input = {
      document,
      revision,
      op: {
        type: 'opcode',
        target: generic.id,
        edit: { kind: 'edit', id: opcode.id, code: opcode.code },
      },
    };
    const xml = raw.saveXml();
    for (const invalid of [
      { ...input, op: { ...input.op, target: bsb.id } },
      { ...input, op: { ...input.op, target: generic.arrangementId } },
      { ...input, op: { ...input.op, edit: { ...input.op.edit, id: foreign.id } } },
      { ...input, op: { ...input.op, edit: ['edit', opcode.id, opcode.code] } },
      { ...input, op: { ...input.op, edit: { ...input.op.edit, name: null } } },
      { ...input, op: { ...input.op, edit: { kind: 'restore', id: opcode.id } } },
      { ...input, op: { ...input.op, source: bsb.id } },
      { ...input, op: ['opcode', generic.id, input.op.edit] },
      [document, revision, input.op],
    ]) {
      assert.throws(() => raw.applyArrangement(JSON.stringify(invalid)));
    }
    assert.throws(() => raw.instrumentOpcodeState({ toString: () => generic.id }), /string/i);
    assert.throws(() =>
      raw.applyArrangement(
        JSON.stringify(input).replace('"kind":"edit"', '"kind":"edit","kind":"edit"'),
      ),
    );
    assert.equal(raw.applyArrangement(JSON.stringify(input)), 'null');
    assert.equal(raw.instrumentOpcodeState(generic.id), initial);
    assert.equal(raw.saveXml(), xml);
  },
);
