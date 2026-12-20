import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

export function projectOpcodeCases({ add }) {
  const xml = readFileSync(new URL('../fixtures/project-udos.blue', import.meta.url), 'utf8');
  const modernCode = '\tkAdjusted = kLevel - kOffset\r\n\r\n  xout kAdjusted\n\n';
  const withVoid = xml.replace(
    '</opcodeList>',
    '<udo><style>MODERN</style><opcodeName>LogValue</opcodeName><outTypes>()</outTypes><inputArguments>iValue</inputArguments><codeBody>print iValue</codeBody></udo></opcodeList>',
  );
  add('project UDO overload text edits', withVoid, {
    projectOpcodeSteps: [
      { index: 1, code: modernCode, comments: ' Comparison: λ < level & gain.\rNext\tline.\n' },
      { index: 1, code: modernCode },
      { index: 0, comments: '' },
      { index: 0, code: '\taSignal, kGain xin\n\n  xout aSignal * kGain * 0.5\n\n' },
    ],
  });
  add('project UDO definition commands', withVoid, {
    projectOpcodeSteps: [
      {
        edit: { kind: 'add', style: 'CLASSIC', after: 0 },
        order: [0, null, 1, 2],
        createdName: 'newOpcode',
      },
      {
        edit: { kind: 'add' },
        order: [0, 1, 2, 3, null],
        createdName: 'newOpcode2',
      },
      {
        edit: {
          kind: 'edit',
          id: 1,
          name: 'ShapeSignal',
          inputs: 'ak',
          outTypes: 'a',
          code: 'aSignal, kGain xin\nxout aSignal * kGain',
          comments: '  Authored together.\nSecond line.  ',
        },
      },
      {
        edit: {
          kind: 'edit',
          id: 2,
          name: 'ShiftLevel',
          inputs: 'kValue, kBias, kScale',
          outTypes: 'k, k',
          code: 'xout kValue + kBias, kValue * kScale',
        },
      },
      {
        edit: { kind: 'duplicate', id: 2 },
        order: [0, 1, 2, null, 3, 4],
        createdName: 'ShiftLevelCopy',
      },
      { edit: { kind: 'move', id: 3, to: 0 }, order: [3, 0, 1, 2, 4, 5] },
      { edit: { kind: 'move', id: 0, to: 0 } },
      {
        edit: { kind: 'edit', id: 0, name: 'line\nbreak', comments: 'Must not be committed' },
        reject: true,
      },
      {
        edit: { kind: 'edit', id: 0, inputs: 'xValue:z', comments: 'Must not be committed' },
        reject: true,
      },
      { edit: { kind: 'move', id: 0, to: 6 }, reject: true },
      { edit: { kind: 'remove', id: 3 }, order: [0, 1, 2, 4, 5] },
    ],
  });
  add('project UDO style conversion and generated source', withVoid, {
    projectOpcodeSteps: [
      { edit: { kind: 'convert', id: 0, style: 'MODERN' } },
      { edit: { kind: 'convert', id: 1, style: 'CLASSIC' } },
      { edit: { kind: 'convert', id: 1, style: 'CLASSIC' } },
      { edit: { kind: 'edit', id: 0, inputs: 'aSignal, kGain = 1' } },
      { edit: { kind: 'convert', id: 0, style: 'CLASSIC' }, reject: true },
      {
        edit: {
          kind: 'edit',
          id: 1,
          code: 'kLevel, kOffset xin ; preserve this inline comment\nxout kLevel + kOffset',
        },
      },
      { edit: { kind: 'convert', id: 1, style: 'MODERN' }, reject: true },
      { edit: { kind: 'edit', id: 2, inputs: '', code: 'prints "Message"' } },
      { edit: { kind: 'convert', id: 2, style: 'CLASSIC' } },
      { edit: { kind: 'convert', id: 2, style: 'MODERN' } },
    ],
  });
}

export function opcodeListReference(list) {
  const definitions = list.getOpcodes();
  const opcodes = definitions.map((opcode) => ({
    name: opcode.getName(),
    style: opcode.getStyle(),
    outTypes: opcode.getOutTypes(),
    inputs: opcode.getStyle() === 'MODERN' ? opcode.getInputArguments() : opcode.getInTypes(),
    code: opcode.getCode(),
    comments: opcode.getComments(),
  }));
  return {
    opcodes,
    source: definitions.map((opcode) => opcode.generateCode()),
  };
}

