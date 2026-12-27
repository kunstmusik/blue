import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const aborted = { name: 'AbortError' };
const reply = { kind: 'text', text: 'note' };

function fixture(t) {
  let freed = 0;
  const calls = [];
  class Project {
    loadXml(xml) {
      return JSON.stringify({ ok: xml !== 'bad', diagnostics: [] });
    }
    edit(input) {
      return input;
    }
    applyPlacement(input) {
      const patch = JSON.parse(input);
      const { start } = patch.op;
      assert.deepEqual(patch, {
        document: 'doc',
        revision: 0,
        target: 'phrase',
        op: { type: 'move', start },
      });
      if (start < 0) throw new Error('Invalid start');
      return start !== 0;
    }
    editableScoreLayers() {
      return JSON.stringify([{ id: 'layer', name: 'Phrases', path: [0, 1] }]);
    }
    applyStructure(input) {
      const patch = JSON.parse(input);
      const { start } = patch.op;
      assert.deepEqual(patch, {
        document: 'doc',
        revision: 0,
        op: { type: 'create', layer: 'layer', start },
      });
      if (start < 0) throw new Error('Invalid start');
      return true;
    }
    compileStep(disk, json) {
      assert.equal(freed, 0);
      const replies = JSON.parse(json);
      calls.push(replies);
      if (replies.length) return JSON.stringify({ csd: replies[0].text + (disk ? ' disk' : '') });
      return JSON.stringify({ request: { kind: 'audio', path: 'file.wav' } });
    }
    toCSD() {
      assert.equal(freed, 0);
      return 'realtime';
    }
    toDiskCSD() {
      return 'disk';
    }
    free() {
      freed++;
    }
  }
  const doc = new BlueProject({ Project });
  t.after(() => {
    doc.close();
    assert.equal(freed, 1);
  });
  return { doc, calls };
}

test('synchronous session replays replies and cleans up before delivery', async (t) => {
  const { doc, calls } = fixture(t);
  let disposed = 0;
  const result = await doc.compile({
    disk: true,
    openSession: (signal) => ({
      resolve(request, active) {
        assert.equal(active, signal);
        assert.deepEqual(request, { kind: 'audio', path: 'file.wav' });
        return reply;
      },
      async dispose() {
        disposed++;
      },
    }),
  });
  assert.equal(result, 'note disk');
  assert.deepEqual(calls, [[], [reply]]);
  assert.equal(disposed, 1);
  assert.equal(await doc.compile({ disk: true }), 'disk');
});

test('placement changes cancel compilation and rejected or identical edits preserve it', async (t) => {
  const { doc } = fixture(t);
  const move = (start) =>
    doc.applyPlacement({
      document: 'doc',
      revision: 0,
      target: 'phrase',
      op: { type: 'move', start },
    });
  const unchanged = doc.compile();
  assert.equal(move(0), false);
  assert.throws(() => move(-1), /invalid start/i);
  assert.equal(await unchanged, 'realtime');

  const pending = doc.compile();
  assert.equal(move(1.5), true);
  await assert.rejects(pending, aborted);
});

test('structure uses detached layer targets and cancels compilation only on commit', async (t) => {
  const { doc } = fixture(t);
  const [layer] = doc.editableScoreLayers();
  layer.path[1] = 3;
  assert.deepEqual(doc.editableScoreLayers()[0].path, [0, 1]);
  const create = (start) =>
    doc.applyStructure({
      document: 'doc',
      revision: 0,
      op: { type: 'create', layer: layer.id, start },
    });
  const current = doc.compile();
  assert.throws(() => create(-1), /invalid start/i);
  assert.equal(await current, 'realtime');

  const pending = doc.compile();
  assert.equal(create(2.5), true);
  await assert.rejects(pending, aborted);
});

for (const action of ['edit', 'replace', 'reject load', 'supersede', 'abort', 'close']) {
  test(action + ' cancels pending resolution even when the host ignores abort', async (t) => {
    const { doc, calls } = fixture(t);
    const started = Promise.withResolvers();
    const pending = Promise.withResolvers();
    const disposed = Promise.withResolvers();
    const controller = new AbortController();
    let count = 0;
    const result = doc.compile({
      signal: controller.signal,
      openSession: async () => ({
        resolve(_, signal) {
          started.resolve(signal);
          return pending.promise;
        },
        dispose() {
          count++;
          disposed.resolve();
        },
      }),
    });
    const signal = await started.promise;
    let replacement;
    switch (action) {
      case 'edit':
        doc.edit({ title: 'edited' });
        break;
      case 'replace':
        doc.load('good', 'ok', 'new');
        break;
      case 'reject load':
        assert.equal(doc.load('bad', 'bad', 'other').ok, false);
        break;
      case 'supersede':
        replacement = doc.compile();
        break;
      case 'abort':
        controller.abort();
        break;
      case 'close':
        doc.close();
        break;
    }
    assert.ok(signal.aborted);
    await assert.rejects(result, aborted);
    await disposed.promise;
    pending.resolve(reply);
    await pending.promise;
    if (replacement) assert.equal(await replacement, 'realtime');
    assert.equal(count, 1);
    assert.deepEqual(calls, [[]]);
  });
}

test('late acquisition after close is disposed once without touching the handle', async (t) => {
  const { doc, calls } = fixture(t);
  const started = Promise.withResolvers();
  const session = Promise.withResolvers();
  const disposed = Promise.withResolvers();
  const result = doc.compile({
    openSession() {
      started.resolve();
      return session.promise;
    },
  });
  await started.promise;
  doc.close();
  doc.close();
  await assert.rejects(result, aborted);
  await assert.rejects(doc.compile(), /closed/);
  assert.throws(() => doc.saveXml(), /closed/);
  let count = 0;
  session.resolve({
    dispose() {
      count++;
      disposed.resolve();
    },
  });
  await disposed.promise;
  assert.equal(count, 1);
  assert.deepEqual(calls, []);
});

test('abort while disposing prevents stale delivery and permits recovery', async (t) => {
  const { doc } = fixture(t);
  const started = Promise.withResolvers();
  const finish = Promise.withResolvers();
  const pending = doc.compile({
    openSession: () => ({
      resolve: () => reply,
      dispose() {
        started.resolve();
        return finish.promise;
      },
    }),
  });
  await started.promise;
  doc.edit({ title: 'changed' });
  await assert.rejects(pending, aborted);
  finish.resolve();
  assert.equal(await doc.compile(), 'realtime');
});

test('failure paths release owned sessions and allow subsequent compilation', async (t) => {
  const { doc } = fixture(t);
  let count = 0;
  function fail() {
    throw new Error('host failed');
  }
  await assert.rejects(doc.compile({ signal: AbortSignal.abort(), openSession: fail }), aborted);
  await assert.rejects(doc.compile({ openSession: fail }), /host failed/);
  await assert.rejects(
    doc.compile({
      openSession: () => ({
        resolve: fail,
        dispose() {
          count++;
        },
      }),
    }),
    /host failed/,
  );
  await assert.rejects(
    doc.compile({ openSession: () => ({ resolve: () => reply, dispose: fail }) }),
    /host failed/,
  );
  assert.equal(count, 1);
  assert.equal(await doc.compile(), 'realtime');
});

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
test(
  'marker changes cancel compilation and rejected or identical edits preserve it',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.markerState(), /no project loaded/i);
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'example.blue', 'markers').ok);
    const initial = doc.markerState();
    const { document, revision } = initial;
    const before = doc.saveXml();
    const csd = await doc.compile();
    const unchanged = doc.compile();
    assert.equal(
      doc.applyMarker({
        document,
        revision,
        op: { type: 'setSnapValue', value: initial.snapValue },
      }),
      false,
    );
    assert.throws(
      () => doc.applyMarker({ document, revision, op: { type: 'remove', sourceIndex: 0 } }),
      /outside the authored list/i,
    );
    assert.deepEqual(doc.markerState(), initial);
    assert.equal(doc.saveXml(), before);
    assert.equal(await unchanged, csd);

    const pending = doc.compile();
    const add = { document, revision, op: { type: 'add', beat: 2, name: 'Cue' } };
    assert.equal(doc.applyMarker(add), true);
    await assert.rejects(pending, aborted);
    const after = doc.markerState();
    assert.equal(after.revision, revision + 1);
    assert.deepEqual(after.markers, [{ sourceIndex: 0, name: 'Cue', beat: 2 }]);
    after.markers[0].name = 'detached';
    assert.equal(doc.markerState().markers[0].name, 'Cue');

    const current = doc.compile();
    assert.throws(() => doc.applyMarker(add), /stale/i);
    assert.equal(await current, csd);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'example.blue', 'markers-reloaded').ok);
    assert.deepEqual(doc.markerState().markers, [{ sourceIndex: 0, name: 'Cue', beat: 2 }]);
    assert.equal(doc.saveXml(), saved);
    assert.throws(() => doc.applyMarker(add), /wrong document/i);

    const converted = doc.markerState();
    const setTime = {
      document: converted.document,
      revision: converted.revision,
      op: { type: 'setTime', sourceIndex: 0, beat: 3.5, timeBase: 'BBST' },
    };
    assert.throws(() =>
      doc.applyMarker({ ...setTime, op: { ...setTime.op, timeBase: 'invalid' } }),
    );
    assert.equal(doc.saveXml(), saved);
    assert.equal(doc.applyMarker(setTime), true);
    assert.deepEqual(doc.markerState().markers, [{ sourceIndex: 0, name: 'Cue', beat: 3.5 }]);
    const formatted = doc.saveXml();
    assert.match(formatted, /<time type="BBST">/);
    assert.ok(doc.load(formatted, 'example.blue', 'formatted-marker').ok);
    assert.equal(doc.saveXml(), formatted);
  },
);

test(
  'selection copy and rejected batches preserve compilation, while cut and paste commit once',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    assert.throws(() => doc.copyScoreSelection(['missing']), /no project loaded/i);
    assert.ok(doc.load(xml, 'example.blue', 'selection').ok);
    const [{ id: target }] = doc.scoreTargets();
    const [{ id: layer }] = doc.editableScoreLayers();
    const { document, revision } = doc.patch(null, {});
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const current = doc.compile();
    const clipboard = doc.copyScoreSelection([target]);
    const detached = doc.copyScoreSelection([target]);
    detached.entries[0].xml = '';
    assert.deepEqual(doc.copyScoreSelection([target]), clipboard);
    assert.equal(
      doc.applySelection({
        document,
        revision,
        op: { type: 'move', moves: [{ target, layer }], delta: 0 },
      }),
      null,
    );
    assert.throws(() =>
      doc.applySelection({
        document,
        revision,
        op: { type: 'remove', targets: [target, 'missing'] },
      }),
    );
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.equal(await current, originalCsd);

    const pending = doc.compile();
    assert.equal(
      doc.applySelection({
        document,
        revision,
        op: { type: 'transform', targets: [target], transform: { kind: 'shift', beats: 0 } },
      }),
      null,
    );
    assert.throws(() =>
      doc.applySelection({
        document,
        revision,
        op: { type: 'transform', targets: [target], transform: { kind: 'shift', beats: -1 } },
      }),
    );
    const remove = { document, revision, op: { type: 'remove', targets: [target] } };
    assert.deepEqual(doc.applySelection(remove), { type: 'removed', targets: [target] });
    await assert.rejects(pending, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.deepEqual(doc.scoreTargets(), []);
    assert.throws(() => doc.applySelection(remove), /stale/i);

    assert.ok(doc.load(doc.saveXml(), 'example.blue', 'selection-reloaded').ok);
    const destination = doc.editableScoreLayers()[0].id;
    const base = doc.patch(null, {});
    const result = doc.applySelection({
      document: base.document,
      revision: base.revision,
      op: { type: 'paste', clipboard, layer: destination, start: 4 },
    });
    const [pasted] = doc.scoreTimeline()[0].layers[0].objects;
    assert.deepEqual(result, { type: 'added', targets: [pasted.target] });
    assert.notEqual(pasted.target, target);
    assert.equal(pasted.startBeat, 4);
    assert.equal(pasted.durationBeats, 2);
    assert.equal(doc.revision(), base.revision + 1);
    const shift = {
      document: base.document,
      revision: doc.revision(),
      op: { type: 'transform', targets: [pasted.target], transform: { kind: 'shift', beats: 1.5 } },
    };
    assert.deepEqual(doc.applySelection(shift), { type: 'moved', targets: [pasted.target] });
    assert.equal(doc.scoreTimeline()[0].layers[0].objects[0].startBeat, 5.5);
    assert.throws(() => doc.applySelection(shift), /stale/i);
    const beforeGrouping = await doc.compile();
    const group = doc.applySelection({
      document: base.document,
      revision: doc.revision(),
      op: { type: 'convertToPolyObject', targets: [pasted.target], layer: destination },
    });
    assert.equal(group.type, 'added');
    assert.equal(group.targets.length, 1);
    assert.notEqual(group.targets[0], pasted.target);
    assert.equal(doc.scoreTimeline()[0].layers[0].objects[0].startBeat, 5.5);
    const grouped = doc.saveXml();
    assert.match(grouped, /PolyObject/);
    assert.ok(doc.load(grouped, 'example.blue', 'grouped').ok);
    assert.equal(doc.saveXml(), grouped);
    assert.equal(await doc.compile(), beforeGrouping);
  },
);

