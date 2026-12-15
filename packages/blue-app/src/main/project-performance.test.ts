import { describe, expect, it, vi } from 'vite-plus/test';
import type { ProjectInputBatch, ProjectPerformanceReceipt } from '@blue/engine-client';
import { evaluateOrdinaryProject, ProjectPerformance } from './project-performance';
import type { EngineClient } from '@blue/engine-client';
import { codeEvaluationTarget } from '../shared/clip-playback';
import {
  acceptsPerformanceSender,
  matchesInputFence,
  matchesInputSession,
} from './ipc/project-performance';

const note = {
  liveObjectId: 'cell',
  instrument: 1.125,
  startSeconds: 0.25,
  durationSeconds: 0.5,
  pfields: [220, 'à'],
};
function setup() {
  let active = true;
  const receipts: ProjectPerformanceReceipt[] = [];
  const fault = vi.fn();
  const release = vi.fn();
  const cancel = vi.fn<EngineClient['projectInputRelease']>(async (request) => ({
    ok: true,
    receipt: { identity: request.identity, disposition: 'released', diagnostic: '' },
  }));
  const send = vi.fn(async (batch: ProjectInputBatch) => ({
    ok: true as const,
    receipt: { identity: batch.identity, disposition: 'admitted' as const, diagnostic: '' },
  }));
  const host = new ProjectPerformance({
    transport: {
      owner: { sessionId: 10n, generation: 7n },
      isCurrent: () => active,
      client: {
        projectInputBatch: send,
        readProjectInputReceipts: async () => ({ ok: true, receipts: receipts.splice(0) }),
        projectInputRelease: cancel,
        projectInputPanic: vi.fn(),
      },
    },
    generation: 3,
    targets: () => [{ kind: 'orchestra', assignmentId: '1', runtimeInstrumentId: 1 }],
    snapshot: () => (active ? { sampleRate: 48000, appliedRevision: 8n } : null),
    retain: () => release,
    fault,
    diagnostic: vi.fn(),
  });
  return {
    host,
    fault,
    send,
    receipts,
    release,
    cancel,
    disconnect: () => {
      active = false;
    },
  };
}
describe('project performance', () => {
  it('rejects foreign windows, subframes and stale admissions', () => {
    const frame = {};
    const sender = { mainFrame: frame, isDestroyed: () => false };
    expect(acceptsPerformanceSender({ sender, senderFrame: frame }, () => false)).toBe(false);
    expect(acceptsPerformanceSender({ sender, senderFrame: {} }, () => true)).toBe(false);
    expect(acceptsPerformanceSender({ sender, senderFrame: frame }, () => true)).toBe(true);
    expect(matchesInputFence({ sessionId: 3, documentRevision: 2 }, 3, 3)).toBe(false);
    expect(matchesInputFence({ sessionId: 2, documentRevision: 3 }, 3, 3)).toBe(false);
    expect(matchesInputFence({ sessionId: 3, documentRevision: 3 }, 3, 3)).toBe(true);
  });
  it('preflights the entire set and publishes ordered rows once to the captured host', async () => {
    const { host, send } = setup();
    expect((await host.submit([note, { ...note, instrument: 9 }], 1n)).ok).toBe(false);
    expect(send).not.toHaveBeenCalled();
    expect((await host.submit([note, { ...note, startSeconds: 0 }], 1n)).ok).toBe(true);
    expect(send.mock.calls[0]![0]).toMatchObject({
      identity: { session: 10n, generation: 7n },
      revision: 8n,
      rows: [
        { instrument: 1.125, target: 1, onsetFrames: 12000n, pfields: note.pfields },
        { onsetFrames: 0n },
      ],
    });
  });
  it('requires the session observed by the sender for panic and notes', () => {
    expect(matchesInputSession(undefined, 4)).toBe(false);
    expect(matchesInputSession(3, 4)).toBe(false);
    expect(matchesInputSession(4, 4)).toBe(true);
  });
  it('faults a rejected receipt stream even without a voice token', async () => {
    const { host, receipts, fault } = setup();
    await host.submit([note], 2n);
    receipts.push({
      identity: { session: 10n, generation: 7n, request: 2n },
      disposition: 'rejected',
      diagnostic: 'Host retired',
    });
    await host.poll();
    expect(fault).toHaveBeenCalledWith('Host retired');
  });
  it('waits for the exact terminal receipt and forgets duplicate or late ends', async () => {
    const { host, send, receipts, release } = setup();
    await host.submit([note], 2n);
    const { identity, rows } = send.mock.calls[0]![0];
    const finished = {
      identity,
      token: rows[0]!.token,
      diagnostic: '',
      disposition: 'finished' as const,
    };
    receipts.push(
      { ...finished, disposition: 'released' },
      { ...finished, identity: { ...identity, request: 777n } },
    );
    await host.poll();
    expect(release).not.toHaveBeenCalled();
    receipts.push(finished, finished);
    await host.poll();
    host.dispose();
    expect(release).toHaveBeenCalledOnce();
  });
  it('retries only a retired Piano Roll batch after release was rejected', async () => {
    const { host, send, receipts, cancel, release, fault } = setup();
    const retired = host.allocateOwner();
    const other = host.allocateOwner();
    await host.submit([{ ...note, durationSeconds: -1 }], retired);
    await host.submit([{ ...note, durationSeconds: -1 }], other);
    cancel.mockImplementationOnce(async (request) => ({
      ok: true,
      receipt: { identity: request.identity, disposition: 'rejected', diagnostic: 'Busy.' },
    }));
    expect(await host.releaseRetiredBatch(retired)).toEqual({ ok: false, message: 'Busy.' });
    await host.poll();
    await host.poll();
    expect(cancel.mock.calls.map(([request]) => [request.owner, request.token])).toEqual([
      [retired, undefined],
      [retired, undefined],
    ]);
    const ended = send.mock.calls[0]![0];
    receipts.push({
      identity: ended.identity,
      token: ended.rows[0]!.token,
      disposition: 'finished',
      diagnostic: '',
    });
    await host.poll();
    expect(release).toHaveBeenCalledOnce();
    expect(host.active).toBe(true);
    expect(fault).not.toHaveBeenCalled();
  });
  it('invalidates pending results on teardown and never retries on a replacement', async () => {
    const { host, send, release, disconnect } = setup();
    const pending = host.submit([note], 2n);
    disconnect();
    host.dispose();
    expect((await pending).ok).toBe(false);
    expect((await host.submit([note], 2n)).ok).toBe(false);
    expect(send).toHaveBeenCalledOnce();
    expect(release).toHaveBeenCalledOnce();
  });
});

