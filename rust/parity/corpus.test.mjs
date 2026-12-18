import assert from 'node:assert/strict';
import test from 'node:test';
import { equivalentSave, reviewed } from './corpus-policy.mjs';

test('first blockers require a reviewed input, probe, type and path', () => {
  const name = 'soundObjects/score_machine.blue';
  const issue = {
    severity: 'error',
    code: 'type',
    member: '@type',
    value: 'blue.soundObject.ObjectBuilder',
    path: '/blueData/score[1]/soundObject[1]/soundLayer[1]/soundObject[1]/@type',
  };
  const reject = (overrides = {}) => ({
    ok: false,
    diagnostics: [{ severity: 'warning' }, { ...issue, ...overrides }],
  });
  assert.ok(reviewed(name, reject(), false));
  assert.ok(!reviewed(name, reject(), true));
  assert.ok(!reviewed('new.blue', reject(), false));
  assert.ok(!reviewed('features/mixer.blue', reject(), false));
  for (const change of [
    { code: 'member' },
    { value: 'blue.soundObject.Sound' },
    { path: '/blueData' },
  ])
    assert.ok(!reviewed(name, reject(change), false));
  assert.ok(reviewed(name, { ok: true }, false));
});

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