test(
  'nested layer targets are detached and only layer commits cancel compilation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.scoreLayerTargets(), /no project loaded/i);
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'layers').ok);
    const initial = doc.scoreLayerTargets();
    const [parent, inner] = initial;
    assert.deepEqual(inner.path, [0, 0, 1, 0]);
    assert.notEqual(inner.id, parent.id);
    const detached = doc.scoreLayerTargets()[1];
    detached.name = 'Detached';
    detached.path.push(42);
    assert.deepEqual(doc.scoreLayerTargets(), initial);

    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target: inner.id };
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    assert.match(originalCsd, /\t550\t/);
    assert.equal(doc.applyLayer({ ...patch, op: { type: 'setMuted', muted: false } }), false);
    assert.throws(() => doc.applyLayer({ ...patch, op: { type: 'setHeight', height: 661 } }));
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.equal(await unchanged, originalCsd);

    const pending = doc.compile();
    const mute = { ...patch, op: { type: 'setMuted', muted: true } };
    assert.equal(doc.applyLayer(mute), true);
    await assert.rejects(pending, aborted);
    assert.deepEqual(doc.scoreLayerTargets(), [parent, { ...inner, muted: true }]);
    const saved = doc.saveXml();
    const replacement = doc.compile();
    assert.throws(() => doc.applyLayer(mute), /stale/i);
    assert.equal(doc.revision(), revision + 1);
    const mutedCsd = await replacement;
    assert.match(mutedCsd, /\t440\t/);
    assert.doesNotMatch(mutedCsd, /\t550\t/);
    assert.ok(doc.load(saved, 'targets.blue', 'layers-reloaded').ok);
    const reopened = doc.scoreLayerTargets()[1];
    assert.notEqual(reopened.id, inner.id);
    assert.deepEqual({ ...reopened, id: inner.id }, { ...inner, muted: true });
    assert.throws(() => doc.applyLayer(mute), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), mutedCsd);
  },
);

for (const [type, kind] of [
  ['ZakLineObject', 'zakLineObject'],
  ['LineObject', 'lineObject'],
]) {
  test(
    `${type} historical timing is visible but cannot be authored through public property edits`,
    {
      skip:
        !existsSync(moduleUrl) &&
        process.env.BLUE_WASM_REQUIRED !== '1' &&
        'Build Node bindings first',
    },
    (t) => {
      const doc = new BlueProject(
        createRequire(import.meta.url)('../target/node/blue_data_wasm.js'),
      );
      t.after(() => doc.close());
      const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8').replace(
        '</soundLayer>',
        `<soundObject type="${type}"><timeBehavior>-1</timeBehavior>` +
          '<repeatPoint>1</repeatPoint></soundObject></soundLayer>',
      );
      assert.ok(doc.load(xml, 'curve.blue', 'properties').ok);
      const curve = doc.scoreObjectPropertiesTargets().find((row) => row.kind === kind);
      assert.equal(curve.timeBehavior, 'NOT_SUPPORTED');
      const { document, revision } = doc.patch(null, {});
      const patch = { document, revision, target: curve.id };
      assert.throws(() =>
        doc.applyScoreObjectProperties({
          ...patch,
          op: { type: 'setTimeBehavior', behavior: curve.timeBehavior },
        }),
      );
      assert.equal(
        doc.applyScoreObjectProperties({ ...patch, op: { type: 'rename', name: 'Curve' } }),
        true,
      );
      assert.deepEqual(doc.scoreObjectProperties(curve.id), { ...curve, name: 'Curve' });
    },
  );
}

test(
  'score object property snapshots detach and accepted edits alone cancel compilation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.scoreObjectPropertiesTargets(), /no project loaded/i);
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'properties').ok);
    const objects = doc.scoreObjectPropertiesTargets();
    const [sibling, poly, phrase] = objects;
    assert.equal(sibling.name, phrase.name);
    assert.equal(poly.kind, 'polyObject');
    assert.equal(phrase.kind, 'genericScore');
    assert.equal(new Set(objects.map(({ id }) => id)).size, 3);
    const detached = doc.scoreObjectProperties(phrase.id);
    assert.deepEqual(detached, phrase);
    detached.start.beats = 18;
    assert.deepEqual(doc.scoreObjectPropertiesTargets(), objects);

    const { document, revision } = doc.patch(null, {});
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    const patch = { document, revision, target: poly.id };
    assert.equal(
      doc.applyScoreObjectProperties({ ...patch, op: { type: 'rename', name: poly.name } }),
      false,
    );
    assert.throws(() =>
      doc.applyScoreObjectProperties({
        ...patch,
        op: { type: 'setDuration', beats: 0, timeBase: 'BEATS' },
      }),
    );
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.equal(await unchanged, originalCsd);

    const pending = doc.compile();
    const change = { ...patch, op: { type: 'setStart', beats: 3.5, timeBase: 'SMPTE' } };
    assert.equal(doc.applyScoreObjectProperties(change), true);
    await assert.rejects(pending, aborted);
    const after = { ...poly, start: { beats: 3.5, timeBase: 'TIME' } };
    assert.deepEqual(doc.scoreObjectPropertiesTargets(), [sibling, after, phrase]);
    assert.throws(() => doc.applyScoreObjectProperties(change), /stale/i);
    assert.equal(doc.revision(), revision + 1);
    const saved = doc.saveXml();
    const editedCsd = await doc.compile();
    assert.notEqual(editedCsd, originalCsd);
    assert.ok(doc.load(saved, 'targets.blue', 'properties-reloaded').ok);
    const reopened = doc.scoreObjectPropertiesTargets()[1];
    assert.notEqual(reopened.id, poly.id);
    assert.deepEqual({ ...reopened, id: poly.id }, after);
    assert.throws(() => doc.applyScoreObjectProperties(change), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), editedCsd);
  },
);

test(
  'SoundObject editor patches preserve authored payloads and cancel compilation only on commit',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'sound-objects').ok);
    const [{ id: layer }] = doc.editableScoreLayers();
    const before = await doc.compile();
    for (const type of ['createComment', 'createAudioFile', 'createExternal']) {
      const { document, revision } = doc.patch(null, {});
      assert.equal(doc.applyStructure({ document, revision, op: { type, layer, start: 1 } }), true);
    }
    assert.equal(await doc.compile(), before);

    const targets = doc.scoreObjectPropertiesTargets();
    const target = (kind) => targets.find((entry) => entry.kind === kind).id;
    const patch = (kind, op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, target: target(kind), op };
    };
    const setup = doc.saveXml();
    const unchanged = doc.compile();
    const same = doc.soundObjectContent(target('comment'));
    assert.equal(
      doc.applySoundObject(patch('comment', { type: 'setContent', content: same })),
      false,
    );
    assert.throws(() =>
      doc.applySoundObject(
        patch('comment', {
          type: 'setContent',
          content: { kind: 'comment', text: 'bad\0' },
        }),
      ),
    );
    assert.throws(() =>
      doc.applySoundObject(
        patch('comment', {
          type: 'setContent',
          content: ['comment', 'text'],
        }),
      ),
    );
    assert.equal(doc.saveXml(), setup);
    assert.equal(await unchanged, before);

    const comment = { kind: 'comment', text: '  & <blue>\n\t音符\n' };
    const change = patch('comment', { type: 'setContent', content: comment });
    const pending = doc.compile();
    assert.equal(doc.applySoundObject(change), true);
    await assert.rejects(pending, aborted);
    assert.throws(() => doc.applySoundObject(change), /stale/i);
    assert.deepEqual(doc.soundObjectContent(target('comment')), comment);
    const audio = {
      kind: 'audioFile',
      filePath: 'media/Take 1.wav',
      csoundPostCode: '\touts aChannel1, aChannel1\n',
    };
    assert.equal(
      doc.applySoundObject(patch('audioFile', { type: 'setContent', content: audio })),
      true,
    );
    const replace = {
      type: 'replaceAudioFileSource',
      filePath: 'media/Take 2.wav',
      name: 'Take 2',
    };
    assert.equal(doc.applySoundObject(patch('audioFile', replace)), true);
    assert.equal(doc.scoreObjectProperties(target('audioFile')).name, 'Take 2');
    assert.deepEqual(doc.soundObjectContent(target('audioFile')), {
      ...audio,
      filePath: replace.filePath,
    });
    const external = {
      kind: 'external',
      commandLine: 'generator --input',
      scoreText: '  # contents\n',
      syntaxType: 'Python',
    };
    assert.equal(
      doc.applySoundObject(patch('external', { type: 'setContent', content: external })),
      true,
    );
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'targets.blue', 'sound-objects-reopened').ok);
    const reopened = doc.scoreObjectPropertiesTargets();
    assert.deepEqual(
      doc.soundObjectContent(reopened.find(({ kind }) => kind === 'external').id),
      external,
    );
    assert.equal(doc.saveXml(), saved);
    assert.throws(() => doc.applySoundObject(change), /wrong document/i);
  },
);

test(
  'Pattern PianoRolls require the owning row and only cancel compilation for committed edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/pattern-source-piano-roll.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'source.blue', 'first').ok);
    const [neighbor, source] = doc.keyedScoreTimeline()[1].layers;
    const row = source.key;
    const target = source.objects[0].key;
    const { document, revision } = doc.patch(null, {});
    const op = { type: 'moveNote', index: 0, start: 1, octave: 8, scaleDegree: 4 };
    const change = { document, revision, row, target, op };
    const projection = doc.patternSourcePianoRoll(row, target);
    projection.notes[0].start = 2;
    assert.equal(doc.patternSourcePianoRoll(row, target).notes[0].start, 0);
    const unchanged = doc.compile();
    assert.equal(doc.applyPatternSourcePianoRoll({ ...change, op: { ...op, start: 0 } }), false);
    assert.throws(() => doc.applyPianoRoll(change));
    assert.throws(() => doc.applyPatternSourcePianoRoll({ document, revision, target, op }));
    assert.throws(() => doc.applyPatternSourcePianoRoll({ ...change, row: neighbor.key }));
    let calls = 0;
    const redirect = () => {
      calls++;
      return change;
    };
    const before = doc.saveXml();
    for (const invalid of [
      { ...change, row: neighbor.key, toJSON: redirect },
      {
        ...change,
        op: {
          toJSON: () => {
            calls++;
            return op;
          },
        },
      },
      {
        ...change,
        get row() {
          calls++;
          return row;
        },
      },
      { ...change, slot: undefined },
    ]) {
      assert.throws(() => doc.applyPatternSourcePianoRoll(invalid), TypeError);
    }
    assert.equal(calls, 0);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.throws(() =>
      doc.applyPatternSourcePianoRoll({ ...change, op: { ...op, start: Infinity } }),
    );
    assert.throws(
      () =>
        doc.applyPatternSourcePianoRoll({
          ...change,
          op: {
            type: 'pasteNotes',
            notes: [{ ...projection.notes[0], fieldValues: [0.25], noteTemplate: Object(NaN) }],
          },
        }),
      { name: 'TypeError', message: /template must be a string or null/ },
    );
    await unchanged;
    const pending = doc.compile();
    assert.equal(doc.applyPatternSourcePianoRoll(change), true);
    await assert.rejects(pending, aborted);
    assert.throws(() => doc.applyPatternSourcePianoRoll(change), /stale/i);
    assert.equal(doc.patternSourcePianoRoll(row, target).notes[0].start, 1);
    assert.equal(
      doc.patternSourcePianoRoll(neighbor.key, neighbor.objects[0].key).notes[0].start,
      0,
    );
  },
);

test(
  'Clips PianoRolls require both the captured slot and clip ID and publish only committed edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/clip-source-piano-roll.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'clips.blue', 'bins').ok);
    const { document, revision } = doc.clipsSnapshot();
    const slot = { sceneId: 'second', groupId: 'group', trackId: 'music' };
    const other = { ...slot, sceneId: 'first' };
    const target = 'two';
    const phrase = doc.clipsPianoRoll(slot, target);
    phrase.notes[0].start = 2;
    assert.equal(doc.clipsPianoRoll(slot, target).notes[0].start, 0.5);
    assert.throws(() => doc.clipsPianoRoll(other, target));
    assert.throws(() => doc.clipsPianoRoll({ ...other, trackId: 'other' }, 'text'));
    assert.throws(() => doc.clipsPianoRoll(slot, 2), /Expected a clip ID/);
    const before = doc.saveXml();
    const op = { type: 'moveNote', index: 0, start: 1, octave: 8, scaleDegree: 0 };
    const patch = { document, revision, slot, target, op };
    const unchanged = doc.compile();
    assert.equal(doc.applyClipsPianoRoll({ ...patch, op: { ...op, start: 0.5 } }), false);
    assert.throws(() => doc.applyPianoRoll(patch));
    assert.throws(() => doc.applyClipsPianoRoll({ document, revision, target, op }));
    assert.throws(() => doc.applyClipsPianoRoll({ ...patch, slot: other }));
    assert.throws(() => doc.applyClipsPianoRoll({ ...patch, target: 'one' }));
    assert.throws(() => doc.applyClipsPianoRoll({ ...patch, row: 'foreign' }));
    let calls = 0;
    for (const invalid of [
      { ...patch, row: undefined },
      {
        ...patch,
        slot: {
          ...other,
          toJSON() {
            calls++;
            return slot;
          },
        },
      },
      {
        ...patch,
        slot: other,
        toJSON() {
          calls++;
          return patch;
        },
      },
      {
        ...patch,
        get target() {
          calls++;
          return target;
        },
      },
    ]) {
      assert.throws(() => doc.applyClipsPianoRoll(invalid), TypeError);
    }
    assert.equal(calls, 0);
    assert.equal(doc.revision(), revision);
    assert.throws(() => doc.applyClipsPianoRoll({ ...patch, op: { ...op, start: Infinity } }), {
      name: 'TypeError',
      message: /Piano roll edits require finite numbers/,
    });
    const note = { ...phrase.notes[0], fieldValues: [], noteTemplate: Object(Number.NaN) };
    assert.throws(
      () => doc.applyClipsPianoRoll({ ...patch, op: { type: 'pasteNotes', notes: [note] } }),
      { name: 'TypeError', message: /Piano roll note template must be a string or null/ },
    );
    await unchanged;
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    const pending = doc.compile();
    assert.equal(doc.applyClipsPianoRoll(patch), true);
    await assert.rejects(pending, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.throws(() => doc.applyClipsPianoRoll(patch), /stale/i);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'clips.blue', 'reopened').ok);
    assert.equal(doc.clipsPianoRoll(slot, target).notes[0].start, 1);
    assert.equal(doc.clipsPianoRoll(other, 'one').notes[0].start, 0);
    assert.equal(doc.saveXml(), saved);
  },
);

