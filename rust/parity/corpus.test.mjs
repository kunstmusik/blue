import assert from 'node:assert/strict';
import test from 'node:test';
import { reviewed } from './corpus-policy.mjs';

const path = 'soundObjects/score_machine.blue';
function rejection(member) {
  const path = {
    pixelSecond: '/blueData/soundObject[1]/pixelSecond[1]',
    timeUnit: '/blueData/score[1]/timeState[1]/timeUnit[1]',
    tempo: '/blueData/score[1]/tempo[1]',
  }[member];
  return { ok: false, diagnostics: [{ severity: 'error', code: 'member', member, path }] };
}

test('reviewed first errors distinguish original XML from reference saves', () => {
  assert.ok(reviewed(path, rejection('tempo'), false));
  assert.ok(!reviewed('new.blue', rejection('tempo'), false));
  assert.ok(!reviewed('features/automation1.blue', rejection('tempo'), false));
  assert.ok(!reviewed(path, rejection('timeUnit'), true));
  assert.ok(!reviewed(path, rejection('pixelSecond'), false));
  assert.ok(reviewed('noteProcessors/pythonProcessor.blue', rejection('pixelSecond'), false));
  assert.ok(reviewed('noteProcessors/pythonProcessor.blue', rejection('timeUnit'), true));
});

test('node limits are scoped to large fixtures and improvements are allowed', () => {
  const limit = {
    ok: false,
    diagnostics: [{ severity: 'error', code: 'syntax', message: 'nodes limit reached' }],
  };
  assert.ok(!reviewed(path, limit, false));
  assert.ok(reviewed('techniques/tapePiece.blue', limit, false));
  assert.ok(reviewed('techniques/tapePiece.blue', { ok: true }, true));
});
