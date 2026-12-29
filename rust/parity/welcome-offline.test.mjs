import assert from 'node:assert/strict';
import test from 'node:test';
import { stageExtent } from './welcome-offline.mjs';

test('a progress callback alone cannot establish an interrupted WAV', () => {
  const expected = 617516;
  assert.equal(stageExtent(null, expected), 'missing');
  assert.equal(stageExtent(0, expected), 'empty-or-header');
  assert.equal(stageExtent(44, expected), 'empty-or-header');
  assert.equal(stageExtent(36908, null), 'unverified');
  assert.equal(stageExtent(36908, expected), 'partial');
  assert.equal(stageExtent(expected, expected), 'full');
  assert.equal(stageExtent(expected + 4, expected), 'oversized');
});
