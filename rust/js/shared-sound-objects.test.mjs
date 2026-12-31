import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import test from 'node:test';
import { BlueProject } from '@blue/project-wasm';
import { sharedSoundObjectReference } from '../parity/shared-sound-objects.mjs';

const moduleUrl = new URL('../target/node/blue_data_wasm.js', import.meta.url);
const xml = readFileSync(new URL('../fixtures/sine.blue', import.meta.url), 'utf8');

test(
  'uses detached and linked library items through the WASM API and agrees with Electron generation',
  {
    skip:
      !existsSync(moduleUrl) &&
      process.env.BLUE_WASM_REQUIRED !== '1' &&
      'Build Node bindings first',
  },
  async (t) => {
    const bindings = createRequire(import.meta.url)('../target/node/blue_data_wasm.js');
    const document = new BlueProject(bindings);
    t.after(() => document.close());
    assert.ok(document.load(xml, 'library.blue', 'library').ok);
    const original = 'i1 0 2 613 0.2';
    const edited = 'i1 0 2 787 0.2';
    const source = `<soundObject type="GenericScore"><name>Study</name><subjectiveDuration>2</subjectiveDuration><score>${original}</score></soundObject>`;
    const patch = (op) => {
      const { document: key, revision } = document.patch(null, {});
      return { document: key, revision, op };
    };
    const added = document.applySelection(patch({ type: 'addShared', xml: source }));
    assert.equal(added.type, 'sharedDefinition');
    const { id } = added;
    const [{ id: layer }] = document.editableScoreLayers();
    const linked = document.applySelection(
      patch({ type: 'insertShared', id, layer, start: 5, linked: true }),
    );
    assert.equal(linked.type, 'added');
    assert.throws(() => document.placedSoundObjectXml(linked.targets[0]), /project-local/i);
    const independent = document.applySelection(
      patch({ type: 'insertShared', id, layer, start: 8, linked: false }),
    );
    assert.equal(independent.type, 'added');
    const copy = document.placedSoundObjectXml(independent.targets[0]);
    assert.match(copy, /613/);
    const addFromPlacement = document.applySelection(patch({ type: 'addShared', xml: copy }));
    assert.equal(addFromPlacement.type, 'sharedDefinition');
    assert.notEqual(addFromPlacement.id, id);
    assert.equal(
      document.applySelection(patch({ type: 'removeShared', id: addFromPlacement.id })).id,
      addFromPlacement.id,
    );
    const edit = patch({
      type: 'replaceShared',
      id,
      xml: document.projectSoundObjectXml(id).replace(original, edited),
    });
    assert.deepEqual(document.applySelection(edit), added);
    assert.throws(() => document.applySelection(edit), /stale project revision/i);
    assert.equal(document.placedSoundObjectXml(independent.targets[0]), copy);
    assert.match(document.detachedProjectSoundObjectXml(id), /787/);
    assert.equal(document.projectSoundObjects()[0].linkedInstanceCount, 1);
    const saved = document.saveXml();
    const revision = document.revision();
    assert.throws(
      () => document.applySelection(patch({ type: 'removeShared', id })),
      /linked instances/i,
    );
    assert.equal(document.revision(), revision);
    assert.equal(document.saveXml(), saved);
    assert.ok(document.load(saved, 'saved.blue', 'reopen').ok);
    assert.equal(document.saveXml(), saved);
    assert.deepEqual(
      document.projectSoundObjects().map((row) => row.id),
      [id],
    );

    const expected = sharedSoundObjectReference(xml, source, edited, 5, 8);
    assert.equal(await document.compile(), expected.toCSD);
    assert.equal(await document.compile({ disk: true }), expected.toDiskCSD);
  },
);
