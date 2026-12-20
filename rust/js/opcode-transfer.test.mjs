import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import {
  BlueProject,
  formatOpcodeDefinitionSource,
  parseCsoundOpcodes,
  parseOpcodeXml,
  writeOpcodeXml,
} from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};
const loadBindings = () => createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
const fixture = (name) => readFileSync(new URL('../fixtures/' + name, import.meta.url), 'utf8');

const csound = [
  'opcode ExchangeGain,a,a',
  'aSignal xin',
  'xout aSignal * 0.5',
  'endop',
  '',
  'opcode ExchangeGain(kSignal):k',
  'xout kSignal * 0.25',
  'endop',
].join('\n');
const authored = {
  name: 'ArchiveNote',
  style: 'MODERN',
  outTypes: '',
  inputs: 'iValue',
  code: 'print iValue\n',
  comments: '  Preserve λ & comments\rwith indentation\t  ',
};

test('UDO insertion wrapper validates detached definition records before serialization', () => {
  const received = [];
  const project = new BlueProject({
    Project: class {
      applyProjectOpcodeDefinition(value) {
        received.push(JSON.parse(value));
        return true;
      }
      free() {}
    },
  });
  const patch = (definitions) => ({
    document: 'test',
    revision: 0,
    edit: { kind: 'insert', definitions },
  });
  const lazy = {
    ...authored,
    get code() {
      throw new Error('a getter must not run');
    },
  };
  const listGetter = Object.defineProperty([authored], 0, {
    get() {
      throw new Error('an array getter must not run');
    },
  });
  for (const definitions of [
    null,
    [undefined],
    [{ ...authored, code: { toJSON: () => authored.code } }],
    [lazy],
    listGetter,
    Object.assign([authored], { toJSON: () => [authored] }),
    Array(1),
  ]) {
    assert.throws(() => project.applyProjectOpcodeDefinition(patch(definitions)), TypeError);
  }
  assert.deepEqual(received, []);
  assert.equal(project.applyProjectOpcodeDefinition(patch([authored])), true);
  assert.deepEqual(received, [patch([authored])]);
  project.close();
});

test('standalone UDO XML and Csound helpers round-trip supported definitions', options, () => {
  const bindings = loadBindings();
  const xml = writeOpcodeXml(bindings, authored);
  assert.deepEqual(parseOpcodeXml(bindings, xml), authored);
  assert.match(xml, /<comments>.*λ &amp; comments/);
  const [classic, modern] = parseCsoundOpcodes(bindings, csound);
  assert.deepEqual(
    [classic, modern].map(({ name, style, outTypes, inputs }) => [name, style, outTypes, inputs]),
    [
      ['ExchangeGain', 'CLASSIC', 'a', 'a'],
      ['ExchangeGain', 'MODERN', 'k', 'kSignal'],
    ],
  );
  for (const definition of [classic, modern]) {
    assert.deepEqual(parseOpcodeXml(bindings, writeOpcodeXml(bindings, definition)), definition);
  }
  assert.match(formatOpcodeDefinitionSource(bindings, modern), /^opcode ExchangeGain\(kSignal\):k/);
  assert.match(
    formatOpcodeDefinitionSource(bindings, authored),
    /^opcode ArchiveNote\(iValue\):void/,
  );
  assert.throws(() => parseCsoundOpcodes(bindings, csound + '\nopcode Unfinished,0,0'));
  assert.throws(() => parseCsoundOpcodes(bindings, '; no declarations'));
  assert.throws(() => parseOpcodeXml(bindings, xml + xml));

  for (const invalid of [
    null,
    Object.values(authored),
    { ...authored, id: 'not-a-transfer-key' },
    { ...authored, style: 'modern' },
    { ...authored, comments: undefined },
    { ...authored, comments: 'invalid\u0000XML' },
  ]) {
    const raw = JSON.stringify(invalid);
    assert.throws(() => bindings.writeOpcodeXml(raw));
    assert.throws(() => bindings.formatOpcodeDefinitionSource(raw));
  }
  for (const invalid of [false, { toString: () => xml }]) {
    assert.throws(() => bindings.parseOpcodeXml(invalid), /string/i);
    assert.throws(() => bindings.parseCsoundOpcodes(invalid), /string/i);
  }
  const spoofedJson = { toString: () => JSON.stringify(authored) };
  assert.throws(() => bindings.writeOpcodeXml(spoofedJson), /string/i);
  assert.throws(() => bindings.formatOpcodeDefinitionSource(spoofedJson), /string/i);
});

