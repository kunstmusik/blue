import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/project-udos.blue', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

test(
  'project opcode edits target one overload and cancel compilation only on commit',
  options,
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.throws(() => project.projectOpcodeState(), /no project loaded/i);
    const report = project.load(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'udos');
    assert.ok(report.ok, JSON.stringify(report.diagnostics));

    const initial = project.projectOpcodeState();
    const [first, second] = initial.opcodes;
    assert.deepEqual(
      initial.opcodes.map(({ name, style, outTypes, inputs }) => [name, style, outTypes, inputs]),
      [
        ['AdjustLevel', 'CLASSIC', 'a', 'ak'],
        ['AdjustLevel', 'MODERN', 'k', 'kLevel, kOffset'],
      ],
    );
    assert.notEqual(first.id, second.id);
    project.projectOpcodeState().opcodes[1].code = 'Detached';
    assert.deepEqual(project.projectOpcodeState(), initial);

    const key = { document: initial.document, revision: initial.revision, id: second.id };
    const initialXml = project.saveXml();
    const csd = await project.compile();
    const pending = project.compile();
    assert.equal(project.applyProjectOpcode({ ...key, code: second.code }), false);
    for (const wrongType of [
      null,
      1,
      () => 'ignored',
      Symbol('ignored'),
      new Date(0),
      { toJSON: () => 'hidden' },
    ]) {
      assert.throws(() =>
        project.applyProjectOpcode({ ...key, code: 'otherwise valid', comments: wrongType }),
      );
    }
    assert.throws(() => project.applyProjectOpcode({ ...key, id: 'missing', comments: '' }));
    assert.throws(() =>
      project.applyProjectOpcode({ ...key, code: 'otherwise valid', comments: '\u0000' }),
    );
    assert.deepEqual(project.projectOpcodeState(), initial);
    assert.equal(project.saveXml(), initialXml);
    assert.equal(await pending, csd);

    const comments = '  Revised & annotated\n\tPreserve spacing.  ';
    const editing = project.compile();
    assert.equal(project.applyProjectOpcode({ ...key, comments }), true);
    await assert.rejects(editing, { name: 'AbortError' });
    assert.throws(() => project.applyProjectOpcode({ ...key, code: '' }), /stale/i);

    const afterComments = project.projectOpcodeState();
    assert.deepEqual(afterComments, {
      document: initial.document,
      revision: initial.revision + 1,
      opcodes: [first, { ...second, comments }],
    });
    const code = '  kAdjusted = kLevel\t- kOffset\n  xout kAdjusted  ';
    assert.equal(
      project.applyProjectOpcode({ ...key, revision: afterComments.revision, code, comments: '' }),
      true,
    );
    const edited = project.projectOpcodeState();
    assert.equal(edited.revision, afterComments.revision + 1);
    assert.deepEqual(edited.opcodes, [first, { ...second, code, comments: '' }]);

    const saved = project.saveXml();
    assert.ok(project.load(saved, 'reopened.blue', 'reopened-udos').ok);
    assert.equal(project.saveXml(), saved);
    const reopened = project.projectOpcodeState();
    assert.notEqual(reopened.document, initial.document);
    const textRows = ({ opcodes }) => opcodes.map(({ id: _id, ...row }) => row);
    assert.deepEqual(textRows(reopened), textRows(edited));
    assert.notEqual(reopened.opcodes[1].id, second.id);
    assert.throws(() => project.applyProjectOpcode({ ...key, code }), /wrong document/i);
  },
);

