import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BlueData, GenericInstrument } from '@blue/data';
import type { OrchestraRevisionRequest, OrchestraRevisionReceipt } from '@blue/engine-client';
import { describe, it, expect } from 'vite-plus/test';
import { getLiveOrchestraAssignmentKey } from '../shared/project-editor/identity';
import { ProjectHistory } from './project-history';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { MockHistoryContext, createDeferred } from './project-history-test-support';
import { LiveOrchestraReconciliation } from './live-orchestra-reconciliation';

const body = (n: number) => 'aSig oscili 0.1, ' + n + '\nblueMixerOut aSig, aSig';
function setup(retainedEntryLimit = 200) {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setText(body(110));
  data.getArrangement().addInstrument(instrument, '1');
  const session = new ProjectSession();
  session.replace(data, join(tmpdir(), 'live-orchestra.blue'));
  const key = getLiveOrchestraAssignmentKey(data.getArrangement().getArrangement()[0]!);
  const context = new MockHistoryContext('test');
  const owner = { sessionId: 1n, generation: 2n };
  const sent: OrchestraRevisionRequest[] = [];
  let appliedRevision = 0n;
  const controls = {
    delay: undefined as Promise<void> | undefined,
    claimed: undefined as Promise<void> | undefined,
    fail: false,
    lost: false,
  };
  const runtime = new LiveOrchestraReconciliation({
    documentId: session.read().documentId!,
    generation: 1n,
    read: () => session.read().data!,
    plan: {
      fixedProgram: '',
      pinnedInstrumentAddresses: [],
      alwaysOnAddresses: [],
      fixedOpcodeNames: [],
      inactivePublicIds: [],
      definitions: [
        {
          publicId: 1,
          sourceKind: 'generic',
          owner: { kind: 'arrangement', key },
          route: null,
          body: body(110),
          compiledBody: body(110).replace('blueMixerOut', 'outc'),
          startupAddress: 1,
          firstPrivateAddress: 2,
          lastPrivateAddress: 10,
        },
      ],
    },
    transport: {
      owner,
      send: async (r) => {
        sent.push(r);
        let outcome: OrchestraRevisionReceipt['outcome'] = 'unchanged';
        if (r.kind === 'prepare') {
          await controls.delay;
          outcome = controls.fail ? 'compile-failure' : 'ready';
        }
        if (r.kind === 'publish') {
          appliedRevision = r.desiredRevision;
          await controls.claimed;
          if (controls.lost) throw Error('lost');
          outcome = 'applied';
        }
        if (r.kind === 'inspect')
          outcome = appliedRevision === r.desiredRevision ? 'applied' : 'pending';
        if (r.kind === 'cancel') outcome = 'cancelled';
        return {
          ...owner,
          requestId: r.kind === 'status' ? 0n : r.requestId,
          appliedRevision,
          frame: 0n,
          scoreRevision: 1n,
          mixerRevision: 0n,
          order: 1,
          active: 1,
          draining: 0,
          available: 8,
          programs: 1,
          sourceBytes: 42,
          outcome,
          detail: '',
        };
      },
    },
    notify: () => {},
  });
  const history = new ProjectHistory({
    session,
    retainedEntryLimit,
    publishUpdated: () => {},
    reconciliation: new ProjectRuntimeReconciliation({
      onLiveOrchestraCommit: (c) => runtime.reconcile(c),
    }),
  });
  const request = () => {
    const { documentId, revision } = session.read();
    return [documentId!, revision] as const;
  };
  const commit = async (text: string, phase?: 'begin' | 'update' | 'cancel') => {
    const result = await history.commit(
      context.nextCommitRequest(
        ...request(),
        'Edit Instrument',
        [{ orchestra: { type: 'updateInstrument', assignmentId: '1', patch: { text } } }],
        phase ? { phase, gestureId: 'typing', fieldId: 'body' } : {},
      ),
    );
    if (phase !== 'cancel') expect(result.status).toBe('committed');
  };
  const meta = () =>
    history.commit(
      context.nextCommitRequest(...request(), 'Rename', [
        { orchestra: { type: 'updateInstrument', assignmentId: '1', patch: { name: 'Lead' } } },
      ]),
    );
  const undo = async () => {
    await history.undo(context.nextUndoRequest(...request()));
    await runtime.settled();
  };
  const redo = async () => {
    await history.redo(context.nextRedoRequest(...request()));
    await runtime.settled();
  };
  const status = () => runtime.snapshot().owners[0]!;
  const apply = () => {
    history.closeGroup();
    return runtime.apply({
      documentId: request()[0],
      generation: '1',
      owner: { kind: 'arrangement', key },
      expectedVersion: status().authored.version,
      correlation: 'apply',
    });
  };
  const prepared = () => sent.filter((r) => r.kind === 'prepare').map((r) => r.source);
  return {
    commit,
    meta,
    undo,
    redo,
    apply,
    runtime,
    status,
    history,
    controls,
    prepared,
    session,
    sent,
  };
}
describe('audible Orchestra history', () => {
  it('restores audio when Undo crosses an already claimed block', async () => {
    const t = setup();
    const late = createDeferred<void>();
    t.controls.claimed = late.promise;
    await t.commit(body(330));
    t.apply();
    await new Promise((resolve) => setImmediate(resolve));
    expect(t.sent.at(-1)?.kind).toBe('publish');
    const pending = t.undo();
    await new Promise((resolve) => setImmediate(resolve));
    late.resolve();
    await pending;
    expect(t.status().accepted?.version).toBe('1');
    expect(t.prepared()).toHaveLength(2);
    await t.redo();
    expect(t.status().state).toBe('current');
    expect(t.prepared()).toHaveLength(3);
  });
  it('attaches sound to the last source edit across other edits, grouping and save', async () => {
    const t = setup();
    await t.commit(body(220));
    await t.commit(body(300), 'begin');
    await t.commit(body(330), 'update');
    t.history.closeGroup();
    await t.meta();
    t.history.checkpointSave();
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.history.isDirty()).toBe(false);
    const accepted = t.status().accepted;
    expect(accepted).toEqual(t.status().authored);
    await t.commit('invalid D');
    expect(t.status().state).toBe('edited');
    const authored = t.session.read().data!;
    const pinned = t.runtime.projectForPlayback(authored);
    expect((pinned.getArrangement().getInstrumentById('1') as GenericInstrument).getText()).toBe(
      body(110),
    );
    expect((authored.getArrangement().getInstrumentById('1') as GenericInstrument).getText()).toBe(
      'invalid D',
    );
    await t.undo();
    await t.undo();
    expect(t.status().accepted).toEqual(accepted);
    await t.undo();
    expect(t.status().accepted?.version).toBe('1');
    expect(t.status().state).toBe('edited');
    await t.redo();
    await t.redo();
    await t.redo();
    expect(t.status().accepted).toEqual(accepted);
    expect(t.prepared().map((s) => s.split('\n')[0])).toEqual(
      [330, 110, 330].map((n) => body(n).split('\n')[0]),
    );
  });
  it('keeps rejected drafts, cancellation and eviction out of the sounding history', async () => {
    const t = setup(1);
    await t.commit(body(220));
    t.controls.fail = true;
    t.apply();
    await t.runtime.settled();
    expect(t.status().state).toBe('failed');
    await t.undo();
    await t.redo();
    expect(t.prepared()).toHaveLength(1);
    t.controls.fail = false;
    t.controls.lost = true;
    t.apply();
    await t.runtime.settled();
    expect(t.status().state).toBe('current');
    await t.commit(body(440), 'begin');
    await t.commit(body(440), 'cancel');
    expect(t.status().state).toBe('current');
    await t.meta();
    await t.undo();
    expect(t.runtime.retainedBytes).toBe(0);
    expect(t.prepared()).toHaveLength(2);
  });
  it.each(['undo', 'replacement', 'edit', 'stop'])('fences pending work on %s', async (action) => {
    const t = setup();
    const delay = createDeferred<void>();
    t.controls.delay = delay.promise;
    await t.commit(body(330));
    t.apply();
    await new Promise((resolve) => setImmediate(resolve));
    expect(t.prepared()).toHaveLength(1);
    const pending =
      action === 'undo'
        ? t.undo()
        : action === 'replacement'
          ? t.runtime.dispose()
          : action === 'edit'
            ? t.commit(body(440))
            : t.runtime.cancel();
    delay.resolve();
    await pending;
    await t.runtime.settled();
    expect(t.sent.some((r) => r.kind === 'publish')).toBe(false);
  });
});
