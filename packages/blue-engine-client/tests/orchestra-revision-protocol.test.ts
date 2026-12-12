import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vite-plus/test';
import {
  decodeOrchestraRevision,
  encodeOrchestraRevision,
} from '../src/orchestra-revision-protocol';

const fixtures = JSON.parse(
  readFileSync(
    new URL(
      '../../../native/blue-engine/tests/fixtures/orchestra-revisions/v1.json',
      import.meta.url,
    ),
    'utf8',
  ),
);
const owner = { sessionId: 1n, generation: 2n };
const fence = {
  ...owner,
  requestId: 3n,
  desiredRevision: 5n,
  baseRevision: 4n,
  scoreRevision: 6n,
  mixerRevision: 0n,
};
const prepare = {
  kind: 'prepare' as const,
  ...fence,
  ownerKey: 7n,
  definition: 9n,
  route: 7n,
  target: 7,
  source: 'aSig = p4\nouts aSig, aSig',
};
const receipt = Buffer.from(fixtures.applied, 'hex');

describe('live Orchestra wire compatibility', () => {
  it('matches the stock engine fixtures for all five commands', () => {
    expect(encodeOrchestraRevision({ kind: 'status', ...owner }).toString('hex')).toBe(
      fixtures.status,
    );
    for (const kind of ['publish', 'inspect', 'cancel'] as const)
      expect(encodeOrchestraRevision({ kind, ...fence }).toString('hex')).toBe(fixtures.fence);
    expect(encodeOrchestraRevision(prepare).toString('hex')).toBe(fixtures.prepare);
    expect(decodeOrchestraRevision(receipt, prepare)).toMatchObject({
      ...owner,
      requestId: 3n,
      appliedRevision: 5n,
      frame: 64n,
      order: 2,
      outcome: 'applied',
      detail: '',
    });
  });
  it('rejects invalid fences, mismatched targets and unrepresentable source text', () => {
    for (const bad of [
      { sessionId: 0n },
      { generation: 1n << 64n },
      { requestId: 0n },
      { desiredRevision: 4n },
      { scoreRevision: 0n },
      { target: 8 },
      { route: 1n },
      { definition: 0n },
      { source: '' },
      { source: 'a\0b' },
      { source: '\ud800' },
      { source: 'é'.repeat(32769) },
    ]) {
      expect(() => encodeOrchestraRevision({ ...prepare, ...bad })).toThrow();
    }
    expect(encodeOrchestraRevision({ ...prepare, source: 'é'.repeat(32768) }).length).toBe(
      65536 + 89,
    );
  });
  it('rejects a foreign, malformed, ambiguous or truncated receipt', () => {
    for (const bad of [
      { sessionId: 2n },
      { generation: 3n },
      { requestId: 99n },
      { baseRevision: 3n },
    ])
      expect(() => decodeOrchestraRevision(receipt, { ...prepare, ...bad })).toThrow();
    for (let n = 0; n < receipt.length; n++)
      expect(() => decodeOrchestraRevision(receipt.subarray(0, n), prepare)).toThrow();
    for (const at of [0, 81, 82]) {
      const invalid = Buffer.from(receipt);
      invalid[at] = 255;
      expect(() => decodeOrchestraRevision(invalid, prepare)).toThrow();
    }
    expect(() =>
      decodeOrchestraRevision(Buffer.concat([receipt, Buffer.of(0)]), prepare),
    ).toThrow();
  });
});
