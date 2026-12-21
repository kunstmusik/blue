import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);

test(
  'script source and Process on Load are an atomic editor edit through WASM',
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
    const source = readFileSync(
      new URL('../fixtures/targets.blue', import.meta.url),
      'utf8',
    ).replace(
      '      </soundLayer>\n    </soundObject>',
      '<soundObject type="blue.clojure.soundObject.ClojureObject"><name>Retained</name>' +
        '<clojureCode>(def score "i1 0 1")</clojureCode></soundObject></soundLayer></soundObject>',
    );
    assert.ok(project.load(source, 'scripts.blue', 'scripts').ok);
    const [{ id: layer }] = project.editableScoreLayers();
    const revision = () => {
      const { document, revision } = project.patch(null, {});
      return { document, revision };
    };
    const find = (kind) =>
      project.scoreObjectPropertiesTargets().find((target) => target.kind === kind).id;
    for (const type of ['createPythonObject', 'createJavaScriptObject']) {
      assert.equal(project.applyStructure({ ...revision(), op: { type, layer, start: 3 } }), true);
    }
    assert.equal(project.soundObjectContent(find('pythonObject')).language, 'python');
    assert.equal(project.soundObjectContent(find('javaScriptObject')).language, 'javaScript');
    const target = find('clojureObject');
    const original = project.soundObjectContent(target);
    const edited = {
      ...original,
      text: '; retained & <annotation>\n(def score "i1 0 1")\n',
      onLoadProcessable: true,
    };
    const patch = (content) => ({ ...revision(), target, op: { type: 'setContent', content } });
    const operation = patch(edited);
    assert.equal(project.applySoundObject(operation), true);
    assert.throws(() => project.applySoundObject(operation), /stale/i);
    assert.throws(() => project.applySoundObject(patch({ ...edited, language: 'python' })));
    assert.throws(() => project.applySoundObject(patch({ ...edited, onLoadProcessable: 'true' })));
    assert.deepEqual(project.soundObjectContent(target), edited);
    assert.equal(project.applySoundObject(patch(edited)), false);
    const saved = project.saveXml();
    assert.ok(project.load(saved, 'scripts-reopened.blue', 'reopened').ok);
    assert.deepEqual(project.soundObjectContent(find('clojureObject')), edited);
    assert.equal(project.saveXml(), saved);
    await assert.rejects(project.compile(), /external score runtime/i);

    const phases = [];
    await project.compile({
      openSession: () => ({
        dispose() {},
        resolve(request) {
          assert.equal(request.kind, 'script');
          phases.push([request.language, request.phase]);
          return { kind: 'text', text: request.phase === 'score' ? 'i1 0 1' : '' };
        },
      }),
    });
    assert.deepEqual(
      phases.filter(([language]) => language === 'clojure'),
      [
        ['clojure', 'onLoad'],
        ['clojure', 'score'],
      ],
    );
  },
);