test('raw opcode binding rejects malformed JSON without changing project text', options, (t) => {
  const { Project } = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const raw = new Project();
  t.after(() => raw.free());
  const report = JSON.parse(
    raw.loadXml(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'raw-udos'),
  );
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const state = raw.projectOpcodeState();
  const { document, revision, opcodes } = JSON.parse(state);
  const id = opcodes[1].id;
  const key = { document, revision, id };
  const value = { ...key, code: 'xout kLevel' };
  const xml = raw.saveXml();

  for (const invalid of [
    null,
    [document, revision, id, value.code],
    key,
    { ...value, document: true },
    { ...value, revision: undefined },
    { ...value, revision: '0' },
    { ...value, revision: -1 },
    { ...value, revision: 0.5 },
    { ...value, revision: 0x100000000 },
    { ...value, id: null },
    { ...value, name: 'Renamed' },
    { ...value, code: null, comments: 'valid' },
    { ...value, comments: null },
    { ...value, code: [] },
    { ...value, comments: 1 },
    { ...value, comments: '\u0001' },
  ]) {
    assert.throws(() => raw.applyProjectOpcode(JSON.stringify(invalid)));
  }
  assert.throws(() =>
    raw.applyProjectOpcode(JSON.stringify(value).slice(0, -1) + ',"code":"duplicate"}'),
  );
  assert.throws(() => raw.applyProjectOpcode('{'));
  assert.equal(raw.projectOpcodeState(), state);
  assert.equal(raw.saveXml(), xml);

  assert.equal(raw.applyProjectOpcode(JSON.stringify({ ...key, code: opcodes[1].code })), false);
  assert.equal(raw.applyProjectOpcode(JSON.stringify(value)), true);
  const committed = JSON.parse(raw.projectOpcodeState());
  assert.equal(committed.revision, revision + 1);
  assert.deepEqual(committed.opcodes, [opcodes[0], { ...opcodes[1], code: value.code }]);
});

test(
  'project opcode definition commands preserve IDs and only abort compilation on commit',
  options,
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'definition').ok);
    const initial = project.projectOpcodeState();
    const {
      document,
      revision,
      opcodes: [classic, modern],
    } = initial;
    const apply = (edit) =>
      project.applyProjectOpcodeDefinition({
        document,
        revision: project.projectOpcodeState().revision,
        edit,
      });

    const xml = project.saveXml();
    const csd = await project.compile();
    const pending = project.compile();
    assert.equal(apply({ kind: 'edit', id: modern.id, inputs: modern.inputs }), false);
    assert.equal(apply({ kind: 'move', id: modern.id, to: 1 }), false);
    assert.throws(
      () => apply({ kind: 'edit', id: modern.id, name: 'bad name', code: 'xout 0' }),
      /identifier/i,
    );
    assert.throws(() => apply({ kind: 'move', id: modern.id, to: 2 }), /position/i);
    for (const edit of [
      ['remove', modern.id],
      null,
      { kind: 'move', id: modern.id, to: Infinity },
      { kind: 'add', after: { toJSON: () => modern.id } },
      { kind: 'add', style: undefined },
      { kind: 'remove', id: modern.id, toJSON: () => ({ kind: 'add' }) },
      { kind: 'remove', id: modern.id, [Symbol('extra')]: true },
    ]) {
      assert.throws(() => apply(edit), TypeError);
    }
    assert.deepEqual(project.projectOpcodeState(), initial);
    assert.equal(project.saveXml(), xml);
    assert.equal(await pending, csd);

    const superseded = project.compile();
    assert.equal(apply({ kind: 'duplicate', id: modern.id }), true);
    await assert.rejects(superseded, { name: 'AbortError' });
    const { opcodes: duplicated } = project.projectOpcodeState();
    const copy = duplicated[2];
    assert.deepEqual(duplicated.slice(0, 2), [classic, modern]);
    assert.notEqual(copy.id, modern.id);
    assert.deepEqual(copy, { ...modern, id: copy.id, name: 'AdjustLevelCopy' });
    assert.throws(
      () =>
        project.applyProjectOpcodeDefinition({
          document,
          revision,
          edit: { kind: 'remove', id: copy.id },
        }),
      /stale/i,
    );

    assert.equal(
      apply({
        kind: 'edit',
        id: copy.id,
        name: 'Shaped',
        outTypes: 'k',
        code: 'xout kLevel - kOffset',
      }),
      true,
    );
    assert.equal(apply({ kind: 'move', id: copy.id, to: 0 }), true);
    const { opcodes: reordered } = project.projectOpcodeState();
    assert.deepEqual(reordered, [
      { ...copy, name: 'Shaped', code: 'xout kLevel - kOffset' },
      classic,
      modern,
    ]);
    assert.equal(apply({ kind: 'remove', id: copy.id }), true);
    assert.throws(() => apply({ kind: 'remove', id: copy.id }), /no longer exists/i);
    assert.equal(apply({ kind: 'add', after: classic.id, style: 'CLASSIC' }), true);
    const committed = project.projectOpcodeState();
    assert.equal(committed.revision, revision + 5);
    const added = committed.opcodes[1];
    assert.notEqual(added.id, copy.id);
    assert.deepEqual(committed.opcodes, [
      classic,
      {
        id: added.id,
        name: 'newOpcode',
        style: 'CLASSIC',
        outTypes: '0',
        inputs: '0',
        code: '',
        comments: '',
      },
      modern,
    ]);
  },
);

