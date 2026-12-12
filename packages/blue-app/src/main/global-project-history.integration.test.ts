import { describe, expect, it, vi } from 'vite-plus/test';
import {
  BlueData,
  GenericInstrument,
  PianoNote,
  PianoRoll,
  PolyObject,
  TimeBehavior,
  TimeDuration,
  prepareRuntimeScore,
} from '@blue/data';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { RuntimeScorePublisher } from './runtime-score-publication';
import { getRuntimeScoreSourceIdentity } from '../shared/project-editor/identity';
import { resolveProjectSaveDecision } from './project-replacement-flow';
import {
  MockHistoryContext,
  captureProjectStateXml,
  generate100ActionWorkload,
} from './project-history-test-support';

/**
 * End-to-end User Story 1 scenario: two renderer contexts alternate 100 mixed
 * scalar/structural actions through one main-owned history. The whole span
 * must undo exactly back to the initial state and redo exactly forward, with
 * duplicate deliveries applied once.
 */
describe('global project history integration (T027, US1)', () => {
  function setup() {
    const session = new ProjectSession();
    const data = new BlueData();
    data.getProjectProperties().title = 'Integration Base';
    session.replace(data, '/tmp/integration.blue');

    const history = new ProjectHistory({ session });
    const contextA = new MockHistoryContext('ctx-a');
    const contextB = new MockHistoryContext('ctx-b');
    return { session, history, contextA, contextB };
  }

  it('commits, undoes, and redoes 100 alternating mixed actions exactly', async () => {
    const { session, history, contextA, contextB } = setup();
    const docId = session.read().documentId!;
    const initialXml = captureProjectStateXml(session);

    const requests = generate100ActionWorkload(docId, contextA, contextB, 0);
    expect(requests).toHaveLength(100);

    for (const request of requests) {
      const res = await history.commit(request);
      expect(res.status).toBe('committed');
    }
    expect(session.read().revision).toBe(100);
    expect(history.read().length).toBe(100);
    expect(history.read().cursor).toBe(100);
    expect(history.read().canUndo).toBe(true);
    expect(history.read().canRedo).toBe(false);

    const finalXml = captureProjectStateXml(session);
    expect(finalXml).not.toBe(initialXml);

    // Undo the entire span, alternating undo requests between the two contexts.
    for (let i = 0; i < 100; i += 1) {
      const context = i % 2 === 0 ? contextA : contextB;
      const res = await history.undo(context.nextUndoRequest(docId, session.read().revision));
      expect(res.status).toBe('committed');
    }
    expect(history.read().cursor).toBe(0);
    expect(history.read().canUndo).toBe(false);
    expect(history.read().canRedo).toBe(true);
    expect(captureProjectStateXml(session)).toBe(initialXml);

    // Redo the entire span with the other context leading.
    for (let i = 0; i < 100; i += 1) {
      const context = i % 2 === 0 ? contextB : contextA;
      const res = await history.redo(context.nextRedoRequest(docId, session.read().revision));
      expect(res.status).toBe('committed');
    }
    expect(history.read().cursor).toBe(100);
    expect(history.read().canRedo).toBe(false);
    expect(captureProjectStateXml(session)).toBe(finalXml);
  });

  it('applies each of the 100 actions exactly once under duplicate delivery', async () => {
    const { session, history, contextA, contextB } = setup();
    const docId = session.read().documentId!;
    const initialXml = captureProjectStateXml(session);

    const requests = generate100ActionWorkload(docId, contextA, contextB, 0);
    for (const request of requests) {
      const first = await history.commit(request);
      expect(first.status).toBe('committed');

      // Simulated IPC retry of the identical submission.
      const duplicate = await history.commit(request);
      expect(duplicate).toBe(first);
    }

    expect(session.read().revision).toBe(100);
    expect(history.read().length).toBe(100);

    // A single full undo returns to the initial state: no action was applied
    // twice as a second history entry.
    const undoAll = await history.undo(contextA.nextUndoRequest(docId, 100));
    expect(undoAll.status).toBe('committed');
    for (let i = 1; i < 100; i += 1) {
      await history.undo(contextB.nextUndoRequest(docId, session.read().revision));
    }
    expect(captureProjectStateXml(session)).toBe(initialXml);
  });

  it('keeps labels and branches intact across the 100-action span', async () => {
    const { session, history, contextA, contextB } = setup();
    const docId = session.read().documentId!;

    const requests = generate100ActionWorkload(docId, contextA, contextB, 0);
    for (const request of requests) {
      await history.commit(request);
    }

    const projection = history.read();
    expect(projection.undoLabel).toBe(requests[99]!.label);

    // Branch after undoing one action, then verify the redo branch is gone.
    await history.undo(contextA.nextUndoRequest(docId, 100));
    const branch = await history.commit(
      contextA.nextCommitRequest(docId, 101, 'Branched Final', [
        { projectProperties: { author: 'Branch Author' } },
      ]),
    );
    expect(branch.status).toBe('committed');
    expect(history.read().length).toBe(100);
    expect(history.read().cursor).toBe(100);
    expect(history.read().canRedo).toBe(false);
    expect(session.read().data?.getProjectProperties().author).toBe('Branch Author');
  });

  it('summarizes the workload for the undo panel without side effects (spec 106)', async () => {
    const { session, history, contextA, contextB } = setup();
    const docId = session.read().documentId!;

    const requests = generate100ActionWorkload(docId, contextA, contextB, 0);
    for (const request of requests) {
      await history.commit(request);
    }

    const before = {
      revision: session.read().revision,
      projection: history.read(),
    };
    const snapshot = history.readEntries({ documentId: docId });
    const snapshotAgain = history.readEntries({ documentId: docId });

    // Snapshot correctness over the full workload.
    expect(snapshot.documentId).toBe(docId);
    expect(snapshot.revision).toBe(before.revision);
    expect(snapshot.cursor).toBe(100);
    expect(snapshot.entries).toHaveLength(100);
    expect(snapshot.entries.map((entry) => entry.label)).toEqual(
      requests.map((request) => request.label),
    );

    // Read-only guarantee: repeated reads leave document, history, and dirty
    // state untouched (FR-007).
    expect(snapshotAgain).toEqual(snapshot);
    expect(session.read().revision).toBe(before.revision);
    expect(history.read()).toEqual(before.projection);
    expect(history.getEntries()).toHaveLength(100);
  });
  it('keeps canonical references and order intact after a blocked exit (spec 109)', async () => {
    const { session, history, contextA, contextB } = setup();
    const docId = session.read().documentId!;
    history.checkpointSave();

    for (const request of generate100ActionWorkload(docId, contextA, contextB, 0).slice(0, 5)) {
      const res = await history.commit(request);
      expect(res.status).toBe('committed');
    }
    expect(history.getSaveState()).toBe('modified');

    const xmlBefore = captureProjectStateXml(session);
    const projectionBefore = history.read();
    const revisionBefore = session.read().revision;

    // The user cancels the quit save decision: the exit is blocked and every
    // canonical fact must survive unchanged.
    const outcome = await resolveProjectSaveDecision({
      runSettlementBarrier: (action) => history.runSettlementBarrier('replacement', action),
      getSaveState: () => history.getSaveState(),
      choose: () => 'cancel',
      hasCurrentPath: () => true,
      saveCurrent: () => {
        throw new Error('cancel must not save');
      },
      saveAs: () => false,
    });
    expect(outcome).toBe('cancelled');
    expect(captureProjectStateXml(session)).toBe(xmlBefore);
    expect(history.read()).toEqual(projectionBefore);
    expect(session.read().revision).toBe(revisionBefore);
    expect(session.read().documentId).toBe(docId);

    // Commit -> undo -> redo still reconciles after the blocked exit.
    const commit = await history.commit(
      contextA.nextCommitRequest(docId, revisionBefore, 'After Blocked Exit', [
        { projectProperties: { title: 'Resumed' } },
      ]),
    );
    expect(commit.status).toBe('committed');
    const undo = await history.undo(contextB.nextUndoRequest(docId, session.read().revision));
    expect(undo.status).toBe('committed');
    const redo = await history.redo(contextA.nextRedoRequest(docId, session.read().revision));
    expect(redo.status).toBe('committed');
    expect(session.read().data?.getProjectProperties().title).toBe('Resumed');
  });
});