test(
  'Blue Live Pattern edits cannot redirect, enable or overwrite a sibling cell',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/blue-live-pattern.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'live.blue', 'live').ok);
    const { document, revision, cells } = doc.blueLive();
    const { slot, id: target, enabled } = cells.find((cell) => cell.id === 'two');
    const other = cells.find((cell) => cell.id === 'one').slot;
    assert.equal(enabled, false);
    const grid = () => doc.blueLivePatternGrid(slot, target);
    const op = { type: 'setSteps', cells: [{ row: 0, step: 0 }], enabled: true };
    const patch = { document, revision, slot, target, op };
    const apply = (edit) => doc.applyBlueLivePatternGrid(edit);
    const before = doc.saveXml();
    assert.throws(() => doc.blueLivePatternGrid(other, target));
    assert.throws(() => apply({ ...patch, slot: other }));
    assert.throws(() => apply({ ...patch, target: 'one' }));
    assert.throws(() => apply({ ...patch, row: 'foreign' }));
    assert.throws(() => apply({ ...patch, toJSON: () => patch }), TypeError);
    assert.throws(() => doc.applyPatternGrid(patch));
    assert.equal(apply({ ...patch, op: { ...op, enabled: false } }), false);
    assert.equal(doc.saveXml(), before);
    assert.equal(apply(patch), true);
    assert.throws(() => apply(patch), /stale/i);
    assert.equal(grid().rows[0].steps[0], '1');
    assert.equal(doc.blueLivePatternGrid(other, 'one').rows[0].steps[0], '0');
    assert.equal(doc.blueLive().cells.find((cell) => cell.id === target).enabled, false);
  },
);

test(
  'Blue Live PianoRoll edits cannot redirect, enable or overwrite a sibling cell',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../fixtures/blue-live-piano-roll.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'live.blue', 'live').ok);
    const { document, revision, cells } = doc.blueLive();
    const { slot, id: target, enabled } = cells.find((cell) => cell.id === 'two');
    const other = cells.find((cell) => cell.id === 'one').slot;
    assert.equal(enabled, false);
    const sibling = () => doc.blueLivePianoRoll(other, 'one').notes;
    const roll = () => doc.blueLivePianoRoll(slot, target);
    const selected = () => doc.prepareBlueLiveTrigger({ kind: 'selected', id: target });
    const batch = () => doc.prepareBlueLiveTrigger({ kind: 'enabled' }).notes;
    const before = { xml: doc.saveXml(), sibling: sibling(), enabled: batch() };
    roll().notes[0].start = 2;
    assert.equal(roll().notes[0].start, 0.5);
    assert.equal(selected().notes[0].onsetSeconds, 0.5);
    assert.throws(() => doc.blueLivePianoRoll(other, target));
    assert.throws(() => doc.blueLivePianoRoll(slot, 2), TypeError);
    const op = { type: 'moveNote', index: 0, start: 1, octave: 8, scaleDegree: 0 };
    const patch = { document, revision, slot, target, op };
    const apply = (edit) => doc.applyBlueLivePianoRoll(edit);
    const pending = doc.compile();
    assert.equal(apply({ ...patch, op: { ...op, start: 0.5 } }), false);
    assert.throws(() => doc.applyPianoRoll(patch));
    assert.throws(() => doc.applyClipsPianoRoll(patch));
    assert.throws(() => apply({ ...patch, slot: other }));
    assert.throws(() => apply({ ...patch, target: 'one' }));
    assert.throws(() => apply({ ...patch, row: 'foreign' }));
    assert.throws(() => apply({ ...patch, op: { ...op, start: Infinity } }), /finite numbers/);
    const redirect = () => assert.fail('Edit serialization executed user code');
    assert.throws(() => apply({ ...patch, toJSON: redirect }), TypeError);
    assert.throws(
      () =>
        apply({
          ...patch,
          slot: {
            ...slot,
            get row() {
              return redirect();
            },
          },
        }),
      TypeError,
    );
    assert.throws(() => apply({ ...patch, op: { ...op, toJSON: redirect } }), TypeError);
    await pending;
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before.xml);

    const stale = doc.compile();
    assert.equal(apply(patch), true);
    await assert.rejects(stale, aborted);
    assert.throws(() => apply(patch), /stale/i);
    assert.equal(doc.revision(), revision + 1);
    assert.equal(selected().revision, revision + 1);
    assert.equal(selected().notes[0].onsetSeconds, 1);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'live.blue', 'reopened').ok);
    assert.equal(roll().notes[0].start, 1);
    assert.deepEqual(sibling(), before.sibling);
    assert.deepEqual(batch(), before.enabled);
    assert.equal(doc.saveXml(), saved);
  },
);

test(
  'PatternObject sources require the owning row through reorder, deletion and reload',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    const source =
      '<patternLayer name="Same"><soundObject type="blue.soundObject.PatternObject">' +
      '<name>Pulse</name><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>' +
      '<beats>1</beats><subDivisions>2</subDivisions><patterns><pattern>' +
      '<patternName>Beat</patternName><patternScore>i1 0 .25 550 0.2</patternScore>' +
      '<values>10</values></pattern></patterns></soundObject><patternData>101</patternData></patternLayer>';
    const group =
      '<patternsLayerGroup><patternLayers>' +
      source.repeat(2) +
      '</patternLayers></patternsLayerGroup>';
    assert.ok(doc.load(xml.replace('  </score>', group + '  </score>'), 'source.blue', 'first').ok);
    const rows = () => doc.keyedScoreTimeline()[1].layers;
    const [neighbor, sourceRow] = rows();
    const row = sourceRow.key;
    const target = sourceRow.objects[0].key;
    const patch = (op) => {
      const { document, revision } = doc.patch(null, {});
      return { document, revision, op };
    };
    const op = { type: 'setSteps', cells: [{ row: 0, step: 1 }], enabled: true };
    const change = () => ({ ...patch(op), row, target });
    const stale = change();
    assert.equal(doc.applyStructure(patch({ type: 'moveLayer', layer: row, index: 0 })), true);
    assert.deepEqual(rows(), [sourceRow, neighbor]);
    assert.throws(() => doc.applyPatternSourceGrid(stale), /stale/i);
    const initial = doc.patternSourceGrid(row, target);
    initial.rows[0].steps = '00';
    assert.equal(doc.patternSourceGrid(row, target).rows[0].steps, '10');
    const pending = doc.compile();
    assert.equal(doc.applyPatternSourceGrid(change()), true);
    await assert.rejects(pending, aborted);
    const current = doc.compile();
    assert.equal(doc.applyPatternSourceGrid(change()), false);
    assert.throws(() => doc.applyPatternSourceGrid({ ...change(), row: neighbor.key }));
    await current;
    assert.equal(doc.patternSourceGrid(row, target).rows[0].steps, '11');
    assert.equal(doc.patternSourceGrid(neighbor.key, neighbor.objects[0].key).rows[0].steps, '10');
    const saved = doc.saveXml();
    const delayed = change();
    assert.equal(doc.applyStructure(patch({ type: 'removeLayer', layer: row })), true);
    assert.throws(() => doc.applyPatternSourceGrid(delayed), /stale/i);
    assert.throws(() => doc.applyPatternSourceGrid(change()));
    assert.deepEqual(rows(), [neighbor]);
    assert.ok(doc.load(saved, 'saved.blue', 'second').ok);
    assert.throws(() => doc.patternSourceGrid(row, target));
    const [reopened] = rows();
    assert.equal(doc.patternSourceGrid(reopened.key, reopened.objects[0].key).rows[0].steps, '11');
  },
);

test(
  'PatternObject grid edits detach snapshots and cancel compilation only after a change',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.patternGridTargets(), /no project loaded/i);
    const xml = readFileSync(
      new URL('../../examples/soundObjects/patternObject.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'patternObject.blue', 'grid').ok);
    const targets = doc.patternGridTargets();
    assert.deepEqual(
      targets.map(({ name }) => name),
      ['Pattern C'],
    );
    const [{ id: target }] = targets;
    assert.equal(doc.scoreObjectProperties(target).kind, 'patternObject');

    const initial = doc.patternGrid(target);
    const detached = doc.patternGrid(target);
    detached.rows[0].steps = '1';
    detached.rows[0].muted = true;
    assert.deepEqual(doc.patternGrid(target), initial);

    const { document, revision } = doc.patch(null, {});
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    const patch = { document, revision, target };
    const op = { type: 'setSteps', cells: [{ row: 0, step: 1 }], enabled: true };
    assert.equal(doc.applyPatternGrid({ ...patch, op: { ...op, cells: [] } }), false);
    assert.equal(
      doc.applyPatternGrid({ ...patch, op: { type: 'setRowMute', row: 0, muted: false } }),
      false,
    );
    for (const invalid of [
      [document, revision, target, op],
      { ...patch, op: { ...op, cells: [[0, 1]] } },
      { ...patch, op: { ...op, cells: [{ row: 0, step: 1, restore: true }] } },
      { ...patch, op: { ...op, cells: [{ row: 0, step: -1 }] } },
      { ...patch, op: { type: 'restore' } },
      { ...patch, reason: 'history', op },
    ]) {
      assert.throws(() => doc.applyPatternGrid(invalid));
    }
    assert.throws(
      () =>
        doc.applyPatternGrid({
          ...patch,
          op: { ...op, cells: [...op.cells, { row: 0, step: 16 }] },
        }),
      /step index/i,
    );
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.deepEqual(doc.patternGrid(target), initial);
    assert.equal(await unchanged, originalCsd);

    const pending = doc.compile();
    const change = { ...patch, op };
    assert.equal(doc.applyPatternGrid(change), true);
    await assert.rejects(pending, aborted);
    assert.deepEqual(doc.patternGridTargets(), targets);
    const expected = structuredClone(initial);
    expected.rows[0].steps = '01' + initial.rows[0].steps.slice(2);
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.throws(() => doc.applyPatternGrid(change), /stale/i);
    assert.equal(doc.revision(), revision + 1);

    const editedCsd = await doc.compile();
    assert.notEqual(editedCsd, originalCsd);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'patternObject.blue', 'grid-reloaded').ok);
    const [{ id: reopened }] = doc.patternGridTargets();
    assert.notEqual(reopened, target);
    assert.deepEqual(doc.patternGrid(reopened), { ...expected, id: reopened });
    assert.throws(() => doc.patternGrid(target));
    assert.throws(() => doc.applyPatternGrid(change), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), editedCsd);
  },
);

test(
  'generated Node bindings preserve exact PatternObject row text',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../../examples/soundObjects/patternObject.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'patternObject.blue', 'row-text').ok);
    const targets = doc.patternGridTargets();
    const [{ id: target }] = targets;
    const initial = doc.patternGrid(target);
    const expected = structuredClone(initial);
    const { name, score } = initial.rows[0];
    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target };
    const rename = { type: 'setRowName', row: 0, name: '  Rim & <snare>  ' };
    const rewrite = { type: 'setRowScore', row: 0, score: '  i1 0 .25 92\r\n\ti2 .125 .125 71\n' };
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    assert.equal(doc.applyPatternGrid({ ...patch, op: { ...rename, name } }), false);
    assert.equal(doc.applyPatternGrid({ ...patch, op: { ...rewrite, score } }), false);
    for (const op of [
      ['setRowName', 0, rename.name],
      { ...rename, name: null },
      { ...rewrite, score: 7 },
      { ...rename, score: rewrite.score },
      { ...rewrite, restore: true },
      { ...rewrite, row: 0.5 },
      { type: 'setRowScore', row: 0 },
    ]) {
      assert.throws(() => doc.applyPatternGrid({ ...patch, op }));
    }
    for (const op of [rename, rewrite]) {
      assert.throws(() => doc.applyPatternGrid({ ...patch, op: { ...op, row: 3 } }), /row index/i);
    }
    assert.throws(
      () => doc.applyPatternGrid({ ...patch, op: { ...rename, name: 'invalid\0' } }),
      /forbidden in XML 1\.0/i,
    );
    assert.throws(
      () => doc.applyPatternGrid({ ...patch, op: { ...rewrite, score: 'invalid\0' } }),
      /forbidden in XML 1\.0/i,
    );
    assert.equal(await unchanged, originalCsd);
    assert.equal(doc.revision(), patch.revision);
    assert.equal(doc.saveXml(), before);
    assert.deepEqual(doc.patternGrid(target), initial);

    const pendingRename = doc.compile();
    const namePatch = { ...patch, op: rename };
    assert.equal(doc.applyPatternGrid(namePatch), true);
    await assert.rejects(pendingRename, aborted);
    assert.throws(() => doc.applyPatternGrid(namePatch), /stale/i);
    expected.rows[0].name = rename.name;
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.equal(doc.revision(), patch.revision + 1);
    assert.equal(await doc.compile(), originalCsd);

    const pendingScore = doc.compile();
    const scorePatch = { ...patch, revision: doc.revision(), op: rewrite };
    assert.equal(doc.applyPatternGrid(scorePatch), true);
    await assert.rejects(pendingScore, aborted);
    expected.rows[0].score = rewrite.score;
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.deepEqual(doc.patternGridTargets(), targets);
    assert.equal(doc.revision(), patch.revision + 2);
    assert.notEqual(await doc.compile(), originalCsd);

    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'patternObject.blue', 'row-text-reloaded').ok);
    const [{ id: reopened }] = doc.patternGridTargets();
    assert.notEqual(reopened, target);
    assert.deepEqual(doc.patternGrid(reopened), { ...expected, id: reopened });
    assert.throws(() => doc.applyPatternGrid(scorePatch), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
  },
);