test('transfers overloads atomically into project and instrument UDO lists', options, async (t) => {
  const bindings = loadBindings();
  const project = new BlueProject(bindings);
  const instrumentProject = new BlueProject(bindings);
  t.after(() => {
    project.close();
    instrumentProject.close();
  });
  assert.ok(project.load(fixture('project-udos.blue'), 'project-udos.blue', 'udo-transfer').ok);
  assert.ok(
    instrumentProject.load(
      fixture('instrument-udos.blue'),
      'instrument-udos.blue',
      'instrument-udo-transfer',
    ).ok,
  );
  const definitions = parseCsoundOpcodes(bindings, csound);
  const before = project.projectOpcodeState();
  const {
    document,
    revision,
    opcodes: [first, second],
  } = before;
  const initialXml = project.saveXml();
  const pending = project.compile();
  for (const rejected of [
    [],
    [authored, { ...authored, comments: 'Duplicate second row' }],
    [authored, { ...authored, inputs: null }],
  ]) {
    assert.throws(() =>
      project.applyProjectOpcodeDefinition({
        document,
        revision,
        edit: { kind: 'insert', definitions: rejected },
      }),
    );
  }
  assert.deepEqual(project.projectOpcodeState(), before);
  assert.equal(project.saveXml(), initialXml);
  await pending;

  const superseded = project.compile();
  const command = { document, revision, edit: { kind: 'insert', definitions, after: first.id } };
  assert.equal(project.applyProjectOpcodeDefinition(command), true);
  await assert.rejects(superseded, { name: 'AbortError' });
  assert.throws(() => project.applyProjectOpcodeDefinition(command), /stale/i);
  const added = project.projectOpcodeState();
  assert.equal(added.revision, revision + 1);
  const [preceding, classic, modern, following] = added.opcodes;
  assert.deepEqual([preceding, following], [first, second]);
  assert.equal(new Set(added.opcodes.map(({ id }) => id)).size, 4);
  const fields = ({ id: _id, ...definition }) => definition;
  assert.deepEqual([fields(classic), fields(modern)], definitions);
  project.close();

  const [target, sibling] = instrumentProject.instrumentTargets();
  const local = instrumentProject.instrumentOpcodeState(target.id);
  const siblingRows = instrumentProject.instrumentOpcodeState(sibling.id).opcodes;
  const inserted = instrumentProject.applyArrangement({
    document: local.document,
    revision: local.revision,
    op: { type: 'opcode', target: target.id, edit: { kind: 'insert', definitions } },
  });
  assert.deepEqual(inserted, { action: 'opcode', target: target.id });
  const rows = instrumentProject.instrumentOpcodeState(target.id).opcodes;
  assert.deepEqual(rows.slice(0, 1), local.opcodes);
  assert.deepEqual(rows.slice(1).map(fields), definitions);
  assert.deepEqual(instrumentProject.instrumentOpcodeState(sibling.id).opcodes, siblingRows);
});

test(
  'effect insertion aliases select exact rows only inside their originating batch',
  options,
  (t) => {
    const bindings = loadBindings();
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.ok(
      project.load(
        fixture('mixer-insert-study.blue'),
        'mixer-insert-study.blue',
        'effect-udo-transfer',
      ).ok,
    );
    const master = project.mixerSnapshot().channels.find(({ kind }) => kind === 'master');
    const target = master.pre[0].id;
    const sibling = master.post[0].id;
    const before = project.effectOpcodeState(target);
    const siblingRows = project.effectOpcodeState(sibling).opcodes;
    const xml = project.saveXml();
    const definitions = parseCsoundOpcodes(bindings, csound).map((definition, index) => ({
      ...definition,
      name: ['ExchangeAudio', 'ExchangeControl'][index],
    }));
    const opcode = (edit) => ({ type: 'opcode', edit });
    const apply = (edits) =>
      project.applyMixer({
        document: before.document,
        revision: project.revision(),
        op: { type: 'editEffect', target, edits },
      });
    const insert = opcode({ kind: 'insert', after: before.opcodes[0].id, definitions });
    for (const id of ['effect-opcode@0', 'effect-opcode@0:2', 'effect-opcode@1:0']) {
      assert.throws(() => apply([insert, opcode({ kind: 'remove', id })]));
    }
    assert.deepEqual(project.effectOpcodeState(target), before);
    assert.equal(project.saveXml(), xml);
    assert.equal(
      apply([
        insert,
        opcode({ kind: 'edit', id: 'effect-opcode@0:1', comments: 'Only the second imported row' }),
        opcode({ kind: 'insert', after: 'effect-opcode@0:0', definitions: [authored] }),
        opcode({ kind: 'move', id: 'effect-opcode@2:0', to: 0 }),
      ]),
      true,
    );
    assert.throws(() => apply([opcode({ kind: 'remove', id: 'effect-opcode@0:1' })]));
    const after = project.effectOpcodeState(target);
    assert.equal(after.revision, before.revision + 1);
    assert.deepEqual(
      after.opcodes.map(({ name }) => name),
      ['ArchiveNote', 'PreScale', 'ExchangeAudio', 'ExchangeControl'],
    );
    assert.equal(after.opcodes[3].comments, 'Only the second imported row');
    assert.equal(after.opcodes[2].comments, '');
    assert.deepEqual(project.effectOpcodeState(sibling).opcodes, siblingRows);
  },
);
