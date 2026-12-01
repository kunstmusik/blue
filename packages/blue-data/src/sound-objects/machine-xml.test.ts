import { describe, expect, it } from 'vite-plus/test';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import pathModule from 'node:path';
import { readProjectXml } from '../blue-data/xml-policy';
import type { JavaRuntimeClientContract } from '../java-runtime';
import { getNotes } from '../utilities/score';
import { readResourceXml } from '../resource-xml-policy';
import { Machine } from './machine';

const source = { kind: 'soundObject' as const, label: 'machine-resource.xml' };

const instrument = `<instrument type="blue.orchestra.BlueSynthBuilder" enabled="false" editEnabled="false">
  <name>Private name</name><comment> Private comment </comment>
  <globalOrc>  global orchestra\n</globalOrc><globalSco>  global score\n</globalSco>
  <instrumentText>  instrument code\n</instrumentText><alwaysOnInstrumentText> always on </alwaysOnInstrumentText>
  <graphicInterface editEnabled="true"/><parameterList/><opcodeList/>
</instrument>`;

function canonical({
  type = 'blue.soundObject.Machine',
  output = 'AUDIO',
  score = 'SCRIPT',
  language = 'PYTHON',
}: { type?: string; output?: string; score?: string; language?: string } = {}): string {
  return `<soundObject type="${type}">
    <name>Outer name</name><outputMode>${output}</outputMode>${instrument}
    <scoreGeneration mode="${score}" languageType="${language}">
      <code>  source code\n</code><noteText>  i1 0 1\n</noteText><commandLine> command </commandLine>
    </scoreGeneration><comment> Outer comment </comment>
  </soundObject>`;
}

function loadMachine(xml: string): Machine {
  const result = readResourceXml('soundObject', xml, source);
  expect(result.ok, JSON.stringify(result.diagnostics)).toBe(true);
  if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
  expect(result.value).toBeInstanceOf(Machine);
  return result.value as Machine;
}