test(
  'generated Node bindings edit PatternObject rows and dimensions',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../../examples/soundObjects/patternObject.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'patternObject.blue', 'row-grid').ok);
    const targets = doc.patternGridTargets();
    const [{ id: target }] = targets;
    const initial = doc.patternGrid(target);
    const expected = structuredClone(initial);
    const { document, revision } = doc.patch(null, {});
    const apply = (op) => doc.applyPatternGrid({ document, revision: doc.revision(), target, op });
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    assert.equal(apply({ type: 'setBeats', beats: initial.beats }), false);
    assert.equal(apply({ type: 'setSubdivisions', subdivisions: initial.subdivisions }), false);
    assert.equal(apply({ type: 'moveRow', row: 1, to: 1 }), false);
    for (const op of [
      'addRow',
      { type: 'addRow', row: 0 },
      { type: 'removeRow', row: 0, restore: true },
      { type: 'moveRow', row: 0 },
      { type: 'setBeats', beats: 1.5 },
      { type: 'setSubdivisions', subdivisions: '4' },
    ]) {
      assert.throws(() => apply(op));
    }
    for (const op of [
      { type: 'removeRow', row: initial.rows.length },
      { type: 'moveRow', row: initial.rows.length, to: 0 },
      { type: 'moveRow', row: 0, to: initial.rows.length },
    ]) {
      assert.throws(() => apply(op), /row index/i);
    }
    for (const op of [
      { type: 'setBeats', beats: 0 },
      { type: 'setSubdivisions', subdivisions: 65 },
    ]) {
      assert.throws(() => apply(op), /between 1 and 64/i);
    }
    assert.equal(await unchanged, originalCsd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);
    assert.deepEqual(doc.patternGrid(target), initial);

    const pending = doc.compile();
    const add = { document, revision, target, op: { type: 'addRow' } };
    assert.equal(doc.applyPatternGrid(add), true);
    await assert.rejects(pending, aborted);
    assert.throws(() => doc.applyPatternGrid(add), /stale/i);
    const blank = { name: 'pattern', score: '', solo: false, muted: false, steps: '0'.repeat(16) };
    expected.rows.push(blank);
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.equal(await doc.compile(), originalCsd);

    assert.equal(apply({ type: 'addRow' }), true);
    expected.rows.push(blank);
    const beforeIdenticalMove = doc.saveXml();
    const pendingMove = doc.compile();
    assert.equal(apply({ type: 'moveRow', row: 3, to: 4 }), true);
    await assert.rejects(pendingMove, aborted);
    assert.equal(doc.revision(), revision + 3);
    assert.equal(doc.saveXml(), beforeIdenticalMove);
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.equal(await doc.compile(), originalCsd);

    assert.equal(apply({ type: 'moveRow', row: 3, to: 0 }), true);
    expected.rows = [blank, ...initial.rows, blank];
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.equal(apply({ type: 'removeRow', row: 1 }), true);
    expected.rows.splice(1, 1);
    assert.deepEqual(doc.patternGrid(target), expected);

    assert.equal(apply({ type: 'setBeats', beats: 1 }), true);
    expected.beats = 1;
    expected.rows = expected.rows.map((row) => ({ ...row, steps: row.steps.slice(0, 4) }));
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.equal(apply({ type: 'setSubdivisions', subdivisions: 64 }), true);
    expected.subdivisions = 64;
    expected.rows = expected.rows.map((row) => ({ ...row, steps: '0'.repeat(64) }));
    assert.deepEqual(doc.patternGrid(target), expected);
    assert.deepEqual(doc.patternGridTargets(), targets);
    assert.equal(doc.revision(), revision + 7);
    const editedCsd = await doc.compile();
    assert.notEqual(editedCsd, originalCsd);

    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'patternObject.blue', 'row-grid-reloaded').ok);
    const [{ id: reopened }] = doc.patternGridTargets();
    assert.notEqual(reopened, target);
    assert.deepEqual(doc.patternGrid(reopened), { ...expected, id: reopened });
    assert.throws(() => doc.applyPatternGrid(add), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), editedCsd);
  },
);

test(
  'generated Node bindings move one PianoRoll note in pitch and time',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.pianoRollTargets(), /no project loaded/i);
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'piano-roll').ok);
    const targets = doc.pianoRollTargets();
    assert.deepEqual(
      targets.map(({ name }) => name),
      Array(3).fill('PianoRoll'),
    );
    assert.deepEqual(
      targets.map(({ id }) => doc.scoreObjectProperties(id).start.beats),
      [5, 0, 2],
    );
    const [{ id: target }] = targets;
    assert.equal(doc.scoreObjectProperties(target).kind, 'pianoRoll');
    const initial = targets.map(({ id }) => doc.pianoRoll(id));
    assert.equal(initial[0].degrees, 13);
    const detached = doc.pianoRoll(target);
    detached.notes[0].start = 1;
    assert.deepEqual(doc.pianoRoll(target), initial[0]);

    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target };
    const move = { type: 'moveNote', index: 0, start: 0.5, octave: 9, scaleDegree: 1 };
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const originalDisk = await doc.compile({ disk: true });
    const unchanged = doc.compile();
    assert.equal(
      doc.applyPianoRoll({
        ...patch,
        op: { ...move, start: 0, octave: 8, scaleDegree: 0 },
      }),
      false,
    );
    for (const op of [
      ['moveNote', 0, 0.5, 9, 1],
      { ...move, duration: 4 },
      { ...move, start: NaN },
      { ...move, octave: 9.5 },
      { type: 'restore' },
    ]) {
      assert.throws(() => doc.applyPianoRoll({ ...patch, op }));
    }
    assert.throws(
      () => doc.applyPianoRoll({ ...patch, op: { ...move, index: 11 } }),
      /note index/i,
    );
    assert.throws(
      () => doc.applyPianoRoll({ ...patch, op: { ...move, scaleDegree: 13 } }),
      /note pitch/i,
    );
    assert.equal(await unchanged, originalCsd);
    assert.equal(doc.saveXml(), before);
    assert.equal(doc.revision(), revision);

    const pending = doc.compile();
    const change = { ...patch, op: move };
    assert.equal(doc.applyPianoRoll(change), true);
    await assert.rejects(pending, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.throws(() => doc.applyPianoRoll(change), /stale/i);
    const expected = structuredClone(initial);
    expected[0].notes[0] = { start: 0.5, duration: 4, octave: 9, scaleDegree: 1 };
    assert.deepEqual(doc.pianoRollTargets(), targets);
    assert.deepEqual(
      targets.map(({ id }) => doc.pianoRoll(id)),
      expected,
    );
    const csd = await doc.compile();
    const disk = await doc.compile({ disk: true });
    assert.notEqual(csd, originalCsd);
    assert.notEqual(disk, originalDisk);

    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'pianoRoll.blue', 'piano-roll-reloaded').ok);
    const reopened = doc.pianoRollTargets();
    assert.equal(reopened.length, targets.length);
    for (const [index, { id }] of reopened.entries()) {
      assert.notEqual(id, targets[index].id);
      assert.deepEqual(doc.pianoRoll(id), { ...expected[index], id });
    }
    assert.throws(() => doc.pianoRoll(target));
    assert.throws(() => doc.applyPianoRoll(change), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), csd);
    assert.equal(await doc.compile({ disk: true }), disk);
  },
);

test(
  'generated Node bindings resize one PianoRoll note through raw WASM and wrapper',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    // Raw WASM binding returns a boolean change flag and preserves state on rejection/no-op.
    const raw = new bindings.Project();
    try {
      assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-resize')).ok);
      const [rawTarget] = JSON.parse(raw.pianoRollTargets());
      const { document: rawDoc, revision: rawRev } = JSON.parse(raw.patch(undefined, '{}'));
      const rawXml = raw.saveXml();
      assert.equal(
        raw.applyPianoRoll(
          JSON.stringify({
            document: rawDoc,
            revision: rawRev,
            target: rawTarget.id,
            op: { type: 'resizeNote', index: 0, start: 0, duration: 4 },
          }),
        ),
        false,
      );
      assert.equal(raw.revision(), rawRev);
      assert.equal(raw.saveXml(), rawXml);
      assert.equal(
        raw.applyPianoRoll(
          JSON.stringify({
            document: rawDoc,
            revision: rawRev,
            target: rawTarget.id,
            op: { type: 'resizeNote', index: 0, start: 0, duration: 3 },
          }),
        ),
        true,
      );
      assert.equal(raw.revision(), rawRev + 1);
      assert.throws(
        () =>
          raw.applyPianoRoll(
            JSON.stringify({
              document: rawDoc,
              revision: rawRev,
              target: rawTarget.id,
              op: { type: 'resizeNote', index: 0, start: 1, duration: 2 },
            }),
          ),
        /stale/i,
      );
      assert.throws(
        () =>
          raw.applyPianoRoll(
            JSON.stringify({
              document: rawDoc,
              revision: rawRev + 1,
              target: rawTarget.id,
              op: { type: 'resizeNote', index: 0, start: 0, duration: 0 },
            }),
          ),
        /positive and advance past start/i,
      );
    } finally {
      raw.free();
    }

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-resize').ok);
    const targets = doc.pianoRollTargets();
    const [{ id: target }] = targets;
    const initial = targets.map(({ id }) => doc.pianoRoll(id));
    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target };
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const unchanged = doc.compile();
    assert.equal(
      doc.applyPianoRoll({ ...patch, op: { type: 'resizeNote', index: 0, start: 0, duration: 4 } }),
      false,
    );
    for (const op of [
      ['resizeNote', 0, 0, 3],
      { type: 'resizeNote', index: 0, start: 0, duration: 3, octave: 8 },
      { type: 'moveNote', index: 0, start: 0, octave: 8, scaleDegree: 0, duration: 3 },
      { type: 'resizeNote', index: 0, start: 0 },
      { type: 'resizeNote', index: 0, start: 0, duration: 3, extra: true },
      { type: 'restore' },
      { type: 'restoreSpan', index: 0, start: 0, duration: 3 },
      { type: 'restorePosition', index: 0, start: 0, octave: 8, scaleDegree: 0 },
    ]) {
      assert.throws(() => doc.applyPianoRoll({ ...patch, op }));
    }
    assert.throws(
      () =>
        doc.applyPianoRoll({
          ...patch,
          op: { type: 'resizeNote', index: 11, start: 0, duration: 3 },
        }),
      /Piano roll note index outside the authored list/,
    );
    for (const op of [
      { type: 'resizeNote', index: 0, start: 1e308, duration: 1e308 },
      { type: 'resizeNote', index: 0, start: 0, duration: 0 },
      { type: 'resizeNote', index: 0, start: 0, duration: -1 },
      { type: 'resizeNote', index: 0, start: 1e16, duration: 1 },
    ]) {
      const expected =
        op.start === 1e308
          ? /Piano roll note start and end must be finite/
          : /Piano roll note duration must be positive and advance past start/;
      assert.throws(() => doc.applyPianoRoll({ ...patch, op }), expected);
    }
    assert.equal(await unchanged, originalCsd);
    assert.equal(doc.saveXml(), before);
    assert.equal(doc.revision(), revision);

    const pendingFirst = doc.compile();
    const first = { ...patch, op: { type: 'resizeNote', index: 0, start: 0, duration: 3 } };
    assert.equal(doc.applyPianoRoll(first), true);
    await assert.rejects(pendingFirst, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.throws(() => doc.applyPianoRoll(first), /stale/i);

    const pendingNoop = doc.compile();
    assert.equal(
      doc.applyPianoRoll({
        document,
        revision: revision + 1,
        target,
        op: { type: 'resizeNote', index: 0, start: 0, duration: 3 },
      }),
      false,
    );
    const firstCsd = await pendingNoop;
    assert.notEqual(firstCsd, originalCsd);

    const pendingSecond = doc.compile();
    const second = {
      document,
      revision: revision + 1,
      target,
      op: { type: 'resizeNote', index: 0, start: 1, duration: 2 },
    };
    assert.equal(doc.applyPianoRoll(second), true);
    await assert.rejects(pendingSecond, aborted);
    assert.equal(doc.revision(), revision + 2);
    const expected = structuredClone(initial);
    expected[0].notes[0] = { start: 1, duration: 2, octave: 8, scaleDegree: 0 };
    assert.deepEqual(
      targets.map(({ id }) => doc.pianoRoll(id)),
      expected,
    );
    const saved = doc.saveXml();
    const secondCsd = await doc.compile();
    const secondDisk = await doc.compile({ disk: true });
    assert.ok(doc.load(saved, 'pianoRoll.blue', 'wrapper-resize-reloaded').ok);
    const reopened = doc.pianoRollTargets();
    assert.deepEqual(
      reopened.map(({ id }) => doc.pianoRoll(id)),
      expected.map((roll, index) => ({ ...roll, id: reopened[index].id })),
    );
    assert.throws(() => doc.applyPianoRoll(second), /wrong document/i);
    assert.equal(await doc.compile(), secondCsd);
    assert.equal(await doc.compile({ disk: true }), secondDisk);
  },
);

