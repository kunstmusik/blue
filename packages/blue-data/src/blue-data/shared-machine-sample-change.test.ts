import { describe, expect, it } from 'vite-plus/test';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { prepareSharedMachineInstrument } from './shared-machine-plan';
import { prepareMachineSampleChange } from './shared-machine-sample-change';
import { machineTableRegistry } from './shared-machine-table-bank';

const sampleSource = 'giSample ftgen 0, 0, 0, -1, "<Sample>", .125, 0, 1';
const startupBase = {
  csdText: '<CsInstruments>\n</CsInstruments>',
  midiInstrumentTargets: [],
  blueX7Bindings: [],
};

function addSampleWidget(model: BlueSynthBuilder, name: string, filename: string) {
  const widget = new BSBFileSelector();
  widget.id = `w_${name}`;
  widget.objectName = name;
  widget.fileName = filename;
  widget.stringChannelEnabled = false;
  model.getGraphicInterface().getRootGroup().addChild(widget);
  return widget;
}

function startBank(globalOrc = sampleSource) {
  const model = new BlueSynthBuilder();
  model.setName('Sampler');
  model.setGlobalOrc(globalOrc);
  model.setInstrumentText(
    'SLabel = "giSample giBlueMachineTable_mt1_0"\n' +
      'iCopy ftgen 0, 0, 32, -24, giSample, 0, 1\n' +
      'aOut oscili .1, 220, giSample\nouts aOut, aOut',
  );
  const file = addSampleWidget(model, 'Sample', 'first.wav');
  const otherFile = addSampleWidget(model, 'Other', 'other.wav');
  const tables = machineTableRegistry(undefined);
  tables.bind(
    'owner',
    model.getName(),
    model.generateGlobalOrc()!,
    model.generateInstrument(),
    model,
  );
  const cold = tables.finish(startupBase, 'startup');
  return { model, file, otherFile, cold, bank: cold.startup.machineTables![0]! };
}

