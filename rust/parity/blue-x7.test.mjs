import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const source = new URL('../../packages/blue-data/resources/blue-x7-modern/', import.meta.url);
const embedded = new URL('../crates/blue-data/resources/blue-x7-modern/', import.meta.url);

test('the embedded BlueX7 orchestra and notices match @blue/data', () => {
  for (const file of [
    'bluex7.orc',
    'provenance.json',
    'LICENSES/Apache-2.0.txt',
    'LICENSES/MIT.txt',
  ]) {
    const original = file === 'LICENSES/MIT.txt' ? '../../LICENSE' : file;
    const bytes = readFileSync(new URL(file, embedded));
    assert.ok(
      bytes.equals(readFileSync(new URL(original, source))),
      `BlueX7 copy differs in ${file}`,
    );
  }
  const attribution = readFileSync(new URL('ATTRIBUTION.md', source), 'utf8');
  assert.equal(
    readFileSync(new URL('ATTRIBUTION.md', embedded), 'utf8'),
    attribution.replace('(../../LICENSES/Apache-2.0.txt)', '(LICENSES/Apache-2.0.txt)'),
  );
  const provenance = JSON.parse(readFileSync(new URL('provenance.json', embedded), 'utf8'));
  const orchestra = readFileSync(new URL('bluex7.orc', embedded));
  assert.equal(
    createHash('sha256').update(orchestra).digest('hex'),
    provenance.current.orchestra.sha256,
  );
});