test(
  'generated Node bindings enforce piano roll creation and removal shapes and cancel compilation on commit',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const note = { start: 2, duration: 1, octave: 10, scaleDegree: 0 };
    const add = { type: 'addNote', ...note };
    const remove = { type: 'removeNote', index: 5 };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-note-structure')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawApply = (patch) => raw.applyPianoRoll(JSON.stringify(patch));
    const rawBefore = raw.saveXml();
    for (const op of [
      ['addNote', note.start, note.duration, note.octave, note.scaleDegree],
      { type: 'addNote', start: note.start, duration: note.duration, octave: note.octave },
      { ...add, index: 0 },
      { ...add, scaleDegree: 0.5 },
      ['removeNote', remove.index],
      { type: 'removeNote' },
      { ...remove, index: -1 },
      { ...remove, index: 0.5 },
      { ...remove, duration: 1 },
      { ...remove, type: 'restoreNote' },
      { ...remove, type: 'removeAttached' },
    ]) {
      assert.throws(() => rawApply({ ...rawPatch, op }), JSON.stringify(op));
    }
    assert.throws(() => rawApply({ ...rawPatch, op: add, extra: true }));
    assert.throws(() => rawApply([rawDocument, rawRevision, rawTarget, add]));
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    assert.equal(rawApply({ ...rawPatch, op: add }), true);
    assert.equal(raw.revision(), rawRevision + 1);
    assert.throws(() => rawApply({ ...rawPatch, op: remove }), /stale/i);
    assert.equal(rawApply({ ...rawPatch, revision: rawRevision + 1, op: remove }), true);
    assert.equal(raw.revision(), rawRevision + 2);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-note-structure').ok);
    const targets = doc.pianoRollTargets();
    const [{ id: target }] = targets;
    const initial = targets.map(({ id }) => doc.pianoRoll(id));
    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target };
    const before = doc.saveXml();
    const originalCsd = await doc.compile();
    const pendingInvalid = doc.compile();
    for (const [op, error] of [
      [{ ...add, start: -1 }, /Piano roll note start must be nonnegative/],
      [{ ...add, start: 1e308, duration: 1e308 }, /Piano roll note start and end must be finite/],
      [{ ...add, duration: 0 }, /Piano roll note duration must be positive and advance past start/],
      [{ ...add, scaleDegree: 13 }, /Piano roll note pitch outside the authored grid/],
      [
        { ...remove, index: initial[0].notes.length },
        /Piano roll note index outside the authored list/,
      ],
    ]) {
      assert.throws(() => doc.applyPianoRoll({ ...patch, op }), error);
    }
    assert.throws(() => doc.applyPianoRoll({ ...patch, op: { ...add, fieldValues: [] } }));
    assert.throws(() => doc.applyPianoRoll({ ...patch, op: { ...remove, note } }));
    assert.equal(await pendingInvalid, originalCsd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    const pendingAdd = doc.compile();
    assert.equal(doc.applyPianoRoll({ ...patch, op: add }), true);
    await assert.rejects(pendingAdd, aborted);
    assert.equal(doc.revision(), revision + 1);
    const expected = structuredClone(initial);
    expected[0].notes.push(note);
    expected[0].noteDetails.push({ noteTemplate: null, fieldValues: [] });
    assert.deepEqual(doc.pianoRoll(target), expected[0]);

    const pendingStale = doc.compile();
    assert.throws(() => doc.applyPianoRoll({ ...patch, op: remove }), /stale/i);
    const addedCsd = await pendingStale;
    assert.notEqual(addedCsd, originalCsd);

    const pendingRemove = doc.compile({ disk: true });
    assert.equal(doc.applyPianoRoll({ ...patch, revision: revision + 1, op: remove }), true);
    await assert.rejects(pendingRemove, aborted);
    assert.equal(doc.revision(), revision + 2);
    expected[0].notes.splice(remove.index, 1);
    expected[0].noteDetails.splice(remove.index, 1);
    assert.deepEqual(doc.pianoRollTargets(), targets);
    assert.deepEqual(
      targets.map(({ id }) => doc.pianoRoll(id)),
      expected,
    );
    assert.notEqual(await doc.compile(), addedCsd);
  },
);

test(
  'generated Node bindings enforce group piano roll shapes and cancel only for committed groups',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const moves = [
      { index: 1, start: 1, octave: 9, scaleDegree: 1 },
      { index: 0, start: 1, octave: 8, scaleDegree: 2 },
    ];
    const spans = [
      { index: 0, start: 2, duration: 3 },
      { index: 1, start: 2, duration: 3 },
    ];
    const move = { type: 'moveNotes', notes: moves };
    const resize = { type: 'resizeNotes', notes: spans };
    const remove = { type: 'removeNotes', indices: [5, 0] };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-note-groups')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    for (const op of [
      { ...move, notes: [moves[0], [0, 1, 8, 2]] },
      { ...move, notes: [moves[0], { ...moves[1], duration: 2 }] },
      { ...move, notes: [moves[0], { index: 0, start: 1, octave: 8 }] },
      { ...resize, notes: [spans[0], [1, 2, 3]] },
      { ...resize, notes: [spans[0], { ...spans[1], octave: 9 }] },
      { ...resize, notes: [spans[0], { index: 1, start: 2 }] },
      { ...remove, indices: [5, { index: 0 }] },
      { ...remove, indices: [5, 0.5] },
      { ...remove, noteKeys: [] },
      { ...remove, type: 'restoreNotes' },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op })),
        JSON.stringify(op),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-note-groups').ok);
    const [{ id: target }] = doc.pianoRollTargets();
    const { document, revision } = doc.patch(null, {});
    const apply = (op) => doc.applyPianoRoll({ document, revision: doc.revision(), target, op });
    const before = doc.saveXml();
    const expected = doc.pianoRoll(target).notes;
    const originalCsd = await doc.compile();
    const pendingInvalid = doc.compile();
    assert.throws(
      () => apply({ ...move, notes: [moves[0], { ...moves[1], scaleDegree: 13 }] }),
      /Piano roll note pitch outside the authored grid/,
    );
    assert.throws(
      () => apply({ ...resize, notes: [spans[0], { ...spans[1], duration: 0 }] }),
      /Piano roll note duration must be positive and advance past start/,
    );
    assert.throws(
      () => apply({ ...remove, indices: [5, expected.length] }),
      /Piano roll note index outside the authored list/,
    );
    assert.equal(await pendingInvalid, originalCsd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    for (const op of [move, resize]) {
      const current = doc.revision();
      const pending = doc.compile();
      assert.equal(apply(op), true);
      await assert.rejects(pending, aborted);
      assert.equal(doc.revision(), current + 1);
      const csd = await doc.compile();
      const pendingNoop = doc.compile();
      assert.equal(apply(op), false);
      assert.equal(await pendingNoop, csd);
      assert.equal(doc.revision(), current + 1);
    }

    const pendingRemove = doc.compile({ disk: true });
    assert.equal(apply(remove), true);
    await assert.rejects(pendingRemove, aborted);
    assert.equal(doc.revision(), revision + 3);
    expected[1] = { start: 2, duration: 3, octave: 9, scaleDegree: 1 };
    assert.deepEqual(
      doc.pianoRoll(target).notes,
      expected.filter((_, index) => !remove.indices.includes(index)),
    );
  },
);

test(
  'generated Node bindings require complete named paste records and cancel compilation on commit',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const first = {
      start: 2,
      duration: 1,
      octave: 8,
      scaleDegree: 0,
      fieldValues: [],
      noteTemplate: null,
    };
    const second = {
      ...first,
      scaleDegree: 2,
      noteTemplate: 'i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> 45 0 1',
    };
    const op = { type: 'pasteNotes', notes: [first, second] };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-paste')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawBefore = raw.saveXml();
    const { noteTemplate: _template, ...missingTemplate } = second;
    const { fieldValues: _fields, ...missingFields } = second;
    for (const invalid of [
      [2, 1, 8, 2, [], null],
      missingTemplate,
      missingFields,
      { ...second, noteTemplate: 42 },
      { ...second, fieldValues: ['1'] },
      { ...second, id: 'private-note-key' },
    ]) {
      assert.throws(
        () =>
          raw.applyPianoRoll(
            JSON.stringify({
              document: rawDocument,
              revision: rawRevision,
              target: rawTarget,
              op: { ...op, notes: [first, invalid] },
            }),
          ),
        JSON.stringify(invalid),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-paste').ok);
    const [{ id: target }] = doc.pianoRollTargets();
    const initial = doc.pianoRoll(target).notes;
    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target, op };
    const before = doc.saveXml();
    const csd = await doc.compile();
    const pendingInvalid = doc.compile();
    assert.throws(
      () =>
        doc.applyPianoRoll({
          ...patch,
          op: { ...op, notes: [first, { ...second, fieldValues: [1] }] },
        }),
      /Piano roll note has more fields than the target roll/,
    );
    assert.equal(await pendingInvalid, csd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    for (const [noteTemplate, message] of [
      [NaN, /require finite numbers/],
      [Infinity, /require finite numbers/],
      [-Infinity, /require finite numbers/],
      [Object(NaN), /template must be a string or null/],
    ]) {
      const pending = doc.compile();
      assert.throws(
        () =>
          doc.applyPianoRoll({
            ...patch,
            op: { ...op, notes: [first, { ...second, noteTemplate }] },
          }),
        { name: 'TypeError', message },
      );
      assert.equal(await pending, csd);
      assert.equal(doc.revision(), revision);
      assert.equal(doc.saveXml(), before);
    }

    const pendingPaste = doc.compile({ disk: true });
    assert.equal(doc.applyPianoRoll(patch), true);
    await assert.rejects(pendingPaste, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.deepEqual(doc.pianoRoll(target).notes, [
      ...initial,
      { start: 2, duration: 1, octave: 8, scaleDegree: 0 },
      { start: 2, duration: 1, octave: 8, scaleDegree: 2 },
    ]);
    assert.match(doc.saveXml(), /&lt;FREQ&gt; &lt;FREQ&gt; 45 0 1<\/noteTemplate>/);
    const editedCsd = await doc.compile();
    const pendingStale = doc.compile();
    assert.throws(() => doc.applyPianoRoll(patch), /stale/i);
    assert.equal(await pendingStale, editedCsd);
    assert.notEqual(editedCsd, csd);
  },
);

test(
  'generated Node bindings require complete piano roll properties and cancel only committed edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const updated = {
      instrumentId: ' 2 ',
      template: 'i  <INSTR_ID> <START> <DUR> <FREQ> <FREQ> 71 0 1  ',
      baseFrequency: 440,
      pchGenerationMethod: 2,
      transposition: 1,
    };
    const op = { type: 'setProperties', ...updated };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-properties')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    const { transposition: _transposition, ...incomplete } = op;
    for (const invalid of [
      ['setProperties', ...Object.values(updated)],
      incomplete,
      { ...op, scaleName: 'read-only' },
      { ...op, pchGenerationMethod: 1.5 },
      { ...op, baseFrequency: '440' },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op: invalid })),
        JSON.stringify(invalid),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-properties').ok);
    const [{ id: target }] = doc.pianoRollTargets();
    const initial = doc.pianoRoll(target);
    const { document, revision } = doc.patch(null, {});
    const patch = { document, revision, target, op };
    const before = doc.saveXml();
    const csd = await doc.compile();
    const pendingInvalid = doc.compile();
    assert.throws(
      () => doc.applyPianoRoll({ ...patch, op: { ...op, transposition: 2147483648 } }),
      /Piano roll transposition must be a signed 32-bit integer/,
    );
    assert.throws(
      () => doc.applyPianoRoll({ ...patch, op: { ...op, baseFrequency: Infinity } }),
      /require finite numbers/,
    );
    assert.equal(await pendingInvalid, csd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    const pendingCommit = doc.compile({ disk: true });
    assert.equal(doc.applyPianoRoll(patch), true);
    await assert.rejects(pendingCommit, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.deepEqual(doc.pianoRoll(target), { ...initial, ...updated, degrees: 12, midi: true });
    const edited = doc.saveXml();
    const updatedCsd = await doc.compile();
    assert.match(updatedCsd, /i2\t5\.0\t3\t97\t97\t71\t0\t1/);

    const pendingNoop = doc.compile();
    assert.throws(() => doc.applyPianoRoll(patch), /stale/i);
    assert.equal(doc.applyPianoRoll({ ...patch, revision: revision + 1 }), false);
    assert.equal(await pendingNoop, updatedCsd);
    assert.equal(doc.revision(), revision + 1);
    assert.equal(doc.saveXml(), edited);
  },
);

test(
  'generated Node bindings import and reset piano roll scales with strict operations',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const importScale = { type: 'importScale', text: 'Narrow tuning\n2\n3/2\n3' };
    const reset = { type: 'resetScale' };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-scale')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    for (const op of [
      ['importScale', importScale.text],
      ['resetScale'],
      { type: 'importScale' },
      { type: 'importScale', text: 3 },
      { ...importScale, scaleName: 'unexpected' },
      { ...reset, text: importScale.text },
      { type: 'restoreScale', text: importScale.text },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op })),
        JSON.stringify(op),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-scale').ok);
    const [{ id: target }] = doc.pianoRollTargets();
    const { document, revision } = doc.patch(null, {});
    const apply = (op, atRevision = doc.revision()) =>
      doc.applyPianoRoll({ document, revision: atRevision, target, op });
    const initial = doc.pianoRoll(target);
    const before = doc.saveXml();
    const csd = await doc.compile();
    const pendingInvalid = doc.compile();
    assert.throws(
      () => apply({ ...importScale, text: 'Bad scale\n1\n2/0' }),
      /Invalid Scala ratio/,
    );
    assert.throws(() => apply({ ...reset, text: importScale.text }));
    assert.equal(await pendingInvalid, csd);
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), before);

    const pendingImport = doc.compile();
    assert.equal(apply(importScale), true);
    await assert.rejects(pendingImport, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.deepEqual(doc.pianoRoll(target), {
      ...initial,
      scaleName: 'Narrow tuning',
      baseFrequency: 261.625565,
      degrees: 2,
    });
    const imported = doc.saveXml();
    const importedCsd = await doc.compile();
    assert.notEqual(importedCsd, csd);

    const pendingUnchangedImport = doc.compile();
    assert.equal(apply(importScale), false);
    assert.throws(() => apply(reset, revision), /stale/i);
    assert.equal(await pendingUnchangedImport, importedCsd);
    assert.equal(doc.revision(), revision + 1);
    assert.equal(doc.saveXml(), imported);

    const pendingReset = doc.compile({ disk: true });
    assert.equal(apply(reset), true);
    await assert.rejects(pendingReset, aborted);
    assert.equal(doc.revision(), revision + 2);
    assert.deepEqual(doc.pianoRoll(target), {
      ...initial,
      scaleName: '12TET',
      baseFrequency: 261.625565,
      degrees: 12,
    });
    const resetXml = doc.saveXml();
    const resetCsd = await doc.compile();
    assert.notEqual(resetCsd, importedCsd);

    const pendingUnchangedReset = doc.compile();
    assert.equal(apply(reset), false);
    assert.equal(await pendingUnchangedReset, resetCsd);
    assert.equal(doc.revision(), revision + 2);
    assert.equal(doc.saveXml(), resetXml);
  },
);

