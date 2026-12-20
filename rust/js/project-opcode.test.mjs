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
