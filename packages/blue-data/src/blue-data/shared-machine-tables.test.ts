import { describe, expect, it } from 'vite-plus/test';
import { compileMachineTables } from './shared-machine-tables';

describe('Machine table source preparation', () => {
  it('allocates table names in distinct namespaces and rewrites both instrument placeholders', () => {
    const orchestra =
      'giWave_<INSTR_ID> ftgen 0, 0, 32, 10, 1\n' +
      'giSweep_<INSTR_NAME> ftgen 0, 0, 32, -24, giWave_<INSTR_ID>, -.25, .25';
    const voice = 'aWave oscili 1, 330, giSweep_<INSTR_NAME>\nout aWave';
    const first = compileMachineTables(orchestra, voice, 'first');
    const second = compileMachineTables(orchestra, voice, 'second');
    expect(first.startup).toBe(
      'giBlueMachineTable_first_0 ftgen 0, 0, 32, 10, 1\n' +
        'giBlueMachineTable_first_1 ftgen 0, 0, 32, -24, giBlueMachineTable_first_0, -.25, .25',
    );
    expect(first.body).toBe('aWave oscili 1, 330, giBlueMachineTable_first_1\nout aWave');
    expect(second.startup).toBe(first.startup.replaceAll('first', 'second'));
    expect(second.body).toBe(first.body.replaceAll('first', 'second'));
  });

  it('normalizes comments and continuations while keeping string filename markers literal', () => {
    const path = 'sound//mix;room,034.wav';
    const orchestra = '/* Header */\n' + 'giFile ftgen 0, 0, 0, 1, "' + path + '", 0.1, 0, 1';
    const voice = [
      '/* start of voice */ iLowest = .3',
      'giPrivate ftgen 0, 0, 32, -24, giFile, iLowest, 1\\',
      '  ; Copy and rescale the startup table',
      'tableiw 99, 1, giPrivate  // Set channel mask',
      'iHandle = giPrivate /* A read-only alias */',
      'aWave oscili 1, 330, iHandle',
      'outs aWave, aWave',
    ].join('\r\n');
    const prepared = compileMachineTables(orchestra, voice, 'sample');
    expect(prepared.startup).toBe(
      'giBlueMachineTable_sample_0 ftgen 0, 0, 0, 1, "' + path + '", 0.1, 0, 1',
    );
    expect(prepared.files).toEqual([{ path, skipSeconds: 0.1 }]);
    expect(prepared.body).toBe(
      [
        'iLowest = .3',
        'iMachineOwnTable0 ftgentmp 0, 0, 32, -24, giBlueMachineTable_sample_0, iLowest, 1',
        'tableiw 99, 1, iMachineOwnTable0',
        'iHandle = iMachineOwnTable0',
        'aWave oscili 1, 330, iHandle',
        'outs aWave, aWave',
      ].join('\n'),
    );
  });

  it.each(['i1', 'gi1', 'i<INSTR_ID>', 'gi<INSTR_NAME>'])('binds i-rate table %s', (name) => {
    expect(
      compileMachineTables('', `${name} ftgen 0, 0, 32, 2, 1\ntableiw 2, 1, ${name}`, 'owner').body,
    ).toBe('iMachineOwnTable0 ftgentmp 0, 0, 32, 2, 1\ntableiw 2, 1, iMachineOwnTable0');
  });

  it('preserves comment markers and identifiers inside multiline strings', () => {
    const literal =
      'SNote = {{ ;@blue-example\n/* iMachineOwnTable0 */\ni1 ftgen 0, 0, 32, 2, 1\n}}';
    expect(compileMachineTables('', literal, 'owner').body).toBe(literal);
  });

  it('omits fixed length and RAW files from deferred sample validation', () => {
    const orchestra =
      'giFixed ftgen 0, 0, 512, 1, "example.wav", 1, 0, 1\n' +
      'giRaw ftgen 0, 0, 0, 1, "example.raw", 1, -1, 1';
    expect(compileMachineTables(orchestra, '', 'file').files).toEqual([]);
  });

  it.each([
    ['giOne ftgen 1, 0, 256, 2, 1', /automatic numbering/],
    ['giOne ftgen 0, 1, 256, 2, 1', /zero start time/],
    ['giOne ftgen 0, 0, 256, 2, gk_blue_auto0', /finite constants/],
    ['giOne ftgen 0, 0, 256, 24, giProjectTable, 0, 1', /earlier table/],
    ['giOne ftgen 0, 0, 0, 1, SFile, 0, 0, 0', /literal filename/],
    ['giOne ftgen 0, 0, 0, 1, "sample.wav", -1, 0, 0', /nonnegative skip time/],
    ['giOne ftgen 0, 0, 3e99, 2, 1', /bounded integer/],
    ['giOne ftgen 0, 0, 256, 2, 1,\ngkGain init 0.5', /malformed/],
    ['gkGain init 0.5', /standalone/],
  ] as const)('rejects unsupported startup source %j', (source, message) => {
    expect(() => compileMachineTables(source, '', 'owner')).toThrow(message);
  });

  it.each([
    ['tableiw 1, 2, giStartup', /directly/],
    ['iTable ftgen 0, 0, 32, 2, 1\niAlias = iTable\ntableiw 1, 2, iAlias', /directly/],
    ['iTable ftgen 0, 0, 32, 2, 1\ntableiw 1, 32, iTable', /within the private table/],
    ['iTable ftgen 0, 0, 32, 2, 1\ntableiw 1, iIndex, iTable', /literal index/],
    ['iTable ftgen 0, 0, 32, 2, 1\niTable = 42', /cannot be reassigned/],
    ['iTab_<INSTR_ID> ftgen 0, 0, 32, 2, 1\niTab_<INSTR_ID> = 42', /cannot be reassigned/],
    ['iTable ftgen 0, 0, 32, 2, 1\nlabel: iAnother, iTable someOpcode 0', /cannot be reassigned/],
    ['label: tableiw 1, 2, giStartup', /directly/],
    ['iAlias = giTable\ngiTable ftgen 0, 0, 32, 2, 1', /used before its allocation/],
    ['giStartup ftgen 0, 0, 32, 2, 1', /distinct i-rate/],
    ['iTable ftgentmp 0, 0, 32, 1, "sample.wav", 0, 0, 1', /unsupported generator/],
    ['iMachineOwnTable1 ftgen 0, 0, 32, 2, 1', /reserved table variable/],
    [';@blue-fake-declaration', /metadata/],
  ] as const)('rejects unsupported voice table source %j', (source, message) => {
    expect(() => compileMachineTables('giStartup ftgen 0, 0, 32, 2, 1', source, 'owner')).toThrow(
      message,
    );
  });
});