test('raw opcode definition binding rejects malformed named commands atomically', options, (t) => {
  const { Project } = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const raw = new Project();
  t.after(() => raw.free());
  const report = JSON.parse(
    raw.loadXml(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'raw-definitions'),
  );
  assert.ok(report.ok, JSON.stringify(report.diagnostics));

  const state = raw.projectOpcodeState();
  const xml = raw.saveXml();
  const { document, revision, opcodes } = JSON.parse(state);
  const id = opcodes[0].id;
  const withEdit = (edit) => ({ document, revision, edit });
  const valid = withEdit({ kind: 'edit', id, outTypes: 'a' });
  for (const invalid of [
    null,
    [document, revision, valid.edit],
    { ...valid, id },
    { ...valid, revision: 0x100000000 },
    withEdit(null),
    withEdit(['remove', id]),
    withEdit({ kind: 'restore', id }),
    withEdit({ kind: 'add', style: null }),
    withEdit({ kind: 'add', style: 'modern' }),
    withEdit({ kind: 'add', after: null }),
    withEdit({ kind: 'edit', id }),
    withEdit({ kind: 'edit', id, name: 'Valid', inputs: null }),
    withEdit({ kind: 'edit', id, style: 'MODERN' }),
    withEdit({ kind: 'move', id, to: '1' }),
    withEdit({ kind: 'move', id, to: -1 }),
    withEdit({ kind: 'move', id, to: 0.5 }),
    withEdit({ kind: 'convert', id }),
    withEdit({ kind: 'convert', id, style: 'classic' }),
    withEdit({ kind: 'convert', id, style: null }),
    withEdit({ kind: 'convert', id, style: 'CLASSIC', code: '' }),
    withEdit({ kind: 'remove', id, code: '' }),
    { ...valid, document: 'another-document' },
  ]) {
    assert.throws(() => raw.applyProjectOpcodeDefinition(JSON.stringify(invalid)));
  }
  for (const field of ['kind', 'id', 'outTypes']) {
    const repeated =
      JSON.stringify(valid).slice(0, -2) +
      ',' +
      JSON.stringify(field) +
      ':' +
      JSON.stringify(valid.edit[field]) +
      '}}';
    assert.throws(() => raw.applyProjectOpcodeDefinition(repeated));
  }
  assert.equal(raw.applyProjectOpcodeDefinition(JSON.stringify(valid)), false);
  assert.equal(raw.projectOpcodeState(), state);
  assert.equal(raw.saveXml(), xml);
});

test(
  'formats detached UDO source without publishing or aborting compilation',
  options,
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    const raw = new bindings.Project();
    t.after(() => {
      project.close();
      raw.free();
    });

    const draft = {
      name: 'PreviewDraft',
      style: 'MODERN',
      outTypes: '()',
      inputs: 'kLevel = 1',
      code: '  printks "level", 0.25\n\n',
    };
    const formatted = 'opcode PreviewDraft(kLevel = 1):void\n      printks "level", 0.25\nendop';
    assert.equal(project.formatProjectOpcodeSource(draft), formatted);
    assert.equal(
      raw.formatProjectOpcodeSource(
        draft.name,
        draft.style,
        draft.outTypes,
        draft.inputs,
        draft.code,
      ),
      formatted,
    );
    assert.equal(
      raw.formatProjectOpcodeSource('Empty', 'CLASSIC', '', '0', ''),
      '\topcode Empty,0,0\n\n\n\n\tendop',
    );
    for (const fields of [
      [],
      [draft.name, 'modern', draft.outTypes, draft.inputs, draft.code],
      [true, draft.style, draft.outTypes, draft.inputs, draft.code],
      [draft.name, draft.style, draft.outTypes, null, draft.code],
      [draft.name, draft.style, draft.outTypes, draft.inputs, { toString: () => draft.code }],
    ]) {
      assert.throws(() => raw.formatProjectOpcodeSource(...fields), /style|strings/i);
    }

    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'source-draft').ok);
    const state = project.projectOpcodeState();
    const xml = project.saveXml();
    const csd = await project.compile();
    const pending = project.compile();
    for (const invalid of [
      null,
      Object.values(draft),
      { ...draft, name: undefined },
      { ...draft, style: 'invalid' },
      { ...draft, inputs: null },
      { ...draft, code: { toJSON: () => draft.code } },
      { ...draft, comments: '' },
    ]) {
      assert.throws(() => project.formatProjectOpcodeSource(invalid), TypeError);
    }
    assert.equal(project.formatProjectOpcodeSource(draft), formatted);
    assert.deepEqual(project.projectOpcodeState(), state);
    assert.equal(project.saveXml(), xml);
    assert.equal(await pending, csd);
  },
);

