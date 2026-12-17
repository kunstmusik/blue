import { it, expect, vi } from 'vite-plus/test';
import { SharedTransactionTransportError } from '@blue/engine-client';
import type {
  SharedStage,
  SharedTransactionSnapshot,
  SharedReceipt,
  SharedDecision,
} from '@blue/engine-client';
import { SharedAudition } from './shared-audition';

const target = { timelineIds: ['note'] };
const owner = { sessionId: 5n, generation: 2n };
function fixture() {
  const updates = vi.fn();
  const session = new SharedAudition(updates);
  const status: SharedTransactionSnapshot = {
    outcome: 'applied',
    mode: 'project',
    run: 3n,
    positionBeat: 0,
    frame: 0n,
    projectRevision: 4n,
    pendingCandidate: 0n,
    voiceCount: 0,
    pendingCount: 0,
    receipts: [],
  };
  const send = vi.fn(
    async (
      command: SharedStage | SharedDecision,
      canSend?: () => boolean,
    ): Promise<SharedReceipt> => {
      if (canSend && !canSend()) throw new Error('superseded before delivery');
      return {
        ...command,
        outcome: !('action' in command)
          ? 'staged'
          : command.action === 'cancel'
            ? 'cancelled'
            : 'applied',
        reason: 'none',
        run: 'action' in command && command.action === 'return-project' ? 5n : 4n,
        frame: 0n,
        sequence: 0n,
      };
    },
  );
  const host = {
    readSharedTransaction: vi.fn(async (_owner: typeof owner, after = 0n) => ({
      ...status,
      receipts: status.receipts.filter(({ sequence }) => sequence > after),
    })),
    sendSharedTransaction: send,
  };
  const start = (id: number) => session.begin(42, { callerId: 'window', attemptId: id, target });
  const publish = (request: ReturnType<typeof start>, release = vi.fn()) =>
    session.publish(
      request,
      host,
      owner,
      () => ({ score: {} as SharedStage['score'], startBeat: 0, endBeat: 1 }),
      release,
    );
  return { start, session, publish, send, host, status };
}
it('ignores superseded preparation and preserves the previous preview on rejection', async () => {
  const { start, session, publish, send } = fixture();
  const stale = start(1);
  const first = start(2);
  const release = vi.fn();
  await expect(publish(stale, release)).rejects.toThrow();
  expect(release).toHaveBeenCalledOnce();
  expect(send).not.toHaveBeenCalled();
  await publish(first);
  expect(session.sounding?.attemptId).toBe(2);
  const next = start(3);
  send.mockResolvedValueOnce({
    outcome: 'rejected',
    reason: 'capacity',
    candidate: 2n,
    run: 4n,
    command: 3n,
    frame: 0n,
    projectRevision: 4n,
    sequence: 0n,
  });
  await expect(publish(next)).rejects.toThrow(/capacity/);
  expect(session.sounding?.attemptId).toBe(2);
  expect(session.cancel(77, 'window', { targetAttemptId: 3 })).toBe(false);
});
it('keeps admitted leases until retirement, releases only once and survives replacement', async () => {
  const { start, publish, session, host, status } = fixture();
  const release = vi.fn();
  await publish(start(1), release);
  await publish(start(2));
  expect(release).not.toHaveBeenCalled();
  status.mode = 'preview';
  status.run = 4n;
  status.receipts = [
    {
      sequence: 1n,
      command: 2n,
      frame: 1n,
      run: 4n,
      candidate: 1n,
      outcome: 'retired',
      reason: 'none',
      projectRevision: 4n,
    },
  ];
  await session.poll(host, owner);
  await session.poll(host, owner);
  expect(release).toHaveBeenCalledOnce();
  expect(session.sounding?.attemptId).toBe(2);
  session.closed(host);
  expect(session.sounding).toBeUndefined();
  expect(release).toHaveBeenCalledOnce();
});
it('cancels just the originating window request', () => {
  const { session, start } = fixture();
  const request = start(1);
  expect(session.cancel(43, 'window', { targetAttemptId: 1 })).toBe(false);
  expect(session.cancel(42, 'window', { requestId: request.requestId })).toBe(true);
  expect(request.controller.signal.aborted).toBe(true);
  expect(session.pending).toBeUndefined();
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<T>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

it('ignores a delayed project snapshot after adoption and returns to the project', async () => {
  const { start, publish, session, host, status } = fixture();
  const prior = { ...status };
  await publish(start(1));
  host.readSharedTransaction.mockResolvedValueOnce(prior);
  await session.poll(host, owner);
  expect(session.owns(host)).toBe(true);
  expect(session.sounding?.attemptId).toBe(1);
  Object.assign(status, { mode: 'preview', run: 4n });
  expect(await session.leave(host, owner, 3)).toBe(true);
  expect(session.owns(host)).toBe(false);
});

it('releases pre-delivery failures immediately and retains a stage with a lost reply', async () => {
  const { start, publish, session, send, host, status } = fixture();
  const undispatched = vi.fn();
  send.mockRejectedValueOnce(new RangeError('Invalid staged shared playback'));
  await expect(publish(start(1), undispatched)).rejects.toThrow(/Invalid staged/);
  expect(undispatched).toHaveBeenCalledOnce();
  expect(send).toHaveBeenCalledTimes(1);

  const uncertain = vi.fn();
  send.mockImplementationOnce(async (_command, canSend) => {
    expect(canSend?.()).toBe(true);
    status.pendingCandidate = 2n;
    throw new Error('lost stage reply');
  });
  send.mockImplementationOnce(async (command) => ({
    ...command,
    outcome: 'stale',
    reason: 'dependency',
    run: 3n,
    sequence: 0n,
    frame: 0n,
  }));
  await expect(publish(start(2), uncertain)).rejects.toThrow(/lost stage/);
  await session.poll(host, owner);
  expect(uncertain).not.toHaveBeenCalled();
  status.pendingCandidate = 0n;
  await session.poll(host, owner);
  session.closed(host);
  expect(uncertain).toHaveBeenCalledOnce();
});

it('recovers a lost adoption reply even after polling retires the finished candidate', async () => {
  const { start, publish, session, send, host, status } = fixture();
  const sent = deferred<SharedDecision>();
  const reply = deferred<SharedReceipt>();
  const staged = send.getMockImplementation()!;
  send.mockImplementationOnce(staged);
  send.mockImplementationOnce(async (command, canSend) => {
    expect(canSend?.()).toBe(true);
    sent.resolve(command as SharedDecision);
    return reply.promise;
  });
  const release = vi.fn();
  const result = publish(start(1), release);
  const command = await sent.promise;
  const applied = {
    ...command,
    outcome: 'applied',
    reason: 'none',
    run: 4n,
    sequence: 1n,
    frame: 10n,
  } as const;
  Object.assign(status, {
    mode: 'parked',
    run: 4n,
    frame: 20n,
    receipts: [
      applied,
      { ...applied, outcome: 'ended', sequence: 2n, frame: 20n },
      { ...applied, outcome: 'retired', sequence: 3n, frame: 20n },
    ],
  });
  await session.poll(host, owner);
  expect(release).toHaveBeenCalledOnce();
  reply.reject(new Error('lost adoption reply'));
  await result;
  expect(session.sounding).toBeUndefined();
  expect(session.owns(host)).toBe(true);
  expect(await session.leave(host, owner, 3)).toBe(true);
});

it('leaves a newer request pending when a transport intent loses during preparation', async () => {
  const { start, publish, session, send, host } = fixture();
  await publish(start(1));
  const intent = session.invalidate();
  const newer = start(2);
  expect(await session.leave(host, owner, 3, intent)).toBe(false);
  expect(session.pending?.requestId).toBe(newer.requestId);
  expect(send).toHaveBeenCalledTimes(2);
});

it('settles a cancelled adoption before a competing transport command proceeds', async () => {
  const { start, publish, session, send } = fixture();
  const sending = deferred<SharedDecision>();
  const adoption = deferred<SharedReceipt>();
  const cancelled = deferred<void>();
  const sendNormally = send.getMockImplementation()!;
  send.mockImplementation(async (command, canSend) => {
    if ('action' in command && command.action === 'adopt') {
      expect(canSend?.()).toBe(true);
      sending.resolve(command);
      return adoption.promise;
    }
    const reply = await sendNormally(command, canSend);
    if ('action' in command && command.action === 'cancel') cancelled.resolve();
    return reply;
  });
  const release = vi.fn();
  const result = expect(publish(start(1), release)).rejects.toThrow(/cancelled/);
  const command = await sending.promise;
  session.invalidate();
  const settled = vi.fn();
  const transport = session.settle().then(settled);
  await cancelled.promise;
  expect(settled).not.toHaveBeenCalled();
  adoption.resolve({
    ...command,
    outcome: 'cancelled',
    reason: 'none',
    run: 3n,
    sequence: 2n,
    frame: 0n,
  });
  await result;
  await transport;
  expect(settled).toHaveBeenCalledOnce();
  expect(release).toHaveBeenCalledOnce();
  expect(session.sounding).toBeUndefined();
});

it('reports a definite adoption rejection without polling for a missing receipt', async () => {
  const { start, publish, send, host } = fixture();
  send.mockImplementationOnce(send.getMockImplementation()!);
  send.mockImplementationOnce(async (_command, canSend) => {
    expect(canSend?.()).toBe(true);
    throw new SharedTransactionTransportError('Native protocol rejected the command.', false);
  });
  await expect(publish(start(1))).rejects.toThrow('Native protocol rejected the command.');
  expect(host.readSharedTransaction).toHaveBeenCalledOnce();
});

it('waits to read the replacement run until an older adoption settles', async () => {
  const { start, publish, send, host, status } = fixture();
  const sent = deferred<SharedDecision>();
  const adopted = deferred<SharedReceipt>();
  send.mockImplementationOnce(send.getMockImplementation()!);
  send.mockImplementationOnce(async (command, canSend) => {
    expect(canSend?.()).toBe(true);
    sent.resolve(command as SharedDecision);
    return adopted.promise;
  });
  const first = publish(start(1));
  const command = await sent.promise;
  const second = publish(start(2));
  await Promise.resolve();
  expect(host.readSharedTransaction).toHaveBeenCalledOnce();
  status.run = 4n;
  adopted.resolve({
    ...command,
    outcome: 'applied',
    reason: 'none',
    run: 4n,
    sequence: 1n,
    frame: 0n,
  });
  await first;
  await second;
  expect(host.readSharedTransaction).toHaveBeenCalledTimes(2);
  const replacementStage = send.mock.calls.find(
    ([row]) => !('action' in row) && row.candidate === 2n,
  );
  expect(replacementStage?.[0].expectedRun).toBe(4n);
});

it('orders native IDs by staging when Live overtakes a preparing audition', async () => {
  const { start, session, host, send, status } = fixture();
  const reading = deferred<void>();
  const resume = deferred<void>();
  const delayedHost = {
    ...host,
    dependencies: async () => {
      reading.resolve();
      await resume.promise;
      return { orchestraRevision: 0n, mixerRevision: 0n };
    },
  };
  const request = start(1);
  const release = vi.fn();
  const pending = session.publish(
    request,
    delayedHost,
    owner,
    (id) => ({ score: { revision: id } as SharedStage['score'], startBeat: 0, endBeat: 1 }),
    release,
  );
  await reading.promise;
  await session.publishLive(
    host,
    owner,
    {
      identity: { session: 5n, generation: 2n, request: 1n },
      owner: 1n,
      epoch: 1n,
      revision: 4n,
      rows: [],
    },
    { definitions: [], occurrences: [], bindings: [] },
    () => true,
  );
  resume.resolve();
  await pending;
  expect(send.mock.calls.map(([row]) => [row.command, row.candidate])).toEqual([
    [1n, 1n],
    [2n, 1n],
    [3n, 2n],
    [4n, 2n],
  ]);
  expect(send.mock.calls[2]?.[0]).toMatchObject({ score: { revision: 2n } });
  expect(session.sounding?.requestId).toBe(request.requestId);
  status.mode = 'preview';
  status.run = 4n;
  status.receipts = [
    {
      sequence: 1n,
      command: 4n,
      frame: 0n,
      run: 4n,
      candidate: 2n,
      outcome: 'retired',
      reason: 'none',
      projectRevision: 4n,
    },
  ];
  await session.poll(delayedHost, owner);
  expect(release).toHaveBeenCalledOnce();
  expect(session.sounding).toBeUndefined();
});

it('does not fault Live when cancellation loses the staged cleanup reply', async () => {
  const { session, send, host } = fixture();
  let current = true;
  const reply = send.getMockImplementation()!;
  send.mockImplementationOnce(async (command, canSend) => {
    const staged = await reply(command, canSend);
    current = false;
    return staged;
  });
  send.mockRejectedValueOnce(new Error('Cancel reply lost.'));
  expect(
    await session.publishLive(
      host,
      owner,
      {
        identity: { session: 5n, generation: 2n, request: 1n },
        owner: 1n,
        epoch: 1n,
        revision: 4n,
        rows: [],
      },
      { definitions: [], occurrences: [], bindings: [] },
      () => current,
    ),
  ).toEqual({ ok: false, message: 'Live request cancelled.' });
  expect(send).toHaveBeenCalledTimes(2);
});