describe('shared Machine sample changes', () => {
  it('stages only the new sample and binds subsequent definitions without changing startup', () => {
    const { model, file, cold, bank } = startBank();
    const setup = {
      csdText: cold.startup.csdText,
      dependencySignature: cold.startupDependencySignature,
    };
    const initial = prepareSharedMachineInstrument(
      model,
      null,
      { ...setup, machineTables: [bank] },
      'owner',
    ).definition;
    expect(prepareMachineSampleChange(bank, model, 'swap1')).toBeUndefined();

    file.setPresetValue('C:\\Samples\\A; mix, room.wav');
    expect(() =>
      prepareSharedMachineInstrument(model, null, { ...setup, machineTables: [bank] }, 'owner'),
    ).toThrow(/reopen project audio/i);
    const update = prepareMachineSampleChange(bank, model, 'swap1')!;
    const alias = 'giBlueMachineTable_mt1_0_sample_swap1';
    expect(update.declarations).toBe(
      alias + ' ftgen 0, 0, 0, -1, "C:/Samples/A; mix, room.wav", .125, 0, 1',
    );
    expect(update.files).toEqual([
      { path: 'C:/Samples/A; mix, room.wav', skipSeconds: 0.125, channel: 1 },
    ]);
    expect(file.fileName).toBe('C:\\Samples\\A; mix, room.wav');
    expect(model.getGlobalOrc()).toBe(sampleSource);
    expect(update.bank.startup).toBe(bank.startup);
    expect(update.bank.files).toBe(bank.files);
    expect(prepareMachineSampleChange(update.bank, model, 'swap2')).toBeUndefined();

    const edited = prepareSharedMachineInstrument(
      model,
      null,
      { ...setup, machineTables: [update.bank] },
      'owner',
    ).definition;
    expect(edited.key).not.toBe(initial.key);
    expect(edited.dependencySignature).toBe(initial.dependencySignature);
    expect(edited.body).toBe(
      [
        'SLabel = "giSample giBlueMachineTable_mt1_0"',
        'iMachineOwnTable0 ftgentmp 0, 0, 32, -24, ' + alias + ', 0, 1',
        'aOut oscili .1, 220, ' + alias,
        'outs aOut, aOut',
      ].join('\n'),
    );

    const warm = machineTableRegistry([update.bank]).finish(startupBase, 'startup');
    expect(warm.startup.csdText).toBe(cold.startup.csdText);
    expect(warm.startupDependencySignature).toBe(cold.startupDependencySignature);

    file.setPresetValue('first.wav');
    const undo = prepareMachineSampleChange(update.bank, model, 'swap2')!;
    expect(undo.declarations).toBe('');
    expect(undo.files).toEqual([]);
    expect(undo.bank.sampleBinding).toBeUndefined();
    expect(
      prepareSharedMachineInstrument(model, null, { ...setup, machineTables: [undo.bank] }, 'owner')
        .definition,
    ).toEqual(initial);
  });

  it('keeps existing aliases when a second sample changes and restores one independently', () => {
    const { model, file, otherFile, bank } = startBank(
      sampleSource + '\ngiOther ftgen 0, 0, 0, 1, "<Other>", 0, 0, 1',
    );
    file.setPresetValue('second.wav');
    const first = prepareMachineSampleChange(bank, model, 'swap1')!;
    otherFile.setPresetValue('another.wav');
    const second = prepareMachineSampleChange(first.bank, model, 'swap2')!;
    expect(second.files).toEqual([{ path: 'another.wav', skipSeconds: 0, channel: 1 }]);
    expect(second.bank.sampleBinding?.aliases).toEqual({
      giBlueMachineTable_mt1_0: 'giBlueMachineTable_mt1_0_sample_swap1',
      giBlueMachineTable_mt1_1: 'giBlueMachineTable_mt1_1_sample_swap2',
    });
    file.setPresetValue('first.wav');
    const undoFirst = prepareMachineSampleChange(second.bank, model, 'swap3')!;
    expect(undoFirst.declarations).toBe('');
    expect(undoFirst.bank.sampleBinding?.aliases).toEqual({
      giBlueMachineTable_mt1_1: 'giBlueMachineTable_mt1_1_sample_swap2',
    });
  });

  it.each([
    ['a literal filename', sampleSource.replace('<Sample>', 'first.wav'), sampleSource],
    ['a different widget', sampleSource, sampleSource.replace('Sample>"', 'Other>"')],
    ['a fixed length', sampleSource.replace('0, -1', '32, -1')],
    ['a raw format', sampleSource.replace('.125, 0', '.125, -1')],
    ['another explicit format', sampleSource.replace('.125, 0', '.125, 2')],
    ['a widget fragment', sampleSource.replace('<Sample>', 'audio/<Sample>')],
    [
      'a startup GEN24 that reads the sample',
      sampleSource + '\ngiMask ftgen 0, 0, 32, -24, giSample, 0, 1',
    ],
    [
      'a non-GEN24 reference to the sample',
      sampleSource + '\ngiMask ftgen 0, 0, 32, 2, 1',
      sampleSource + '\ngiMask ftgen 0, 0, 32, 2, giSample',
    ],
    ['an edited skip value', sampleSource, sampleSource.replace('.125', '.25')],
    ['a negative channel', sampleSource.replace(/1$/, '-1')],
    ['a fractional channel', sampleSource.replace(/1$/, '1.5')],
    ['an edited channel', sampleSource, sampleSource.replace(/1$/, '2')],
    ['an edited generator', sampleSource, sampleSource.replace('-1,', '1,')],
    ['a new table', sampleSource, sampleSource + '\ngiTone ftgen 0, 0, 32, 10, 1'],
  ])('rejects %s', (_label, source, candidate = source) => {
    const { model, file, bank } = startBank(source);
    model.setGlobalOrc(candidate);
    file.setPresetValue('second.wav');
    expect(prepareMachineSampleChange(bank, model, 'swap1')).toBeUndefined();
  });

  it.each([
    'a"quoted.wav',
    'a.wav"\n#include "other.inc"',
    'a\nnew.wav',
    '\u0000a.wav',
    '\u2028a.wav',
    '$SAMPLE.wav',
    'path<#>.wav',
  ])('rejects unsafe sample filename %j', (path) => {
    const { model, file, bank } = startBank();
    file.setPresetValue(path);
    expect(prepareMachineSampleChange(bank, model, 'swap1')).toBeUndefined();
  });

  it('requires a stable identity on the file selector that supplies the candidate', () => {
    const { model, file, bank } = startBank();
    file.id = '';
    file.setPresetValue('second.wav');
    expect(prepareMachineSampleChange(bank, model, 'swap1')).toBeUndefined();
  });

  it('rejects invalid and reused namespaces for new declarations', () => {
    const { model, file, bank } = startBank();
    file.setPresetValue('second.wav');
    expect(prepareMachineSampleChange(bank, model, 'bad\nnamespace')).toBeUndefined();
    const update = prepareMachineSampleChange(bank, model, 'swapped')!;
    file.setPresetValue('third.wav');
    expect(prepareMachineSampleChange(update.bank, model, 'swapped')).toBeUndefined();
  });
});