test('converts one overload and rejects a default-losing conversion', options, (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  t.after(() => project.close());
  assert.ok(project.load(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'conversion').ok);
  const before = project.projectOpcodeState();
  const [classic, modern] = before.opcodes;
  const apply = (edit) =>
    project.applyProjectOpcodeDefinition({
      document: before.document,
      revision: project.projectOpcodeState().revision,
      edit,
    });

  assert.equal(apply({ kind: 'convert', id: classic.id, style: 'MODERN' }), true);
  const after = project.projectOpcodeState();
  assert.deepEqual(after, {
    document: before.document,
    revision: before.revision + 1,
    opcodes: [
      {
        ...classic,
        style: 'MODERN',
        inputs: 'aSignal, kGain',
        code: 'aScaled = aSignal * kGain\nxout aScaled',
      },
      modern,
    ],
  });
  assert.equal(apply({ kind: 'convert', id: classic.id, style: 'MODERN' }), false);

  assert.equal(apply({ kind: 'edit', id: modern.id, inputs: 'kLevel, kOffset = 0' }), true);
  const defaulted = project.projectOpcodeState();
  const xml = project.saveXml();
  assert.throws(() => apply({ kind: 'convert', id: modern.id, style: 'CLASSIC' }), /default/i);
  assert.deepEqual(project.projectOpcodeState(), defaulted);
  assert.equal(project.saveXml(), xml);
});

test(
  'grouped UDO changes validate the full selection and invalidate only on publication',
  options,
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    assert.ok(project.load(readFileSync(fixture, 'utf8'), 'project-udos.blue', 'group').ok);
    const state = () => project.projectOpcodeState();
    const {
      document,
      opcodes: [first, second],
    } = state();
    const apply = (edit) =>
      project.applyProjectOpcodeDefinition({ document, revision: state().revision, edit });
    assert.ok(apply({ kind: 'duplicate', id: second.id }));
    const before = state();
    const copy = before.opcodes[2];
    const ids = [second.id, first.id];
    const pending = project.compile();
    for (const invalid of [
      null,
      Array(1),
      [null],
      [1],
      [{ toJSON: () => first.id }],
      Object.assign([...ids], { toJSON: () => [] }),
      Object.defineProperty([...ids], 0, {
        get() {
          throw new Error('unexpected getter');
        },
      }),
    ]) {
      assert.throws(() => apply({ kind: 'removeMany', ids: invalid }), TypeError);
    }
    for (const invalid of [[], [first.id, first.id], [first.id, 'missing']]) {
      assert.throws(() => apply({ kind: 'removeMany', ids: invalid }));
    }
    assert.throws(() => apply({ kind: 'moveMany', ids, direction: 'left' }));
    assert.equal(apply({ kind: 'moveMany', ids, direction: 'up' }), false);
    assert.deepEqual(state(), before);
    await pending;
    const superseded = project.compile();
    assert.ok(apply({ kind: 'moveMany', ids, direction: 'down' }));
    await assert.rejects(superseded, { name: 'AbortError' });
    assert.deepEqual(state().opcodes, [copy, first, second]);
    assert.equal(state().revision, before.revision + 1);
    assert.throws(
      () =>
        project.applyProjectOpcodeDefinition({
          document,
          revision: before.revision,
          edit: { kind: 'removeMany', ids },
        }),
      /stale/i,
    );
    assert.ok(apply({ kind: 'removeMany', ids }));
    assert.deepEqual(state().opcodes, [copy]);
    assert.throws(() => apply({ kind: 'removeMany', ids: [copy.id, first.id] }));
    const xml = project.saveXml();
    assert.ok(project.load(xml, 'reopened.blue', 'reopened').ok);
    assert.deepEqual(
      state().opcodes.map((o) => o.name),
      [copy.name],
    );
    assert.equal(project.saveXml(), xml);
  },
);
