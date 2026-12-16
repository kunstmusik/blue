import { readFileSync } from 'node:fs';
import { it, expect } from 'vite-plus/test';
import {
  encodeSharedStage,
  encodeSharedDecision,
  encodeSharedTransactionRead,
  decodeSharedReceipt,
  decodeSharedTransactionSnapshot,
} from '../src/shared-transaction';
import { encodeMachineResources } from '../src/shared-machine-protocol';
const owner = { sessionId: 1n, generation: 2n };
const fence = {
  owner,
  command: 3n,
  epoch: 4n,
  candidate: 5n,
  expectedRun: 0n,
  projectRevision: 1n,
  orchestraRevision: 0n,
  mixerRevision: 0n,
  dependency: 0n,
};
const stage = {
  ...fence,
  startBeat: 0,
  endBeat: 4,
  score: {
    owner,
    revision: 5n,
    expectedAppliedRevision: 0n,
    endBeat: 4,
    tailSeconds: 0,
    tempo: [{ beat: 0, bpm: 120, linear: false }],
    events: [],
    automations: [],
    trackKeys: [],
    scoreTrackKeys: [],
    scoreOrder: [],
  },
};
it('encodes bounded audition transactions with no nested framing', () => {
  const packet = encodeSharedStage(stage);
  expect(packet[0]).toBe(0x65);
  expect(packet.readUInt32LE(1)).toBe(packet.length - 5);
  expect(packet.readUInt8(87)).toBe(2);
  expect(packet.readUInt32LE(89)).toBe(24);
  expect(packet.readUInt32LE(118)).toBe(packet.length - 122);
  expect(encodeSharedDecision({ ...fence, action: 'adopt' })).toHaveLength(95);
  expect(encodeSharedTransactionRead(owner, 0n)).toHaveLength(30);
  for (const bad of [
    { purpose: 'unknown' as never },
    { epoch: 0n },
    { command: -1n },
    { candidate: 6n },
    { startBeat: 4 },
    { endBeat: NaN },
    { owner: { ...owner, generation: 3n } },
  ])
    expect(() => encodeSharedStage({ ...stage, ...bad })).toThrow();
  expect(() =>
    encodeSharedDecision({ ...fence, action: 'return-project', anchorBeat: Infinity }),
  ).toThrow();
});
it('rejects invalid lengths, versions, enums and expired or corrupt record payloads', () => {
  const receipt = Buffer.alloc(51);
  receipt[0] = 1;
  receipt[1] = 3;
  receipt.writeBigUInt64LE(3n, 3);
  expect(decodeSharedReceipt(receipt)).toMatchObject({ outcome: 'applied', command: 3n });
  for (const bad of [
    Buffer.from([2]),
    receipt.subarray(0, 50),
    Buffer.concat([receipt, Buffer.alloc(1)]),
  ])
    expect(() => decodeSharedReceipt(bad)).toThrow();
  receipt[1] = 99;
  expect(() => decodeSharedReceipt(receipt)).toThrow();
  const status = Buffer.alloc(53);
  status[0] = 1;
  status[1] = 3;
  expect(decodeSharedTransactionSnapshot(status).receipts).toEqual([]);
  status.writeUInt16LE(1, 51);
  expect(() => decodeSharedTransactionSnapshot(status)).toThrow();
  receipt[1] = 3;
  expect(() => decodeSharedTransactionSnapshot(Buffer.concat([status, receipt]))).toThrow();
  receipt.writeBigUInt64LE(1n, 19);
  expect(decodeSharedTransactionSnapshot(Buffer.concat([status, receipt])).receipts).toHaveLength(
    1,
  );
});

