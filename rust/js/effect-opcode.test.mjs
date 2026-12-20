import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from './index.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const fixture = new URL('../fixtures/mixer-insert-study.blue', import.meta.url);
const options = {
  skip:
    !existsSync(moduleUrl) && process.env.BLUE_WASM_REQUIRED !== '1' && 'Build Node bindings first',
};

const opcode = (edit) => ({ type: 'opcode', edit });

test('mixer wrapper keeps opcode commands in their validated batch positions', () => {
  const sent = [];
  const project = new BlueProject({
    Project: class {
      applyMixer(input) {
        sent.push(JSON.parse(input));
        return true;
      }
      free() {}
    },
  });
  const patch = (edits) => ({
    document: 'test',
    revision: 0,
    op: { type: 'editEffect', target: 'effect', edits },
  });
  const add = opcode({ kind: 'add', style: 'MODERN' });
  const unset = opcode({ kind: 'edit', id: 'key', code: undefined });
  const opaque = opcode({ kind: 'edit', id: 'key', code: { toJSON: () => 'xout 0' } });
  const toJSON = { type: 'widget', toJSON: () => add };
  let reads = 0;
  const getter = {
    get type() {
      return ++reads === 1 ? 'widget' : 'opcode';
    },
    edit: add.edit,
  };
  for (const untrusted of [unset, opaque, toJSON, getter, { ...add, type: Object('opcode') }]) {
    assert.throws(() => project.applyMixer(patch([untrusted])), TypeError);
  }
  const substituted = { ...patch([add]), toJSON: () => patch([add]) };
  assert.throws(() => project.applyMixer(substituted), TypeError);
  assert.throws(() => project.applyMixer(patch([add, toJSON])), /changed during serialization/i);
  let shift = false;
  const moved = {
    get type() {
      if (shift) return 'widget';
      shift = true;
      return 'opcode';
    },
    edit: add.edit,
  };
  assert.throws(() => project.applyMixer(patch([moved, toJSON])), /changed during serialization/i);
  let inspect = true;
  const differentOwner = {
    document: 'test',
    revision: 0,
    get op() {
      if (inspect) {
        inspect = false;
        return patch([add]).op;
      }
      return { type: 'addEffect', channel: 'master', tap: 'pre', edits: [add] };
    },
  };
  assert.throws(() => project.applyMixer(differentOwner), /changed during serialization/i);
  const sameKind = {
    document: 'test',
    revision: 0,
    get op() {
      return { ...patch([add]).op, target: ++reads === 1 ? 'pre' : 'post' };
    },
  };
  reads = 0;
  assert.throws(() => project.applyMixer(sameKind), TypeError);
  const changingEdits = patch([]);
  let first = true;
  Object.defineProperty(changingEdits.op, 'edits', {
    enumerable: true,
    get() {
      const item = first ? add : opcode({ kind: 'remove', id: 'other' });
      first = false;
      return [item];
    },
  });
  assert.throws(() => project.applyMixer(changingEdits), TypeError);
  assert.equal(sent.length, 0);
  const valid = patch([
    { type: 'widget', edit: { type: 'setValue', widget: 'gain', value: 0.5 } },
    add,
    opcode({ kind: 'edit', id: 'effect-opcode@1', inputs: 'kValue' }),
  ]);
  assert.equal(project.applyMixer(valid), true);
  assert.deepEqual(sent, [valid]);
  project.close();
});

