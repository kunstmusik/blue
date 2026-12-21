import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'Line and Zak editors share the same typed WASM content contract',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const project = new BlueProject(bindings);
    t.after(() => project.close());
    const xml = readFileSync(new URL('../fixtures/targets.blue', import.meta.url), 'utf8');
    assert.ok(project.load(xml, 'lines.blue', 'lines').ok);
    const [{ id: layer }] = project.editableScoreLayers();
    const patch = (op) => {
      const { document, revision } = project.patch(null, {});
      return { document, revision, op };
    };
    const create = (type) => project.applyStructure(patch({ type, layer, start: 0 }));
    const resolve = (kind) =>
      project.scoreObjectPropertiesTargets().find((target) => target.kind === kind).id;
    const edit = (target, content) => ({
      ...patch({ type: 'setContent', content }),
      target,
    });
    assert.equal(create('createLineObject'), true);
    const target = resolve('lineObject');
    assert.deepEqual(project.soundObjectContent(target), { kind: 'lineObject', lines: [] });

    const line = {
      min: 0,
      max: 1,
      resolution: '0.010',
      color: 0x20dd00,
      rightBound: true,
      endPointsLinked: true,
      points: [
        { x: 0, y: 0.5 },
        { x: 0.5, y: 0.75 },
        { x: 1, y: 0.5 },
      ],
    };
    const content = { kind: 'lineObject', lines: [{ name: 'shape', line }] };
    const change = edit(target, content);
    assert.equal(project.applySoundObject(change), true);
    assert.deepEqual(project.soundObjectContent(target), content);
    assert.throws(() => project.applySoundObject(change), /stale/i);
    assert.match(await project.compile(), /gkshape/);

    const before = project.saveXml();
    const pending = project.compile();
    assert.equal(project.applySoundObject(edit(target, content)), false);
    for (const bad of [
      {
        ...line,
        points: [
          [0, 0.5],
          [1, 0.5],
        ],
      },
      {
        ...line,
        points: [
          { x: 0, y: 0 },
          { x: 1, y: 0.5 },
        ],
      },
      { ...line, resolution: 'invalid' },
      { ...line, points: [] },
    ]) {
      assert.throws(() =>
        project.applySoundObject(
          edit(target, {
            kind: 'lineObject',
            lines: [{ name: 'shape', line: bad }],
          }),
        ),
      );
    }
    assert.equal(project.saveXml(), before);
    await pending;

    assert.equal(create('createZakLineObject'), true);
    const zak = resolve('zakLineObject');
    assert.deepEqual(project.soundObjectContent(zak), {
      kind: 'zakLineObject',
      zakSpace: 0,
      lines: [],
    });
    const zakContent = { kind: 'zakLineObject', zakSpace: 16, lines: [{ channel: 4, line }] };
    assert.equal(project.applySoundObject(edit(zak, zakContent)), true);
    const saved = project.saveXml();
    assert.ok(project.load(saved, 'lines-reopened.blue', 'reopened').ok);
    assert.deepEqual(project.soundObjectContent(resolve('zakLineObject')), zakContent);
    assert.deepEqual(project.soundObjectContent(resolve('lineObject')), content);
    assert.equal(project.saveXml(), saved);
    const csd = await project.compile();
    assert.match(csd, /^zkw kline, 4$/m);
    assert.equal(await project.compile(), csd);
    assert.equal(project.saveXml(), saved);
  },
);
