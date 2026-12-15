import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vite-plus/test';
import {
  decodeProjectPerformanceReceipt,
  decodeProjectPerformanceReceipts,
  encodeProjectEvaluate,
  encodeProjectInputBatch,
  encodeProjectInputPanic,
  encodeProjectInputRead,
  encodeProjectInputRelease,
  type ProjectInputBatch,
} from '../src/project-performance-protocol';

const vectors = new Map(
  readFileSync(
    new URL(
      '../../../native/blue-engine/tests/fixtures/project-performance-v1.tsv',
      import.meta.url,
    ),
    'utf8',
  )
    .split(/\r?\n/u)
    .filter((line) => line && !line.startsWith('#'))
    .map((line) => {
      const [name, hex] = line.split('\t');
      return [name!, Buffer.from(hex!, 'hex')];
    }),
);
const vector = (name: string): Buffer => vectors.get(name)!;
const identity = { session: 0x0102030405060708n, generation: 9n, request: 10n };
const readIdentity = { ...identity, request: 15n };
const batch: ProjectInputBatch = {
  identity,
  owner: 11n,
  epoch: 12n,
  revision: 13n,
  rows: [
    {
      token: 14n,
      onsetFrames: 120n,
      duration: -2,
      target: 5,
      instrument: 5.125,
      pfields: [1.5, 'é', ''],
    },
  ],
};

describe('project performance wire', () => {
  it('matches native vectors and sends original UTF-8 bytes', () => {
    expect(encodeProjectInputBatch(batch)).toEqual(vector('batch'));
    expect(
      encodeProjectInputBatch({
        ...batch,
        rows: [
          {
            token: 14n,
            onsetFrames: 120n,
            duration: 0.5,
            instrument: 'Voice',
            pfields: [],
          },
        ],
      }),
    ).toEqual(vector('batch-named'));
    expect(encodeProjectInputRelease({ identity, owner: 11n, token: 14n })).toEqual(
      vector('release'),
    );
    expect(encodeProjectInputRelease({ identity, owner: 11n })).toEqual(vector('release-owner'));
    expect(encodeProjectInputPanic(identity)).toEqual(vector('panic'));
    expect(encodeProjectInputRead(identity)).toEqual(vector('panic'));
    expect(
      encodeProjectEvaluate({ identity, language: 'score', text: '  i1 0 1\r\n\té  \n' }),
    ).toEqual(vector('evaluate'));
  });

  it('rejects invalid request representation, duplicate voice tokens and u64 overflow', () => {
    const row = batch.rows[0]!;
    expect(() => encodeProjectInputBatch({ ...batch, rows: [row, row] })).toThrow(/token/i);
    expect(() =>
      encodeProjectInputBatch({ ...batch, rows: [{ ...row, duration: NaN }] }),
    ).toThrow();
    expect(() =>
      encodeProjectInputBatch({ ...batch, rows: [{ ...row, onsetFrames: 1n << 64n }] }),
    ).toThrow();
    expect(() => encodeProjectInputRelease({ identity, owner: 0n })).toThrow();
    expect(() => encodeProjectInputPanic({ ...identity, request: 0n })).toThrow();
    for (const text of ['\0', '\ud800']) {
      expect(() => encodeProjectEvaluate({ identity, language: 'orchestra', text })).toThrow();
    }
  });

  it('separates explicit cancellation and runtime failure with their own identities', () => {
    const cancelled = { identity, disposition: 'cancelled', token: 14n, diagnostic: '' };
    expect(decodeProjectPerformanceReceipt(vector('cancelled'), identity)).toEqual(cancelled);
    expect(decodeProjectPerformanceReceipts(vector('receipts'), readIdentity)).toEqual([cancelled]);
    expect(decodeProjectPerformanceReceipt(vector('started'), identity)).toEqual({
      identity,
      disposition: 'started',
      frame: 0n,
      token: 14n,
      diagnostic: '',
    });
    expect(decodeProjectPerformanceReceipt(vector('runtime-failure'), identity)).toEqual({
      identity,
      disposition: 'runtime-failure',
      diagnostic: 'failed!',
    });
  });

  it('rejects truncated, oversized, stale, and malformed receipts', () => {
    const cancelled = vector('cancelled');
    for (let i = 0; i < cancelled.length; i++) {
      expect(() => decodeProjectPerformanceReceipt(cancelled.subarray(0, i), identity)).toThrow();
    }
    expect(() =>
      decodeProjectPerformanceReceipt(Buffer.concat([cancelled, Buffer.of(0)]), identity),
    ).toThrow();
    expect(() =>
      decodeProjectPerformanceReceipt(cancelled, {
        ...identity,
        generation: identity.generation + 1n,
      }),
    ).toThrow(/identity/i);
    expect(() =>
      decodeProjectPerformanceReceipt(cancelled, { ...identity, request: identity.request + 1n }),
    ).toThrow(/identity/i);
    const badDiagnostic = Buffer.from(vector('runtime-failure'));
    badDiagnostic.writeUInt32LE(0xffffffff, 27);
    expect(() => decodeProjectPerformanceReceipt(badDiagnostic, identity)).toThrow();
    const badGeneration = Buffer.from(vector('receipts'));
    badGeneration.writeBigUInt64LE(10n, 36);
    expect(() => decodeProjectPerformanceReceipts(badGeneration, readIdentity)).toThrow(
      /identity/i,
    );
  });
});
