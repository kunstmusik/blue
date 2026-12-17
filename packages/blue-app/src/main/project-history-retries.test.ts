import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import { BlueData } from '@blue/data';
import { forkProjectGraph } from './project-history-graph';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';

beforeEach(() => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
});
afterEach(() => vi.restoreAllMocks());

it('retains a committed receipt if the first update delivery fails', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const publishUpdated = vi.fn(async () => {}).mockRejectedValueOnce(new Error('delivery failed'));
  const reconciliation = new ProjectRuntimeReconciliation();
  const reconcile = vi
    .spyOn(reconciliation, 'reconcileCommit')
    .mockRejectedValueOnce(new Error('runtime failed'));
  const history = new ProjectHistory({ session, publishUpdated, reconciliation });
  const context = new MockHistoryContext('editor');
  const request = context.nextCommitRequest(session.read().documentId!, 0, 'Rename', [
    { projectProperties: { title: 'Song' } },
  ]);

  const first = await history.commit(request);
  const retry = await history.commit(request);
  expect(session.read().data!.getProjectProperties().title).toBe('Song');
  expect(session.read().revision).toBe(1);
  expect(publishUpdated).toHaveBeenCalledTimes(2);
  expect(reconcile).toHaveBeenCalledTimes(1);
  expect(console.error).toHaveBeenCalledWith(
    expect.stringContaining('reconciliation failed'),
    1,
    expect.any(Error),
  );
  expect(publishUpdated.mock.calls[0]).toEqual(publishUpdated.mock.calls[1]);
  expect(first).toMatchObject({ status: 'committed', revision: 1 });
  expect(retry).toMatchObject({ status: 'committed', revision: 1 });
  expect(retry).toEqual(first);
});

it('joins a retry made synchronously by an update observer to the original commit', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const context = new MockHistoryContext('editor');
  const request = context.nextCommitRequest(session.read().documentId!, 0, 'Rename', [
    { projectProperties: { title: 'Song' } },
  ]);
  let retry: ReturnType<ProjectHistory['commit']> | undefined;
  const history = new ProjectHistory({
    session,
    publishUpdated: () => {
      retry = history.commit(request);
    },
  });
  const original = history.commit(request);
  expect(retry).toBe(original);
  expect(await original).toMatchObject({ status: 'committed', revision: 1 });
  expect(history.read()).toMatchObject({ length: 1 });
});

it('rejects conflicting reuse of an oversize confirmation ID after clearing undo history', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const history = new ProjectHistory({ session, retainedBytesLimit: 500 });
  const context = new MockHistoryContext('editor');
  const request = context.nextCommitRequest(session.read().documentId!, 0, 'Add instrument', [
    { orchestra: { type: 'addInstrument', instrumentType: 'generic' } },
  ]);
  const proposal = await history.commit(request);
  if (proposal.status !== 'oversize') throw new Error(proposal.status);
  const confirmation = context.nextCommitRequest(
    request.documentId,
    0,
    request.label,
    request.patches,
    {
      proposalToken: proposal.proposalToken,
    },
  );
  const accepted = await history.commit(confirmation);
  expect(accepted.status).toBe('committed');
  expect(await history.commit(request)).toEqual(proposal);
  expect(await history.commit(confirmation)).toEqual(accepted);
  const conflict = await history.commit({
    ...confirmation,
    patches: [{ projectProperties: { title: 'Different edit' } }],
  });
  expect(session.read().revision).toBe(1);
  expect(conflict.status).toBe('invalid');
});