describe('Runtime Score observes canonical history', () => {
  it('receives completed commit, undo and redo with canonical state and history labels', async () => {
    const session = new ProjectSession();
    const data = new BlueData();
    session.replace(data, null);
    const documentId = session.read().documentId!;
    const observed: Array<{ documentId: string; revision: number; start: number }> = [];
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (request) =>
        observed.push({
          documentId: request.documentId,
          revision: request.revision,
          start: session.read().data!.getRenderStartTime(),
        }),
    });
    const history = new ProjectHistory({ session, reconciliation });
    const participant = new MockHistoryContext('runtime-score');
    const move = participant.nextCommitRequest(documentId, 0, 'Move Score start', [
      { transport: { renderStartTime: 2 } },
    ]);
    expect((await history.commit(move)).status).toBe('committed');
    expect(history.read().undoLabel).toBe('Move Score start');
    expect((await history.undo(participant.nextUndoRequest(documentId, 1))).status).toBe(
      'committed',
    );
    expect(history.read().redoLabel).toBe('Move Score start');
    expect((await history.redo(participant.nextRedoRequest(documentId, 2))).status).toBe(
      'committed',
    );
    await vi.waitFor(() =>
      expect(observed).toEqual([
        { documentId, revision: 1, start: 2 },
        { documentId, revision: 2, start: 0 },
        { documentId, revision: 3, start: 2 },
      ]),
    );
  });

  function createQualifiedRuntimeProject(): BlueData {
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nouts aout, aout');
    data.getArrangement().addInstrument(instrument, '1');
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const noteA = new PianoNote();
    noteA.start = 0;
    noteA.duration = 1;
    noteA.scaleDegree = 0;
    noteA.initFields(roll.getFieldDefinitions());
    roll.addNote(noteA);
    const noteB = new PianoNote();
    noteB.start = 2;
    noteB.duration = 1;
    noteB.scaleDegree = 4;
    noteB.initFields(roll.getFieldDefinitions());
    roll.addNote(noteB);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);
    return data;
  }

  function prepareEventKeys(
    data: BlueData,
  ): Array<{ key: string; startBeat: number; endBeat: number }> {
    const result = prepareRuntimeScore(data, { getSourceIdentity: getRuntimeScoreSourceIdentity });
    if (!result.eligible) throw new Error(result.reason);
    return result.events.map(({ key, startBeat, endBeat }) => ({ key, startBeat, endBeat }));
  }

  it('preserves dirty state, labels, and independent identities across patch and structural commit, undo, and redo (T017, T025)', async () => {
    const session = new ProjectSession();
    session.replace(createQualifiedRuntimeProject(), '/tmp/runtime-history.blue');
    const documentId = session.read().documentId!;

    const publisher = new RuntimeScorePublisher();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req) => publisher.onCommit(req.documentId, req.revision),
    });
    const history = new ProjectHistory({ session, reconciliation });
    history.checkpointSave();
    expect(history.getSaveState()).toBe('saved');

    const submittedRevisions: bigint[] = [];
    const reports: Array<{ revision: bigint; status: string }> = [];
    publisher.start({
      documentId,
      revision: 1n,
      prepare: (revision) => {
        const prepared = prepareRuntimeScore(session.read().data!, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        return prepared.eligible
          ? { ok: true, snapshot: { revision, events: prepared.events } }
          : { ok: false, reason: prepared.reason };
      },
      submit: async (snapshot) => {
        submittedRevisions.push(snapshot.revision);
        return { ok: true, appliedRevision: snapshot.revision };
      },
      report: (revision, diagnostic) => {
        reports.push({ revision, status: diagnostic?.kind ?? 'applied' });
      },
    });

    const initialXml = captureProjectStateXml(session);
    const initialEvents = prepareEventKeys(session.read().data!);
    expect(initialEvents).toHaveLength(2);
    const [initialKeyA, initialKeyB] = initialEvents.map((e) => e.key);
    expect(initialKeyA).not.toBe(initialKeyB);

    const participant = new MockHistoryContext('runtime-score-structural');

    // 1. Canonical patch commit
    const patchRes = await history.commit(
      participant.nextCommitRequest(documentId, session.read().revision, 'Move Score start', [
        { transport: { renderStartTime: 1 } },
      ]),
    );
    expect(patchRes.status).toBe('committed');
    expect(history.getSaveState()).toBe('modified');
    expect(history.read().undoLabel).toBe('Move Score start');

    // 2. Structural commit: shorten noteA and duplicate the PianoRoll
    const dupRes = await history.commitScopedMutation({
      label: 'Shorten note A and duplicate PianoRoll',
      rootFields: ['score'],
      mutator: (candidate) => {
        const layer = (candidate.getScore()[0] as PolyObject)[0]!;
        const roll = layer[0] as PianoRoll;
        roll.getNotes()[0]!.duration = 0.5;
        const duplicate = roll.deepCopy() as PianoRoll;
        layer.push(duplicate);
        return true;
      },
    });
    expect(dupRes).toMatchObject({ changed: true, revision: 2 });
    expect(history.getSaveState()).toBe('modified');
    expect(history.read().undoLabel).toBe('Shorten note A and duplicate PianoRoll');

    const afterDuplicateEvents = prepareEventKeys(session.read().data!);
    expect(afterDuplicateEvents).toHaveLength(4);
    expect(new Set(afterDuplicateEvents.map((e) => e.key)).size).toBe(4);
    // Original notes keep their identities while the duplicated roll gets independent identities
    expect(afterDuplicateEvents.some((e) => e.key === initialKeyA && e.endBeat === 0.5)).toBe(true);
    expect(afterDuplicateEvents.some((e) => e.key === initialKeyB)).toBe(true);

    // 3. Structural commits: remove note B, then add a replacement PianoNote (independent identity)
    const removeRes = await history.commitScopedMutation({
      label: 'Remove note B',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.setNotes([roll.getNotes()[0]!]);
        return true;
      },
    });
    expect(removeRes).toMatchObject({ changed: true, revision: 3 });

    const addReplacementRes = await history.commitScopedMutation({
      label: 'Add replacement note',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        const replacement = new PianoNote();
        replacement.start = 2;
        replacement.duration = 1;
        replacement.scaleDegree = 5;
        replacement.initFields(roll.getFieldDefinitions());
        roll.addNote(replacement);
        return true;
      },
    });
    expect(addReplacementRes).toMatchObject({ changed: true, revision: 4 });
    expect(history.read().undoLabel).toBe('Add replacement note');

    const afterReplaceEvents = prepareEventKeys(session.read().data!);
    expect(afterReplaceEvents).toHaveLength(4);
    expect(new Set(afterReplaceEvents.map((e) => e.key)).size).toBe(4);
    expect(afterReplaceEvents.some((e) => e.key === initialKeyA)).toBe(true);
    expect(afterReplaceEvents.some((e) => e.key === initialKeyB)).toBe(false);
    const replacedEventsXml = captureProjectStateXml(session);

    // Undo all 4 commits back to the checkpoint: labels, identities, and dirty state restore cleanly
    expect(
      (await history.undo(participant.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(history.read().redoLabel).toBe('Add replacement note');
    expect(history.read().undoLabel).toBe('Remove note B');

    expect(
      (await history.undo(participant.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(history.read().redoLabel).toBe('Remove note B');
    expect(history.read().undoLabel).toBe('Shorten note A and duplicate PianoRoll');
    expect(prepareEventKeys(session.read().data!).some((e) => e.key === initialKeyB)).toBe(true);

    expect(
      (await history.undo(participant.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(history.read().redoLabel).toBe('Shorten note A and duplicate PianoRoll');
    expect(history.read().undoLabel).toBe('Move Score start');
    expect(prepareEventKeys(session.read().data!)).toEqual(initialEvents);

    expect(
      (await history.undo(participant.nextUndoRequest(documentId, session.read().revision))).status,
    ).toBe('committed');
    expect(history.read().redoLabel).toBe('Move Score start');
    expect(history.getSaveState()).toBe('saved');
    expect(captureProjectStateXml(session)).toBe(initialXml);
    expect(prepareEventKeys(session.read().data!)).toEqual(initialEvents);

    // Redo all 4 commits forward: identities, dirty state, and labels match forward state
    for (let i = 0; i < 4; i += 1) {
      expect(
        (await history.redo(participant.nextRedoRequest(documentId, session.read().revision)))
          .status,
      ).toBe('committed');
    }
    expect(history.getSaveState()).toBe('modified');
    expect(history.read().undoLabel).toBe('Add replacement note');
    expect(captureProjectStateXml(session)).toBe(replacedEventsXml);
    expect(prepareEventKeys(session.read().data!)).toEqual(afterReplaceEvents);

    await vi.waitFor(() => expect(submittedRevisions.length).toBeGreaterThanOrEqual(1));
    expect(reports.at(-1)?.status).toBe('applied');
    publisher.stop();
  });

  it('recovers latest valid state across source failure and subsequent edit, and suppresses late work on stop/replacement (T025)', async () => {
    const session = new ProjectSession();
    session.replace(createQualifiedRuntimeProject(), null);
    const documentId = session.read().documentId!;
    const publisher = new RuntimeScorePublisher();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req) => publisher.onCommit(req.documentId, req.revision),
    });
    const history = new ProjectHistory({ session, reconciliation });

    const statusLog: Array<{ revision: bigint; status: string }> = [];
    const adoptedSnapshots: Array<{ revision: bigint; durations: number[] }> = [];
    let releaseSubmit: (() => void) | undefined;

    publisher.start({
      documentId,
      revision: 1n,
      prepare: (revision) => {
        const prepared = prepareRuntimeScore(session.read().data!, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        return prepared.eligible
          ? {
              ok: true,
              snapshot: {
                revision,
                durations: prepared.events.map((e) => e.endBeat - e.startBeat),
              },
            }
          : { ok: false, reason: prepared.reason };
      },
      submit: async (snapshot, isCurrent) => {
        adoptedSnapshots.push(snapshot);
        await new Promise<void>((resolve) => {
          releaseSubmit = resolve;
        });
        if (!isCurrent()) {
          return { ok: false, message: 'Session stopped or replaced' };
        }
        return { ok: true, appliedRevision: snapshot.revision };
      },
      report: (revision, diagnostic) => {
        statusLog.push({ revision, status: diagnostic?.kind ?? 'applied' });
      },
    });

    // 1. Source A fails preparation (negative duration) -> pending then failed
    await history.commitScopedMutation({
      label: 'Invalidate note A',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.getNotes()[0]!.duration = -1;
        return true;
      },
    });
    await vi.waitFor(() => expect(statusLog.at(-1)).toEqual({ revision: 2n, status: 'failed' }));
    expect(adoptedSnapshots).toHaveLength(0);

    // 2. Repair Source A and start adoption, then edit Source B while adoption is in flight
    await history.commitScopedMutation({
      label: 'Repair note A',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.getNotes()[0]!.duration = 0.75;
        return true;
      },
    });
    await vi.waitFor(() => expect(adoptedSnapshots).toHaveLength(1));

    await history.commitScopedMutation({
      label: 'Edit note B while adoption pending',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.getNotes()[1]!.duration = 1.5;
        return true;
      },
    });
    releaseSubmit?.();

    await vi.waitFor(() => expect(adoptedSnapshots).toHaveLength(2));
    expect(adoptedSnapshots[1]).toEqual({ revision: 4n, durations: [0.75, 1.5] });
    releaseSubmit?.();
    await vi.waitFor(() => expect(statusLog.at(-1)).toEqual({ revision: 4n, status: 'applied' }));

    // 3. Stop/replace invalidates in-flight adoption without reporting applied
    const statusCountBeforeStop = statusLog.length;
    await history.commitScopedMutation({
      label: 'Edit before stop',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.getNotes()[0]!.duration = 0.25;
        return true;
      },
    });
    await vi.waitFor(() => expect(adoptedSnapshots).toHaveLength(3));
    publisher.stop();
    session.replace(createQualifiedRuntimeProject(), null);
    releaseSubmit?.();
    await Promise.resolve();
    await Promise.resolve();

    expect(statusLog.slice(statusCountBeforeStop)).toEqual([{ revision: 5n, status: 'pending' }]);
  });

  it('propagates semantic edit labels through ProjectHistory -> ProjectRuntimeReconciliation -> RuntimeScorePublisher diagnostics (T052)', async () => {
    const session = new ProjectSession();
    session.replace(createQualifiedRuntimeProject(), null);
    const documentId = session.read().documentId!;

    const publisher = new RuntimeScorePublisher();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req) => publisher.onCommit(req.documentId, req.revision, req.label),
    });
    const history = new ProjectHistory({ session, reconciliation });

    const diagnostics: Array<{
      revision: bigint;
      diagnostic?: { kind: string; reason: string };
    }> = [];
    publisher.start({
      documentId,
      revision: 1n,
      prepare: (revision) => {
        const prepared = prepareRuntimeScore(session.read().data!, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        return prepared.eligible
          ? { ok: true, snapshot: revision }
          : { ok: false, reason: `${prepared.reason} Stop and play to apply.` };
      },
      submit: async (snapshot) => ({ ok: true, appliedRevision: snapshot }),
      report: (revision, diagnostic) => diagnostics.push({ revision, diagnostic }),
    });

    const participant = new MockHistoryContext('label-propagation');
    await history.commit(
      participant.nextCommitRequest(documentId, 0, 'Move Render Start', [
        { transport: { renderStartTime: 2 } },
      ]),
    );
    await vi.waitFor(() =>
      expect(diagnostics.at(-1)).toEqual({ revision: 2n, diagnostic: undefined }),
    );
    expect(diagnostics[0]).toEqual({
      revision: 2n,
      diagnostic: { kind: 'pending', reason: 'Preparing Move Render Start' },
    });

    // Undo propagates "Undo Move Render Start"
    await history.undo(participant.nextUndoRequest(documentId, 1));
    await vi.waitFor(() =>
      expect(diagnostics.at(-1)).toEqual({ revision: 3n, diagnostic: undefined }),
    );
    expect(diagnostics[2]).toEqual({
      revision: 3n,
      diagnostic: { kind: 'pending', reason: 'Preparing Undo Move Render Start' },
    });

    // Structural ineligible edit propagates label into pending and failed diagnostics
    await history.commitScopedMutation({
      label: 'Invalidate note duration',
      rootFields: ['score'],
      mutator: (candidate) => {
        const roll = (candidate.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        roll.getNotes()[0]!.duration = -1;
        return true;
      },
    });
    await vi.waitFor(() =>
      expect(diagnostics.at(-1)).toEqual({
        revision: 4n,
        diagnostic: {
          kind: 'failed',
          reason: expect.stringMatching(/^Invalidate note duration: .*Stop and play to apply\.$/),
        },
      }),
    );
    expect(diagnostics[4]).toEqual({
      revision: 4n,
      diagnostic: { kind: 'pending', reason: 'Preparing Invalidate note duration' },
    });

    publisher.stop();
  });
});