function snapshot(project) {
  const save = () => project.saveToString();
  return {
    ...opcodeListReference(project.getOpcodeList()),
    xml: save(),
    csd: compilePair(project, save),
  };
}

export function applyReferenceDefinition(
  list,
  { edit, createdName },
  { OpcodeDefinition, convertToClassic, convertToModern },
) {
  switch (edit.kind) {
    case 'add': {
      const opcode = new OpcodeDefinition();
      opcode.setName(createdName);
      opcode.setStyle(edit.style ?? 'MODERN');
      if (opcode.getStyle() === 'CLASSIC') opcode.setInTypes('0');
      list.addOpcodeAt(
        edit.after === undefined ? list.size() : edit.after + 1,
        OpcodeDefinition.loadFromXML(opcode.saveAsXML()),
      );
      break;
    }
    case 'edit': {
      const opcode = list.getOpcode(edit.id);
      if (edit.name !== undefined) opcode.setName(edit.name);
      if (edit.outTypes !== undefined) opcode.setOutTypes(edit.outTypes);
      if (edit.inputs !== undefined) {
        if (opcode.getStyle() === 'MODERN') opcode.setInputArguments(edit.inputs);
        else opcode.setInTypes(edit.inputs);
      }
      if (edit.code !== undefined) opcode.setCode(edit.code);
      if (edit.comments !== undefined) opcode.setComments(edit.comments);
      assert(list.replaceOpcodeAt(edit.id, OpcodeDefinition.loadFromXML(opcode.saveAsXML())));
      break;
    }
    case 'convert': {
      const opcode = list.getOpcode(edit.id);
      if (edit.style === opcode.getStyle()) break;
      if (edit.style === 'MODERN') convertToModern(opcode);
      else convertToClassic(opcode);
      assert(list.replaceOpcodeAt(edit.id, OpcodeDefinition.loadFromXML(opcode.saveAsXML())));
      break;
    }
    case 'duplicate': {
      const copy = list.getOpcode(edit.id).deepCopy();
      copy.setName(createdName);
      list.addOpcodeAt(edit.id + 1, copy);
      break;
    }
    case 'move':
      assert(list.moveOpcode(edit.id, edit.to));
      break;
    case 'remove':
      assert(list.removeOpcodeAt(edit.id));
      break;
    default:
      throw new Error('Unknown project UDO definition case ' + edit.kind);
  }
}

// Use the live TypeScript opcode setters and generator behind Electron.
export function projectOpcodeReference(project, edits, reload) {
  const before = snapshot(project);
  assert.deepEqual(
    before.opcodes.map(({ name, style, outTypes, inputs }) => [name, style, outTypes, inputs]),
    [
      ['AdjustLevel', 'CLASSIC', 'a', 'ak'],
      ['AdjustLevel', 'MODERN', 'k', 'kLevel, kOffset'],
      ['LogValue', 'MODERN', '', 'iValue'],
    ],
  );
  const reference = referenceRequire('index.js');
  const list = project.getOpcodeList();
  let previous = before;
  const steps = edits.map((step) => {
    const { index, code, comments, edit, reject } = step;
    if (edit) {
      // Native authoring rejects these commands before applying a model mutation.
      if (!reject) applyReferenceDefinition(list, step, reference);
    } else {
      const opcode = list.getOpcode(index);
      if (code !== undefined) opcode.setCode(code);
      if (comments !== undefined) opcode.setComments(comments);
    }
    const next = snapshot(project);
    const changed = next.xml !== previous.xml;
    if (!edit) {
      const codeChanged = next.opcodes[index].code !== previous.opcodes[index].code;
      for (const key of ['toCSD', 'toDiskCSD']) {
        assert.equal(next.csd[key] !== previous.csd[key], codeChanged, key);
      }
    }
    previous = next;
    return { changed, ...next };
  });
  const expectedChanges = {
    add: [true, true, true, true, true, true, false, false, false, false, true],
    convert: [true, true, false, true, false, true, false, true, true, true],
    text: [true, false, true, true],
  };
  assert.deepEqual(
    steps.map(({ changed }) => changed),
    expectedChanges[edits[0].edit?.kind ?? 'text'],
  );
  const reopened = snapshot(reload(previous.xml));
  assert.deepEqual(reopened, previous);
  return { before, steps, reopened };
}
