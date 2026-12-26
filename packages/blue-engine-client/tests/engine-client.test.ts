import {
  CMD_ROUTE_INSPECT,
  CMD_ROUTE_PUBLISH,
  CMD_ROUTE_STATUS,
} from '../src/mixer-routing-protocol';
import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

type RequestLike = {
  sendTimeout: number;
  receiveTimeout: number;
  linger: number;
  sent: Buffer[];
  responses: Array<Buffer | Error>;
  connect: ReturnType<typeof vi.fn>;
  close: ReturnType<typeof vi.fn>;
};

type SubscriberLike = {
  receiveTimeout: number;
  linger: number;
  subscriptions: Array<string | Buffer>;
  connect: ReturnType<typeof vi.fn>;
  close: ReturnType<typeof vi.fn>;
  push: (message: Buffer[]) => void;
};

const mockState = vi.hoisted(() => ({
  requestInstances: [] as RequestLike[],
  subscriberInstances: [] as SubscriberLike[],
  onRequestCreated: undefined as ((socket: RequestLike, index: number) => void) | undefined,
}));

vi.mock('zeromq', () => {
  const captureKeys = function (this: {
    curveServerKey?: string;
    curvePublicKey?: string;
    curveSecretKey?: string;
  }) {
    return [this.curveServerKey, this.curvePublicKey, this.curveSecretKey];
  };
  class MockRequest {
    sendTimeout = 0;
    receiveTimeout = 0;
    linger = -1;
    sent: Buffer[] = [];
    responses: Array<Buffer | Error> = [];
    securityMechanism = 'curve';
    connect = vi.fn(captureKeys);
    close = vi.fn();

    constructor() {
      const index = mockState.requestInstances.push(this) - 1;
      mockState.onRequestCreated?.(this, index);
    }

    async send(data: Buffer): Promise<void> {
      this.sent.push(Buffer.from(data));
    }

    async receive(): Promise<[Buffer]> {
      const next = this.responses.shift();
      if (!next) {
        throw new Error('No queued response for mock request');
      }
      if (next instanceof Error) {
        throw next;
      }
      return [next];
    }
  }

  class MockSubscriber implements AsyncIterable<Buffer[]> {
    receiveTimeout = 0;
    linger = -1;
    subscriptions: Array<string | Buffer> = [];
    securityMechanism = 'curve';
    connect = vi.fn(captureKeys);
    private closed = false;
    private queue: Buffer[][] = [];
    private waiters: Array<(value: IteratorResult<Buffer[]>) => void> = [];

    constructor() {
      mockState.subscriberInstances.push(this);
    }

    subscribe(...prefixes: Array<string | Buffer>): void {
      this.subscriptions.push(...prefixes);
    }

    unsubscribe(...prefixes: Array<string | Buffer>): void {
      this.subscriptions = this.subscriptions.filter((p) => !prefixes.includes(p));
    }

    close = vi.fn(() => {
      this.closed = true;
      while (this.waiters.length > 0) {
        const resolve = this.waiters.shift();
        resolve?.({ value: undefined, done: true });
      }
    });

    push(message: Buffer[]): void {
      if (this.waiters.length > 0) {
        const resolve = this.waiters.shift();
        resolve?.({ value: message, done: false });
        return;
      }

      this.queue.push(message);
    }

    [Symbol.asyncIterator](): AsyncIterator<Buffer[]> {
      return {
        next: () => {
          if (this.queue.length > 0) {
            return Promise.resolve({ value: this.queue.shift()!, done: false });
          }

          if (this.closed) {
            return Promise.resolve({ value: undefined, done: true });
          }

          return new Promise<IteratorResult<Buffer[]>>((resolve) => {
            this.waiters.push(resolve);
          });
        },
      };
    }
  }

  return {
    capability: { curve: true },
    curveKeyPair: vi.fn(),
    Request: MockRequest,
    Subscriber: MockSubscriber,
  };
});

import { EngineClient } from '../src/engine-client';
import { EngineCurve } from '../src/engine-curve';
import { curveKeyPair } from 'zeromq';
import {
  BLUE_ENGINE_PROTOCOL_VERSION,
  PROJECT_INPUT_FEATURE,
  PROJECT_EVALUATE_FEATURE,
  AUTOMATION_DECIMAL_FEATURE,
  LIVE_MIXER_REVISION_FEATURE,
  LIVE_MIXER_ROUTING_FEATURE,
  LIVE_ORCHESTRA_FEATURE,
  LIVE_ORCHESTRA_STRUCTURAL_FEATURE,
  BATCH_AUTOMATIONS_FEATURE,
  RUNTIME_SCORE_FEATURE,
  RUNTIME_SCORE_CLIPS_FEATURE,
  RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
  RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
  RUNTIME_SCORE_WIDE_PFIELDS_FEATURE,
  RUNTIME_SCORE_SHARED_FEATURE,
  RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE,
  RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE,
} from '../src/capabilities';
import {
  AutomationCurveCode,
  CMD_BATCH_CREATE_AUTOMATIONS,
  CMD_BATCH_UPDATE_AUTOMATIONS,
  CMD_CREATE_ENGINE,
  CMD_COMPILE_ORC,
  CMD_READ_SCORE,
  CMD_CREATE_OWNED_ENGINE,
  CMD_DESTROY_ENGINE,
  CMD_GET_CAPABILITIES,
  CMD_GET_ENGINE_STATE,
  CMD_PROJECT_EVALUATE,
  CMD_PROJECT_INPUT_PANIC,
  CMD_GET_SHM_NAME,
  CMD_RUNTIME_SCORE_CONTROL,
  CMD_RUNTIME_SCORE_CLIPS_STATUS,
  CMD_RUNTIME_SCORE_CLIPS_FEEDBACK,
  CMD_RUNTIME_SCORE_PUBLISH,
  CMD_RUNTIME_SCORE_RETIRE,
  CMD_RUNTIME_SCORE_STATUS,
  CMD_RUNTIME_SCORE_SHARED_CONTROL,
  CMD_RUNTIME_SCORE_SHARED_READ,
  ENGINE_STATE_TOPIC,
} from '../src/protocol';
import type {
  RuntimeScoreCandidate,
  RuntimeScoreControl,
  RuntimeScoreOwner,
  RuntimeScoreReadiness,
  RuntimeScoreResultCode,
  RuntimeScoreTransportState,
} from '../src/runtime-score-protocol';

import {
  CMD_MIXER_REVISION_INSPECT,
  CMD_MIXER_REVISION_PUBLISH,
  type MixerRevisionFence,
} from '../src/mixer-revision-protocol';

function encodeOkResponse(payload = ''): Buffer {
  const payloadBuffer = Buffer.from(payload, 'utf-8');
  const response = Buffer.alloc(5 + payloadBuffer.length);
  response.writeUInt8(0x00, 0);
  response.writeUInt32LE(payloadBuffer.length, 1);
  payloadBuffer.copy(response, 5);
  return response;
}

function encodeOkBinaryResponse(payload: Buffer): Buffer {
  const response = Buffer.alloc(5 + payload.length);
  response.writeUInt8(0x00, 0);
  response.writeUInt32LE(payload.length, 1);
  payload.copy(response, 5);
  return response;
}

function encodeErrorResponse(message: string): Buffer {
  const payloadBuffer = Buffer.from(message, 'utf-8');
  const response = Buffer.alloc(5 + payloadBuffer.length);
  response.writeUInt8(0x01, 0);
  response.writeUInt32LE(payloadBuffer.length, 1);
  payloadBuffer.copy(response, 5);
  return response;
}

const RUNTIME_SCORE_RESULT_CODES: Record<RuntimeScoreResultCode, number> = {
  none: 0,
  'not-seen': 1,
  expired: 2,
  deferred: 3,
  admitted: 4,
  applied: 5,
  rejected: 6,
  capacity: 7,
  'stale-owner': 8,
  dependency: 9,
  unavailable: 10,
};

const RUNTIME_SCORE_READINESS_CODES: Record<RuntimeScoreReadiness, number> = {
  ready: 0,
  'no-engine': 1,
  'no-extension': 2,
  'incompatible-extension': 3,
  'unsupported-session': 4,
  unqualified: 5,
};

const RUNTIME_SCORE_TRANSPORT_CODES: Record<RuntimeScoreTransportState, number> = {
  stopped: 0,
  playing: 1,
  paused: 2,
  draining: 3,
  completed: 4,
};

function encodeRuntimeScoreResultResponse(
  identity: bigint,
  code: RuntimeScoreResultCode,
  effectiveFrame = 0n,
): Buffer {
  const payload = Buffer.alloc(17);
  payload.writeBigUInt64LE(identity, 0);
  payload.writeUInt8(RUNTIME_SCORE_RESULT_CODES[code], 8);
  payload.writeBigUInt64LE(effectiveFrame, 9);
  return encodeOkBinaryResponse(payload);
}

function encodeRuntimeScoreStatusResponse(
  overrides: {
    readiness?: RuntimeScoreReadiness;
    owner?: RuntimeScoreOwner;
    acceptedRevision?: bigint;
    appliedRevision?: bigint;
    appliedFrame?: bigint;
    frame?: bigint;
    positionBeat?: number;
    pass?: bigint;
    transport?: RuntimeScoreTransportState;
    lastCommandId?: bigint;
    result?: { identity: bigint; code: RuntimeScoreResultCode; effectiveFrame?: bigint };
  } = {},
): Buffer {
  const payload = Buffer.alloc(167);
  const owner = overrides.owner ?? { sessionId: 1n, generation: 1n };
  const result = overrides.result ?? { identity: 0n, code: 'none' as const, effectiveFrame: 0n };
  const frame = overrides.frame ?? 256n;
  payload.writeUInt8(RUNTIME_SCORE_READINESS_CODES[overrides.readiness ?? 'ready'], 0);
  payload.writeBigUInt64LE(owner.sessionId, 1);
  payload.writeBigUInt64LE(owner.generation, 9);
  payload.writeBigUInt64LE(overrides.acceptedRevision ?? 0n, 17);
  payload.writeBigUInt64LE(overrides.appliedRevision ?? 0n, 25);
  payload.writeBigUInt64LE(overrides.appliedFrame ?? 0n, 33);
  payload.writeBigUInt64LE(frame, 41);
  payload.writeDoubleLE(overrides.positionBeat ?? 0, 49);
  payload.writeBigUInt64LE(overrides.pass ?? 0n, 57);
  payload.writeUInt8(RUNTIME_SCORE_TRANSPORT_CODES[overrides.transport ?? 'stopped'], 65);
  payload.writeBigUInt64LE(overrides.lastCommandId ?? 0n, 66);
  payload.writeBigUInt64LE(result.identity, 74);
  payload.writeUInt8(RUNTIME_SCORE_RESULT_CODES[result.code], 82);
  payload.writeBigUInt64LE(result.effectiveFrame ?? 0n, 83);
  payload.writeDoubleLE(48000, 91);
  payload.writeUInt32LE(64, 99);
  payload.writeUInt32LE(4 * 1024 * 1024, 103);
  payload.writeUInt32LE(8192, 107);
  payload.writeUInt32LE(16, 111);
  payload.writeUInt32LE(32, 115);
  payload.writeUInt32LE(64, 119);
  payload.writeUInt32LE(1, 123);
  payload.writeUInt32LE(256, 127);
  payload.writeUInt32LE(256, 131);
  payload.writeUInt32LE(2, 135);
  payload.writeBigUInt64LE(0n, 139);
  payload.writeBigUInt64LE(0n, 147);
  payload.writeInt32LE(0, 155);
  payload.writeDoubleLE(0, 159);
  return encodeOkBinaryResponse(payload);
}

