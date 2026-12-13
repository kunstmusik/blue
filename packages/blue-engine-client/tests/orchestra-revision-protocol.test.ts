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
  it('matches cold introduction and renumbering vectors while checking transaction bounds', () => {
    const install = {
      kind: 'install' as const,
      target: 8,
      ownerKey: 40001n,
      expectedOwnerKey: 0n,
      definition: 9n,
      route: 8n,
      source: prepare.source,
    };
    const withdraw = { kind: 'withdraw' as const, target: 7, ownerKey: 40001n };
    const request = { kind: 'prepare' as const, ...fence, operations: [install] };
    expect(encodeOrchestraRevision(request).toString('hex')).toBe(fixtures.coldInstall);
    expect(
      encodeOrchestraRevision({ ...request, operations: [withdraw, install] }).toString('hex'),
    ).toBe(fixtures.renumber);
    for (const operations of [
      [],
      [withdraw, { ...install, target: 7, route: 7n }],
      [withdraw, { ...install, ownerKey: 40002n }],
      [withdraw, { ...install, expectedOwnerKey: 40001n }],
      [install, install],
      [withdraw, withdraw, install],
      [{ ...install, route: 7n }],
      [{ ...install, source: '' }],
      [{ ...install, source: '\ud800' }],
    ]) {
      expect(() => encodeOrchestraRevision({ ...request, operations })).toThrow();
    }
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
    ]) {
      expect(() => encodeOrchestraRevision({ ...prepare, ...bad })).toThrow();
    }
  });
  it('encodes large bodies in both prepare layouts and applies the compiler budget to bytes', () => {
    const source = 'iProbe = 0\n'.repeat(8000) + prepare.source;
    const body = encodeOrchestraRevision({ ...prepare, source });
    expect(body.readUInt32LE(85)).toBe(source.length);
    expect(body.subarray(89).toString()).toBe(source);
    const structural = encodeOrchestraRevision({
      kind: 'prepare',
      ...fence,
      operations: [
        { kind: 'withdraw', target: 7, ownerKey: 40001n },
        {
          kind: 'install',
          target: 8,
          ownerKey: 40001n,
          expectedOwnerKey: 0n,
          definition: 9n,
          route: 8n,
          source,
        },
      ],
    });
    expect(structural.readUInt32LE(108)).toBe(source.length);
    expect(structural.subarray(112).toString()).toBe(source);
    expect(() =>
      encodeOrchestraRevision({ ...prepare, source: 'é'.repeat(8 * 1024 * 1024 + 1) }),
    ).toThrow(/16 MiB live Orchestra compiler budget/);
  });
  it('requests and decodes exactly the next retained initialization rollback', () => {
    const request = { ...owner, kind: 'status' as const, initializationAfter: 0n };
    expect(encodeOrchestraRevision(request).toString('hex')).toBe(fixtures.failureStatus);
    const bytes = Buffer.from(fixtures.reportedFailure, 'hex');
    expect(decodeOrchestraRevision(bytes, request)).toMatchObject({
      outcome: 'ready',
      appliedRevision: 5n,
      initializationFailure: { sequence: 1n, requestId: 7n, frame: 64n, target: 8 },
    });
    expect(() => decodeOrchestraRevision(bytes, { ...request, initializationAfter: 1n })).toThrow();
    expect(() =>
      decodeOrchestraRevision(bytes, { ...request, initializationAfter: undefined }),
    ).toThrow();
    expect(() => decodeOrchestraRevision(bytes.subarray(0, bytes.length - 1), request)).toThrow();
    expect(() => decodeOrchestraRevision(Buffer.concat([bytes, Buffer.of(0)]), request)).toThrow();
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