it('matches the native v1 decision, cursor and response vectors', () => {
  const vectors = new Map(
    readFileSync(
      new URL(
        '../../../native/blue-engine/tests/fixtures/shared-transactions-v1.tsv',
        import.meta.url,
      ),
      'utf8',
    )
      .trim()
      .split(/\r?\n/)
      .slice(1)
      .map((row) => {
        const [name, , , hex] = row.split('\t');
        return [name!, Buffer.from(hex!, 'hex')] as const;
      }),
  );
  const input = {
    identity: { session: 1n, generation: 2n, request: 10n },
    owner: 11n,
    epoch: 4n,
    revision: 1n,
    rows: [{ token: 14n, onsetFrames: 0n, duration: 1, target: 1, instrument: 1, pfields: [] }],
  };
  const machines = {
    definitions: [{ routeTarget: 0, controlCount: 0, body: 'outs 0,0' }],
    occurrences: [{ definition: 0, owner: 1n, originSeconds: 0, durationSeconds: 3, controls: [] }],
    bindings: [{ clipInstance: 0n, eventKey: 1n, occurrence: 0 }],
  };
  expect(encodeSharedStage({ ...fence, purpose: 'live', machines, input })).toEqual(
    vectors.get('private-live'),
  );
  expect(() =>
    encodeSharedStage({
      ...fence,
      purpose: 'live',
      machines: { ...machines, bindings: [{ clipInstance: 1n, eventKey: 1n, occurrence: 0 }] },
      input,
    }),
  ).toThrow();
  const header = {
    ...fence,
    owner: { sessionId: 9007199254740993n, generation: 0xfedcba9876543210n },
    command: 5n,
    candidate: 3n,
    epoch: 1n,
    expectedRun: 2n,
    projectRevision: 7n,
  };
  for (const action of ['adopt', 'cancel', 'stop-preview', 'return-project'] as const) {
    const encoded = encodeSharedDecision({
      ...header,
      candidate: action === 'adopt' || action === 'cancel' ? 3n : 0n,
      action,
      anchorBeat: action === 'return-project' ? 4 : 0,
    });
    expect(encoded).toEqual(vectors.get(action)!);
  }
  expect(encodeSharedTransactionRead(header.owner, 11n)).toEqual(vectors.get('read')!);
  expect(decodeSharedReceipt(vectors.get('queued')!)).toMatchObject({
    outcome: 'queued',
    candidate: 3n,
  });
  expect(decodeSharedTransactionSnapshot(vectors.get('expired-read')!)).toMatchObject({
    outcome: 'expired',
    mode: 'preview',
  });
});
it('binds exact Score events and rejects incomplete or malformed private resources', () => {
  const definition = { routeTarget: 0, controlCount: 1, body: 'outs 0,0' };
  const control = { id: 9n, value: 1, curve: 'LINEAR' as const, points: [{ phase: 0, value: 1 }] };
  const occurrence = {
    definition: 0,
    owner: 1n,
    originSeconds: -1,
    durationSeconds: 3,
    controls: [control],
  };
  const binding = { clipInstance: 0n, eventKey: 1n, occurrence: 0 };
  const machines = { definitions: [definition], occurrences: [occurrence], bindings: [binding] };
  const score = {
    ...stage.score,
    events: [{ key: 1n, pfields: [1, 0, 1], startBeat: 0, endBeat: 1 }],
    scoreTrackKeys: [0],
    scoreOrder: [0],
  };
  const clip = { instanceId: 4n, events: score.events, durationBeats: 1, loop: true };
  const clipPlan = { ...machines, bindings: [{ ...binding, clipInstance: 4n }] };
  expect(() => encodeMachineResources(clipPlan, { events: [], clips: [clip] })).not.toThrow();
  expect(() =>
    encodeMachineResources(machines, { events: [], clips: [{ ...clip, instanceId: 0n }] }),
  ).toThrow(/Machine resources/);
  expect(() =>
    encodeMachineResources(
      { ...machines, bindings: [{ ...binding, eventKey: 0n }] },
      { events: [{ ...score.events[0]!, key: 0n }] },
    ),
  ).toThrow(/Machine resources/);
  expect(() =>
    encodeMachineResources(clipPlan, { events: [], clips: [{ ...clip, audioReader: true }] }),
  ).toThrow();
  expect(() =>
    encodeMachineResources(machines, {
      events: [{ ...score.events[0]!, trackTarget: { originalP1: 1, assignable: true } }],
    }),
  ).toThrow();
  expect(() =>
    encodeMachineResources(machines, {
      ...score,
      readerEntries: [
        {
          clipInstanceId: 0n,
          eventKey: 1n,
          mediaId: 1n,
          mediaRevision: 1n,
          renderedStart: 0n,
          renderedEnd: 1n,
          entryFrame: 0n,
        },
      ],
    }),
  ).toThrow();
  const packet = encodeSharedStage({ ...stage, score, machines });
  expect(packet[87]).toBe(3);
  expect(packet[122 + packet.readUInt32LE(118)]).toBe(3);
  const project = encodeSharedStage({
    ...stage,
    purpose: 'project',
    score: { ...score, expectedAppliedRevision: 1n, revision: 10n },
    machines,
  });
  expect([project[6], project[87], project[88]]).toEqual([1, 2, 2]);
  const apply = {
    ...stage,
    purpose: 'apply' as const,
    score: { ...score, expectedAppliedRevision: 1n, revision: 2n },
    machines,
  };
  const bindingOnly = encodeSharedStage(apply);
  expect([bindingOnly[6], bindingOnly[87], bindingOnly[88]]).toEqual([2, 2, 2]);
  expect(() => encodeSharedStage({ ...apply, machines: undefined })).toThrow();
  expect(() => encodeSharedStage({ ...apply, score })).toThrow();
  for (const change of [
    { definitions: [{ ...definition, routeTarget: -1 }] },
    { definitions: [{ ...definition, routeTarget: 0x100000000 }] },
    { bindings: [] },
    { bindings: [binding, binding] },
    { bindings: [{ ...binding, eventKey: 2n }] },
    { definitions: [{ ...definition, body: '\0' }] },
    { definitions: [{ ...definition, controlCount: 2 }] },
    { occurrences: [{ ...occurrence, owner: 0n }] },
    { occurrences: [{ ...occurrence, definition: 1 }] },
    {
      occurrences: [
        { ...occurrence, controls: [{ ...control, points: [{ phase: 1.5, value: 0 }] }] },
      ],
    },
  ])
    expect(() =>
      encodeSharedStage({ ...stage, score, machines: { ...machines, ...change } }),
    ).toThrow();
  expect(() => encodeSharedStage({ ...stage, purpose: 'project', score, machines })).toThrow();
});