test('effect UDO batches commit once and retain identity through movement', options, async (t) => {
  const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
  const project = new BlueProject(bindings);
  t.after(() => project.close());
  assert.ok(
    project.load(readFileSync(fixture, 'utf8'), 'mixer-insert-study.blue', 'local-effect-udos').ok,
  );

  const master = project.mixerSnapshot().channels.find(({ kind }) => kind === 'master');
  const [pre, post] = [master.pre[0].id, master.post[0].id];
  const initial = project.effectOpcodeState(pre);
  const sibling = project.effectOpcodeState(post);
  const [original] = initial.opcodes;
  const [other] = sibling.opcodes;
  assert.notEqual(original.id, other.id);
  assert.equal(original.name, 'PreScale');
  assert.equal(other.name, 'PostScale');
  const { interface: controls, udoCode: _udoCode, ...definition } = project.effectSnapshot(pre);
  const patch = (edits) => ({
    document: initial.document,
    revision: project.revision(),
    op: { type: 'editEffect', target: pre, edits },
  });
  const definitionEdit = {
    type: 'definition',
    ...definition,
    code: 'kScaled PreScale <gain>, 1\naout1 = ain1 * kScaled\naout2 = ain2 * kScaled',
  };

  const pending = project.compile();
  const xml = project.saveXml();
  assert.equal(
    project.applyMixer(patch([opcode({ kind: 'edit', id: original.id, code: original.code })])),
    false,
  );
  assert.throws(() =>
    project.applyMixer(
      patch([definitionEdit, opcode({ kind: 'edit', id: other.id, code: 'xout 0' })]),
    ),
  );
  assert.throws(() =>
    project.applyMixer(patch([definitionEdit, opcode({ kind: 'remove', id: 'effect-opcode@0' })])),
  );
  assert.deepEqual(project.effectOpcodeState(pre), initial);
  assert.deepEqual(project.effectOpcodeState(post), sibling);
  assert.equal(project.saveXml(), xml);
  const beforeCsd = await pending;

  const superseded = project.compile();
  const command = patch([
    definitionEdit,
    opcode({ kind: 'duplicate', id: original.id }),
    opcode({ kind: 'edit', id: 'effect-opcode@1', comments: 'Detached duplicate' }),
    opcode({ kind: 'add', after: 'effect-opcode@1' }),
    opcode({ kind: 'edit', id: 'effect-opcode@3', code: 'print 0' }),
  ]);
  assert.equal(project.applyMixer(command), true);
  await assert.rejects(superseded, { name: 'AbortError' });
  assert.throws(() => project.applyMixer(command), /stale/i);
  assert.throws(() =>
    project.applyMixer(patch([opcode({ kind: 'remove', id: 'effect-opcode@1' })])),
  );
  const committed = project.effectOpcodeState(pre);
  assert.equal(committed.revision, initial.revision + 1);
  const [retained, copy, added] = committed.opcodes;
  assert.deepEqual(retained, original);
  assert.notEqual(copy.id, original.id);
  assert.deepEqual(copy, {
    ...original,
    id: copy.id,
    name: 'PreScaleCopy',
    comments: 'Detached duplicate',
  });
  assert.notEqual(added.id, copy.id);
  assert.equal(added.code, 'print 0');
  assert.deepEqual(project.effectOpcodeState(post).opcodes, [other]);
  assert.deepEqual(project.effectSnapshot(pre).interface, controls);
  assert.notEqual(await project.compile(), beforeCsd);

  assert.equal(
    project.applyMixer({
      document: committed.document,
      revision: committed.revision,
      op: { type: 'moveEntry', target: pre, tap: 'post', index: 1 },
    }),
    true,
  );
  assert.deepEqual(
    project
      .mixerSnapshot()
      .channels.find(({ kind }) => kind === 'master')
      .post.map(({ id }) => id),
    [post, pre],
  );
  assert.deepEqual(project.effectOpcodeState(pre).opcodes, committed.opcodes);
  assert.deepEqual(project.effectOpcodeState(post).opcodes, [other]);
});

test(
  'raw effect UDO binding rejects malformed, foreign and out-of-batch commands',
  options,
  (t) => {
    const { Project } = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const raw = new Project();
    t.after(() => raw.free());
    assert.ok(
      JSON.parse(
        raw.loadXml(readFileSync(fixture, 'utf8'), 'mixer-insert-study.blue', 'raw-effect-udos'),
      ).ok,
    );
    const { pre, post } = JSON.parse(raw.mixerSnapshot()).channels.find(
      ({ kind }) => kind === 'master',
    );
    const target = pre[0].id;
    const state = raw.effectOpcodeState(target);
    const {
      document,
      revision,
      opcodes: [original],
    } = JSON.parse(state);
    const [other] = JSON.parse(raw.effectOpcodeState(post[0].id)).opcodes;
    const apply = (edits) =>
      raw.applyMixer(
        JSON.stringify({
          document,
          revision,
          op: { type: 'editEffect', target, edits },
        }),
      );
    const xml = raw.saveXml();
    for (const invalid of [
      ['opcode', { kind: 'remove', id: original.id }],
      opcode(['add', 'MODERN']),
      opcode({ kind: 'restore', id: original.id }),
      opcode({ kind: 'edit', id: original.id, code: null }),
      opcode({ kind: 'remove', id: other.id }),
      opcode({ kind: 'remove', id: 'effect-opcode@1' }),
      opcode({ kind: 'remove', id: 'effect-opcode@invalid' }),
      { ...opcode({ kind: 'remove', id: original.id }), history: true },
    ]) {
      assert.throws(() => apply([opcode({ kind: 'add' }), invalid]));
    }
    assert.throws(() => raw.effectOpcodeState({ toString: () => target }), /string/i);
    assert.equal(apply([opcode({ kind: 'edit', id: original.id, code: original.code })]), false);
    assert.equal(raw.effectOpcodeState(target), state);
    assert.equal(raw.saveXml(), xml);
  },
);
