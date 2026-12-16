import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vite-plus/test';
import {
  decodeMixerRoutingStatus,
  encodeMixerRoutingControl,
  encodeMixerRoutingPrepare,
  type MixerRoutingCandidate,
} from '../src/mixer-routing-protocol';
import { encodeMixerRevisionCommand } from '../src/mixer-revision-protocol';

const fixture = new Map(
  readFileSync(
    new URL('../../../native/blue-engine/tests/fixtures/mixer-routing-wire.tsv', import.meta.url),
    'utf8',
  )
    .trim()
    .split(/\r?\n/)
    .map((row) => {
      const [name, hex] = row.split('\t');
      return [name!, Buffer.from(hex!, 'hex')] as const;
    }),
);
const fence = {
  documentId: 'doc',
  engineGeneration: 2n,
  requestId: 7n,
  baseRevision: 4n,
  desiredRevision: 8n,
};
const candidate: MixerRoutingCandidate = {
  fence,
  ingressEpoch: 1n,
  chains: Array.from({ length: 512 }, (_, i) => (i === 1 ? [1024] : [])),
  strips: ([0, 2, 1] as const).map((role, slot) => ({
    slot,
    role,
    output: slot === 1 ? 65535 : 1,
    incarnation: 1n,
    levelDb: 0,
    pan: 0,
    gate: 1,
  })),
  sends: [{ token: 1024, incarnation: 1n, destination: 2, enabled: true, amount: 0.5, gate: 1 }],
};
const control = { fence, slot: 1024, incarnation: 1n, sequence: 3n, kind: 0, value: 0.5 } as const;

describe('live routing wire', () => {
  it('matches the native candidate, control and common publication fence', () => {
    expect(encodeMixerRevisionCommand(fence)).toEqual(fixture.get('fence'));
    expect(encodeMixerRoutingPrepare(candidate)).toEqual(fixture.get('prepare'));
    expect(encodeMixerRoutingControl(control)).toEqual(fixture.get('control'));
    expect(decodeMixerRoutingStatus(fixture.get('status')!)).toMatchObject({
      ingressEpoch: 1n,
      engineGeneration: 2n,
      ready: true,
      strips: candidate.strips,
      sends: candidate.sends,
    });
  });
  it('rejects missing and ambiguous owners, stale identities and non-finite controls', () => {
    const strip = candidate.strips[0]!,
      send = candidate.sends[0]!;
    for (const bad of [
      { ingressEpoch: 0n },
      { strips: [strip, strip] },
      { sends: [] },
      { sends: [{ ...send, amount: Infinity }] },
      { sends: [{ ...send, destination: 0 }] },
      { sends: [{ ...send, incarnation: 0n }] },
      { chains: [[]] },
    ])
      expect(() => encodeMixerRoutingPrepare({ ...candidate, ...bad })).toThrow(RangeError);
    for (const bad of [
      { value: NaN },
      { value: 1.1 },
      { sequence: 0n },
      { slot: 1 },
      { incarnation: -1n },
    ])
      expect(() => encodeMixerRoutingControl({ ...control, ...bad })).toThrow(RangeError);
  });
  it('rejects invalid status lengths, versions and noncanonical flags', () => {
    const bytes = fixture.get('status')!;
    for (let n = 0; n < bytes.length; n++)
      expect(() => decodeMixerRoutingStatus(bytes.subarray(0, n))).toThrow(RangeError);
    for (const i of [0, 10, 16, 40, bytes.length - 17]) {
      const bad = Buffer.from(bytes);
      bad[i] = 255;
      expect(() => decodeMixerRoutingStatus(bad)).toThrow(RangeError);
    }
    expect(() => decodeMixerRoutingStatus(Buffer.concat([bytes, Buffer.alloc(1)]))).toThrow(
      RangeError,
    );
  });
});