function capabilities(
  protocolVersion = BLUE_ENGINE_PROTOCOL_VERSION,
  features = [AUTOMATION_DECIMAL_FEATURE],
): string {
  return JSON.stringify({
    schemaVersion: 1,
    engineVersion: '0.1.0',
    protocolVersion,
    sourceRevision: 'test',
    features: ['engine-state-v1', ...features],
  });
}

async function flushAsyncWork(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
}

describe('EngineClient', () => {
  it.each([
    { language: 'orchestra', command: CMD_COMPILE_ORC },
    { language: 'score', command: CMD_READ_SCORE },
  ] as const)(
    'preserves ordinary $language text and distinguishes missing replies',
    async ({ language, command }) => {
      const client = new EngineClient();
      await client.connect();
      const socket = mockState.requestInstances[0]!;
      socket.responses.push(
        encodeOkResponse(),
        encodeErrorResponse('Csound rejected the text'),
        Buffer.alloc(1),
        new Error('Reply lost'),
      );
      const text = '  ; Café\r\n  ';
      try {
        for (const expected of [
          { kind: 'accepted' },
          { kind: 'failed', message: 'Csound rejected the text' },
          { kind: 'uncertain' },
          { kind: 'uncertain' },
        ]) {
          await expect(client.evaluateRealtime(language, text, () => true)).resolves.toMatchObject(
            expected,
          );
        }

        expect(mockState.requestInstances.flatMap(({ sent }) => sent)).toHaveLength(4);
        for (const sent of socket.sent) {
          expect(sent.readUInt8(0)).toBe(command);
          expect(sent.readUInt32LE(1)).toBe(Buffer.byteLength(text));
          expect(sent.subarray(5).toString('utf-8')).toBe(text);
        }
      } finally {
        await client.disconnect(false);
      }
    },
  );

  it('preserves definite shared transaction errors from a Machine-capable peer', async () => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          'runtime-score-shared-v1',
          'runtime-score-shared-audition-v1',
          'runtime-score-shared-private-machines-v1',
          'runtime-score-shared-machine-automation-v1',
        ]),
      ),
      encodeOkResponse(),
      encodeErrorResponse('Invalid transaction'),
    );
    try {
      expect((await client.createEngine()).ok).toBe(true);
      expect(client.supportsPrivateMachines()).toBe(true);
      expect(client.supportsMachineAutomation()).toBe(true);
      await expect(
        client.sendSharedTransaction({
          owner: { sessionId: 1n, generation: 2n },
          command: 3n,
          epoch: 4n,
          candidate: 5n,
          expectedRun: 0n,
          projectRevision: 1n,
          orchestraRevision: 0n,
          mixerRevision: 0n,
          dependency: 0n,
          action: 'adopt',
        }),
      ).rejects.toMatchObject({ message: 'Invalid transaction', unreliableReply: false });
    } finally {
      await client.disconnect(false);
    }
  });

  it('does not send shared transactions to a legacy peer', async () => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          'runtime-score-shared-v1',
        ]),
      ),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    const count = socket.sent.length;
    expect(client.supportsSharedAudition()).toBe(false);
    await expect(client.readSharedTransaction({ sessionId: 1n, generation: 1n })).rejects.toThrow(
      /unavailable/i,
    );
    expect(socket.sent).toHaveLength(count);
    client.disconnect();
  });

  it('does not send ordinary evaluation for an expired or disconnected owner', async () => {
    const client = new EngineClient();
    await client.connect();
    try {
      let current = true;
      const evaluation = client.evaluateRealtime('orchestra', 'iValue = 2', () => current);
      // A queued request can lose its render session before the socket is used.
      current = false;
      await expect(evaluation).resolves.toMatchObject({ kind: 'rejected' });
      expect(mockState.requestInstances[0]?.sent).toHaveLength(0);
    } finally {
      await client.disconnect(false);
    }
    await expect(client.evaluateRealtime('score', 'i1 0 1', () => true)).resolves.toMatchObject({
      kind: 'rejected',
    });
  });

  it.each(['i1 0 1\0truncated', '\ud800'])(
    'rejects evaluation text with an unrepresentable value before sending',
    async (text) => {
      const client = new EngineClient();
      await client.connect();
      try {
        await expect(client.evaluateRealtime('score', text, () => true)).resolves.toMatchObject({
          kind: 'rejected',
        });
        expect(mockState.requestInstances[0]?.sent).toHaveLength(0);
      } finally {
        await client.disconnect(false);
      }
    },
  );

  it.each([
    { feature: RUNTIME_SCORE_FEATURE, ordered: false, available: false },
    { feature: 'runtime-score-v5', ordered: true, available: false },
    { feature: RUNTIME_SCORE_FEATURE, ordered: true, available: true },
  ])(
    'negotiates $feature with channel ordering $ordered',
    async ({ feature, ordered, available }) => {
      const client = new EngineClient();
      await client.connect();
      const socket = mockState.requestInstances[0]!;
      const features = [AUTOMATION_DECIMAL_FEATURE, feature];
      if (ordered) features.push('runtime-score-channel-order-v1');
      socket.responses.push(
        encodeOkResponse(capabilities(BLUE_ENGINE_PROTOCOL_VERSION, features)),
        encodeOkResponse(),
      );
      expect((await client.createEngine()).ok).toBe(true);
      expect(client.supportsRuntimeScore()).toBe(available);
      await client.disconnect(false);
    },
  );

  it('rejects invalid batch values before sending and accepts a later edit', async () => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          'batch-channels-v1',
        ]),
      ),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    const sent = socket.sent.length;
    expect(await client.setChannels([{ name: 'gain', value: NaN }])).toEqual({
      ok: false,
      message: 'Batch channel values must be finite',
    });
    expect(socket.sent).toHaveLength(sent);
    socket.responses.push(encodeOkResponse());
    expect(await client.setChannels([{ name: 'gain', value: 0.75 }])).toMatchObject({ ok: true });
    await client.disconnect(false);
  });

  it('distinguishes authoritative batch rejection from dropped and malformed gate write replies', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          'batch-channels-v1',
        ]),
      ),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    const entries = [{ name: 'gk_blue_mixgate_commit', value: 1 }];
    socket.responses.push(
      encodeErrorResponse('engine-batch-rejected'),
      Buffer.from([0]),
      encodeOkResponse('unexpected data'),
      new Error('lost reply'),
    );
    expect(await client.setChannels(entries, { orderedGateWrite: true })).not.toHaveProperty(
      'ambiguous',
    );
    for (let i = 0; i < 3; ++i)
      expect(await client.setChannels(entries, { orderedGateWrite: true })).toMatchObject({
        ok: false,
        ambiguous: true,
      });
    expect(socket.sent.at(-1)?.[0]).toBe(0x14);
    await client.disconnect(false);
  });

  it.each([
    [0, 'accepted'],
    [1, 'not-applied'],
    [2, 'not-applied'],
    [3, 'unknown'],
  ] as const)(
    'resolves a lost ordered gate write from its original identity (%s)',
    async (code, outcome) => {
      const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
      await client.connect();
      const socket = mockState.requestInstances[0]!;
      socket.responses.push(
        encodeOkResponse(
          capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
            AUTOMATION_DECIMAL_FEATURE,
            'batch-channels-v1',
            'batch-gate-writes-v1',
          ]),
        ),
        encodeOkResponse(),
      );
      expect((await client.createEngine()).ok).toBe(true);
      socket.responses.push(new Error('lost write reply'));
      const reply = await client.setChannels([{ name: 'gk_blue_mixgate_commit', value: 1 }], {
        orderedGateWrite: true,
      });
      expect(reply).toMatchObject({ ok: false, ambiguous: true });
      const write = socket.sent.at(-1)!;
      expect(write[0]).toBe(0x16);
      const ownerAndId = write.subarray(5, 29);
      const recovery = mockState.requestInstances.at(-1)!;
      const retained = Buffer.concat([
        ownerAndId,
        Buffer.from([code]),
        code === 1 ? Buffer.from('rejected') : Buffer.alloc(0),
      ]);
      recovery.responses.push(encodeOkBinaryResponse(retained));
      await expect(reply.resolve!()).resolves.toBe(outcome);
      const query = recovery.sent.at(-1)!;
      expect(query[0]).toBe(0x16);
      expect(query.subarray(5)).toEqual(ownerAndId);
      await client.disconnect(false);
    },
  );

  it('polls the exact FIFO receipt and prevents a stale resolver from sending into the next performance', async () => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          'batch-channels-v1',
          'batch-gate-writes-v1',
        ]),
      ),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    const firstWriter = socket.sent.at(-1)!.subarray(5);
    expect(firstWriter).toHaveLength(16);
    const id = Buffer.alloc(8);
    id.writeBigUInt64LE(1n);
    const identity = Buffer.concat([firstWriter, id]);
    const receipt = (code: number) =>
      encodeOkBinaryResponse(Buffer.concat([identity, Buffer.from([code])]));
    const entries = [{ name: 'gate', value: 1 }];
    socket.responses.push(receipt(4), receipt(0));
    expect(await client.setChannels(entries, { orderedGateWrite: true })).toMatchObject({
      ok: true,
    });
    expect(socket.sent.at(-1)!.subarray(5)).toEqual(identity);
    // The receipt still names write 1. Its identity cannot acknowledge write 2.
    socket.responses.push(receipt(0));
    const pending = await client.setChannels(entries, { orderedGateWrite: true });
    expect(pending).toMatchObject({ ok: false, ambiguous: true });
    socket.responses.push(encodeOkResponse());
    await client.start();
    expect(socket.sent.at(-1)!.subarray(5)).not.toEqual(firstWriter);
    const count = socket.sent.length;
    await expect(pending.resolve!()).resolves.toBe('unknown');
    expect(socket.sent).toHaveLength(count);
    socket.responses.push(encodeOkResponse());
    expect(await client.setChannels(entries)).toMatchObject({ ok: true });
    expect(socket.sent.at(-1)![0]).toBe(0x14);
    await client.disconnect(false);
  });

  beforeEach(() => {
    mockState.requestInstances.length = 0;
    mockState.subscriberInstances.length = 0;
    mockState.onRequestCreated = undefined;
  });

  function launchCurve() {
    vi.mocked(curveKeyPair)
      .mockReturnValueOnce({ publicKey: 'a'.repeat(40), secretKey: 'b'.repeat(40) })
      .mockReturnValueOnce({ publicKey: 'c'.repeat(40), secretKey: 'd'.repeat(40) });
    return new EngineCurve();
  }

  it('pins CURVE keys before connecting both sockets and replacing a timed-out request', async () => {
    const curve = launchCurve();
    expect(JSON.stringify(curve)).toBe('{}');
    expect(curve.takeBootstrap().toString('ascii')).toBe('b'.repeat(40) + 'c'.repeat(40));
    expect(() => curve.takeBootstrap()).toThrow('already delivered');
    const client = new EngineClient({ curve });
    await client.connect();
    mockState.requestInstances[0].responses.push(new Error('timeout'));
    expect((await client.getEngineState()).ok).toBe(false);
    expect(mockState.requestInstances).toHaveLength(2);
    for (const socket of [...mockState.requestInstances, mockState.subscriberInstances[0]]) {
      expect(socket.connect).toHaveReturnedWith(['a'.repeat(40), 'c'.repeat(40), 'd'.repeat(40)]);
    }
    await client.disconnect(false);
  });

  it('closes without connecting if CURVE options have no effect', async () => {
    mockState.onRequestCreated = (socket) => Object.assign(socket, { securityMechanism: null });
    const client = new EngineClient({ curve: launchCurve() });
    await expect(client.connect()).rejects.toThrow('CURVE');
    expect(mockState.requestInstances[0].connect).not.toHaveBeenCalled();
    expect(mockState.requestInstances[0].close).toHaveBeenCalledOnce();
    expect(mockState.subscriberInstances).toHaveLength(0);
  });

  it.each(['', '/own-launch'])(
    'never downgrades a CURVE launch to legacy CREATE (%s)',
    async (reply) => {
      const client = new EngineClient({ curve: launchCurve() });
      await client.connect();
      const request = mockState.requestInstances[0];
      request.responses.push(encodeOkResponse(reply));
      expect(
        await client.createEngine({ name: 'own-launch', hasLegacyReadySignal: () => true }),
      ).toMatchObject({ ok: false, message: expect.stringContaining('launch-name-v1') });
      expect(request.sent.map((message) => message[0])).toEqual([CMD_GET_SHM_NAME]);
      await client.disconnect(false);
    },
  );

  it('configures request and subscriber sockets on connect', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555', timeout: 1234 });

    await client.connect();

    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];
    expect(request.sendTimeout).toBe(1234);
    expect(request.receiveTimeout).toBe(1234);
    expect(request.linger).toBe(0);
    expect(subscriber.receiveTimeout).toBe(0);
    expect(subscriber.linger).toBe(0);
    expect(subscriber.subscriptions).toEqual([ENGINE_STATE_TOPIC]);

    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('connects to explicit ipc endpoints without deriving pub transport from tcp', async () => {
    const client = new EngineClient({
      endpoint: 'ipc:///tmp/blue-engine-control.ipc',
      pubEndpoint: 'ipc:///tmp/blue-engine-pub.ipc',
      timeout: 1234,
    });

    await client.connect();

    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];
    expect(request.connect).toHaveBeenCalledWith('ipc:///tmp/blue-engine-control.ipc');
    expect(subscriber.connect).toHaveBeenCalledWith('ipc:///tmp/blue-engine-pub.ipc');

    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('polls engine state via GET_ENGINE_STATE', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();

    const request = mockState.requestInstances[0];
    request.responses.push(
      encodeOkResponse(
        JSON.stringify({
          state: 'running',
          stopReason: 'none',
          engineCreated: true,
          running: true,
          sampleFrames: 4096,
          sampleRate: 44100,
          ksmps: 64,
          sequence: 3,
          lastError: '',
        }),
      ),
    );

    const response = await client.getEngineState();

    expect(request.sent[0].readUInt8(0)).toBe(CMD_GET_ENGINE_STATE);
    expect(response.ok).toBe(true);
    expect(response.state).toEqual(
      expect.objectContaining({
        state: 'running',
        sampleFrames: 4096,
        sequence: 3,
      }),
    );

    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('dispatches pubsub engine state snapshots to listeners', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();

    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];
    const listener = vi.fn();
    client.onEngineState(listener);

    subscriber.push([
      Buffer.from(ENGINE_STATE_TOPIC, 'utf-8'),
      Buffer.from(
        JSON.stringify({
          state: 'stopped',
          stopReason: 'completed',
          engineCreated: true,
          running: false,
          sampleFrames: 88200,
          sampleRate: 44100,
          ksmps: 64,
          sequence: 9,
          lastError: '',
        }),
        'utf-8',
      ),
    ]);

    await flushAsyncWork();

    expect(listener).toHaveBeenCalledWith(
      expect.objectContaining({
        state: 'stopped',
        stopReason: 'completed',
        sequence: 9,
      }),
    );

    request.responses.push(encodeOkResponse());
    await client.disconnect();
    expect(request.sent.at(-1)?.readUInt8(0)).toBe(CMD_DESTROY_ENGINE);
  });

  it('continues dispatching pubsub snapshots when one listener throws', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();

    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];
    const badListener = vi.fn(() => {
      throw new Error('listener boom');
    });
    const goodListener = vi.fn();

    client.onEngineState(badListener);
    client.onEngineState(goodListener);

    subscriber.push([
      Buffer.from(ENGINE_STATE_TOPIC, 'utf-8'),
      Buffer.from(
        JSON.stringify({
          state: 'running',
          stopReason: 'none',
          engineCreated: true,
          running: true,
          sampleFrames: 64,
          sampleRate: 44100,
          ksmps: 64,
          sequence: 2,
          lastError: '',
        }),
        'utf-8',
      ),
    ]);

    await flushAsyncWork();

    expect(badListener).toHaveBeenCalledOnce();
    expect(goodListener).toHaveBeenCalledWith(
      expect.objectContaining({
        state: 'running',
        sequence: 2,
      }),
    );

    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it.each([
    [false, false],
    [true, false],
    [false, true],
  ])('negotiates project input (%s) and evaluation (%s) independently', async (input, evaluate) => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    const features = [
      AUTOMATION_DECIMAL_FEATURE,
      ...(input ? [PROJECT_INPUT_FEATURE] : []),
      ...(evaluate ? [PROJECT_EVALUATE_FEATURE] : []),
    ];
    socket.responses.push(
      encodeOkResponse(capabilities(BLUE_ENGINE_PROTOCOL_VERSION, features)),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    expect(client.supportsProjectInput()).toBe(input);
    expect(client.supportsProjectEvaluate()).toBe(evaluate);
    const identity = { session: 1n, generation: 2n, request: 3n };
    if (!input)
      expect(await client.projectInputPanic(identity)).toMatchObject({
        ok: false,
        unsupported: true,
      });
    if (!evaluate)
      expect(
        await client.projectEvaluate({ identity, language: 'score', text: '  i1 0 1\n' }),
      ).toMatchObject({ ok: false, unsupported: true });
    expect(socket.sent.map((command) => command[0])).toEqual([
      CMD_GET_CAPABILITIES,
      CMD_CREATE_ENGINE,
    ]);
    await client.disconnect(false);
  });

  it('does not submit a superseded request or replay evaluation with an unknown outcome', async () => {
    const client = new EngineClient();
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    const features = [AUTOMATION_DECIMAL_FEATURE, PROJECT_INPUT_FEATURE, PROJECT_EVALUATE_FEATURE];
    socket.responses.push(
      encodeOkResponse(capabilities(BLUE_ENGINE_PROTOCOL_VERSION, features)),
      encodeOkResponse(),
    );
    expect((await client.createEngine()).ok).toBe(true);
    const identity = { session: 1n, generation: 2n, request: 3n };
    expect(await client.projectInputPanic(identity, () => false)).toMatchObject({
      ok: false,
      message: /audio changed/i,
    });
    expect(socket.sent.some((command) => command[0] === CMD_PROJECT_INPUT_PANIC)).toBe(false);
    socket.responses.push(new Error('receive timed out'));
    expect(
      await client.projectEvaluate({ identity, language: 'score', text: '  i1 0 1\n' }),
    ).toMatchObject({ ok: false, uncertain: true });
    expect(
      mockState.requestInstances
        .flatMap((request) => request.sent)
        .filter((command) => command[0] === CMD_PROJECT_EVALUATE),
    ).toHaveLength(1);
    await client.disconnect(false);
  });

  it('gets and validates engine capabilities', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    request.responses.push(encodeOkResponse(capabilities()));

    const result = await client.getCapabilities();

    expect(request.sent[0].readUInt8(0)).toBe(CMD_GET_CAPABILITIES);
    expect(result).toEqual({
      ok: true,
      capabilities: expect.objectContaining({ protocolVersion: BLUE_ENGINE_PROTOCOL_VERSION }),
      message: '',
    });
    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('performs the capability handshake before CREATE_ENGINE', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    request.responses.push(encodeOkResponse(capabilities()), encodeOkResponse());

    expect(await client.createEngine()).toEqual(expect.objectContaining({ ok: true, message: '' }));
    expect(request.sent.map((message) => message.readUInt8(0))).toEqual([
      CMD_GET_CAPABILITIES,
      CMD_CREATE_ENGINE,
    ]);
    request.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it.each(['launch-name-v1:foreign', '/foreign'])(
    'sends no mutation to a foreign launch replying %s',
    async (reply) => {
      const client = new EngineClient();
      await client.connect();
      const request = mockState.requestInstances[0]!;
      request.responses.push(encodeOkResponse(reply));
      expect(
        await client.createEngine({ name: 'own-launch', hasLegacyReadySignal: () => true }),
      ).toMatchObject({ ok: false, message: expect.stringContaining('Endpoint contention') });
      expect(request.sent.map((message) => message[0])).toEqual([CMD_GET_SHM_NAME]);
      await client.disconnect(false);
    },
  );

  it('fences the first CREATE and preserves an already-created owned instance', async () => {
    const client = new EngineClient();
    await client.connect();
    const request = mockState.requestInstances[0]!;
    request.responses.push(
      encodeOkResponse('launch-name-v1:own-launch'),
      encodeOkResponse(capabilities()),
      encodeErrorResponse('Engine already created'),
    );
    expect(
      await client.createEngine({ name: 'own-launch', hasLegacyReadySignal: () => false }),
    ).toMatchObject({ ok: false, message: 'Engine already created' });
    expect(request.sent.map((message) => message[0])).toEqual([
      CMD_GET_SHM_NAME,
      CMD_GET_CAPABILITIES,
      CMD_CREATE_OWNED_ENGINE,
    ]);
    expect(request.sent[0]!.subarray(5).toString()).toBe('launch-name-v1');
    expect(request.sent[2]!.subarray(5 + 16).toString()).toBe('own-launch');
    await client.disconnect(false);
  });

  it.each([
    { reply: '/own-launch', ready: false, succeeds: true },
    { reply: '', ready: true, succeeds: true },
    { reply: '', ready: false, succeeds: false },
  ])(
    'checks proof for a legacy TCP sidecar ($reply, ready=$ready)',
    async ({ reply, ready, succeeds }) => {
      const client = new EngineClient();
      await client.connect();
      const request = mockState.requestInstances[0]!;
      request.responses.push(
        encodeOkResponse(reply),
        encodeOkResponse(capabilities()),
        encodeOkResponse(),
      );
      expect(
        await client.createEngine({ name: 'own-launch', hasLegacyReadySignal: () => ready }),
      ).toMatchObject({ ok: succeeds });
      expect(request.sent.map((message) => message[0])).toEqual(
        succeeds ? [CMD_GET_SHM_NAME, CMD_GET_CAPABILITIES, CMD_CREATE_ENGINE] : [CMD_GET_SHM_NAME],
      );
      await client.disconnect(false);
    },
  );

  it.each([
    [false, false],
    [false, true],
    [true, false],
    [true, true],
  ] as const)(
    'recovers a lost mixer receipt or retries the same request (seen %s, routed %s)',
    async (seen, routing) => {
      const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
      await client.connect();
      const socket = mockState.requestInstances[0]!;
      socket.responses.push(
        encodeOkResponse(
          capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
            AUTOMATION_DECIMAL_FEATURE,
            LIVE_MIXER_REVISION_FEATURE,
            ...(routing ? [LIVE_MIXER_ROUTING_FEATURE] : []),
          ]),
        ),
        encodeOkResponse(),
      );
      await expect(client.createEngine()).resolves.toMatchObject({ ok: true });
      const fence: MixerRevisionFence = {
        documentId: 'doc:music',
        engineGeneration: 3n,
        requestId: 7n,
        baseRevision: 0n,
        desiredRevision: 10n,
      };
      const receipt = (applied: boolean) => {
        const payload = Buffer.alloc(47);
        payload.writeUInt8(applied ? 3 : 0, 0);
        payload.writeBigUInt64LE(fence.engineGeneration, 1);
        payload.writeBigUInt64LE(applied ? 1n : 0n, 9);
        payload.writeBigUInt64LE(fence.requestId, 17);
        payload.writeBigUInt64LE(fence.desiredRevision, 25);
        payload.writeBigUInt64LE(applied ? 384n : 0n, 33);
        return encodeOkBinaryResponse(payload);
      };
      socket.responses.push(new Error('lost reply'));
      mockState.onRequestCreated = (next) => {
        next.responses.push(receipt(seen));
        if (!seen) next.responses.push(receipt(true));
      };
      await expect(
        routing ? client.publishMixerRouting(fence) : client.publishMixerRevision(fence),
      ).resolves.toEqual({
        ok: true,
        receipt: { outcome: 'applied', audibleRevision: 1n, sampleFrame: 384n, order: 0 },
      });
      const recovered = mockState.requestInstances[1]!;
      expect(recovered.sent.map((message) => message[0])).toEqual(
        seen
          ? [routing ? CMD_ROUTE_INSPECT : CMD_MIXER_REVISION_INSPECT]
          : [
              routing ? CMD_ROUTE_INSPECT : CMD_MIXER_REVISION_INSPECT,
              routing ? CMD_ROUTE_PUBLISH : CMD_MIXER_REVISION_PUBLISH,
            ],
      );
      expect(recovered.sent[0]!.subarray(5)).toEqual(socket.sent[2]!.subarray(5));
      recovered.responses.push(encodeOkResponse());
      await client.disconnect();
    },
  );

  it('keeps the optional mixer sidecar disabled for an older engine', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    socket.responses.push(encodeOkResponse(capabilities()), encodeOkResponse());
    await expect(client.createEngine()).resolves.toMatchObject({ ok: true });
    expect(client.supportsLiveMixerRevision()).toBe(false);
    expect(client.supportsLiveMixerRouting()).toBe(false);
    await expect(client.getMixerRoutingStatus()).resolves.toMatchObject({ ok: false });
    await expect(client.getMixerRevisionStatus()).resolves.toMatchObject({ ok: false });
    expect(socket.sent).toHaveLength(2);
    socket.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('reports unavailable routing on a capable engine before the performance starts', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const socket = mockState.requestInstances[0]!;
    const message = 'Live mixer routing is unavailable for this performance.';
    socket.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          LIVE_MIXER_REVISION_FEATURE,
          LIVE_MIXER_ROUTING_FEATURE,
        ]),
      ),
      encodeOkResponse(),
      encodeErrorResponse(message),
    );
    await expect(client.createEngine()).resolves.toMatchObject({ ok: true });
    expect(client.supportsLiveMixerRouting()).toBe(true);
    await expect(client.getMixerRoutingStatus()).resolves.toEqual({ ok: false, message });
    expect(socket.sent.at(-1)?.[0]).toBe(CMD_ROUTE_STATUS);
    socket.responses.push(encodeOkResponse());
    await client.disconnect();
  });

  it('distinguishes a malformed mixer control receipt from a rejected write', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    request.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          LIVE_MIXER_REVISION_FEATURE,
        ]),
      ),
      encodeOkResponse(),
      encodeOkBinaryResponse(Buffer.alloc(1)),
      encodeErrorResponse('Write rejected'),
    );
    await expect(client.createEngine()).resolves.toMatchObject({ ok: true });
    const update = {
      fence: {
        documentId: 'doc:music',
        engineGeneration: 3n,
        requestId: 7n,
        baseRevision: 0n,
        desiredRevision: 10n,
      },
      token: 1,
      channel: 'gain',
      value: 0.5,
    };

    await expect(client.writeMixerNumber(update)).resolves.toEqual({
      ok: false,
      message: 'Incomplete mixer revision receipt',
      uncertain: true,
    });
    await expect(client.writeMixerNumber(update)).resolves.toEqual({
      ok: false,
      message: 'Write rejected',
    });
    await expect(client.writeMixerNumber({ ...update, value: NaN })).resolves.toEqual({
      ok: false,
      message: 'Invalid live mixer numeric value',
    });
    expect(request.sent).toHaveLength(4);
  });

  it('rejects malformed capabilities and closes sockets', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];
    request.responses.push(encodeOkResponse('{'));

    const result = await client.createEngine();

    expect(result.ok).toBe(false);
    expect(result.message).toContain('capability handshake failed');
    expect(request.sent).toHaveLength(1);
    expect(request.close).toHaveBeenCalledOnce();
    expect(subscriber.close).toHaveBeenCalledOnce();
  });

  it('rejects a protocol mismatch before CREATE_ENGINE and tears down', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    request.responses.push(encodeOkResponse(capabilities(99)));

    const result = await client.createEngine();

    expect(result).toEqual({
      ok: false,
      message: `Blue Engine protocol mismatch: expected ${BLUE_ENGINE_PROTOCOL_VERSION}, received 99`,
    });
    expect(request.sent.map((message) => message.readUInt8(0))).toEqual([CMD_GET_CAPABILITIES]);
    expect(request.close).toHaveBeenCalledOnce();
  });

  it('manages ENGINE_METERS_TOPIC subscription with onEngineMeters lifecycle', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const subscriber = mockState.subscriberInstances[0];

    // Initially only engine.state is subscribed
    expect(subscriber.subscriptions).toEqual(['engine.state']);

    const listener = vi.fn();
    const unsubscribe = client.onEngineMeters(listener);

    // Subscribed to engine.meters
    expect(subscriber.subscriptions).toContain('engine.meters');

    unsubscribe();
    // Unsubscribed when all listeners removed
    expect(subscriber.subscriptions).not.toContain('engine.meters');
  });

  it('defers meter subscription until a listener attaches after createEngine', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    const subscriber = mockState.subscriberInstances[0];

    const caps = capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
      AUTOMATION_DECIMAL_FEATURE,
      'mixer-metering-v1',
    ]);
    request.responses.push(encodeOkResponse(caps), encodeOkResponse());

    const created = await client.createEngine();
    expect(created.ok).toBe(true);
    expect(subscriber.subscriptions).toEqual(['engine.state']);

    const unsub = client.onEngineMeters(vi.fn());
    expect(subscriber.subscriptions).toContain('engine.meters');

    unsub();
    expect(subscriber.subscriptions).not.toContain('engine.meters');
  });

  it('guards batch automations behind batch-automations-v1 capability and decodes IDs', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];

    // Missing batch-automations-v1 fails closed before sending a command.
    request.responses.push(encodeOkResponse(capabilities()), encodeOkResponse());
    expect((await client.createEngine()).ok).toBe(true);
    const rejected = await client.createAutomations([
      {
        name: 'a1',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.5 }],
      },
    ]);
    expect(rejected).toEqual({
      ok: false,
      message: `Blue Engine is missing required capability: ${BATCH_AUTOMATIONS_FEATURE}`,
    });

    // Connected with batch-automations-v1 sends batch commands cleanly.
    const batchClient = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await batchClient.connect();
    const batchRequest = mockState.requestInstances[1];
    const idPayload = Buffer.alloc(5 + 2 + 2 * 4);
    idPayload.writeUInt8(0x00, 0);
    idPayload.writeUInt32LE(2 + 2 * 4, 1);
    idPayload.writeUInt16LE(2, 5);
    idPayload.writeUInt32LE(101, 7);
    idPayload.writeUInt32LE(102, 11);

    batchRequest.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          BATCH_AUTOMATIONS_FEATURE,
        ]),
      ),
      encodeOkResponse(),
      idPayload,
      encodeOkResponse(),
    );

    expect((await batchClient.createEngine()).ok).toBe(true);
    const created = await batchClient.createAutomations([
      {
        name: 'a1',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.5 }],
      },
      {
        name: 'a2',
        curve: AutomationCurveCode.STEP,
        enabled: true,
        resolutionDecimal: '0.01',
        points: [{ time: 0, value: 1 }],
      },
    ]);
    expect(created).toEqual({ ok: true, ids: [101, 102] });

    const updated = await batchClient.updateAutomations([
      {
        name: 'a1',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.75 }],
      },
    ]);
    expect(updated).toMatchObject({ ok: true, message: '' });
    expect(batchRequest.sent.map((m) => m.readUInt8(0))).toEqual([
      CMD_GET_CAPABILITIES,
      CMD_CREATE_ENGINE,
      CMD_BATCH_CREATE_AUTOMATIONS,
      CMD_BATCH_UPDATE_AUTOMATIONS,
    ]);

    const obsolete = () => false;
    expect(
      await batchClient.createAutomations(
        [
          {
            name: 'a1',
            curve: AutomationCurveCode.LINEAR,
            enabled: true,
            resolutionDecimal: '-1',
            points: [{ time: 0, value: 0.9 }],
          },
        ],
        obsolete,
      ),
    ).toMatchObject({ ok: false, message: 'The automation owner is no longer current.' });
    expect(await batchClient.deleteAutomation('a1', obsolete)).toMatchObject({
      ok: false,
      message: 'The automation owner is no longer current.',
    });
    expect(batchRequest.sent).toHaveLength(4);

    // Reject response frames whose payload length mismatches msgLen or request count.
    const truncatedFrame = Buffer.alloc(7);
    truncatedFrame.writeUInt8(0x00, 0);
    truncatedFrame.writeUInt32LE(10, 1);
    batchRequest.responses.push(truncatedFrame);
    const badFrame = await batchClient.updateAutomations([
      {
        name: 'a1',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.75 }],
      },
    ]);
    expect(badFrame).toEqual({
      ok: false,
      message: 'Invalid response (length mismatch)',
      payload: Buffer.alloc(0),
    });

    const wrongCountIds = Buffer.alloc(5 + 2 + 4);
    wrongCountIds.writeUInt8(0x00, 0);
    wrongCountIds.writeUInt32LE(2 + 4, 1);
    wrongCountIds.writeUInt16LE(1, 5);
    wrongCountIds.writeUInt32LE(101, 7);
    batchRequest.responses.push(wrongCountIds);
    const countMismatch = await batchClient.createAutomations([
      {
        name: 'a1',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.5 }],
      },
      {
        name: 'a2',
        curve: AutomationCurveCode.STEP,
        enabled: true,
        resolutionDecimal: '0.01',
        points: [{ time: 0, value: 1 }],
      },
    ]);
    expect(countMismatch).toEqual({
      ok: false,
      message: 'Batch automation response count mismatch',
      uncertain: true,
    });
  });

  it('distinguishes a lost batch automation receipt from a rejected install', async () => {
    const client = new EngineClient({ endpoint: 'tcp://localhost:5555' });
    await client.connect();
    const request = mockState.requestInstances[0];
    request.responses.push(
      encodeOkResponse(
        capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
          AUTOMATION_DECIMAL_FEATURE,
          BATCH_AUTOMATIONS_FEATURE,
        ]),
      ),
      encodeOkResponse(),
      encodeErrorResponse('Install rejected'),
      new Error('Lost install receipt'),
    );
    await expect(client.createEngine()).resolves.toMatchObject({ ok: true });
    const entries = [
      {
        name: 'gain',
        curve: AutomationCurveCode.LINEAR,
        enabled: true,
        resolutionDecimal: '-1',
        points: [{ time: 0, value: 0.5 }],
      },
    ];

    await expect(client.createAutomations(entries)).resolves.toEqual({
      ok: false,
      message: 'Install rejected',
    });
    await expect(client.createAutomations(entries)).resolves.toEqual({
      ok: false,
      message: 'Lost install receipt',
      uncertain: true,
    });
  });

  describe('Runtime Score recovery and same-identity idempotency', () => {
    const owner: RuntimeScoreOwner = { sessionId: 7n, generation: 3n };

    function makeCandidate(overrides: Partial<RuntimeScoreCandidate> = {}): RuntimeScoreCandidate {
      return {
        owner,
        revision: 2n,
        expectedAppliedRevision: 1n,
        endBeat: 8,
        tailSeconds: 1,
        tempo: [{ beat: 0, bpm: 120, linear: false }],
        events: [{ key: 101n, startBeat: 0, endBeat: 1, pfields: [1, 0, 0.5] }],
        automations: [],
        ...overrides,
      };
    }

    function makeControl(overrides: Partial<RuntimeScoreControl> = {}): RuntimeScoreControl {
      return {
        owner,
        commandId: 11n,
        requiredAppliedRevision: 1n,
        kind: 'play',
        positionBeat: 2,
        ...overrides,
      } as RuntimeScoreControl;
    }

    async function createRuntimeScoreClient(extraFeatures: string[] = []): Promise<EngineClient> {
      const client = new EngineClient({ endpoint: 'tcp://localhost:5555', timeout: 250 });
      await client.connect();
      const initialSocket = mockState.requestInstances[0];
      initialSocket.responses.push(
        encodeOkResponse(
          capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
            AUTOMATION_DECIMAL_FEATURE,
            RUNTIME_SCORE_FEATURE,
            ...extraFeatures,
          ]),
        ),
        encodeOkResponse(),
      );
      const created = await client.createEngine();
      expect(created.ok).toBe(true);
      initialSocket.sent.length = 0;
      return client;
    }

    it.each([false, true])('negotiates the launcher sidecar (supported %s)', async (supported) => {
      const client = await createRuntimeScoreClient(
        supported ? [RUNTIME_SCORE_CLIPS_FEATURE, RUNTIME_SCORE_CHANNEL_ORDER_FEATURE] : [],
      );
      const socket = mockState.requestInstances[0]!;
      const candidate = makeCandidate({
        endBeat: 0,
        tailSeconds: 0,
        clips: [{ instanceId: 103n, durationBeats: 2, loop: true, events: makeCandidate().events }],
        events: [],
      });
      if (supported) {
        const status = Buffer.alloc(43);
        status.writeBigUInt64LE(owner.sessionId, 1);
        status.writeBigUInt64LE(owner.generation, 9);
        status.writeBigUInt64LE(candidate.revision, 17);
        status.writeBigUInt64LE(128n, 25);
        status.writeUInt16LE(1, 33);
        status.writeBigUInt64LE(103n, 35);
        socket.responses.push(
          encodeOkBinaryResponse(status),
          encodeRuntimeScoreResultResponse(candidate.revision, 'admitted'),
        );
      }
      expect(client.supportsRuntimeScoreClips()).toBe(supported);
      const status = await client.getRuntimeScoreClipsStatus(owner);
      const publication = await client.publishRuntimeScore(candidate);
      if (supported) {
        expect(status).toMatchObject({
          ok: true,
          status: { activeInstanceIds: [103n], frame: 128n },
        });
        expect(publication).toMatchObject({ ok: true, result: { code: 'admitted' } });
        expect(socket.sent.map((message) => message[0])).toEqual([
          CMD_RUNTIME_SCORE_CLIPS_STATUS,
          CMD_RUNTIME_SCORE_PUBLISH,
        ]);
      } else {
        const missing = {
          ok: false,
          message: expect.stringContaining(RUNTIME_SCORE_CLIPS_FEATURE),
        };
        expect(status).toMatchObject(missing);
        expect(publication).toMatchObject(missing);
        expect(socket.sent).toHaveLength(0);
      }
    });

    it('requires shared playback and orchestra revision negotiation before sending', async () => {
      const client = await createRuntimeScoreClient([RUNTIME_SCORE_SHARED_FEATURE]);
      expect(client.supportsLiveOrchestra()).toBe(false);
      expect(
        await client.sendOrchestraRevision({ kind: 'status', sessionId: 1n, generation: 2n }),
      ).toMatchObject({ ok: false });
      expect(mockState.requestInstances[0]!.sent).toHaveLength(0);
    });

    it.each([false, true])(
      'keeps body-only negotiation compatible when structural support is %s',
      async (structural) => {
        const client = await createRuntimeScoreClient([
          RUNTIME_SCORE_SHARED_FEATURE,
          LIVE_ORCHESTRA_FEATURE,
          ...(structural ? [LIVE_ORCHESTRA_STRUCTURAL_FEATURE] : []),
        ]);
        const socket = mockState.requestInstances[0]!;
        const status = { kind: 'status', sessionId: 1n, generation: 2n } as const;
        const ready = (extended: boolean) => {
          const reply = Buffer.alloc(extended ? 87 : 86);
          reply[0] = extended ? 2 : 1;
          reply.writeBigUInt64LE(1n, 1);
          reply.writeBigUInt64LE(2n, 9);
          reply[81] = 1;
          return encodeOkBinaryResponse(reply);
        };
        expect(client.supportsLiveOrchestra()).toBe(true);
        expect(client.supportsLiveOrchestraStructural()).toBe(structural);
        socket.responses.push(ready(false));
        expect(await client.sendOrchestraRevision(status)).toMatchObject({
          ok: true,
          receipt: { outcome: 'ready' },
        });
        if (structural) socket.responses.push(ready(true));
        expect(
          await client.sendOrchestraRevision({ ...status, initializationAfter: 0n }),
        ).toMatchObject({ ok: structural });
        expect(socket.sent.map((packet) => packet[5])).toEqual(structural ? [1, 2] : [1]);
      },
    );

    it('keeps shared Score off for older engines and separates capability support from readiness', async () => {
      const legacy = await createRuntimeScoreClient([
        RUNTIME_SCORE_CLIPS_FEATURE,
        RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
      ]);
      expect(legacy.supportsRuntimeScoreClipsFeedback()).toBe(true);
      expect(legacy.supportsRuntimeScoreShared()).toBe(false);
      expect(await legacy.getRuntimeScoreSharedSnapshot()).toEqual({
        ok: false,
        unsupported: true,
        message: `Blue Engine is missing required capability: ${RUNTIME_SCORE_SHARED_FEATURE}`,
      });
      expect(mockState.requestInstances[0]!.sent).toHaveLength(0);
      await legacy.disconnect(false);
      mockState.requestInstances.length = 0;
      const shared = await createRuntimeScoreClient([RUNTIME_SCORE_SHARED_FEATURE]);
      expect(shared.supportsRuntimeScoreShared()).toBe(true);
      expect(shared.supportsRuntimeScoreClips()).toBe(false);
      const socket = mockState.requestInstances[0]!;
      const fixtures = readFileSync(
        new URL(
          '../../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv',
          import.meta.url,
        ),
        'utf8',
      )
        .trim()
        .split('\n')
        .map((row) => row.split('\t'));
      const snapshot = Buffer.from(
        fixtures.find((row) => row[0] === 'snapshot-overflow')![3]!,
        'hex',
      );
      snapshot.writeUInt8(5); // The compiled host's profile does not match.
      socket.responses.push(encodeOkBinaryResponse(snapshot));

      const response = await shared.getRuntimeScoreSharedSnapshot();
      expect(response).toMatchObject({
        ok: true,
        snapshot: { readiness: 'profile-mismatch', overflow: true },
      });
      const controlPayload = Buffer.from(fixtures.find((row) => row[0] === 'reserved')![3]!, 'hex');
      socket.responses.push(encodeOkBinaryResponse(controlPayload));
      const reply = await shared.controlRuntimeScoreShared({
        owner,
        commandId: 0xffff_ffff_ffff_fffen,
        requiredAppliedRevision: 1n,
        runToken: 0x8000_0000_0000_0015n,
        kind: 'reserve',
        grid: 'bar',
        changes: [{ trackKey: 7, source: { kind: 'score' }, entry: 'triggerFromStart' }],
      });
      expect(reply).toMatchObject({ ok: true, result: { code: 'reserved' } });
      expect(socket.sent.map((buffer) => buffer[0])).toEqual([
        CMD_RUNTIME_SCORE_SHARED_READ,
        CMD_RUNTIME_SCORE_SHARED_CONTROL,
      ]);
      expect(socket.sent[0]).toEqual(Buffer.from('3800000000', 'hex'));
      await shared.disconnect(false);
    });

    it.each([false, true])(
      'keeps ordinary Seek compatible when clearing the bounded end is supported (%s)',
      async (supported) => {
        const client = await createRuntimeScoreClient([
          RUNTIME_SCORE_SHARED_FEATURE,
          ...(supported ? [RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE] : []),
        ]);
        const socket = mockState.requestInstances[0]!;
        const seek = {
          owner,
          commandId: 8n,
          requiredAppliedRevision: 1n,
          runToken: 2n,
          kind: 'seek',
          positionBeat: 4,
        } as const;
        try {
          expect(client.supportsRuntimeScoreSharedClearEnd()).toBe(supported);
          socket.responses.push(encodeErrorResponse('Peer received the ordinary seek'));
          expect(await client.controlRuntimeScoreShared(seek)).toEqual({
            ok: false,
            message: 'Peer received the ordinary seek',
          });
          expect(socket.sent[0]?.length).toBe(54);
          if (supported)
            socket.responses.push(encodeErrorResponse('Peer received the extended seek'));
          const reply = await client.controlRuntimeScoreShared({
            ...seek,
            commandId: 9n,
            clearBoundedEnd: true,
          });
          if (supported) {
            expect(reply).toEqual({ ok: false, message: 'Peer received the extended seek' });
            expect(socket.sent).toHaveLength(2);
            expect(socket.sent[1]?.length).toBe(55);
            expect(socket.sent[1]?.at(-1)).toBe(1);
          } else {
            expect(reply).toMatchObject({
              ok: false,
              unsupported: true,
              message: expect.stringMatching(/Stop.*Play/i),
            });
            expect(socket.sent).toHaveLength(1);
          }
        } finally {
          await client.disconnect(false);
        }
      },
    );

    it('requests and decodes shared clip phase when the engine supports it', async () => {
      const shared = await createRuntimeScoreClient([
        RUNTIME_SCORE_SHARED_FEATURE,
        RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE,
      ]);
      const socket = mockState.requestInstances[0]!;
      const fixture = readFileSync(
        new URL(
          '../../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv',
          import.meta.url,
        ),
        'utf8',
      )
        .split('\n')
        .find((row) => row.startsWith('snapshot-clip-phase\t'))!;
      socket.responses.push(encodeOkBinaryResponse(Buffer.from(fixture.split('\t')[3]!, 'hex')));

      const response = await shared.getRuntimeScoreSharedSnapshot();
      expect(response).toMatchObject({ ok: true });
      if (response.ok) {
        expect(response.snapshot.tracks[1]?.clipPhase).toEqual({
          phaseFrames: 1024.25,
          cycleFrames: 16384.5,
        });
      }
      expect(socket.sent).toEqual([Buffer.from('380100000001', 'hex')]);
      await shared.disconnect(false);
    });

    it('negotiates runtime-score-clips-feedback-v1 for enhanced and v5-only engines', async () => {
      // Unverified client fails closed before handshake
      const unverified = new EngineClient({ endpoint: 'tcp://localhost:5555' });
      await unverified.connect();
      expect(unverified.supportsRuntimeScoreClipsFeedback()).toBe(false);
      expect(await unverified.getRuntimeScoreClipsFeedback(owner)).toEqual({
        ok: false,
        message: 'Runtime Score Clips require a completed capability handshake',
      });
      expect(mockState.requestInstances[0]!.sent).toHaveLength(0);
      await unverified.disconnect(false);

      // Engine advertising feedback feature WITHOUT clips-v5 still fails closed
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      const missingClipsClient = await createRuntimeScoreClient([
        RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
      ]);
      const missingClipsSocket = mockState.requestInstances[0]!;
      expect(missingClipsClient.supportsRuntimeScoreClipsFeedback()).toBe(false);
      expect(await missingClipsClient.getRuntimeScoreClipsFeedback(owner)).toEqual({
        ok: false,
        message: `Blue Engine is missing required capability: ${RUNTIME_SCORE_CLIPS_FEATURE}`,
      });
      expect(missingClipsSocket.sent).toHaveLength(0);
      await missingClipsClient.disconnect(false);

      // Clips v5-only engine supports clips status (0x34) but not feedback (0x35)
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      const v5Client = await createRuntimeScoreClient([
        RUNTIME_SCORE_CLIPS_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
      ]);
      const v5Socket = mockState.requestInstances[0]!;
      expect(v5Client.supportsRuntimeScoreClips()).toBe(true);
      expect(v5Client.supportsRuntimeScoreClipsFeedback()).toBe(false);
      expect(await v5Client.getRuntimeScoreClipsFeedback(owner)).toEqual({
        ok: false,
        message: `Blue Engine is missing required capability: ${RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE}`,
      });
      expect(v5Socket.sent).toHaveLength(0);
      await v5Client.disconnect(false);

      // Enhanced engine supports both and queries 0x35 with optional owner scoping
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      const enhancedClient = await createRuntimeScoreClient([
        RUNTIME_SCORE_CLIPS_FEATURE,
        RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
      ]);
      const enhancedSocket = mockState.requestInstances[0]!;
      expect(enhancedClient.supportsRuntimeScoreClips()).toBe(true);
      expect(enhancedClient.supportsRuntimeScoreClipsFeedback()).toBe(true);

      const feedbackPayload = Buffer.alloc(35 + 2 * 49);
      feedbackPayload.writeUInt8(0, 0);
      feedbackPayload.writeBigUInt64LE(owner.sessionId, 1);
      feedbackPayload.writeBigUInt64LE(owner.generation, 9);
      feedbackPayload.writeBigUInt64LE(4n, 17);
      feedbackPayload.writeBigUInt64LE(1024n, 25);
      feedbackPayload.writeUInt16LE(2, 33);
      // Row 0: queued
      feedbackPayload.writeBigUInt64LE(101n, 35);
      feedbackPayload.writeUInt8(1, 35 + 8);
      // Row 1: active with pending stop
      const row1 = 35 + 49;
      feedbackPayload.writeBigUInt64LE(102n, row1);
      feedbackPayload.writeUInt8(2, row1 + 8);
      feedbackPayload.writeBigUInt64LE(3n, row1 + 9);
      feedbackPayload.writeBigUInt64LE(512n, row1 + 17);
      feedbackPayload.writeBigUInt64LE(48000n, row1 + 25);
      feedbackPayload.writeBigUInt64LE(4n, row1 + 33);
      feedbackPayload.writeBigUInt64LE(48000n, row1 + 41);

      enhancedSocket.responses.push(
        encodeOkBinaryResponse(feedbackPayload),
        encodeOkBinaryResponse(feedbackPayload),
      );

      const currentReply = await enhancedClient.getRuntimeScoreClipsFeedback();
      const ownerReply = await enhancedClient.getRuntimeScoreClipsFeedback(owner);
      expect(currentReply).toEqual({
        ok: true,
        feedback: {
          readiness: 'ready',
          owner,
          appliedRevision: 4n,
          frame: 1024n,
          rows: [
            {
              instanceId: 101n,
              state: 'queued',
              audibleRevision: 0n,
              phaseFrames: 0n,
              cycleFrames: 0n,
              stopRevision: 0n,
              stopFrame: 0n,
            },
            {
              instanceId: 102n,
              state: 'active',
              audibleRevision: 3n,
              phaseFrames: 512n,
              cycleFrames: 48000n,
              stopRevision: 4n,
              stopFrame: 48000n,
            },
          ],
        },
      });
      expect(ownerReply).toEqual(currentReply);
      expect(enhancedSocket.sent.map((m) => [m.readUInt8(0), m.readUInt32LE(1)])).toEqual([
        [CMD_RUNTIME_SCORE_CLIPS_FEEDBACK, 0],
        [CMD_RUNTIME_SCORE_CLIPS_FEEDBACK, 16],
      ]);
      await enhancedClient.disconnect(false);
    });

    it('rejects malformed clips feedback replies and invalid owners without breaking subsequent queries', async () => {
      const client = await createRuntimeScoreClient([
        RUNTIME_SCORE_CLIPS_FEATURE,
        RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
        RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
      ]);
      const socket = mockState.requestInstances[0]!;

      // Invalid owner fails before sending
      const badOwner = await client.getRuntimeScoreClipsFeedback({ sessionId: 0n, generation: 1n });
      expect(badOwner).toEqual({ ok: false, message: 'Invalid Runtime Score identity' });
      expect(socket.sent).toHaveLength(0);

      // Server error reply
      socket.responses.push(encodeErrorResponse('Feedback query failed'));
      expect(await client.getRuntimeScoreClipsFeedback(owner)).toEqual({
        ok: false,
        message: 'Feedback query failed',
      });

      // Malformed feedback payload (active row with phaseFrames >= cycleFrames)
      const malformed = Buffer.alloc(35 + 49);
      malformed.writeUInt8(0, 0);
      malformed.writeBigUInt64LE(owner.sessionId, 1);
      malformed.writeBigUInt64LE(owner.generation, 9);
      malformed.writeBigUInt64LE(2n, 17);
      malformed.writeBigUInt64LE(512n, 25);
      malformed.writeUInt16LE(1, 33);
      malformed.writeBigUInt64LE(101n, 35);
      malformed.writeUInt8(2, 35 + 8);
      malformed.writeBigUInt64LE(2n, 35 + 9);
      malformed.writeBigUInt64LE(1000n, 35 + 17);
      malformed.writeBigUInt64LE(1000n, 35 + 25);

      const validEmpty = Buffer.alloc(35);
      validEmpty.writeUInt8(0, 0);
      validEmpty.writeBigUInt64LE(owner.sessionId, 1);
      validEmpty.writeBigUInt64LE(owner.generation, 9);
      validEmpty.writeBigUInt64LE(2n, 17);
      validEmpty.writeBigUInt64LE(576n, 25);
      validEmpty.writeUInt16LE(0, 33);

      socket.responses.push(encodeOkBinaryResponse(malformed), encodeOkBinaryResponse(validEmpty));

      const malformedReply = await client.getRuntimeScoreClipsFeedback(owner);
      expect(malformedReply.ok).toBe(false);
      if (!malformedReply.ok) {
        expect(malformedReply.message).toContain('Invalid active Runtime Score clip feedback row');
      }
      expect(socket.close).not.toHaveBeenCalled();

      // Subsequent query succeeds on the same socket
      expect(await client.getRuntimeScoreClipsFeedback(owner)).toEqual({
        ok: true,
        feedback: {
          readiness: 'ready',
          owner,
          appliedRevision: 2n,
          frame: 576n,
          rows: [],
        },
      });
      await client.disconnect(false);
    });

    it.each([
      { count: 64, wide: false, admitted: true },
      { count: 65, wide: false, admitted: false },
      { count: 32_767, wide: true, admitted: true },
    ])(
      'negotiates a $count-field note with wide fields $wide',
      async ({ count, wide, admitted }) => {
        const client = await createRuntimeScoreClient(
          wide ? [RUNTIME_SCORE_WIDE_PFIELDS_FEATURE] : [],
        );
        const socket = mockState.requestInstances[0]!;
        const candidate = makeCandidate({
          events: [{ key: 1n, startBeat: 0, endBeat: 1, pfields: Array<number>(count).fill(1) }],
        });
        if (admitted)
          socket.responses.push(encodeRuntimeScoreResultResponse(candidate.revision, 'admitted'));
        const reply = await client.publishRuntimeScore(candidate);
        expect(reply.ok).toBe(admitted);
        expect(socket.sent).toHaveLength(admitted ? 1 : 0);
        if (!admitted)
          expect(reply).toMatchObject({
            message: expect.stringContaining(RUNTIME_SCORE_WIDE_PFIELDS_FEATURE),
          });
      },
    );

    it.each([
      ['a short envelope', Buffer.alloc(3)],
      ['a length mismatch', Buffer.from([0, 1, 0, 0, 0])],
      ['an unknown status', Buffer.from([2, 0, 0, 0, 0])],
      ['a malformed result', encodeOkBinaryResponse(Buffer.alloc(1))],
      ['a mismatched identity', encodeRuntimeScoreResultResponse(99n, 'applied')],
    ] as const)(
      'recovers a delivered operation when its reply contains %s',
      async (_reason, badReply) => {
        const client = await createRuntimeScoreClient();
        const socket = mockState.requestInstances[0];
        socket.responses.push(
          badReply,
          encodeRuntimeScoreStatusResponse({
            owner,
            acceptedRevision: 2n,
            appliedRevision: 2n,
            appliedFrame: 64n,
          }),
        );
        await expect(client.publishRuntimeScore(makeCandidate())).resolves.toEqual({
          ok: true,
          result: { identity: 2n, code: 'applied', effectiveFrame: 64n },
        });
        socket.responses.push(
          badReply,
          encodeRuntimeScoreStatusResponse({
            owner,
            lastCommandId: 11n,
            result: { identity: 11n, code: 'applied', effectiveFrame: 128n },
          }),
        );
        await expect(client.controlRuntimeScore(makeControl())).resolves.toEqual({
          ok: true,
          result: { identity: 11n, code: 'applied', effectiveFrame: 128n },
        });
        expect(socket.sent.map((m) => m[0])).toEqual([
          CMD_RUNTIME_SCORE_PUBLISH,
          CMD_RUNTIME_SCORE_STATUS,
          CMD_RUNTIME_SCORE_CONTROL,
          CMD_RUNTIME_SCORE_STATUS,
        ]);
        expect(socket.sent[3].readBigUInt64LE(5)).toBe(owner.sessionId);
        expect(socket.sent[3].readBigUInt64LE(13)).toBe(owner.generation);
        expect(socket.sent[3].readBigUInt64LE(21)).toBe(11n);
      },
    );

    it('checks publication eligibility at the head of the request queue before the first socket send', async () => {
      const client = await createRuntimeScoreClient();
      const socket = mockState.requestInstances[0];
      socket.responses.push(
        encodeRuntimeScoreStatusResponse({ owner }),
        encodeRuntimeScoreResultResponse(2n, 'applied'),
      );
      const poll = client.getRuntimeScoreStatus(owner);
      let eligible = true;
      const edit = client.publishRuntimeScore(makeCandidate(), () => eligible);
      eligible = false;
      await poll;
      await expect(edit).resolves.toMatchObject({ ok: false });
      expect(socket.sent.map((m) => m[0])).toEqual([CMD_RUNTIME_SCORE_STATUS]);
    });

    it('distinguishes a read-only command lookup from abandonment of the same ID', async () => {
      const client = await createRuntimeScoreClient();
      const socket = mockState.requestInstances[0];
      for (const lastCommandId of [1n, 11n])
        socket.responses.push(
          encodeRuntimeScoreStatusResponse({
            owner,
            lastCommandId,
            result: { identity: 11n, code: 'not-seen' },
          }),
        );
      await expect(client.getRuntimeScoreStatus(owner, 11n)).resolves.toMatchObject({
        ok: true,
        status: { lastCommandId: 1n },
      });
      await expect(client.resolveRuntimeScoreCommand(owner, 11n)).resolves.toMatchObject({
        ok: true,
        status: { lastCommandId: 11n },
      });
      const [observe, abandon] = socket.sent;
      expect(observe.length).toBe(5 + 24);
      expect(abandon.subarray(5, 29)).toEqual(observe.subarray(5));
      expect(abandon.subarray(29)).toEqual(Buffer.from([1]));
    });

    it('reuses the original command only when the bad reply is confirmed unseen', async () => {
      const client = await createRuntimeScoreClient();
      const socket = mockState.requestInstances[0];
      socket.responses.push(
        encodeOkResponse(),
        encodeRuntimeScoreStatusResponse({
          owner,
          result: { identity: 11n, code: 'not-seen' },
        }),
        encodeRuntimeScoreResultResponse(11n, 'applied', 64n),
      );
      await expect(client.controlRuntimeScore(makeControl())).resolves.toMatchObject({
        ok: true,
        result: { code: 'applied' },
      });
      expect(socket.sent[2]).toEqual(socket.sent[0]);
      socket.sent.length = 0;
      socket.responses.push(
        encodeRuntimeScoreResultResponse(99n, 'applied'),
        encodeErrorResponse('lookup unavailable'),
      );
      await expect(client.controlRuntimeScore(makeControl())).resolves.toMatchObject({
        ok: false,
        ambiguous: true,
      });
      expect(socket.sent.map((m) => m[0])).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
      ]);
    });

    it('recovers an applied retry with a malformed reply without a third mutation', async () => {
      const client = await createRuntimeScoreClient();
      const socket = mockState.requestInstances[0];
      socket.responses.push(
        encodeOkResponse(),
        encodeRuntimeScoreStatusResponse({
          owner,
          result: { identity: 11n, code: 'not-seen' },
        }),
        encodeRuntimeScoreResultResponse(12n, 'applied'),
        encodeRuntimeScoreStatusResponse({
          owner,
          lastCommandId: 11n,
          result: { identity: 11n, code: 'applied', effectiveFrame: 128n },
        }),
      );
      await expect(client.controlRuntimeScore(makeControl())).resolves.toEqual({
        ok: true,
        result: { identity: 11n, code: 'applied', effectiveFrame: 128n },
      });
      expect(socket.sent.map((m) => m[0])).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
      ]);
      expect(socket.sent[2]).toEqual(socket.sent[0]);
    });

    it('recovers timeout-after-apply on publishRuntimeScore without sending a duplicate publication', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(new Error('Resource temporarily unavailable'));

      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 2n,
              appliedRevision: 2n,
              appliedFrame: 128n,
              frame: 192n,
              lastCommandId: 1n,
              result: { identity: 0n, code: 'none' },
            }),
          );
        }
      };

      const reply = await client.publishRuntimeScore(makeCandidate());

      expect(reply).toEqual({
        ok: true,
        result: { identity: 2n, code: 'applied', effectiveFrame: 128n },
      });
      expect(socket0.close).toHaveBeenCalledOnce();
      expect(mockState.requestInstances).toHaveLength(2);
      const socket1 = mockState.requestInstances[1];
      expect(socket1.connect).toHaveBeenCalledWith('tcp://localhost:5555');
      expect(socket0.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_PUBLISH]);
      expect(socket1.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_STATUS]);
      // Publication status query checks owner/revisions with commandId = 0n to avoid control ID collision.
      expect(socket1.sent[0].readBigUInt64LE(21)).toBe(0n);
    });

    it('recovers timeout-after-admit on publishRuntimeScore as admitted without retrying', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(new Error('ETIMEDOUT'));

      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 2n,
              appliedRevision: 1n,
              appliedFrame: 64n,
              frame: 128n,
            }),
          );
        }
      };

      const reply = await client.publishRuntimeScore(makeCandidate());

      expect(reply).toEqual({
        ok: true,
        result: { identity: 2n, code: 'admitted', effectiveFrame: 0n },
      });
      expect(mockState.requestInstances).toHaveLength(2);
      expect(mockState.requestInstances[1].sent.map((m) => m.readUInt8(0))).toEqual([
        CMD_RUNTIME_SCORE_STATUS,
      ]);
    });

    it('recovers timeout-after-apply and retained outcomes on controlRuntimeScore without duplicate commands', async () => {
      for (const retained of [
        { code: 'applied' as const, effectiveFrame: 192n },
        { code: 'admitted' as const, effectiveFrame: 0n },
        { code: 'rejected' as const, effectiveFrame: 0n },
        { code: 'dependency' as const, effectiveFrame: 0n },
        { code: 'capacity' as const, effectiveFrame: 0n },
        { code: 'unavailable' as const, effectiveFrame: 0n },
      ]) {
        mockState.requestInstances.length = 0;
        mockState.subscriberInstances.length = 0;
        mockState.onRequestCreated = undefined;

        const client = await createRuntimeScoreClient();
        const socket0 = mockState.requestInstances[0];
        socket0.responses.push(new Error('Resource temporarily unavailable'));

        mockState.onRequestCreated = (socket, index) => {
          if (index === 1) {
            socket.responses.push(
              encodeRuntimeScoreStatusResponse({
                owner,
                acceptedRevision: 1n,
                appliedRevision: 1n,
                appliedFrame: 64n,
                frame: 256n,
                lastCommandId: 11n,
                result: {
                  identity: 11n,
                  code: retained.code,
                  effectiveFrame: retained.effectiveFrame,
                },
              }),
            );
          }
        };

        const reply = await client.controlRuntimeScore(makeControl());

        expect(reply).toEqual({
          ok: true,
          result: {
            identity: 11n,
            code: retained.code,
            effectiveFrame: retained.effectiveFrame,
          },
        });
        expect(mockState.requestInstances).toHaveLength(2);
        const socket1 = mockState.requestInstances[1];
        expect(socket0.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_CONTROL]);
        expect(socket1.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_STATUS]);
        expect(socket1.sent[0].readBigUInt64LE(21)).toBe(11n);
      }
    });

    it('recovers across a lost status reply by resetting REQ socket and retrying status query', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(new Error('timeout on control'));

      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          // First status reply is lost on transport.
          socket.responses.push(new Error('lost status reply'));
        } else if (index === 2) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 1n,
              appliedRevision: 1n,
              appliedFrame: 64n,
              frame: 320n,
              lastCommandId: 11n,
              result: { identity: 11n, code: 'applied', effectiveFrame: 320n },
            }),
            encodeOkResponse(),
          );
        }
      };

      const reply = await client.controlRuntimeScore(makeControl());

      expect(reply).toEqual({
        ok: true,
        result: { identity: 11n, code: 'applied', effectiveFrame: 320n },
      });
      expect(mockState.requestInstances).toHaveLength(3);
      expect(socket0.close).toHaveBeenCalledOnce();
      expect(mockState.requestInstances[1].close).toHaveBeenCalledOnce();
      expect(mockState.requestInstances[1].sent.map((m) => m.readUInt8(0))).toEqual([
        CMD_RUNTIME_SCORE_STATUS,
      ]);
      expect(mockState.requestInstances[2].sent.map((m) => m.readUInt8(0))).toEqual([
        CMD_RUNTIME_SCORE_STATUS,
      ]);
      // Subsequent operations use the recovered socket cleanly.
      await client.disconnect();
      expect(mockState.requestInstances[2].sent.at(-1)?.readUInt8(0)).toBe(CMD_DESTROY_ENGINE);
    });

    it('returns ambiguous failure without retrying mutation when bounded status recovery fails', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(new Error('mutation timed out'));

      mockState.onRequestCreated = (socket) => {
        socket.responses.push(new Error('status timed out'));
      };

      const reply = await client.controlRuntimeScore(makeControl());

      expect(reply.ok).toBe(false);
      if (!reply.ok) {
        expect(reply.ambiguous).toBe(true);
        expect(reply.message).toContain('status recovery failed');
      }
      // 1 initial socket + 3 bounded status attempt sockets (3rd also reset on transport error = 4 total)
      const allSentCommands = mockState.requestInstances.flatMap((s) =>
        s.sent.map((m) => m.readUInt8(0)),
      );
      expect(allSentCommands).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
        CMD_RUNTIME_SCORE_STATUS,
        CMD_RUNTIME_SCORE_STATUS,
      ]);
    });

    it('returns ambiguous without retrying on generation-change stale-owner and expired outcomes', async () => {
      // Case 1: controlRuntimeScore generation changed (stale-owner)
      const client1 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner: { sessionId: owner.sessionId, generation: 4n },
              acceptedRevision: 1n,
              appliedRevision: 1n,
              result: { identity: 11n, code: 'stale-owner' },
            }),
          );
        }
      };

      const staleControl = await client1.controlRuntimeScore(makeControl());
      expect(staleControl.ok).toBe(false);
      if (!staleControl.ok) {
        expect(staleControl.ambiguous).toBe(true);
      }
      expect(mockState.requestInstances.flatMap((s) => s.sent.map((m) => m.readUInt8(0)))).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
      ]);

      // Case 2: publishRuntimeScore (initial expectedAppliedRevision=0n) generation changed
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client2 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner: { sessionId: 0n, generation: 4n },
              acceptedRevision: 0n,
              appliedRevision: 0n,
              result: { identity: 0n, code: 'stale-owner' },
            }),
          );
        }
      };

      const stalePublish = await client2.publishRuntimeScore(
        makeCandidate({ revision: 1n, expectedAppliedRevision: 0n }),
      );
      expect(stalePublish.ok).toBe(false);
      if (!stalePublish.ok) {
        expect(stalePublish.ambiguous).toBe(true);
      }
      expect(mockState.requestInstances.flatMap((s) => s.sent.map((m) => m.readUInt8(0)))).toEqual([
        CMD_RUNTIME_SCORE_PUBLISH,
        CMD_RUNTIME_SCORE_STATUS,
      ]);

      // Case 3: controlRuntimeScore expired outcome
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client3 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 1n,
              appliedRevision: 1n,
              lastCommandId: 60n,
              result: { identity: 11n, code: 'expired' },
            }),
          );
        }
      };

      const expiredControl = await client3.controlRuntimeScore(makeControl());
      expect(expiredControl.ok).toBe(false);
      if (!expiredControl.ok) {
        expect(expiredControl.ambiguous).toBe(true);
        expect(expiredControl.message).toContain('expired');
      }
      expect(mockState.requestInstances.flatMap((s) => s.sent.map((m) => m.readUInt8(0)))).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
      ]);

      // Case 4: retireRuntimeScore generation changed
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client4 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner: { sessionId: 0n, generation: 4n },
              acceptedRevision: 0n,
              appliedRevision: 0n,
              result: { identity: 0n, code: 'stale-owner' },
            }),
          );
        }
      };

      const staleRetire = await client4.retireRuntimeScore(owner);
      expect(staleRetire.ok).toBe(false);
      if (!staleRetire.ok) {
        expect(staleRetire.ambiguous).toBe(true);
      }
      expect(mockState.requestInstances.flatMap((s) => s.sent.map((m) => m.readUInt8(0)))).toEqual([
        CMD_RUNTIME_SCORE_RETIRE,
        CMD_RUNTIME_SCORE_STATUS,
      ]);
    });

    it('performs at most one bounded idempotent retry with exact identity on not-seen for control, publish, and retire', async () => {
      // Control not-seen -> single retry with identical wire payload
      const client1 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 1n,
              appliedRevision: 1n,
              lastCommandId: 10n,
              result: { identity: 11n, code: 'not-seen' },
            }),
            encodeRuntimeScoreResultResponse(11n, 'admitted'),
          );
        }
      };

      const controlReply = await client1.controlRuntimeScore(makeControl());
      expect(controlReply).toEqual({
        ok: true,
        result: { identity: 11n, code: 'admitted', effectiveFrame: 0n },
      });
      const firstControlPayload = mockState.requestInstances[0].sent[0];
      const retryControlPayload = mockState.requestInstances[1].sent[1];
      expect(retryControlPayload).toEqual(firstControlPayload);
      expect(mockState.requestInstances[1].sent.map((m) => m.readUInt8(0))).toEqual([
        CMD_RUNTIME_SCORE_STATUS,
        CMD_RUNTIME_SCORE_CONTROL,
      ]);

      // Control not-seen where single retry ALSO times out -> stops at 1 retry and reports ambiguous
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client2 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout 1'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 1n,
              appliedRevision: 1n,
              lastCommandId: 10n,
              result: { identity: 11n, code: 'not-seen' },
            }),
            new Error('timeout 2'),
          );
        } else if (index === 2) {
          socket.responses.push(encodeErrorResponse('lookup unavailable'));
        }
      };

      const boundedFail = await client2.controlRuntimeScore(makeControl());
      expect(boundedFail.ok).toBe(false);
      if (!boundedFail.ok) {
        expect(boundedFail.ambiguous).toBe(true);
      }
      expect(mockState.requestInstances.flatMap((s) => s.sent.map((m) => m.readUInt8(0)))).toEqual([
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
        CMD_RUNTIME_SCORE_CONTROL,
        CMD_RUNTIME_SCORE_STATUS,
      ]);

      // Initial publish not-seen (sessionId=0n, same generation, readiness=ready) -> single retry
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client3 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner: { sessionId: 0n, generation: owner.generation },
              acceptedRevision: 0n,
              appliedRevision: 0n,
              result: { identity: 0n, code: 'stale-owner' },
            }),
            encodeRuntimeScoreResultResponse(1n, 'admitted'),
          );
        }
      };

      const initPublish = await client3.publishRuntimeScore(
        makeCandidate({ revision: 1n, expectedAppliedRevision: 0n }),
      );
      expect(initPublish).toEqual({
        ok: true,
        result: { identity: 1n, code: 'admitted', effectiveFrame: 0n },
      });
      expect(mockState.requestInstances[1].sent[1]).toEqual(mockState.requestInstances[0].sent[0]);

      // Subsequent publish not-seen (acceptedRevision < revision && appliedRevision === expectedAppliedRevision)
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client4 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 1n,
              appliedRevision: 1n,
              appliedFrame: 64n,
            }),
            encodeRuntimeScoreResultResponse(2n, 'admitted'),
          );
        }
      };

      // After the first socket send, settlement uses the original identity even if superseded.
      const canSend = () => mockState.requestInstances[0].sent.length === 0;
      const editPublish = await client4.publishRuntimeScore(makeCandidate(), canSend);
      expect(editPublish).toEqual({
        ok: true,
        result: { identity: 2n, code: 'admitted', effectiveFrame: 0n },
      });
      expect(mockState.requestInstances[1].sent[1]).toEqual(mockState.requestInstances[0].sent[0]);

      // Retire not-seen (owner still active) -> single retry
      mockState.requestInstances.length = 0;
      mockState.subscriberInstances.length = 0;
      mockState.onRequestCreated = undefined;
      const client5 = await createRuntimeScoreClient();
      mockState.requestInstances[0].responses.push(new Error('timeout'));
      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({ owner, acceptedRevision: 1n, appliedRevision: 1n }),
            encodeRuntimeScoreResultResponse(0n, 'applied', 256n),
          );
        }
      };

      const retireReply = await client5.retireRuntimeScore(owner);
      expect(retireReply).toEqual({
        ok: true,
        result: { identity: 0n, code: 'applied', effectiveFrame: 256n },
      });
      expect(mockState.requestInstances[1].sent[1]).toEqual(mockState.requestInstances[0].sent[0]);
    });

    it('preserves server error envelopes and capability guards without marking ambiguous or resetting socket', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(encodeErrorResponse('Invalid Runtime Score control'));

      const serverError = await client.controlRuntimeScore(makeControl());
      expect(serverError).toEqual({ ok: false, message: 'Invalid Runtime Score control' });
      expect('ambiguous' in serverError).toBe(false);
      expect(socket0.close).not.toHaveBeenCalled();
      expect(mockState.requestInstances).toHaveLength(1);
      expect(socket0.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_CONTROL]);

      // Replaying the same command ID returns the server's retained result idempotently.
      socket0.responses.push(encodeRuntimeScoreResultResponse(11n, 'applied', 128n));
      const replayed = await client.controlRuntimeScore(makeControl());
      expect(replayed).toEqual({
        ok: true,
        result: { identity: 11n, code: 'applied', effectiveFrame: 128n },
      });
    });

    it('treats appliedRevision > mutation.identity on publish timeout recovery as ambiguous', async () => {
      const client = await createRuntimeScoreClient();
      const socket0 = mockState.requestInstances[0];
      socket0.responses.push(new Error('ETIMEDOUT'));

      mockState.onRequestCreated = (socket, index) => {
        if (index === 1) {
          socket.responses.push(
            encodeRuntimeScoreStatusResponse({
              owner,
              acceptedRevision: 3n,
              appliedRevision: 3n,
              appliedFrame: 256n,
              frame: 320n,
            }),
          );
        }
      };

      const reply = await client.publishRuntimeScore(makeCandidate({ revision: 2n }));

      expect(reply.ok).toBe(false);
      if (!reply.ok) {
        expect(reply.ambiguous).toBe(true);
        expect(reply.message).toContain('could not be established');
      }
      expect(mockState.requestInstances).toHaveLength(2);
      expect(socket0.sent.map((m) => m.readUInt8(0))).toEqual([CMD_RUNTIME_SCORE_PUBLISH]);
      expect(mockState.requestInstances[1].sent.map((m) => m.readUInt8(0))).toEqual([
        CMD_RUNTIME_SCORE_STATUS,
      ]);
    });

    it('guards all Runtime Score methods when capability handshake is incomplete or runtime-score-v6 is absent', async () => {
      const unverifiedClient = new EngineClient({ endpoint: 'tcp://localhost:5555' });
      await unverifiedClient.connect();
      const unverifiedSocket = mockState.requestInstances[0];

      expect(unverifiedClient.supportsRuntimeScore()).toBe(false);
      expect(await unverifiedClient.getRuntimeScoreStatus()).toEqual({
        ok: false,
        message: 'Runtime Score commands require a completed capability handshake',
      });
      expect(await unverifiedClient.publishRuntimeScore(makeCandidate())).toEqual({
        ok: false,
        message: 'Runtime Score commands require a completed capability handshake',
      });
      expect(await unverifiedClient.controlRuntimeScore(makeControl())).toEqual({
        ok: false,
        message: 'Runtime Score commands require a completed capability handshake',
      });
      expect(await unverifiedClient.resolveRuntimeScoreCommand(owner, 1n)).toMatchObject({
        ok: false,
      });
      expect(await unverifiedClient.retireRuntimeScore(owner)).toEqual({
        ok: false,
        message: 'Runtime Score commands require a completed capability handshake',
      });
      expect(unverifiedSocket.sent).toHaveLength(0);

      const legacyClient = new EngineClient({ endpoint: 'tcp://localhost:5555' });
      await legacyClient.connect();
      const legacySocket = mockState.requestInstances[1];
      legacySocket.responses.push(
        encodeOkResponse(
          capabilities(BLUE_ENGINE_PROTOCOL_VERSION, [
            AUTOMATION_DECIMAL_FEATURE,
            'runtime-score-v4',
          ]),
        ),
        encodeOkResponse(),
      );
      expect((await legacyClient.createEngine()).ok).toBe(true);
      legacySocket.sent.length = 0;

      const missingMessage = `Blue Engine is missing required capability: ${RUNTIME_SCORE_FEATURE}`;
      expect(legacyClient.supportsRuntimeScore()).toBe(false);
      expect(await legacyClient.getRuntimeScoreStatus(owner, 1n)).toEqual({
        ok: false,
        message: missingMessage,
      });
      expect(await legacyClient.publishRuntimeScore(makeCandidate())).toEqual({
        ok: false,
        message: missingMessage,
      });
      expect(await legacyClient.controlRuntimeScore(makeControl())).toEqual({
        ok: false,
        message: missingMessage,
      });
      expect(await legacyClient.resolveRuntimeScoreCommand(owner, 1n)).toEqual({
        ok: false,
        message: missingMessage,
      });
      expect(await legacyClient.retireRuntimeScore(owner)).toEqual({
        ok: false,
        message: missingMessage,
      });
      expect(legacySocket.sent).toHaveLength(0);
    });
  });
});
