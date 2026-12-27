import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { reviewedExamples } from './bundled-exchange.mjs';

test('either changed example blocks the complete exchange before loading', () => {
  const inputs = reviewedExamples();
  assert.equal(inputs.length, 2);
  for (const { path } of inputs) {
    const read = (url) => {
      const copy = readFileSync(url);
      if (url.pathname.endsWith('/' + path)) copy[0] ^= 1;
      return copy;
    };
    assert.throws(
      () => reviewedExamples(read),
      (error) => error.code === 'ERR_ASSERTION' && error.message.includes(path),
    );
  }
});