describe('ordinary Project Audio evaluation', () => {
  it.each([
    {
      editorKind: 'orc',
      sourcePanelId: 'BlueLiveLiveCodeTab',
      language: 'orchestra',
      success: 'evaluated',
    },
    {
      editorKind: 'sco',
      sourcePanelId: 'GlobalScoreTopComponent',
      language: 'score',
      success: 'submitted',
    },
  ] as const)(
    'reports a single $success, failed, rejected or unknown outcome for $language',
    async ({ editorKind, sourcePanelId, language, success }) => {
      expect(codeEvaluationTarget(true, null)).toBe('realtime');
      const outcomes: Awaited<ReturnType<EngineClient['evaluateRealtime']>>[] = [
        { kind: 'accepted', message: '' },
        { kind: 'failed', message: 'Csound rejected the text.' },
        { kind: 'uncertain', message: 'Lost reply' },
        { kind: 'rejected', message: 'Audio changed before submission.' },
      ];
      const evaluateRealtime = vi.fn<EngineClient['evaluateRealtime']>(async () =>
        outcomes.shift()!,
      );
      const current = () => true;
      const text = '  ; Café\r\n ';
      const request = {
        editorKind,
        sourcePanelId,
        text,
        requestId: 1,
        fence: null,
        ordinary: true,
      };
      for (const outcome of [
        { ok: true, routedTo: 'realtime', disposition: success },
        {
          ok: false,
          routedTo: 'realtime',
          disposition: 'runtime-failure',
          message: 'Csound rejected the text.',
        },
        {
          ok: false,
          routedTo: 'realtime',
          disposition: 'unknown',
          message: expect.stringContaining('may have received'),
        },
        {
          ok: false,
          routedTo: 'none',
          disposition: 'rejected',
          message: 'Audio changed before submission.',
        },
      ]) {
        await expect(
          evaluateOrdinaryProject({ evaluateRealtime }, request, current),
        ).resolves.toMatchObject(outcome);
      }
      expect(evaluateRealtime.mock.calls).toEqual(Array(4).fill([language, text, current]));
    },
  );
});