test(
  'generated Node bindings edit ordered piano roll field definitions atomically',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const depth = {
      fieldName: 'depth',
      fieldType: 'CONTINUOUS',
      minValue: 0,
      maxValue: 1,
      defaultValue: 0.5,
    };
    const route = {
      fieldName: 'route',
      fieldType: 'DISCRETE',
      minValue: 0,
      maxValue: 8,
      defaultValue: 2,
    };
    const add = { type: 'addField', definition: depth };
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-fields')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    for (const op of [
      ['addField', depth],
      { type: 'addField' },
      { ...add, definition: { ...depth, index: 0 } },
      { ...add, definition: { ...depth, fieldType: 'continuous' } },
      { ...add, definition: { ...depth, fieldType: { CONTINUOUS: null } } },
      { ...add, definition: { ...depth, fieldName: ' \uFEFF ' } },
      { type: 'updateField', index: 0, definition: { defaultValue: 0.25 } },
      { type: 'removeField', index: '0' },
      { type: 'moveField', from: 0, to: 1 },
      { type: 'restoreFields' },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op })),
        JSON.stringify(op),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-fields').ok);
    const targets = doc.pianoRollTargets();
    const [{ id: target }] = targets;
    const { document, revision } = doc.patch(null, {});
    const apply = (op, atRevision = doc.revision()) =>
      doc.applyPianoRoll({ document, revision: atRevision, target, op });
    const initial = doc.pianoRoll(target);
    assert.deepEqual(initial.fieldDefinitions, []);
    const csd = await doc.compile();
    const pendingAdd = doc.compile();
    assert.equal(apply(add), true);
    await assert.rejects(pendingAdd, aborted);
    assert.equal(doc.revision(), revision + 1);
    const withField = (definition) => ({
      ...initial,
      fieldDefinitions: [definition],
      noteDetails: initial.noteDetails.map(({ noteTemplate }) => ({
        noteTemplate,
        fieldValues: [definition.defaultValue],
      })),
    });
    assert.deepEqual(doc.pianoRoll(target), withField(depth));
    const afterAdd = doc.saveXml();
    assert.equal(
      Array.from(afterAdd.matchAll(/<field name="depth" val="0.5"\/>/g)).length,
      initial.notes.length,
    );

    const pendingUnchanged = doc.compile();
    assert.equal(apply({ type: 'updateField', index: 0, definition: depth }), false);
    assert.equal(apply({ type: 'moveField', index: 0, to: 0 }), false);
    assert.throws(() => apply(add), /field name already exists/i);
    assert.throws(
      () => apply({ ...add, definition: { ...depth, maxValue: Infinity } }),
      /require finite numbers/,
    );
    assert.throws(
      () =>
        apply({
          type: 'updateField',
          index: 0,
          definition: { ...depth, minValue: 0.6, defaultValue: 0.75 },
        }),
      /field value is outside its declared range/i,
    );
    assert.throws(() => apply({ type: 'removeField', index: 0 }, revision), /stale/i);
    assert.equal(await pendingUnchanged, csd);
    assert.equal(doc.revision(), revision + 1);
    assert.equal(doc.saveXml(), afterAdd);

    assert.equal(apply({ type: 'addField', definition: route }), true);
    assert.equal(apply({ type: 'moveField', index: 1, to: 0 }), true);
    assert.deepEqual(doc.pianoRoll(target).fieldDefinitions, [route, depth]);
    const pendingRemove = doc.compile({ disk: true });
    assert.equal(apply({ type: 'removeField', index: 1 }), true);
    await assert.rejects(pendingRemove, aborted);
    assert.deepEqual(doc.pianoRoll(target), withField(route));
    assert.deepEqual(doc.pianoRollTargets(), targets);
    assert.equal(doc.revision(), revision + 4);
    assert.equal(await doc.compile(), csd);
  },
);

test(
  'a loaded piano roll field retains its exact name and note values when its default changes',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    ).replace(
      '<pianoNote>',
      '<fieldDef name="gain&#9;legacy" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote>',
    );
    assert.ok(doc.load(xml, 'field.blue', 'retained-name').ok);
    const [{ id: target }] = doc.pianoRollTargets();
    const { document, revision } = doc.patch(null, {});
    const initial = doc.pianoRoll(target);
    const definition = { ...initial.fieldDefinitions[0], defaultValue: 0.25 };
    assert.equal(definition.fieldName, 'gain\tlegacy');
    const update = (def) =>
      doc.applyPianoRoll({
        document,
        revision: doc.revision(),
        target,
        op: { type: 'updateField', index: 0, definition: def },
      });
    const before = await doc.compile();
    const pending = doc.compile();
    assert.equal(update(definition), true);
    await assert.rejects(pending, aborted);
    const unchanged = doc.compile();
    assert.equal(update(definition), false);
    assert.throws(() => update({ ...definition, fieldName: 'other\tname' }), /field name/i);
    assert.equal(await unchanged, before);
    assert.equal(doc.revision(), revision + 1);
    const saved = doc.saveXml();
    assert.match(saved, /name="gain&#9;legacy"/);
    assert.ok(doc.load(saved, 'saved.blue', 'retained-reload').ok);
    const [{ id: reopened }] = doc.pianoRollTargets();
    assert.deepEqual(doc.pianoRoll(reopened), {
      ...initial,
      id: reopened,
      fieldDefinitions: [definition],
    });
  },
);

test(
  'generated Node bindings edit piano roll note values and templates atomically',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    )
      .replace('80 0 1</noteTemplate>', '&lt;gain&gt; &lt;route&gt; 1</noteTemplate>')
      .replace(/(<pianoNote>[\s\S]*?)<noteTemplate>[^<]*<\/noteTemplate>/, '$1')
      .replace(
        '<pianoNote>',
        '<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>' +
          '<fieldDef name="route" fieldType="DISCRETE" min="0" max="4" default="0"/><pianoNote>',
      );
    const values = (field, ...entries) => ({
      type: 'setFieldValues',
      field,
      values: entries.map(([index, value]) => ({ index, value })),
    });
    const template = (template) => ({ type: 'setNoteTemplate', index: 0, template });
    const batch = values(0, [0, 0.75], [1, 0.8]);
    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-note-values')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    for (const op of [
      ['setFieldValues', 0, batch.values],
      { ...batch, values: [[0, 0.75]] },
      { ...batch, values: [{ index: 0 }] },
      { ...batch, values: [{ index: 0, value: 0.75, field: 1 }] },
      { ...batch, field: '0' },
      { type: 'setNoteTemplate', index: 0 },
      template(null),
      { ...template('x'), noteTemplate: 'x' },
      { type: 'restoreNoteDetails' },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op })),
        JSON.stringify(op),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-note-values').ok);
    const targets = doc.pianoRollTargets();
    const [{ id: target }] = targets;
    const { document, revision } = doc.patch(null, {});
    const apply = (op, atRevision = doc.revision()) =>
      doc.applyPianoRoll({ document, revision: atRevision, target, op });
    const initial = doc.pianoRoll(target);
    assert.equal(initial.noteDetails.length, initial.notes.length);
    assert.deepEqual(initial.noteDetails[0], { noteTemplate: null, fieldValues: [0.5, 0] });
    const detached = doc.pianoRoll(target);
    detached.noteDetails[0].fieldValues[0] = 1;
    assert.deepEqual(doc.pianoRoll(target), initial);
    const original = await doc.compile();
    const pendingBatch = doc.compile();
    assert.equal(apply(batch), true);
    await assert.rejects(pendingBatch, aborted);
    assert.equal(doc.revision(), revision + 1);
    assert.deepEqual(doc.pianoRoll(target).noteDetails.slice(0, 2), [
      { noteTemplate: null, fieldValues: [0.75, 0] },
      { ...initial.noteDetails[1], fieldValues: [0.8, 0] },
    ]);
    const edited = await doc.compile();
    assert.notEqual(edited, original);
    const afterBatch = doc.saveXml();

    const pendingUnchanged = doc.compile();
    assert.equal(apply(batch), false);
    assert.equal(apply(template(initial.template)), false);
    assert.throws(() => apply(template(''), revision), /stale/i);
    assert.throws(() => apply(values(0, [0, NaN])), /require finite numbers/);
    assert.throws(() => apply(values(0, [0, 0.8], [0, 0.9])), /note index appears more than once/i);
    assert.throws(() => apply(values(1, [0, 1], [1, 1.5])), /field value is outside/i);
    assert.throws(() => apply(template('invalid\0text')), /template contains a character/i);
    assert.equal(await pendingUnchanged, edited);
    assert.equal(doc.revision(), revision + 1);
    assert.equal(doc.saveXml(), afterBatch);

    const pendingTemplate = doc.compile({ disk: true });
    const override = initial.template.replace(/ 1$/, ' 2');
    assert.equal(apply(template(override)), true);
    await assert.rejects(pendingTemplate, aborted);
    assert.equal(doc.pianoRoll(target).noteDetails[0].noteTemplate, override);
    assert.notEqual(await doc.compile(), edited);
    assert.equal(apply(template('')), true);
    assert.equal(doc.pianoRoll(target).noteDetails[0].noteTemplate, null);
    assert.equal(doc.revision(), revision + 3);
    assert.deepEqual(doc.pianoRollTargets(), targets);
    assert.equal(doc.saveXml(), afterBatch);
    assert.equal(await doc.compile(), edited);
  },
);

test(
  'generated Node bindings validate and reload piano roll timing edits',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    );
    const snap = { type: 'setSnap', enabled: false, value: 'FRAME' };
    const ruler = {
      type: 'setRuler',
      useGlobalRuler: true,
      primaryTimeDisplay: 'BBST',
      secondaryRulerEnabled: true,
      secondaryTimeDisplay: 'SMPTE',
    };

    const raw = new bindings.Project();
    t.after(() => raw.free());
    assert.ok(JSON.parse(raw.loadXml(xml, 'pianoRoll.blue', 'raw-timing')).ok);
    const [{ id: rawTarget }] = JSON.parse(raw.pianoRollTargets());
    const { document: rawDocument, revision: rawRevision } = JSON.parse(raw.patch(undefined, '{}'));
    const rawPatch = { document: rawDocument, revision: rawRevision, target: rawTarget };
    const rawBefore = raw.saveXml();
    for (const op of [
      ['setSnap', false, 'FRAME'],
      { type: 'setSnap', value: 'FRAME' },
      { ...snap, enabled: 'false' },
      { ...snap, value: 1 },
      { ...snap, snapBeats: 0 },
      ['setRuler', true, 'BBST', true, 'SMPTE'],
      { ...ruler, secondaryTimeDisplay: undefined },
      { ...ruler, secondaryRulerEnabled: 1 },
      { ...ruler, primaryTimeDisplay: null },
      { ...ruler, secondary_time_display: 'SMPTE' },
      { type: 'restoreRuler' },
    ]) {
      assert.throws(
        () => raw.applyPianoRoll(JSON.stringify({ ...rawPatch, op })),
        JSON.stringify(op),
      );
    }
    assert.equal(raw.revision(), rawRevision);
    assert.equal(raw.saveXml(), rawBefore);

    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'wrapper-timing').ok);
    const targets = doc.pianoRollTargets();
    const [{ id: target }, { id: sibling }] = targets;
    const initial = doc.pianoRoll(target);
    const initialSibling = doc.pianoRoll(sibling);
    const { document, revision } = doc.patch(null, {});
    const apply = (op, atRevision = doc.revision()) =>
      doc.applyPianoRoll({ document, revision: atRevision, target, op });
    const initialCsd = await doc.compile();
    const initialDiskCsd = await doc.compile({ disk: true });
    assert.equal(initial.snapValue, 'BEAT');
    assert.equal(initial.primaryTimeDisplay, 'BEATS');

    const pendingSnap = doc.compile();
    assert.equal(apply(snap), true);
    await assert.rejects(pendingSnap, aborted);
    assert.deepEqual(doc.pianoRoll(target), {
      ...initial,
      snapEnabled: false,
      snapValue: 'FRAME',
      snapBeats: null,
    });
    const pendingRuler = doc.compile({ disk: true });
    assert.equal(apply(ruler), true);
    await assert.rejects(pendingRuler, aborted);

    const saved = doc.saveXml();
    const pendingUnchanged = doc.compile();
    assert.equal(apply(snap), false);
    assert.equal(apply(ruler), false);
    assert.throws(() => apply(ruler, revision), /stale/i);
    assert.throws(() => apply({ ...snap, value: 'QUARTER' }), /Unknown piano roll snap value/);
    assert.throws(
      () => apply({ ...ruler, secondaryTimeDisplay: 'INVALID' }),
      /Unknown piano roll time display/,
    );
    assert.equal(await pendingUnchanged, initialCsd);
    assert.equal(doc.revision(), revision + 2);
    assert.deepEqual(doc.pianoRollTargets(), targets);
    assert.deepEqual(doc.pianoRoll(sibling), initialSibling);
    assert.equal(doc.saveXml(), saved);
    assert.deepEqual(doc.pianoRoll(target), {
      ...initial,
      snapEnabled: false,
      snapValue: 'FRAME',
      snapBeats: null,
      useGlobalRuler: true,
      primaryTimeDisplay: 'BBST',
      secondaryRulerEnabled: true,
      secondaryTimeDisplay: 'SMPTE',
      effectivePrimaryTimeDisplay: 'TIME',
      effectiveSecondaryTimeDisplay: null,
    });

    const edited = doc.pianoRoll(target);
    assert.ok(doc.load(saved, 'saved.blue', 'reopened-timing').ok);
    const [{ id: reopened }] = doc.pianoRollTargets();
    assert.notEqual(reopened, target);
    assert.equal(doc.revision(), 0);
    assert.deepEqual(doc.pianoRoll(reopened), { ...edited, id: reopened });
    assert.throws(() => apply(ruler), /wrong document/i);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile(), initialCsd);
    assert.equal(await doc.compile({ disk: true }), initialDiskCsd);
  },
);

