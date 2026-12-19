import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { GenericInstrument, readProjectXml } = referenceRequire('index.js');

// Alias the original assignments by their authored IDs and bind new aliases at
// creation. Renumbered targets are used through their original aliases.
export function arrangementCases({ add, canonical }) {
  const voice = [
    '<instrumentAssignment arrangementId="7" isEnabled="true">',
    '<instrument type="blue.orchestra.GenericInstrument">',
    '<name>Sine</name><instrumentText>; second Sine</instrumentText>',
    '<opcodeList><udo><opcodeName>ArrangeGain</opcodeName><inTypes>a</inTypes>',
    '<outTypes>a</outTypes><codeBody>ain xin&#10;xout ain * 0.5</codeBody></udo></opcodeList>',
    '</instrument></instrumentAssignment>',
  ].join('');
  const preserved =
    '<instrumentAssignment arrangementId="Py" isEnabled="false"><instrument type="blue.orchestra.PythonInstrument"><name>Keep Me</name><instrumentText># retained source</instrumentText></instrument></instrumentAssignment>';
  const xml = canonical.replace('</arrangement>', voice + preserved + '</arrangement>');
  add('arrangement assignment edits, Generic text and detached paste', xml, {
    arrangementSteps: [
      { op: { type: 'add' }, remember: 'new', outcome: 'add' },
      {
        edit: {
          target: '7',
          text: 'aLead oscili 0.1, p4\naOut ArrangeGain aLead\nouts aOut, aOut',
          comment: 'Edits & notes\n\twith indentation',
          globalOrc: 'giVoice<INSTR_NAME> init 1',
          globalSco: '; instrument <INSTR_ID>',
        },
      },
      { op: { type: 'rename', target: '7', name: 'New & Lead' }, outcome: 'rename' },
      { op: { type: 'renumber', target: '7', id: ' 4 ' }, outcome: 'renumber' },
      { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: 'disable' },
      { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: null },
      {
        op: { type: 'paste', insertAfter: '1' },
        copy: '7',
        // Electron's unified-library insertion fills the available numeric gap.
        pasteId: '2',
        remember: 'paste',
        outcome: 'paste',
      },
      { op: { type: 'rename', target: '7', name: 'Source only' }, outcome: 'rename' },
      { op: { type: 'remove', target: '7' }, outcome: 'remove' },
      { op: { type: 'remove', target: 'new' }, outcome: 'remove' },
      { op: { type: 'setEnabled', target: 'paste', enabled: false }, outcome: 'disable' },
      { op: { type: 'setEnabled', target: 'paste', enabled: true }, outcome: 'enable' },
    ],
  });
}

export function arrangementReference(name, xml, steps, inspect, load) {
  const input = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(input.ok, JSON.stringify(input.diagnostics));
  const project = input.value;
  const arrangement = project.getArrangement();
  const aliases = new Map(arrangement.getArrangement().map((a) => [a.arrangementId, a]));
  const snapshot = (p) => ({
    targets: inspect(p),
    xml: p.saveToString(),
    csd: compilePair(p, () => p.saveToString()),
  });
  const before = snapshot(project);
  const snapshots = steps.map(({ op, edit, copy, pasteId, remember, outcome }) => {
    const prior = project.saveToString();
    if (edit) {
      const instrument = aliases.get(edit.target).instr;
      assert.ok(instrument instanceof GenericInstrument);
      instrument.setText(edit.text);
      instrument.setComment(edit.comment);
      instrument.setGlobalOrc(edit.globalOrc);
      instrument.setGlobalSco(edit.globalSco);
    } else {
      const target = aliases.get(op.target);
      switch (op.type) {
        case 'add': {
          const id = arrangement.getNextInstrumentId();
          arrangement.addInstrument(new GenericInstrument());
          aliases.set(
            remember,
            arrangement.getArrangement().find((a) => a.arrangementId === id),
          );
          break;
        }
        case 'rename':
          target.instr.setName(op.name);
          break;
        case 'renumber':
          assert.ok(
            arrangement.updateAssignment(target.arrangementId, { nextArrangementId: op.id }),
          );
          break;
        case 'setEnabled':
          assert.equal(
            arrangement.updateAssignment(target.arrangementId, { enabled: op.enabled }),
            outcome !== null,
          );
          break;
        case 'paste': {
          const index = arrangement.getArrangement().indexOf(aliases.get(op.insertAfter));
          assert.ok(index >= 0);
          const id = arrangement.addInstrumentAtIndex(
            aliases.get(copy).instr.deepCopy(),
            index + 1,
            pasteId,
          );
          aliases.set(
            remember,
            arrangement.getArrangement().find((a) => a.arrangementId === id),
          );
          break;
        }
        case 'remove':
          assert.equal(arrangement.removeInstrumentById(target.arrangementId), target.instr);
          break;
        default:
          assert.fail('Unknown arrangement fixture edit ' + op.type);
      }
    }
    const current = snapshot(project);
    assert.equal(current.xml !== prior, outcome !== null);
    return { ...current, outcome: edit ? 'text' : outcome };
  });
  const reopened = snapshot(load(snapshots.at(-1).xml));
  const { outcome: _outcome, ...final } = snapshots.at(-1);
  assert.deepEqual(reopened, final);
  return {
    report: { ok: input.ok, diagnostics: input.diagnostics },
    arrangement: { before, steps: snapshots, reopened, diagnostics: [] },
  };
}