describe('Machine XML acceptance', () => {
  it.each(['blue.soundObject.Machine', 'Machine'])('loads canonical type %s', (type) => {
    const machine = loadMachine(canonical({ type }));
    const template = machine.getBlueSynthBuilder();
    expect(machine.getName()).toBe('Outer name');
    expect(machine.getComment()).toBe(' Outer comment ');
    expect(template.getName()).toBe('Private name');
    expect(template.getComment()).toBe(' Private comment ');
    expect(template.isEnabled()).toBe(false);
    expect(template.isEditEnabled()).toBe(false);
    expect(template.getGraphicInterface().isEditEnabled()).toBe(true);
    expect(template.getInstrumentText()).toBe('  instrument code\n');
    expect(template.getGlobalOrc()).toBe('  global orchestra\n');
    expect(template.getGlobalSco()).toBe('  global score\n');
    expect(template.getAlwaysOnInstrumentText()).toBe(' always on ');
    expect(machine.getCode()).toBe('  source code\n');
    expect(machine.getNoteText()).toBe('  i1 0 1\n');
    expect(machine.getCommandLine()).toBe(' command ');
    expect(machine.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
  });

  it.each(
    ['AUDIO', 'SCORE', 'BOTH'].flatMap((output) =>
      ['CSOUND_SCORE', 'SCRIPT'].flatMap((score) =>
        ['PYTHON', 'JAVASCRIPT', 'CLOJURE', 'EXTERNAL'].map((language) => [
          output,
          score,
          language,
        ]),
      ),
    ),
  )('round-trips output %s independently of %s and %s', (output, score, language) => {
    const first = loadMachine(canonical({ output, score, language }));
    const serialized = first.saveAsXML().toXml();
    const second = loadMachine(serialized);
    expect(second.getOutputMode()).toBe(output);
    expect(second.getScoreMode()).toBe(score);
    expect(second.getLanguageType()).toBe(language);
    expect(second.getCode()).toBe('  source code\n');
    expect(second.getNoteText()).toBe('  i1 0 1\n');
    expect(second.getCommandLine()).toBe(' command ');
    expect(second.getBlueSynthBuilder().getInstrumentText()).toBe('  instrument code\n');
    expect(second.saveAsXML().toXml()).toBe(serialized);
  });

  it('accepts and retains empty score fields and comment', () => {
    const xml = canonical()
      .replace('<code>  source code\n</code>', '<code/>')
      .replace('<noteText>  i1 0 1\n</noteText>', '<noteText/>')
      .replace('<commandLine> command </commandLine>', '<commandLine/>')
      .replace('<comment> Outer comment </comment>', '<comment/>');
    const machine = loadMachine(xml);
    expect(machine.getCode()).toBe('');
    expect(machine.getNoteText()).toBe('');
    expect(machine.getCommandLine()).toBe('');
    expect(machine.getComment()).toBe('');
    const reloaded = loadMachine(machine.saveAsXML().toXml());
    expect(reloaded.getCode()).toBe('');
    expect(reloaded.getNoteText()).toBe('');
    expect(reloaded.getCommandLine()).toBe('');
    expect(reloaded.getComment()).toBe('');
  });

  it.each(['Sound', 'blue.soundObject.Sound'])(
    'converts legacy %s with plain instrument text to Audio',
    (type) => {
      const machine = loadMachine(
        `<soundObject type="${type}"><name>Old Sound</name><instrumentText>  out 0\n</instrumentText><comment> old comment </comment></soundObject>`,
      );
      expect(machine.getName()).toBe('Old Sound');
      expect(machine.getOutputMode()).toBe('AUDIO');
      expect(machine.getScoreMode()).toBe('SCRIPT');
      expect(machine.getLanguageType()).toBe('PYTHON');
      expect(machine.getCode()).toBe('');
      expect(machine.getComment()).toBe(' old comment ');
      expect(machine.getBlueSynthBuilder().getInstrumentText()).toBe('  out 0\n');
      expect(machine.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
    },
  );

  it.each(['Sound', 'blue.soundObject.Sound'])(
    'converts legacy %s with a nested instrument without merging names or locks',
    (type) => {
      const machine = loadMachine(
        `<soundObject type="${type}"><name>Old Sound</name>${instrument}<comment> outer </comment></soundObject>`,
      );
      expect(machine.getOutputMode()).toBe('AUDIO');
      expect(machine.getName()).toBe('Old Sound');
      expect(machine.getComment()).toBe(' outer ');
      expect(machine.getBlueSynthBuilder().getName()).toBe('Private name');
      expect(machine.getBlueSynthBuilder().isEnabled()).toBe(false);
      expect(machine.isEditEnabled()).toBe(false);
      expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
    },
  );

  it.each(['ObjectBuilder', 'blue.soundObject.ObjectBuilder'])(
    'converts legacy %s with historical language and independent locks',
    (type) => {
      const machine = loadMachine(`<soundObject type="${type}" editEnabled="false">
        <name>Old Builder</name><code>  score code\n</code><commandLine> run </commandLine>
        <isExternal>true</isExternal><graphicInterface editEnabled="true"/>
        <presetGroup name="Presets"/><comment> builder comment </comment>
      </soundObject>`);
      expect(machine.getName()).toBe('Old Builder');
      expect(machine.getOutputMode()).toBe('SCORE');
      expect(machine.getScoreMode()).toBe('SCRIPT');
      expect(machine.getLanguageType()).toBe('EXTERNAL');
      expect(machine.getCode()).toBe('  score code\n');
      expect(machine.getCommandLine()).toBe(' run ');
      expect(machine.getComment()).toBe(' builder comment ');
      expect(machine.isEditEnabled()).toBe(false);
      expect(machine.getGraphicInterface().isEditEnabled()).toBe(true);
      expect(machine.saveAsXML().getAttribute('type')).toBe('blue.soundObject.Machine');
    },
  );

  it.each([
    ['', 'PYTHON'],
    ['<isExternal>false</isExternal>', 'PYTHON'],
    ['<languageType>CLOJURE</languageType>', 'CLOJURE'],
    ['<languageType>JAVASCRIPT</languageType>', 'JAVASCRIPT'],
    ['<isExternal>true</isExternal><languageType>EXTERNAL</languageType>', 'EXTERNAL'],
  ])('applies documented ObjectBuilder language mapping for %s', (languageXml, expected) => {
    const machine = loadMachine(`<soundObject type="ObjectBuilder">${languageXml}</soundObject>`);
    expect(machine.getOutputMode()).toBe('SCORE');
    expect(machine.getLanguageType()).toBe(expected);
  });

  it('preserves the accepted historical Python syntax warning', () => {
    const result = readResourceXml(
      'soundObject',
      '<soundObject type="ObjectBuilder"><syntaxType>Python</syntaxType></soundObject>',
      source,
    );
    expect(result.ok).toBe(true);
    if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
    expect(result.value).toBeInstanceOf(Machine);
    expect(result.diagnostics).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ code: 'SL-H02', severity: 'warning', source }),
      ]),
    );
  });

  const valid = canonical();
  it.each([
    ['foreign type', canonical({ type: 'foreign.Machine' }), '@type'],
    ['missing output', valid.replace('<outputMode>AUDIO</outputMode>', ''), 'outputMode'],
    [
      'duplicate output',
      valid.replace(
        '<outputMode>AUDIO</outputMode>',
        '<outputMode>AUDIO</outputMode><outputMode>SCORE</outputMode>',
      ),
      'outputMode',
    ],
    ['invalid output', canonical({ output: 'MIXED' }), 'outputMode'],
    ['missing instrument', valid.replace(instrument, ''), 'instrument'],
    ['duplicate instrument', valid.replace(instrument, instrument + instrument), 'instrument'],
    [
      'missing scoreGeneration',
      valid.replace(/<scoreGeneration[\s\S]*?<\/scoreGeneration>/, ''),
      'scoreGeneration',
    ],
    [
      'duplicate scoreGeneration',
      valid.replace(
        '</scoreGeneration>',
        '</scoreGeneration><scoreGeneration mode="SCRIPT" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration>',
      ),
      'scoreGeneration',
    ],
    ['missing comment', valid.replace('<comment> Outer comment </comment>', ''), 'comment'],
    [
      'duplicate comment',
      valid.replace(
        '<comment> Outer comment </comment>',
        '<comment>1</comment><comment>2</comment>',
      ),
      'comment',
    ],
    [
      'unknown root attribute',
      valid.replace('type="blue.soundObject.Machine"', 'type="blue.soundObject.Machine" extra="1"'),
      '@extra',
    ],
    [
      'legacy root field',
      valid.replace('</soundObject>', '<instrumentText>lost</instrumentText></soundObject>'),
      'instrumentText',
    ],
    [
      'unknown root field',
      valid.replace('</soundObject>', '<mystery>lost</mystery></soundObject>'),
      'mystery',
    ],
    ['missing score mode', valid.replace('mode="SCRIPT" ', ''), 'mode'],
    ['invalid score mode', canonical({ score: 'SINGLE_NOTE' }), 'mode'],
    ['missing language', valid.replace(' languageType="PYTHON"', ''), 'languageType'],
    ['invalid language', canonical({ language: 'RUBY' }), 'languageType'],
    [
      'unknown score attribute',
      valid.replace('mode="SCRIPT"', 'mode="SCRIPT" other="1"'),
      '@other',
    ],
    ['missing code', valid.replace('<code>  source code\n</code>', ''), 'code'],
    ['missing noteText', valid.replace('<noteText>  i1 0 1\n</noteText>', ''), 'noteText'],
    [
      'missing commandLine',
      valid.replace('<commandLine> command </commandLine>', ''),
      'commandLine',
    ],
    ['duplicate code', valid.replace('<code>  source code\n</code>', '<code/><code/>'), 'code'],
    [
      'duplicate noteText',
      valid.replace('<noteText>  i1 0 1\n</noteText>', '<noteText/><noteText/>'),
      'noteText',
    ],
    [
      'duplicate commandLine',
      valid.replace('<commandLine> command </commandLine>', '<commandLine/><commandLine/>'),
      'commandLine',
    ],
    [
      'unknown score member',
      valid.replace('</scoreGeneration>', '<unknown/></scoreGeneration>'),
      'unknown',
    ],
    [
      'nested scalar content',
      valid.replace('<noteText>  i1 0 1\n</noteText>', '<noteText><value/></noteText>'),
      'noteText',
    ],
    [
      'conflicting builder language',
      '<soundObject type="ObjectBuilder"><isExternal>true</isExternal><languageType>PYTHON</languageType></soundObject>',
      'languageType',
    ],
    [
      'invalid builder language',
      '<soundObject type="ObjectBuilder"><languageType>RUBY</languageType></soundObject>',
      'languageType',
    ],
    [
      'unsupported builder syntax',
      '<soundObject type="ObjectBuilder"><syntaxType>Java</syntaxType></soundObject>',
      'syntaxType',
    ],
    [
      'conflicting Sound representations',
      `<soundObject type="Sound">${instrument}<instrumentText>different</instrumentText></soundObject>`,
      'instrumentText',
    ],
    [
      'conflicting BSB parameter forms',
      canonical().replace('<parameterList/>', '<parameterList/><bsbParameterList/>'),
      'parameterList',
    ],
  ])('rejects %s with a source-specific diagnostic', (_label, xml, field) => {
    const result = readResourceXml('soundObject', xml, source);
    expect(result.ok).toBe(false);
    expect(result).not.toHaveProperty('value');
    const diagnostic = result.diagnostics.find((item) => item.severity === 'error');
    expect(diagnostic).toBeDefined();
    expect(diagnostic!.source).toEqual(source);
    expect(diagnostic!.path).toContain('/soundObject');
    expect(`${diagnostic!.path} ${diagnostic!.member ?? ''}`).toContain(field);
    expect(diagnostic!.message).toBeTruthy();
    expect(diagnostic!.recovery).toBeTruthy();
  });
});

