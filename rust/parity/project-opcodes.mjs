import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compilePair } from './exercise.mjs';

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
}

function snapshot(project) {
  const save = () => project.saveToString();
  const opcodes = project
    .getOpcodeList()
    .getOpcodes()
    .map((opcode) => ({
      name: opcode.getName(),
      style: opcode.getStyle(),
      outTypes: opcode.getOutTypes(),
      inputs: opcode.getStyle() === 'MODERN' ? opcode.getInputArguments() : opcode.getInTypes(),
      code: opcode.getCode(),
      comments: opcode.getComments(),
    }));
  return { opcodes, xml: save(), csd: compilePair(project, save) };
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
  let previous = before;
  const steps = edits.map(({ index, code, comments }) => {
    const opcode = project.getOpcodeList().getOpcode(index);
    if (code !== undefined) opcode.setCode(code);
    if (comments !== undefined) opcode.setComments(comments);
    const next = snapshot(project);
    const changed = next.xml !== previous.xml;
    const codeChanged = next.opcodes[index].code !== previous.opcodes[index].code;
    for (const key of ['toCSD', 'toDiskCSD']) {
      assert.equal(next.csd[key] !== previous.csd[key], codeChanged, key);
    }
    previous = next;
    return { changed, ...next };
  });
  assert.deepEqual(
    steps.map(({ changed }) => changed),
    [true, false, true, true],
  );
  const reopened = snapshot(reload(previous.xml));
  assert.deepEqual(reopened, previous);
  return { before, steps, reopened };
}