test(
  'generated Node bindings validate zoom, retain local dimensions and leave CSD unchanged',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(
      new URL('../../examples/soundObjects/pianoRoll.blue', import.meta.url),
      'utf8',
    ).replace(
      /<pixelSecond>64<\/pixelSecond>(\s*<noteHeight>)15/,
      (_, heightTag) => `<pixelSecond>510</pixelSecond>${heightTag}24`,
    );
    assert.ok(doc.load(xml, 'pianoRoll.blue', 'zoom').ok);
    const [{ id: target }, { id: sibling }] = doc.pianoRollTargets();
    const initial = doc.pianoRoll(target);
    const siblingBefore = doc.pianoRoll(sibling);
    assert.equal(initial.pixelSecond, 510);
    assert.equal(initial.noteHeight, 24);
    const csd = await doc.compile();
    const { document, revision } = doc.patch(null, {});
    const apply = (op, atRevision = doc.revision()) =>
      doc.applyPianoRoll({ document, revision: atRevision, target, op });

    for (const op of [
      ['zoom', 'verticalOut'],
      { type: 'zoom' },
      { type: 'zoom', direction: 'up' },
      { type: 'zoom', direction: 'horizontalIn', pixelSecond: 250 },
      { type: 'restoreZoom', pixelSecond: 64, noteHeight: 15 },
    ]) {
      assert.throws(() => apply(op), JSON.stringify(op));
    }
    assert.equal(doc.revision(), revision);
    assert.deepEqual(doc.pianoRoll(target), initial);

    const horizontal = { type: 'zoom', direction: 'horizontalIn' };
    const vertical = { type: 'zoom', direction: 'verticalIn' };
    assert.equal(apply(horizontal), true);
    assert.equal(apply(vertical), true);
    assert.equal(apply(horizontal), false);
    assert.equal(apply(vertical), false);
    assert.throws(() => apply(horizontal, revision), /stale/i);
    assert.equal(doc.revision(), revision + 2);
    assert.deepEqual(doc.pianoRoll(sibling), siblingBefore);
    const expected = { ...initial, pixelSecond: 512, noteHeight: 25 };
    assert.deepEqual(doc.pianoRoll(target), expected);
    const saved = doc.saveXml();
    assert.ok(doc.load(saved, 'saved.blue', 'reopened-zoom').ok);
    const [{ id: reopened }] = doc.pianoRollTargets();
    assert.deepEqual(doc.pianoRoll(reopened), { ...expected, id: reopened });
    assert.equal(await doc.compile(), csd);
  },
);

test(
  'generated Node bindings round-trip edits and recover after failed replacement',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'example.blue', 'test').ok);
    const step = new bindings.Project();
    try {
      assert.ok(JSON.parse(step.loadXml(xml, 'example.blue', 'limits')).ok);
      assert.throws(
        () => step.compileStep(false, '[{"kind":"text","text":"extra"}]'),
        /extra host responses/i,
      );
      assert.throws(
        () => step.compileStep(false, JSON.stringify(Array(257).fill({ kind: 'text', text: '' }))),
        /too many host replies/i,
      );
      assert.throws(() => step.compileStep(false, ' '.repeat(8 * 1024 * 1024 + 1)), /exceed 8 MiB/);
      const baseline = JSON.parse(step.compileStep(false, '[]')).csd;
      assert.equal(baseline, step.toCSD());
      for (const invalid of [
        'null',
        '[]',
        '{"late.wav":"1"}',
        '{"late.wav":{"channels":1}}',
        '{"late.wav":1.5}',
        '{"late.wav":0}',
        '{"late.wav":-1}',
        '{"late.wav":4294967296}',
        '{"":1}',
      ]) {
        assert.throws(() => step.compileStep(false, '[]', undefined, invalid));
      }
      assert.equal(
        JSON.parse(step.compileStep(false, '[]', undefined, '{"late.wav":1}')).csd,
        baseline,
      );
    } finally {
      step.free();
    }
    const initial = doc.saveXml();
    const undo = doc.edit({ title: 'Modified' });
    assert.equal(doc.inspect().title, 'Modified');
    const redo = doc.edit(undo);
    assert.equal(doc.saveXml(), initial);
    doc.edit(redo);
    assert.equal(doc.inspect().title, 'Modified');
    const before = doc.saveXml();
    assert.equal(doc.load('<broken>', 'broken.blue', 'bad').ok, false);
    assert.equal(doc.saveXml(), before);
    await assert.rejects(doc.compile());
    assert.ok(doc.load(initial, 'saved.blue', 'again').ok);
    for (const disk of [true, false]) {
      const plain = await doc.compile({ disk });
      assert.match(plain, /<CsoundSynthesizer>/);
      const hosted = await doc.compile({
        disk,
        openSession: () => ({
          resolve() {
            throw new Error('Unexpected request');
          },
          dispose() {},
        }),
      });
      assert.equal(hosted, plain);
    }
  },
);

test(
  'target projections are detached and only successful patches cancel compilation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'test').ok);
    const initialCsd = await doc.compile();
    const initialXml = doc.saveXml();
    assert.match(initialCsd, /550/);
    const [first, second] = doc.scoreTargets();
    assert.equal(first.name, second.name);
    second.text = 'detached';
    assert.equal(doc.scoreTargets()[1].text, 'i1 0 2 550 0.2');
    const [instrument] = doc.instrumentTargets();
    assert.deepEqual(instrument, {
      id: instrument.id,
      arrangementId: '1',
      name: 'Sine',
      kind: 'blue.orchestra.GenericInstrument',
      enabled: true,
      text: doc.inspect().instrumentText,
      comment: '',
      globalOrc: '',
      globalSco: '',
      udoCode: '',
    });
    const text = instrument.text.replace('ifreq = p4', 'ifreq = p4 * 2');
    instrument.text = 'detached';
    assert.equal(doc.instrumentTargets()[0].text, doc.inspect().instrumentText);
    const patch = doc.patch(second.id, {
      scoreText: 'i1 0 2 880 0.2',
      instrument: { target: instrument.id, text },
    });
    const pending = doc.compile();
    const undo = doc.applyPatch(patch);
    await assert.rejects(pending, aborted);
    assert.equal(doc.revision(), 1);
    assert.deepEqual(doc.scoreTargets()[0], first);
    const current = doc.compile();
    assert.throws(() => doc.applyPatch(patch), /stale/i);
    const editedCsd = await current;
    const editedXml = doc.saveXml();
    assert.equal(doc.instrumentTargets()[0].text, text);
    assert.ok(editedCsd.includes('ifreq = p4 * 2'));
    assert.match(editedCsd, /880/);
    assert.doesNotMatch(editedCsd, /550/);
    const redo = doc.applyPatch(undo);
    assert.equal(await doc.compile(), initialCsd);
    assert.equal(doc.saveXml(), initialXml);
    assert.equal(doc.scoreTargets()[1].text, 'i1 0 2 550 0.2');
    doc.applyPatch(redo);
    assert.equal(await doc.compile(), editedCsd);
    assert.equal(doc.saveXml(), editedXml);
    assert.ok(doc.load(xml, 'targets.blue', 'test').ok);
    assert.throws(() => doc.applyPatch(patch), /wrong document/i);
    const rejectBody = (target, reason) => {
      const before = doc.saveXml();
      const revision = doc.revision();
      assert.throws(
        () => doc.applyPatch(doc.patch(null, { title: 'Rejected', instrument: { target, text } })),
        reason,
      );
      assert.equal(doc.saveXml(), before);
      assert.equal(doc.revision(), revision);
    };
    rejectBody(instrument.id, /invalid instrument target/i);
    const stillCurrent = doc.compile();
    const envelope = doc.patch(null, { title: 'Rejected' });
    const positional = ['Rejected', null, null];
    for (const submit of [
      () => doc.edit(positional),
      () => doc.patch(null, positional),
      () => doc.applyPatch([envelope.document, envelope.revision, null, envelope.edit]),
      () => doc.applyPatch({ ...envelope, edit: positional }),
    ]) {
      assert.throws(submit, /named fields/);
    }
    const malformed = { title: 'Rejected', instrument: [doc.instrumentTargets()[0].id, text] };
    assert.throws(() => doc.edit(malformed), /instrument edit object/i);
    assert.throws(() => doc.patch(null, malformed), /instrument edit object/i);
    assert.equal(doc.revision(), 0);
    assert.equal(doc.saveXml(), initialXml);
    assert.equal(await stillCurrent, initialCsd);
    const compiling = doc.compile();
    const newTarget = doc.instrumentTargets()[0];
    const inverse = doc.edit({ instrument: { target: newTarget.id, text } });
    assert.deepEqual(inverse.instrument, { target: newTarget.id, text: newTarget.text });
    await assert.rejects(compiling, aborted);
    assert.equal(doc.inspect().instrumentText, text);
    doc.edit(inverse);
    assert.equal(doc.saveXml(), initialXml);
    const script = xml.replace(
      'blue.orchestra.GenericInstrument',
      'blue.orchestra.PythonInstrument',
    );
    assert.ok(doc.load(script, 'script.blue', 'script').ok);
    const [scriptRow] = doc.instrumentTargets();
    assert.equal(scriptRow.text, newTarget.text);
    const saved = doc.saveXml();
    const original = doc.edit({
      instrument: { target: scriptRow.id, text: "instrument = 'out 0'" },
    });
    doc.edit(original);
    assert.equal(doc.saveXml(), saved);
    for (const language of ['Python', 'JavaScript']) {
      const op = { type: 'add' + language };
      const { document, revision } = doc.patch(null, {});
      assert.throws(() =>
        doc.applyArrangement({ document, revision, op: { ...op, target: scriptRow.id } }),
      );
      const { target, action } = doc.applyArrangement({ document, revision, op });
      assert.equal(action, 'add');
      const row = doc.instrumentTargets().find((r) => r.id === target);
      assert.equal(row.kind, 'blue.orchestra.' + language + 'Instrument');
      for (const key of ['text', 'globalOrc', 'globalSco', 'udoCode', 'comment'])
        assert.equal(typeof row[key], 'string');
      const source =
        language === 'Python' ? 'raise Exception("never run")' : 'throw new Error("never run")';
      doc.edit({ instrument: { target, text: source } });
      assert.equal(doc.instrumentTargets().find((r) => r.id === target).text, source);
    }
    const authored = doc.saveXml();
    assert.ok(doc.load(authored, 'script.blue', 'reopened').ok);
    assert.equal(doc.saveXml(), authored);
  },
);

test(
  'nested timeline snapshots link to editable targets for one document lifetime',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    assert.throws(() => doc.scoreTimeline(), /No project loaded/);
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'original').ok);
    const saved = doc.saveXml();
    const [group] = doc.scoreTimeline();
    assert.equal(group.kind, 'poly');
    const [first, parent] = group.layers[0].objects;
    assert.equal(parent.kind, 'blue.soundObject.PolyObject');
    assert.equal(parent.target, null);
    assert.equal(parent.startBeat, 2);
    const nested = parent.layers[0].objects[0];
    assert.equal(nested.startBeat, 0);
    assert.equal(nested.durationBeats, 2);
    assert.deepEqual(
      [first.target, nested.target],
      doc.scoreTargets().map(({ id }) => id),
    );
    const patch = doc.patch(nested.target, { scoreText: 'i1 0 2 880 0.2' });
    nested.name = 'detached';
    const timeline = doc.scoreTimeline();
    assert.equal(timeline[0].layers[0].objects[1].layers[0].objects[0].name, 'Sine Phrase');
    assert.equal(doc.revision(), 0);
    assert.equal(doc.saveXml(), saved);
    assert.equal(doc.load('<', 'invalid.blue', 'failed').ok, false);
    assert.deepEqual(doc.scoreTimeline(), timeline);
    assert.ok(doc.load(xml, 'targets.blue', 'replacement').ok);
    assert.notEqual(
      doc.scoreTimeline()[0].layers[0].objects[1].layers[0].objects[0].target,
      nested.target,
    );
    const replacement = doc.saveXml();
    assert.throws(() => doc.applyPatch(patch), /wrong document/i);
    assert.equal(doc.saveXml(), replacement);
    doc.close();
    assert.throws(() => doc.scoreTimeline(), /closed/);
  },
);

test('host layout is validated before acquisition and captured for one compile', async (t) => {
  const layouts = [];
  class Project {
    compileStep(_disk, input, _processor, layout) {
      layouts.push(layout === undefined ? undefined : JSON.parse(layout));
      if (JSON.parse(input).length) return JSON.stringify({ csd: 'ready' });
      return JSON.stringify({ request: { kind: 'audio', path: 'clip.wav' } });
    }
    free() {}
  }
  const doc = new BlueProject({ Project });
  t.after(() => doc.close());
  let opened = 0;
  const audioLayout = { 'late.wav': 1 };
  const openSession = () => {
    opened++;
    return {
      resolve(request) {
        assert.deepEqual(request, { kind: 'audio', path: 'clip.wav' });
        audioLayout['late.wav'] = 2;
        return { kind: 'audio', path: 'clip.wav', channels: 1, sampleRate: 8000, frames: 8000 };
      },
      dispose() {},
    };
  };
  for (const invalid of [
    null,
    [],
    new Map(),
    'late.wav',
    { '': 1 },
    { 'late.wav': '1' },
    { 'late.wav': { channels: 1 } },
    { 'late.wav': 1.5 },
    { 'late.wav': 0 },
    { 'late.wav': -1 },
    { 'late.wav': Infinity },
    { 'late.wav': 0x100000000 },
  ]) {
    await assert.rejects(doc.compile({ audioLayout: invalid, openSession }), TypeError);
  }
  await assert.rejects(doc.compile({ audioLayout }), /requires an openSession/);
  assert.equal(opened, 0);
  assert.equal(await doc.compile({ audioLayout, openSession }), 'ready');
  assert.equal(await doc.compile({ openSession }), 'ready');
  assert.deepEqual(layouts, [{ 'late.wav': 1 }, { 'late.wav': 1 }, undefined, undefined]);
});