describe('legacy Machine project acceptance', () => {
  function deterministicRuntime(): {
    client: JavaRuntimeClientContract;
    requests: { method: string; request: unknown }[];
  } {
    const requests: { method: string; request: unknown }[] = [];
    // Original test events, chosen to exercise timing transformations and preserve pfields.
    const scoreText = 'i1 0 0.25 12345\ni1 0.5 0.5 23456\n';
    const client = {
      async evaluateJythonObjectBuilder(
        request: Parameters<JavaRuntimeClientContract['evaluateJythonObjectBuilder']>[0],
      ) {
        requests.push({ method: 'evaluateJythonObjectBuilder', request });
        return { ok: true, result: { scoreText } };
      },
      async evaluateJythonScoreObject(
        request: Parameters<JavaRuntimeClientContract['evaluateJythonScoreObject']>[0],
      ) {
        requests.push({ method: 'evaluateJythonScoreObject', request });
        return { ok: true, result: { scoreText } };
      },
      async evaluateClojureScoreObject(
        request: Parameters<JavaRuntimeClientContract['evaluateClojureScoreObject']>[0],
      ) {
        requests.push({ method: 'evaluateClojureScoreObject', request });
        return { ok: true, result: { scoreText, namespace: 'test' } };
      },
      async evaluateJythonInstrument(
        request: Parameters<JavaRuntimeClientContract['evaluateJythonInstrument']>[0],
      ) {
        requests.push({ method: 'evaluateJythonInstrument', request });
        return { ok: true, result: { instrumentText: 'outs 0, 0' } };
      },
      async processJythonNoteList(
        request: Parameters<JavaRuntimeClientContract['processJythonNoteList']>[0],
      ) {
        requests.push({ method: 'processJythonNoteList', request });
        return { ok: true, result: { notes: request.notes } };
      },
    } as unknown as JavaRuntimeClientContract;
    return { client, requests };
  }

  it.each([
    {
      path: '../../../../examples/soundObjects/lineObject.blue',
      expected: [
        ['1', 0, 8.71875],
        ['2', 0, 8.71875],
        ['3', 0, 8.734375],
      ],
      required: ['f1 0 16384 -7', 'f2 0 16384 -7', 'gkfreq', 'gkcutoff'],
    },
    {
      path: '../../../../examples/techniques/pvoc2.blue',
      expected: [
        ['1', 4, 18.2272727273],
        ['2', 1.0909090909090908, 18.2272727273],
        ['3', 4.454545454545453, 17.2727272727],
      ],
      required: ['opcode pan_gm2', 'ga_bluesub_Master_0', 'gk_blue_auto1', 'gk_blue_auto2'],
    },
  ])(
    'loads, renders, saves and reopens $path with baseline score and routing',
    ({ path, expected, required }) => {
      const original = readFileSync(pathModule.resolve(__dirname, path), 'utf8');
      const source = { kind: 'project' as const, label: path };
      const accepted = readProjectXml(original, source);
      expect(accepted.ok, JSON.stringify(accepted.diagnostics)).toBe(true);
      if (!accepted.ok) throw new Error(JSON.stringify(accepted.diagnostics));
      const first = accepted.value.toDiskCSD();
      const saved = accepted.value.saveToString();
      expect(saved).toContain('blue.soundObject.Machine');
      const reloaded = readProjectXml(saved, source);
      expect(reloaded.ok, JSON.stringify(reloaded.diagnostics)).toBe(true);
      if (!reloaded.ok) throw new Error(JSON.stringify(reloaded.diagnostics));
      const second = reloaded.value.toDiskCSD();
      expect(second).toBe(first);
      const score = first.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1];
      expect(score).toBeDefined();
      const notes = [...getNotes(score!)].slice(0, 3);
      expect(notes).toHaveLength(3);
      notes.forEach((note, index) => {
        expect(note.getPField(1)).toBe(expected[index][0]);
        expect(note.getStartTime()).toBeCloseTo(expected[index][1] as number, 9);
        expect(note.getSubjectiveDuration()).toBeCloseTo(expected[index][2] as number, 9);
      });
      for (const fragment of required) expect(first).toContain(fragment);
      if (path.endsWith('pvoc2.blue')) {
        const parameters = [
          ...first.matchAll(/\tinstr (\d+)\t;Param: ([^\n]+)\n([\s\S]*?)\tendin/g),
        ].map(([, id, name, body]) => ({
          id,
          name,
          channel: body.match(/(gk_blue_auto\d+) init p4/)?.[1],
        }));
        const baselineEnvelopes = [
          ['panning', 'b8e351f2c00b899856e2b01ca48e19fea797fc1fecc313d67454472a31860779'],
          ['timePointer', '252be64b2c2da947ba7b3eea4e12ea15065494d42a062fdb9872cb360a0fe059'],
          ['timePointer', '91375247362911ff7b4822c4246134e6a172dfa42c0f40ece874d3b174f597ef'],
          ['timePointer', 'ef25897b1efc664dc2d4a3e37af3ad128f393fc2097d5c8318250bcc2f927507'],
        ];
        const withHashes = parameters.map((parameter) => {
          const events = score!
            .split('\n')
            .filter((line) => new RegExp(`^i${parameter.id}\\s`).test(line))
            .map((line) => line.replace(/^i\d+/, 'i'))
            .join('\n');
          return { ...parameter, hash: createHash('sha256').update(events).digest('hex') };
        });
        expect(withHashes.map(({ name, hash }) => [name, hash]).sort()).toEqual(
          baselineEnvelopes.sort(),
        );
        const instrument = first.match(/\tinstr 1\t;PVOC Player\n([\s\S]*?)\tendin/)?.[1];
        expect(instrument).toContain(
          `kpan\t= ${withHashes.find((entry) => entry.name === 'panning')?.channel}`,
        );
        const firstTime = withHashes.find(
          (entry) =>
            entry.hash === '252be64b2c2da947ba7b3eea4e12ea15065494d42a062fdb9872cb360a0fe059',
        );
        expect(instrument).toContain(`ktime\t= ${firstTime?.channel}`);
      }
    },
  );

  it.each([
    '../../../../examples/soundObjects/objectBuilder.blue',
    '../../../../examples/soundObjects/objectBuilder2.blue',
    '../../../../examples/techniques/surfaces.blue',
    '../../../../examples/pieces/stevenYi/04_phenomena/phenomena.blue',
  ])('retains every Machine across canonical save/reload for %s', (projectPath) => {
    const original = readFileSync(pathModule.resolve(__dirname, projectPath), 'utf8');
    const projectSource = { kind: 'project' as const, label: projectPath };
    const loaded = readProjectXml(original, projectSource);
    expect(loaded.ok, JSON.stringify(loaded.diagnostics)).toBe(true);
    if (!loaded.ok) throw new Error(JSON.stringify(loaded.diagnostics));
    expect(loaded.value.usesJavaRuntime()).toBe(true);
    const originalCount = [
      ...original.matchAll(/type=['"]blue\.soundObject\.(?:Sound|ObjectBuilder)['"]/g),
    ].length;
    expect(originalCount).toBeGreaterThan(0);
    const saved = loaded.value.saveToString();
    expect([...saved.matchAll(/type="blue\.soundObject\.Machine"/g)]).toHaveLength(originalCount);
    const reloaded = readProjectXml(saved, projectSource);
    expect(reloaded.ok, JSON.stringify(reloaded.diagnostics)).toBe(true);
    if (!reloaded.ok) throw new Error(JSON.stringify(reloaded.diagnostics));
    expect(reloaded.value.usesJavaRuntime()).toBe(true);
    expect(reloaded.value.saveToString()).toBe(saved);
  });

  it.each([
    {
      path: '../../../../examples/soundObjects/objectBuilder.blue',
      required: ['instr 1', 'outs', 'f1 0 8193 10 1'],
    },
    {
      path: '../../../../examples/soundObjects/objectBuilder2.blue',
      required: ['gi_fm_table', 'ftgen', 'outs'],
    },
    {
      path: '../../../../examples/techniques/surfaces.blue',
      required: [
        'opcode yiEnvelope',
        'opcode blueEffect0',
        'instr BlueMixer',
        'ga_bluesub_Master_0',
      ],
    },
    {
      path: '../../../../examples/pieces/stevenYi/04_phenomena/phenomena.blue',
      required: [
        'opcode yiEnvelope',
        'opcode getFrequency',
        'instr BlueMixer',
        'ga_bluesub_Master_0',
      ],
    },
  ])(
    'renders and rerenders $path with the same runtime requests and synthetic notes',
    async ({ path, required }) => {
      const original = readFileSync(pathModule.resolve(__dirname, path), 'utf8');
      const projectSource = { kind: 'project' as const, label: path };
      const accepted = readProjectXml(original, projectSource);
      expect(accepted.ok, JSON.stringify(accepted.diagnostics)).toBe(true);
      if (!accepted.ok) throw new Error(JSON.stringify(accepted.diagnostics));

      const firstRuntime = deterministicRuntime();
      const first = await accepted.value.toDiskCSDAsync(undefined, firstRuntime.client);
      const saved = accepted.value.saveToString();
      const reopened = readProjectXml(saved, projectSource);
      expect(reopened.ok, JSON.stringify(reopened.diagnostics)).toBe(true);
      if (!reopened.ok) throw new Error(JSON.stringify(reopened.diagnostics));
      const secondRuntime = deterministicRuntime();
      const second = await reopened.value.toDiskCSDAsync(undefined, secondRuntime.client);

      expect(firstRuntime.requests.length).toBeGreaterThan(0);
      expect(firstRuntime.requests.map(({ method }) => method)).toContain(
        'evaluateJythonObjectBuilder',
      );
      for (const { method, request } of firstRuntime.requests) {
        if (!method.startsWith('evaluate') || method === 'evaluateJythonInstrument') continue;
        const source = request as { code: string; blueDuration: number };
        expect(source.code.trim()).not.toBe('');
        expect(Number.isFinite(source.blueDuration)).toBe(true);
        expect(source.blueDuration).toBeGreaterThan(0);
      }
      expect(secondRuntime.requests).toEqual(firstRuntime.requests);
      expect(second).toBe(first);
      for (const fragment of required) expect(first).toContain(fragment);
      const score = first.match(/<CsScore>([\s\S]*?)<\/CsScore>/)?.[1];
      expect(score).toBeDefined();
      const notes = [...getNotes(score!)];
      expect(notes.some((note) => note.getPField(4) === '12345')).toBe(true);
      expect(notes.some((note) => note.getPField(4) === '23456')).toBe(true);
      expect(
        notes
          .filter((note) => ['12345', '23456'].includes(note.getPField(4) ?? ''))
          .every((note) => note.getPField(1) === '1'),
      ).toBe(true);
    },
  );
});
