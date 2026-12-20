import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { applyReferenceDefinition, opcodeListReference } from './project-opcodes.mjs';
import { referenceRequire } from './reference-build.mjs';

const reference = referenceRequire('index.js');
const {
  PythonInstrument,
  JavaScriptInstrument,
  BlueX7,
  decodeBankVoice,
  decodeSingleVoice,
  BlueSynthBuilder,
  GenericInstrument,
  Preset,
  readProjectXml,
} = reference;

// Alias the original assignments by their authored IDs and bind new aliases at
// creation. Renumbered targets are used through their original aliases.
export function arrangementCases({ add, canonical }) {
  const study = readFileSync(new URL('../fixtures/bsb-controls.blue', import.meta.url), 'utf8');
  const move = {
    type: 'moveWidgets',
    positions: [
      { widget: 'gain-control', x: 25, y: 18 },
      { widget: 'head', x: 130, y: 10 },
    ],
  };
  // Materialize the fixture's missing default mixer parameter IDs once so
  // every implementation starts with the same exact history snapshots.
  const seed = readProjectXml(study, { kind: 'project', label: 'BSB design' });
  assert.ok(seed.ok, JSON.stringify(seed.diagnostics));
  add('arrangement BSB design grid and nested geometry', seed.value.saveToString(), {
    arrangementSteps: [
      { edit: { type: 'setGrid', style: 'LINE', width: 8, height: 12, snap: true } },
      { edit: move },
      { edit: move, noop: true },
      { edit: { type: 'resize', widget: 'gain-control', width: 75 } },
      { edit: { type: 'resizeFrom', widget: 'gain-control', width: 80, x: 20, y: 18 } },
      {
        edit: {
          type: 'setProperty',
          widget: 'head',
          property: { type: 'label', value: 'Nested & measured' },
        },
      },
      {
        edit: {
          type: 'setProperty',
          widget: 'section',
          property: { type: 'titleEnabled', value: false },
        },
      },
      { edit: { type: 'removeWidgets', widgets: ['head'] } },
    ].map(({ edit, noop }) => ({
      op: { type: 'bsb', target: '1', edit },
      outcome: noop ? null : 'bsb',
    })),
  });
  add('arrangement BSB preset capture and recall', seed.value.saveToString(), {
    arrangementSteps: [
      { type: 'presets', edit: { kind: 'addPreset', parent: [], name: 'Capture', id: 'capture' } },
      { type: 'recall', preset: 'loud' },
      { type: 'presets', edit: { kind: 'update', id: 'loud' } },
      { type: 'presets', edit: { kind: 'synchronize' } },
      { type: 'recall', preset: 'capture' },
    ].map((edit) => ({ op: { type: 'bsb', target: '1', edit }, outcome: 'bsb' })),
  });
  const opcodeStudy = readFileSync(
    new URL('../fixtures/instrument-udos.blue', import.meta.url),
    'utf8',
  );
  const opcodeSeed = readProjectXml(opcodeStudy, { kind: 'project', label: 'Instrument UDOs' });
  assert.ok(opcodeSeed.ok, JSON.stringify(opcodeSeed.diagnostics));
  const local = (target, edit, spec = {}) => ({
    op: { type: 'opcode', target, edit },
    outcome: 'opcode',
    ...spec,
  });
  const copiedCode = 'aSignal xin\nxout aSignal * 0.875';
  add('arrangement instrument UDO ownership and aliases', opcodeSeed.value.saveToString(), {
    arrangementSteps: [
      local(
        '1',
        { kind: 'edit', id: 0, code: 'xout 0' },
        { opcodeOwner: '2', reject: true, outcome: null },
      ),
      local('1', { kind: 'edit', id: 0, code: 'aSignal xin\nxout aSignal * 0.625' }),
      local('2', {
        kind: 'edit',
        id: 0,
        code: 'xout aSignal * 2',
        comments: 'Independent BSB body',
      }),
      local('2', { kind: 'duplicate', id: 0 }, { createdName: 'ToneGainCopy' }),
      local('2', { kind: 'move', id: 1, to: 0 }),
      local('2', { kind: 'remove', id: 0 }),
      { op: { type: 'renumber', target: '1', id: '4' }, outcome: 'renumber' },
      {
        op: { type: 'paste', insertAfter: '2' },
        copy: '1',
        pasteId: '3',
        remember: 'copy',
        outcome: 'paste',
      },
      local('copy', { kind: 'edit', id: 0, code: copiedCode }),
      local('copy', { kind: 'edit', id: 0, code: copiedCode }, { outcome: null }),
    ],
  });
  const voice = [
    '<instrumentAssignment arrangementId="7" isEnabled="true">',
    '<instrument type="blue.orchestra.GenericInstrument">',
    '<name>Sine</name><instrumentText>; second Sine</instrumentText>',
    '<opcodeList><udo><opcodeName>ArrangeGain</opcodeName><inTypes>a</inTypes>',
    '<outTypes>a</outTypes><codeBody>ain xin&#10;xout ain * 0.5</codeBody></udo></opcodeList>',
    '</instrument></instrumentAssignment>',
  ].join('');
  add(
    'arrangement create BSB and convert a GenericInstrument with a local UDO',
    canonical.replace('</arrangement>', voice + '</arrangement>'),
    {
      arrangementSteps: [
        { op: { type: 'addBsb' }, remember: 'builder', outcome: 'add' },
        { op: { type: 'convertGenericToBsb', target: 'builder' }, reject: true, outcome: null },
        {
          edit: {
            target: '7',
            text: 'aLead oscili 0.1, p4\naOut ArrangeGain aLead\nouts aOut, aOut',
            comment: 'Converted & retained\n\tcomment',
            globalOrc: 'giBuilder init 1',
            globalSco: '; retained score',
          },
        },
        { op: { type: 'convertGenericToBsb', target: '7' }, outcome: 'convert' },
        { op: { type: 'convertGenericToBsb', target: '7' }, reject: true, outcome: null },
        { op: { type: 'rename', target: '7', name: 'Converted' }, outcome: 'rename' },
        { op: { type: 'rename', target: 'builder', name: 'Independent' }, outcome: 'rename' },
      ],
    },
  );
  const standalone =
    '<instrument type="blue.orchestra.GenericInstrument"><name>From file</name><instrumentText>; standalone</instrumentText><comment>Retain &amp; reload</comment></instrument>';
  add(
    'arrangement import after a row and replace a disabled builder',
    canonical.replace('</arrangement>', voice + '</arrangement>'),
    {
      arrangementSteps: [
        { op: { type: 'convertGenericToBsb', target: '7' }, outcome: 'convert' },
        { op: { type: 'setEnabled', target: '7', enabled: false }, outcome: 'disable' },
        {
          op: { type: 'importInstrument', insertAfter: '1', xml: standalone },
          remember: 'file',
          outcome: 'import',
        },
        {
          op: { type: 'importInstrument', insertAfter: '1', xml: '<udo/>' },
          reject: true,
          outcome: null,
        },
        { op: { type: 'replaceWithGeneric', target: '7' }, outcome: 'replace' },
        { op: { type: 'replaceWithGeneric', target: '7' }, outcome: null },
        { op: { type: 'rename', target: 'file', name: 'Separate voice' }, outcome: 'rename' },
      ],
    },
  );
  // Exercise history without invoking a script host on either side.
  for (const [language, text] of [
    ['Python', 'raise Exception("must stay inert")'],
    ['JavaScript', 'throw new Error("must stay inert")'],
  ]) {
    add('arrangement ' + language + ' instrument authoring', canonical, {
      arrangementSteps: [
        { op: { type: 'add' + language }, remember: 'script', outcome: 'add' },
        {
          edit: {
            target: 'script',
            text,
            globalOrc: '; authored orchestra',
            globalSco: '; authored score',
            comment: 'Separate & retained',
          },
        },
        { op: { type: 'rename', target: 'script', name: 'Script ' + language }, outcome: 'rename' },
      ],
    });
  }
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
  const includeOpcodes = steps.some(({ op }) => op?.type === 'opcode');
  const snapshot = (p) => ({
    targets: inspect(p),
    ...(includeOpcodes && {
      udoLists: {
        project: opcodeListReference(p.getOpcodeList()),
        instruments: p
          .getArrangement()
          .getArrangement()
          .filter(
            ({ instr }) =>
              instr instanceof GenericInstrument ||
              instr instanceof BlueSynthBuilder ||
              instr instanceof PythonInstrument ||
              instr instanceof JavaScriptInstrument,
          )
          .map(({ arrangementId, instr }) => ({
            arrangementId,
            ...opcodeListReference(instr.getOpcodeList()),
          })),
      },
    }),
    xml: p.saveToString(),
    // Never evaluate authored scripts in the reference builder.
    csd: p
      .getArrangement()
      .getArrangement()
      .some(
        ({ instr, enabled }) =>
          enabled && (instr instanceof PythonInstrument || instr instanceof JavaScriptInstrument),
      )
      ? {}
      : compilePair(p, () => p.saveToString()),
  });
  const before = snapshot(project);
  if (includeOpcodes) {
    for (const csd of Object.values(before.csd)) {
      assert.match(csd, /opcode ToneGain,a,a/);
      assert.match(csd, /opcode uniqueUDO0,a,a/);
      assert.match(csd, /opcode uniqueUDO1\(aSignal\):a/);
      assert.match(csd, /aWet uniqueUDO0 aDry/);
      assert.match(csd, /aWet uniqueUDO1 aDry/);
    }
  }
  const snapshots = steps.map((step) => {
    const { op, edit, copy, pasteId, remember, outcome, reject, createdName } = step;
    const prior = project.saveToString();
    if (edit && aliases.get(edit.target).instr instanceof BlueX7) {
      const instrument = aliases.get(edit.target).instr;
      instrument.setCsoundPostCode(edit.text);
      instrument.setComment(edit.comment);
    } else if (edit) {
      const instrument = aliases.get(edit.target).instr;
      assert.ok(
        instrument instanceof GenericInstrument ||
          instrument instanceof PythonInstrument ||
          instrument instanceof JavaScriptInstrument,
      );
      instrument.setText(edit.text);
      instrument.setComment(edit.comment);
      instrument.setGlobalOrc(edit.globalOrc);
      instrument.setGlobalSco(edit.globalSco);
    } else {
      const target = aliases.get(op.target);
      switch (op.type) {
        case 'blueX7': {
          const { instr } = target;
          const change = op.edit;
          switch (change.type) {
            case 'setControl':
              instr.applyFixedValue(change.key, change.value);
              break;
            case 'setEnvelopePoint': {
              const point = { rate: change.rate, level: change.level };
              if (change.operator === undefined) instr.setPitchEnvelopePoint(change.stage, point);
              else instr.setOperatorEnvelopePoint(change.operator, change.stage, point);
              break;
            }
            case 'importSysex': {
              const bytes = new Uint8Array(change.bytes);
              if (reject) assert.throws(() => decodeBankVoice(bytes, change.slot));
              else if (change.slot === undefined)
                instr.replaceVoice(decodeSingleVoice(bytes).voice);
              else {
                const { voice } = decodeBankVoice(bytes, change.slot);
                voice.common.operatorEnabled = [...instr.getVoice().common.operatorEnabled];
                instr.replaceVoice(voice);
              }
              break;
            }
            default:
              assert.fail('Unexpected BlueX7 fixture');
          }
          break;
        }
        case 'opcode':
          // The Rust authoring boundary rejects owner mismatches before mutation.
          if (!reject) {
            applyReferenceDefinition(
              target.instr.getOpcodeList(),
              { edit: op.edit, createdName },
              reference,
            );
          }
          break;
        case 'bsb': {
          const { instr } = target;
          const change = op.edit;
          const tree = instr.getGraphicInterface();
          switch (change.type) {
            case 'recall':
              assert.ok(instr.applyPreset(change.preset));
              break;
            case 'presets': {
              const group = instr.getPresetGroup();
              const { edit } = change;
              if (edit.kind === 'addPreset') {
                // Supply a shared ID in place of Electron's generated UUID.
                assert.deepEqual(edit.parent, []);
                assert.equal(group.presets.length, 0);
                const preset = new Preset();
                preset.updatePresets(tree);
                preset.setPresetName(edit.name);
                preset.uniqueId = edit.id;
                group.presets.push(preset);
                group.setCurrentPresetUniqueId(edit.id);
                group.setCurrentPresetModified(false);
              } else if (edit.kind === 'update') {
                group.findPresetByUniqueId(edit.id).updatePresets(tree);
                group.setCurrentPresetModified(false);
              } else {
                assert.equal(edit.kind, 'synchronize');
                group.synchronizePresets(tree);
              }
              break;
            }
            case 'setGrid':
              instr.setBsbGridSettings({
                enabled: change.style !== 'NONE',
                gridStyle: change.style,
                width: change.width,
                height: change.height,
                snapEnabled: change.snap,
              });
              break;
            case 'moveWidgets':
              for (const { widget, x, y } of change.positions) {
                const node = tree.findWidgetById(widget);
                node.x = x;
                node.y = y;
              }
              break;
            case 'resizeFrom':
              instr.updateWidgetProperties(change.widget, {
                knobWidth: change.width,
                x: change.x,
                y: change.y,
              });
              break;
            case 'resize':
              instr.updateWidgetProperties(change.widget, { knobWidth: change.width });
              break;
            case 'setProperty':
              instr.updateWidgetProperties(change.widget, {
                [change.property.type]: change.property.value,
              });
              break;
            case 'removeWidgets':
              for (const id of change.widgets) assert.ok(instr.removeWidget(id));
              break;
            default:
              assert.fail('Unknown designer fixture operation');
          }
          break;
        }
        case 'replaceWithGeneric':
          arrangement.replaceInstrument(target.arrangementId, new GenericInstrument());
          break;
        case 'importInstrument': {
          const result = reference.readResourceXml('instrument', op.xml, {
            kind: 'instrument',
            label: 'test.binstr',
          });
          assert.equal(result.ok, !reject);
          if (reject) break;
          const anchor = arrangement.getArrangement().indexOf(aliases.get(op.insertAfter));
          assert.ok(anchor >= 0);
          arrangement.addInstrumentAtIndex(result.value, anchor + 1);
          aliases.set(remember, arrangement.getArrangement()[anchor + 1]);
          break;
        }
        case 'convertGenericToBsb': {
          // Match Electron's snapshot-mixer-orchestra.ts conversion using live data classes.
          const current = target.instr;
          if (reject) {
            assert.ok(current instanceof BlueSynthBuilder);
            break;
          }
          assert.ok(current instanceof GenericInstrument);
          const next = new BlueSynthBuilder();
          next.setName(current.getName());
          next.setComment(current.getComment());
          next.setGlobalOrc(current.getGlobalOrc());
          next.setGlobalSco(current.getGlobalSco());
          next.setInstrumentText(current.getText());
          next.setOpcodeList(current.getOpcodeList());
          assert.ok(arrangement.replaceInstrument(target.arrangementId, next));
          break;
        }
        case 'addJavaScript':
        case 'addPython':
        case 'addBsb':
        case 'add': {
          const id = arrangement.getNextInstrumentId();
          const Type = {
            add: GenericInstrument,
            addBsb: BlueSynthBuilder,
            addPython: PythonInstrument,
            addJavaScript: JavaScriptInstrument,
          }[op.type];
          arrangement.addInstrument(new Type());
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