test('processor replay snapshots a reused host note buffer', async (t) => {
  const shared = {
    kind: 'notes',
    notes: [{ pfields: ['1', '0', '1', '220'], subjectiveDuration: 1, tied: false }],
  };
  class Project {
    compileStep(_disk, input, enabled) {
      assert.equal(enabled, true);
      const replies = JSON.parse(input);
      if (replies.length === 2) {
        return JSON.stringify({ csd: replies.map((r) => r.notes[0].pfields[3]).join(' ') });
      }
      return JSON.stringify({
        request: { kind: 'pythonProcessor', code: String(replies.length), notes: [] },
      });
    }
    free() {}
  }
  const doc = new BlueProject({ Project });
  t.after(() => doc.close());
  const result = await doc.compile({
    pythonProcessor: true,
    openSession: () => ({
      resolve({ code }) {
        if (code === '1') shared.notes[0].pfields[3] = '440';
        return shared;
      },
      dispose() {},
    }),
  });
  assert.equal(result, '220 440');
});

test(
  'arrangement bindings keep assignment identities, validate commands and detach pasted instruments',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    const raw = new bindings.Project();
    t.after(() => {
      raw.free();
      doc.close();
    });
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(doc.load(xml, 'targets.blue', 'arrangement').ok);
    assert.ok(JSON.parse(raw.loadXml(xml, 'other.blue', 'other')).ok);
    const [original] = doc.instrumentTargets();
    const [foreign] = JSON.parse(raw.instrumentTargets());
    const submit = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyArrangement({ document, revision, op });
    };
    const firstXml = doc.saveXml();
    const pending = doc.compile();
    assert.equal(submit({ type: 'setEnabled', target: original.id, enabled: true }), null);
    assert.throws(() => submit({ type: 'remove', target: foreign.id }), /instrument target/i);
    assert.throws(() => doc.copyInstrument(foreign.id), /instrument target/i);
    const originalClipboard = doc.copyInstrument(original.id);
    const originalPatch = doc.patch(null, {});
    for (const invalid of [NaN, Infinity, -Infinity]) {
      assert.throws(
        () => submit({ type: 'paste', insertAfter: invalid, clipboard: originalClipboard }),
        /insertAfter must be a string or null/,
      );
      for (const field of ['comment', 'globalOrc', 'globalSco', 'alwaysOn']) {
        const edit = { instrument: { target: original.id, text: '; changed', [field]: invalid } };
        const error = new RegExp(field + ' must be a string or null');
        assert.throws(() => doc.edit(edit), error);
        assert.throws(() => doc.patch(null, edit), error);
        assert.throws(() => doc.applyPatch({ ...originalPatch, edit }), error);
      }
    }
    assert.equal(doc.revision(), 0);
    assert.equal(doc.saveXml(), firstXml);
    assert.equal(await pending, raw.toCSD());

    const unchanged = raw.saveXml();
    const { document, revision } = JSON.parse(raw.patch(undefined, '{}'));
    const clipboard = JSON.parse(raw.copyInstrument(foreign.id));
    for (const input of [
      [document, revision, { type: 'add' }],
      { document, revision, op: ['remove', foreign.id] },
      { document, revision, op: { type: 'add', target: foreign.id } },
      { document, revision, op: { type: 'restore', target: foreign.id } },
      { document, revision, op: { type: 'paste', clipboard: [clipboard.instrumentXml] } },
      {
        document,
        revision,
        op: { type: 'paste', clipboard: { ...clipboard, target: foreign.id } },
      },
      { document, revision, op: { type: 'paste', clipboard: { instrumentXml: '<instrument/>' } } },
    ]) {
      assert.throws(() => raw.applyArrangement(JSON.stringify(input)));
      assert.equal(raw.revision(), revision);
      assert.equal(raw.saveXml(), unchanged);
    }

    const { document: startDocument, revision: startRevision } = doc.patch(null, {});
    const compiling = doc.compile();
    const added = submit({ type: 'add' });
    assert.equal(added.action, 'add');
    assert.notEqual(added.target, original.id);
    await assert.rejects(compiling, aborted);
    assert.throws(
      () =>
        doc.applyArrangement({
          document: startDocument,
          revision: startRevision,
          op: { type: 'add' },
        }),
      /stale/i,
    );
    assert.deepEqual(submit({ type: 'renumber', target: added.target, id: ' 4 ' }), {
      target: added.target,
      action: 'renumber',
    });
    assert.equal(doc.instrumentTargets().find(({ id }) => id === added.target).arrangementId, '4');
    assert.throws(() => submit({ type: 'renumber', target: added.target, id: '1' }));

    const authorship = {
      target: added.target,
      text: '; body',
      comment: 'A & B\n\tnotes',
      globalOrc: 'giVoice<INSTR_NAME> init 1',
      globalSco: '; <INSTR_ID>',
    };
    const originalXml = doc.saveXml();
    const patch = doc.patch(null, { instrument: authorship });
    const invalid = {
      ...patch,
      edit: {
        title: 'Unpublished',
        instrument: { ...authorship, globalSco: '\u0001' },
      },
    };
    const revisionBeforeText = doc.revision();
    assert.throws(() => doc.applyPatch(invalid));
    assert.equal(doc.revision(), revisionBeforeText);
    assert.equal(doc.saveXml(), originalXml);
    const inverse = doc.applyPatch(patch);
    const authoredXml = doc.saveXml();
    const edited = doc.instrumentTargets().find(({ id }) => id === added.target);
    assert.equal(edited.comment, authorship.comment);
    assert.equal(edited.globalOrc, authorship.globalOrc);
    assert.equal(edited.globalSco, authorship.globalSco);
    const redo = doc.applyPatch(inverse);
    assert.equal(doc.saveXml(), originalXml);
    doc.applyPatch(redo);
    assert.equal(doc.saveXml(), authoredXml);

    const captured = doc.copyInstrument(added.target);
    assert.match(captured.instrumentXml, /A &amp; B/);
    assert.ok(!captured.instrumentXml.includes(added.target));
    submit({ type: 'rename', target: added.target, name: 'Only the original' });
    const pasted = submit({ type: 'paste', insertAfter: original.id, clipboard: captured });
    const [first, second, third] = doc.instrumentTargets();
    assert.deepEqual([first.id, second.id, third.id], [original.id, pasted.target, added.target]);
    assert.equal(second.arrangementId, '2');
    assert.equal(second.name, 'untitled');
    assert.equal(second.comment, authorship.comment);
    assert.equal(pasted.action, 'paste');
    assert.equal(submit({ type: 'remove', target: added.target }).action, 'remove');
    assert.throws(() => submit({ type: 'rename', target: added.target, name: 'Detached' }));
    assert.throws(() => doc.copyInstrument(added.target));
    const saved = doc.saveXml();
    const csd = await doc.compile({ disk: true });
    assert.match(csd, /giVoice2 init 1/);
    const old = doc.patch(null, {});
    assert.ok(doc.load(saved, 'saved.blue', 'reopen').ok);
    assert.equal(doc.saveXml(), saved);
    assert.equal(await doc.compile({ disk: true }), csd);
    assert.throws(
      () =>
        doc.applyArrangement({
          document: old.document,
          revision: old.revision,
          op: { type: 'add' },
        }),
      /wrong document/i,
    );
    const reopened = doc.instrumentTargets()[1];
    assert.notEqual(reopened.id, pasted.target);
    const created = submit({ type: 'addBsb' });
    assert.equal(created.action, 'add');
    const conversion = { type: 'convertGenericToBsb', target: reopened.id };
    assert.deepEqual(submit(conversion), { action: 'convert', target: reopened.id });
    for (const target of [created.target, reopened.id]) {
      const row = doc.instrumentTargets().find(({ id }) => id === target);
      assert.equal(row.kind, 'blue.orchestra.BlueSynthBuilder');
      assert.equal(row.alwaysOn, '');
    }
    const converted = doc.saveXml();
    const after = doc.revision();
    assert.throws(() => submit(conversion));
    assert.throws(() => submit({ type: 'addBsb', target: reopened.id }));
    assert.equal(doc.revision(), after);
    assert.equal(doc.saveXml(), converted);
    assert.match(await doc.compile({ disk: true }), /giVoice2 init 1/);

    const imported = submit({
      type: 'importInstrument',
      insertAfter: reopened.id,
      xml: originalClipboard.instrumentXml,
    });
    assert.equal(imported.action, 'import');
    assert.equal(doc.instrumentTargets()[2].id, imported.target);
    const replace = { type: 'replaceWithGeneric', target: reopened.id };
    assert.deepEqual(submit(replace), { action: 'replace', target: reopened.id });
    assert.equal(doc.instrumentTargets()[1].kind, 'blue.orchestra.GenericInstrument');
    const replaced = doc.saveXml();
    const latestRevision = doc.revision();
    assert.equal(submit(replace), null);
    assert.throws(() =>
      submit({ type: 'importInstrument', insertAfter: reopened.id, xml: '<udo/>' }),
    );
    assert.equal(doc.saveXml(), replaced);
    assert.equal(doc.revision(), latestRevision);

    // A valid standalone UDO can still change what another voice calls.
    const study = readFileSync(new URL('../fixtures/instrument-udos.blue', import.meta.url), 'utf8')
      .replace('ToneGain</opcodeName>', 'GlobalTone</opcodeName>')
      .replace('ToneGain</opcodeName>', 'PrivateTone</opcodeName>');
    assert.ok(doc.load(study, 'study.blue', 'instrument-exchange').ok);
    const [caller] = doc.instrumentTargets();
    const beforeImport = doc.saveXml();
    const conflicting = doc
      .copyInstrument(caller.id)
      .instrumentXml.replace('PrivateTone</opcodeName>', 'ToneGain</opcodeName>')
      .replace('aSignal * 0.5', 'aSignal * 0.25');
    assert.throws(
      () => submit({ type: 'importInstrument', insertAfter: caller.id, xml: conflicting }),
      /refers to this UDO/,
    );
    assert.equal(doc.saveXml(), beforeImport);
    assert.match(
      await doc.compile({ disk: true }),
      /opcode ToneGain\(aSignal\):a\s+aOut = aSignal \* 3/,
    );
  },
);

test(
  'BlueX7 arrangement commands author and import a voice through WASM',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const doc = new BlueProject(bindings);
    t.after(() => doc.close());
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    const fixtures = new URL(
      '../../packages/blue-data/src/instruments/blue-x7/test-fixtures/',
      import.meta.url,
    );
    const single = Array.from(readFileSync(new URL('single-voice.syx', fixtures)));
    const bank = Array.from(readFileSync(new URL('voice-bank.syx', fixtures)));
    assert.ok(doc.load(xml, 'targets.blue', 'blue-x7-authoring').ok);
    const [generic] = doc.instrumentTargets();

    const submit = (op) => {
      const { document, revision } = doc.patch(null, {});
      return doc.applyArrangement({ document, revision, op });
    };
    const added = submit({ type: 'addBlueX7' });
    const target = added.target;
    assert.equal(added.action, 'add');
    assert.notEqual(target, generic.id);
    assert.equal(
      doc.instrumentTargets().find(({ id }) => id === target).kind,
      'blue.orchestra.BlueX7',
    );
    const editVoice = (edit) => submit({ type: 'blueX7', target, edit });
    const initial = doc.saveXml();
    const parameterIds = (source) =>
      Array.from(
        source
          .match(/<instrument type="blue\.orchestra\.BlueX7"[\s\S]*?<\/instrument>/)[0]
          .matchAll(/<parameter uniqueId="([^"]+)"/g),
        ([, id]) => id,
      );
    const identities = parameterIds(initial);
    assert.ok(identities.length > 100);
    assert.deepEqual(editVoice({ type: 'setControl', key: 'common.algorithm', value: 5 }), {
      target,
      action: 'blueX7',
    });
    assert.match(doc.saveXml(), /<algorithm>5<\/algorithm>/);
    assert.equal(editVoice({ type: 'setControl', key: 'common.algorithm', value: 5 }), null);
    editVoice({ type: 'setEnvelopePoint', operator: 0, stage: 0, rate: 82, level: 73 });
    editVoice({ type: 'setEnvelopePoint', operator: null, stage: 0, rate: 83, level: 54 });
    assert.match(doc.saveXml(), /<envelopePoint x="82" y="73"\/>/);
    assert.match(doc.saveXml(), /<envelopePoint x="83" y="54"\/>/);
    editVoice({ type: 'resetControl', key: 'common.algorithm' });
    assert.doesNotMatch(doc.saveXml(), /<algorithm>5<\/algorithm>/);
    editVoice({ type: 'resetVoice' });
    assert.equal(doc.saveXml(), initial);

    const revision = doc.revision();
    assert.throws(() => submit({ type: 'addBlueX7', target }));
    assert.throws(() =>
      submit({ type: 'blueX7', target: generic.id, edit: { type: 'resetVoice' } }),
    );
    for (const edit of [
      ['setControl', 'common.algorithm', 5],
      { type: 'setControl', key: 'common.algorithm', value: 33 },
      { type: 'setControl', key: 'common.algorithm', value: 5, unknown: true },
      { type: 'setEnvelopePoint', operator: 6, stage: 0, rate: 0, level: 0 },
      { type: 'restore', value: null },
      { type: 'importSysex', bytes: [256] },
      { type: 'importSysex', bytes: bank, slot: 32 },
    ]) {
      assert.throws(() => editVoice(edit));
    }
    assert.equal(doc.revision(), revision);
    assert.equal(doc.saveXml(), initial);

    assert.deepEqual(editVoice({ type: 'importSysex', bytes: single }), {
      target,
      action: 'blueX7',
    });
    const singleImported = doc.saveXml();
    assert.match(singleImported, /<algorithm>19<\/algorithm>/);
    assert.deepEqual(parameterIds(singleImported), identities);
    assert.deepEqual(editVoice({ type: 'importSysex', bytes: bank, slot: 2 }), {
      target,
      action: 'blueX7',
    });
    const bankImported = doc.saveXml();
    assert.notEqual(bankImported, singleImported);
    assert.deepEqual(parameterIds(bankImported), identities);

    const csd = await doc.compile({ disk: true });
    assert.ok(doc.load(bankImported, 'voice.blue', 'reopen').ok);
    assert.equal(doc.saveXml(), bankImported);
    assert.equal(await doc.compile({ disk: true }), csd);
  },
);