it('encodes a project publication with explicit private values and no private events', () => {
  const request = {
    ...stage,
    purpose: 'project' as const,
    score: { ...stage.score, expectedAppliedRevision: fence.projectRevision },
    values: [{ owner: 7n, control: 9n, value: 0.75 }],
  };
  const packet = encodeSharedStage(request);
  const vectors = readFileSync(
    new URL(
      '../../../native/blue-engine/tests/fixtures/shared-transactions-v1.tsv',
      import.meta.url,
    ),
    'utf8',
  );
  const expected = vectors
    .split(/\r?\n/)
    .find((row) => row.startsWith('private-values\t'))
    ?.split('\t')[3];
  expect(packet.toString('hex')).toBe(expected);
  const apply = { ...request, purpose: 'apply' as const };
  expect(() => encodeSharedStage(apply)).toThrow();
  const controlsOnly = encodeSharedStage({ ...apply, score: { ...apply.score, revision: 2n } });
  expect(controlsOnly[6]).toBe(2);
  expect(() =>
    encodeSharedStage({ ...apply, score: { ...apply.score, revision: 2n, reanchorBeat: 1 } }),
  ).toThrow();
  expect(packet[87]).toBe(2);
  const offset = 93 + packet.readUInt32LE(89);
  expect(packet[offset]).toBe(5);
  expect(packet.readUInt32LE(offset + 1)).toBe(27);
  expect(packet[offset + 5]).toBe(1);
  expect(packet.readUInt16LE(offset + 6)).toBe(1);
  expect(packet.readBigUInt64LE(offset + 8)).toBe(7n);
  expect(packet.readBigUInt64LE(offset + 16)).toBe(9n);
  expect(packet.readDoubleLE(offset + 24)).toBe(0.75);
  const withCurve = (points: { phase: number; value: number }[]) =>
    encodeSharedStage({
      ...request,
      values: [
        { owner: 7n, control: 10n, value: 0.5, automation: { curve: 'STEP', points } },
        ...request.values,
      ],
    });
  const point = { phase: 0.25, value: 0.3 };
  const mixed = withCurve([point]);
  expect(mixed[offset + 5]).toBe(2);
  expect(mixed.readUInt16LE(offset + 6)).toBe(2);
  expect(mixed[offset + 32]).toBe(1);
  expect(mixed[offset + 33]).toBe(2);
  expect(mixed.readUInt16LE(offset + 34)).toBe(1);
  expect(mixed.readDoubleLE(offset + 36)).toBe(point.phase);
  expect(mixed.readDoubleLE(offset + 44)).toBe(point.value);
  expect(mixed[offset + 76]).toBe(0);
  expect(withCurve([]).readUInt16LE(offset + 34)).toBe(0);
  expect(() => withCurve([point, { ...point, phase: 0.1 }])).toThrow();
  expect(() => withCurve([{ ...point, phase: 1.2 }])).toThrow();
  expect(() => withCurve(Array(1025).fill(point))).toThrow();
  expect(() => encodeSharedStage({ ...stage, values: request.values })).toThrow();
  expect(() =>
    encodeSharedStage({ ...request, values: [...request.values, ...request.values] }),
  ).toThrow();
  expect(() =>
    encodeSharedStage({ ...request, values: [{ owner: 7n, control: 9n, value: NaN }] }),
  ).toThrow();
});
