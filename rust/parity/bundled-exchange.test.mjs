import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { reviewedExamples } from './bundled-exchange.mjs';

test('any changed example blocks the complete exchange before loading', () => {
  const inputs = reviewedExamples();
  assert.deepEqual(
    inputs.map(({ path }) => path.split('/').slice(-2).join('/')),
    [
      'features/mixer.blue',
      'features/blueLiveMidi.blue',
      'soundObjects/lineObject2.blue',
      'soundObjects/pianoRoll.blue',
    ],
  );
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
