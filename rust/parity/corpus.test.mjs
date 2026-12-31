import assert from 'node:assert/strict';
import test from 'node:test';
import { equivalentSave } from './corpus-policy.mjs';

test('two reference loads distinguish allocated IDs from authored XML', () => {
  const xml = (id) =>
    `<bsbObject uniqueId="fixed"><label>&lt;tag&gt;</label><parameter uniqueId="${id}"/></bsbObject>`;
  const ref = xml('param-one');
  const repeat = xml('param-two');
  const migrated = xml('corpus-1');
  assert.ok(equivalentSave(ref, repeat, migrated));
  assert.ok(!equivalentSave(ref, ref, migrated));
  assert.ok(!equivalentSave(ref, repeat, migrated.replace('fixed', 'lost')));
  assert.ok(!equivalentSave(ref, repeat, migrated.replace('tag', 'lost')));
  assert.ok(!equivalentSave(ref, repeat, migrated.replace('<parameter', '<liveObject')));
});

test('fresh dropdown item IDs may differ while authored identity, labels and values stay exact', () => {
  const item = (id) =>
    `<bsbDropdownItem uniqueId="${id}"><name>Pitch</name><value>7</value></bsbDropdownItem>`;
  const a = item('first');
  const b = item('other');
  const rust = item('dropdown-0');
  assert.ok(equivalentSave(a, b, rust));
  assert.ok(!equivalentSave(a, a, rust));
  assert.ok(!equivalentSave(a, b, rust.replace('Pitch', 'Tone')));
  assert.ok(!equivalentSave(a, b, rust.replace('7', '2')));
});