it('preserves direct edits and replay receipts when observers stay unavailable', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const documentId = session.read().documentId!;
  const context = new MockHistoryContext('editor');
  const failure = new Error('offline');
  const publishUpdated = vi.fn(() => {
    throw failure;
  });
  const history = new ProjectHistory({ session, publishUpdated });
  history.markClean();
  const original = session.read().data!.getProjectProperties().title;
  const direct = await history.commitScopedMutation({
    label: 'Rename',
    rootFields: ['projectProperties'],
    mutator: (data) => {
      data.getProjectProperties().title = 'Song';
      return true;
    },
  });
  expect(direct).toMatchObject({ changed: true, revision: 1 });
  const undo = context.nextUndoRequest(documentId, 1);
  const undone = await history.undo(undo);
  expect(undone).toMatchObject({ status: 'committed', revision: 2, isDirty: false });
  expect(await history.undo(undo)).toEqual(undone);
  expect(session.read().data!.getProjectProperties().title).toBe(original);
  const redo = context.nextRedoRequest(documentId, 2);
  const redone = await history.redo(redo);
  expect(redone).toMatchObject({ status: 'committed', revision: 3, isDirty: true });
  expect(await history.redo(redo)).toEqual(redone);
  expect(session.read().data!.getProjectProperties().title).toBe('Song');
  expect(publishUpdated).toHaveBeenCalledTimes(6);
  expect(console.error).toHaveBeenCalledWith(expect.stringContaining('retry failed'), 3, failure);
});

it('settles grouped cancellation despite snapshot and delivery failures', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const documentId = session.read().documentId!;
  const context = new MockHistoryContext('editor');
  const original = session.read().data!.getProjectProperties().title;
  const captureSnapshot = vi
    .fn()
    .mockReturnValueOnce({})
    .mockImplementation(() => {
      throw new Error('capture');
    });
  const publishUpdated = vi
    .fn()
    .mockResolvedValueOnce(undefined)
    .mockRejectedValueOnce(new Error('offline'));
  const history = new ProjectHistory({ session, captureSnapshot, publishUpdated });
  history.markClean();
  await history.commit(
    context.nextCommitRequest(documentId, 0, 'Rename', [{ projectProperties: { title: 'Song' } }], {
      gestureId: 'drag',
      phase: 'begin',
    }),
  );
  const cancel = context.nextCommitRequest(documentId, 1, 'Rename', [], {
    gestureId: 'drag',
    phase: 'cancel',
  });
  const rollback = await history.commit(cancel);
  expect(rollback).toMatchObject({ status: 'committed', isDirty: false, history: { length: 0 } });
  expect(await history.commit(cancel)).toEqual(rollback);
  expect(session.read().data!.getProjectProperties().title).toBe(original);
  expect(publishUpdated.mock.calls[2][0].snapshot).toBeNull();
});

it('retires pending delivery and its receipt when the document changes', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const delivery = createDeferred<void>();
  const publishUpdated = vi.fn().mockReturnValueOnce(delivery.promise);
  const history = new ProjectHistory({ session, publishUpdated });
  const context = new MockHistoryContext('editor');
  const request = context.nextCommitRequest(session.read().documentId!, 0, 'Rename', [
    { projectProperties: { title: 'Song' } },
  ]);
  const pending = history.commit(request);
  expect(publishUpdated).toHaveBeenCalledTimes(1);
  history.clear();
  session.replace(new BlueData(), 'next.blue');
  delivery.reject(new Error('window closed'));
  expect(await pending).toMatchObject({ status: 'committed', documentId: request.documentId });
  expect(publishUpdated).toHaveBeenCalledTimes(1);
  const documentId = session.read().documentId!;
  expect(await history.commit({ ...request, documentId })).toMatchObject({
    status: 'committed',
    documentId,
  });
});

it('delivers a prepared mutation even when its settlement callback throws', async () => {
  const session = new ProjectSession();
  session.replace(new BlueData(), 'project.blue');
  const current = session.read();
  const candidate = forkProjectGraph(current.data!, new Set(['projectProperties']));
  candidate.getProjectProperties().title = 'Prepared';
  const publishUpdated = vi.fn();
  const history = new ProjectHistory({ session, publishUpdated });
  const failure = new Error('settlement failed');
  const receipt = await history.commitPreparedStructuralMutation({
    candidate,
    expectedDocumentId: current.documentId!,
    expectedRevision: current.revision,
    expectedSessionId: current.sessionId,
    label: 'Rename',
    rootFields: ['projectProperties'],
    onCommitted: () => {
      throw failure;
    },
  });
  expect(receipt).toMatchObject({ changed: true, revision: 1 });
  expect(session.read().data!.getProjectProperties().title).toBe('Prepared');
  expect(publishUpdated).toHaveBeenCalledTimes(1);
  expect(console.error).toHaveBeenCalledWith(expect.stringContaining('callback failed'), failure);
});
