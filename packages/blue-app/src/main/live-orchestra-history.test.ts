import { tmpdir } from 'node:os';
import { join, win32 } from 'node:path';
import {
  BlueData,
  BlueSynthBuilder,
  Channel,
  Element,
  GenericInstrument,
  Mixer,
  OpcodeDefinition,
  ScoreTrack,
  TrackLayerGroup,
  loadInstrumentFromXML,
} from '@blue/data';
import type { OrchestraRevisionRequest, OrchestraRevisionReceipt } from '@blue/engine-client';
import { describe, it, expect, vi } from 'vite-plus/test';
import {
  getLiveOrchestraAssignmentKey,
  getLiveOrchestraTrackKey,
} from '../shared/project-editor/identity';
import {
  orchestraPatchActionLabel,
  createInstrumentSnapshot,
} from '../shared/project-editor/snapshot-mixer-orchestra';
import type { OrchestraPatch, TrackScorePatch } from '../shared/project-editor/contract';
import { ProjectHistory } from './project-history';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { MockHistoryContext, createDeferred } from './project-history-test-support';
import { OrchestraFailure } from './live-orchestra-publication';
import { LiveOrchestraReconciliation } from './live-orchestra-reconciliation';
import { readArrangementInstrumentImport } from './ipc/arrangement-instrument-import';
import { createHistoryLibraryAdapter } from './unified-library/project-history-test-support';

const body = (n: number) => 'aSig oscili 0.1, ' + n + '\nblueMixerOut aSig, aSig';
function setup(
  retainedEntryLimit = 200,
  retainedBytesLimit?: number,
  structural = false,
  withTrack = false,
  mixing = false,
  helper?: BlueSynthBuilder,
) {
  const data = new BlueData();
  const instrument = new GenericInstrument();
  instrument.setText(body(110));
  data.getArrangement().addInstrument(instrument, '1');
  if (helper) data.getArrangement().addInstrument(helper, '5');
  data.getMixer().setEnabled(mixing);
  if (mixing) {
    const channel = new Channel();
    channel.setName('1');
    channel.setAssociation('1');
    data.getMixer().getChannels().push(channel);
  }
  const group = new TrackLayerGroup();
  const track = new ScoreTrack();
  if (withTrack) {
    group.push(track);
    data.getScore().push(group);
  }
  const session = new ProjectSession();
  session.replace(data, join(tmpdir(), 'live-orchestra.blue'));
  const key = getLiveOrchestraAssignmentKey(data.getArrangement().getArrangement()[0]!);
  const context = new MockHistoryContext('test');
  const owner = { sessionId: 1n, generation: 2n };
  const sent: OrchestraRevisionRequest[] = [];
  let appliedRevision = 0n;
  const failures: NonNullable<OrchestraRevisionReceipt['initializationFailure']>[] = [];
  let invalidatedCaptures = 0;
  const controls = {
    delay: undefined as Promise<void> | undefined,
    claimed: undefined as Promise<void> | undefined,
    fail: false,
    prepareError: undefined as OrchestraFailure | undefined,
    lost: false,
    waitingForRelease: 0,
    exhaustedSources: false,
    notify: vi.fn(),
  };
  const runtime = new LiveOrchestraReconciliation({
    documentId: session.read().documentId!,
    generation: 1n,
    read: () => session.read().data!,
    structuralSupported: structural,
    onInitializationFailure: () => {
      invalidatedCaptures++;
    },
    trackKeys: new Map([[track.getUniqueId(), 44]]),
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
          route: mixing ? [Mixer.getChannelVar(0, 0), Mixer.getChannelVar(0, 1)] : null,
          body: body(110),
          compiledBody: body(110).replace('blueMixerOut', 'outc'),
          startupAddress: 1,
          firstPrivateAddress: 2,
          lastPrivateAddress: 10,
        },
        ...[2, 3, 4]
          .filter(() => structural)
          .map((id) => ({
            publicId: id,
            sourceKind: 'generic' as const,
            owner: { kind: 'arrangement' as const, key: 'reserved-' + id },
            dormant: true as const,
            route: mixing
              ? ([
                  Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 0),
                  Mixer.getSubChannelVar(Mixer.MASTER_CHANNEL, 1),
                ] as const)
              : null,
            body: '',
            compiledBody: '',
            startupAddress: id * 32,
            firstPrivateAddress: id * 32 + 1,
            lastPrivateAddress: id * 32 + 15,
          })),
        ...(withTrack
          ? [
              {
                publicId: 5,
                sourceKind: 'generic' as const,
                owner: { kind: 'track' as const, trackId: track.getUniqueId() },
                dormant: true as const,
                route: null,
                body: '',
                compiledBody: '',
                startupAddress: 160,
                firstPrivateAddress: 161,
                lastPrivateAddress: 175,
              },
            ]
          : []),
      ],
    },
    transport: {
      owner,
      send: async (r) => {
        sent.push(r);
        let outcome: OrchestraRevisionReceipt['outcome'] = 'unchanged';
        let detail = '';
        if (r.kind === 'prepare') {
          await controls.delay;
          if (controls.prepareError) throw controls.prepareError;
          outcome = controls.fail ? 'compile-failure' : 'ready';
          if (controls.waitingForRelease > 0) {
            controls.waitingForRelease--;
            outcome = 'stale';
            detail = 'Waiting for sounding notes to release before replacing this source.';
          } else if (controls.exhaustedSources) {
            outcome = 'capacity';
            detail = 'The source compiler budget is full for this performance.';
          }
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
          detail,
          ...(r.kind === 'status' && r.initializationAfter !== undefined
            ? { initializationFailure: failures.find((f) => f.sequence > r.initializationAfter!) }
            : {}),
        };
      },
    },
    notify: () => controls.notify(),
  });
  const history = new ProjectHistory({
    session,
    retainedEntryLimit,
    retainedBytesLimit,
    publishUpdated: () => {},
    reconciliation: new ProjectRuntimeReconciliation({
      onLiveOrchestraCommit: (c) => runtime.reconcile(c),
      getLiveOrchestraHistoryBytes: (ids) => runtime.getHistoryBytes(ids),
    }),
  });
  const request = () => {
    const { documentId, revision } = session.read();
    return [documentId!, revision] as const;
  };
  const commit = async (text: string, phase?: 'begin' | 'update' | 'cancel', target = '1') => {
    const result = await history.commit(
      context.nextCommitRequest(
        ...request(),
        'Edit Instrument',
        [{ orchestra: { type: 'updateInstrument', assignmentId: target, patch: { text } } }],
        phase ? { phase, gestureId: 'typing', fieldId: 'body' } : {},
      ),
    );
    if (phase !== 'cancel') expect(result.status).toBe('committed');
  };
  const meta = (name = 'Lead') =>
    history.commit(
      context.nextCommitRequest(...request(), 'Rename', [
        { orchestra: { type: 'updateInstrument', assignmentId: '1', patch: { name } } },
      ]),
    );
  const undoDocument = () => history.undo(context.nextUndoRequest(...request()));
  const undo = async () => {
    await undoDocument();
    await runtime.settled();
  };
  const redo = async () => {
    await history.redo(context.nextRedoRequest(...request()));
    await runtime.settled();
  };
  const assignments = () => session.read().data!.getArrangement().getArrangement();
  const status = (id = '1') => {
    const assignment = assignments().find((a) => a.arrangementId === id);
    return runtime
      .snapshot()
      .owners.find(
        (s) => s.owner.key === (assignment ? getLiveOrchestraAssignmentKey(assignment) : key),
      )!;
  };
  const apply = (id = '1') => {
    history.closeGroup();
    const selected = status(id);
    return runtime.apply({
      documentId: request()[0],
      generation: '1',
      owner: selected.owner,
      expectedVersion: selected.authored.version,
      correlation: 'apply',
    });
  };
  const trackStatus = () =>
    runtime.snapshot().owners.find((owner) => owner.owner.kind === 'track')!;
  const trackRef = () => ({
    rootGroupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    projectSessionId: session.read().sessionId,
    projectRevision: session.read().revision,
  });
  const prepared = () =>
    sent.flatMap((r) => (r.kind === 'prepare' && 'source' in r ? [r.source] : []));
  return {
    commit,
    meta,
    undo,
    undoDocument,
    redo,
    apply,
    runtime,
    status,
    history,
    controls,
    prepared,
    session,
    sent,
    invalidatedCaptures: () => invalidatedCaptures,
    failInitialization: (target: number, rolledBack: boolean) => {
      const last = sent.filter((r) => r.kind === 'publish').at(-1);
      if (!last || last.kind === 'status') throw new Error('No published definition');
      failures.push({
        target,
        sequence: BigInt(failures.length + 1),
        requestId: last.requestId,
        frame: 1024n,
      });
      if (rolledBack) appliedRevision++;
    },
    assignments,
    trackStatus,
    trackRef,
    applyTrack: () =>
      runtime.apply({
        documentId: request()[0],
        generation: '1',
        owner: trackStatus().owner,
        expectedVersion: trackStatus().authored.version,
        correlation: 'apply-track',
      }),
    editTrack: async (score: TrackScorePatch) => {
      const result = await history.commit(
        context.nextCommitRequest(...request(), score.type, [{ score }]),
      );
      await runtime.settled();
      return result;
    },
    editAssignment: async (
      orchestra: OrchestraPatch,
      label = orchestraPatchActionLabel(orchestra),
    ) => {
      const result = await history.commit(
        context.nextCommitRequest(...request(), label, [{ orchestra }]),
      );
      await runtime.settled();
      return result;
    },
  };
}
describe('audible Orchestra history', () => {
  it('continues applying after a status listener throws on completion', async () => {
    const t = setup();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      await t.commit(body(330));
      expect(t.apply().status).toBe('accepted');
      t.controls.notify.mockImplementationOnce(() => {
        throw new Error('Window closed');
      });
      await t.runtime.settled();
      expect(warn).toHaveBeenCalledOnce();
      await t.commit(body(440));
      expect(t.apply().status).toBe('accepted');
      await t.runtime.settled();
      expect(t.prepared()).toHaveLength(2);
    } finally {
      warn.mockRestore();
    }
  });

  it.each(['globals', 'tables', 'UDO', 'global score', 'instrument globals'])(
    'keeps the accepted sound until changed %s match the startup declarations',
    async (section) => {
      const t = setup();
      await t.commit(body(330));
      const data = t.session.read().data!;
      const instrument = data.getArrangement().getInstrumentById('1') as GenericInstrument;
      const original = data.deepCopy('history');
      const initial = t.status().accepted;
      if (section === 'globals') data.getGlobalOrcSco().setGlobalOrc('giLevel init 0.5');
      if (section === 'tables') data.getTableSet().setTables('f 7 0 16 10 1');
      if (section === 'UDO') data.getOpcodeList().addOpcode(new OpcodeDefinition());
      if (section === 'global score') data.getGlobalOrcSco().setGlobalSco('f7 0 16 10 1');
      if (section === 'instrument globals') instrument.setGlobalOrc('giLevel init 0.5');
      expect(t.apply()).toMatchObject({ status: 'refused', reason: { code: 'dependency' } });
      expect(t.status().accepted).toEqual(initial);
      expect(t.sent).toHaveLength(0);
      data.getGlobalOrcSco().setGlobalOrc(original.getGlobalOrcSco().getGlobalOrc());
      data.getGlobalOrcSco().setGlobalSco(original.getGlobalOrcSco().getGlobalSco());
      data.getTableSet().setTables(original.getTableSet().getTables());
      if (section === 'UDO') data.getOpcodeList().removeOpcodeAt(0);
      instrument.setGlobalOrc('');
      expect(t.apply().status).toBe('accepted');
      await t.runtime.settled();
      expect(t.prepared()).toHaveLength(1);
    },
  );

  it('checks shared declarations from other instruments, including a fixed BSB helper', async () => {
    const helper = new BlueSynthBuilder();
    helper.setGlobalOrc('gkLevel init 1');
    helper.setAlwaysOnInstrumentText('gkLevel = 0.125');
    const t = setup(200, undefined, false, false, false, helper);
    await t.commit(body(330).replace('0.1', 'gkLevel'));
    const installed = t.session
      .read()
      .data!.getArrangement()
      .getInstrumentById('5') as BlueSynthBuilder;
    installed.setAlwaysOnInstrumentText('gkLevel = 0.5');
    expect(t.apply()).toMatchObject({ status: 'refused', reason: { code: 'dependency' } });
    expect(t.sent).toHaveLength(0);
    installed.setAlwaysOnInstrumentText('gkLevel = 0.125');
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.prepared()[0]).toContain('gkLevel');
  });

  it('retains the running route when a renumber would create a numeric bus', async () => {
    const t = setup(200, undefined, true, false, true);
    const before = t.status().accepted;
    expect(
      (
        await t.editAssignment({
          type: 'updateAssignment',
          assignmentId: '1',
          nextAssignmentId: '2',
        })
      ).status,
    ).toBe('committed');
    expect(t.status('2')).toMatchObject({
      state: 'reopen-audio',
      accepted: before,
      reason: { code: 'dependency' },
    });
    expect(t.runtime.acceptedColdPublicIds.size).toBe(0);
    expect(t.runtime.withdrawnPublicIds.size).toBe(0);
    expect(t.sent).toHaveLength(0);
    const projected = t.runtime.projectForPlayback(t.session.read().data!);
    expect(projected.getArrangement().getInstrumentById('1')).toBeDefined();
    expect(Array.from(projected.getMixer().getChannels(), (c) => c.getName())).toEqual(['1']);
  });

  it('accepts default Master fallback but refuses a numeric bus introduced by import', async () => {
    const t = setup(200, undefined, true, false, true);
    const instrument = new GenericInstrument();
    instrument.setText(body(260));
    instrument.setName('Warm tone');
    expect(
      (
        await t.editAssignment({
          type: 'pasteInstrument',
          instrument: createInstrumentSnapshot('imported', instrument),
        })
      ).status,
    ).toBe('committed');
    expect(t.status('2').state).toBe('current');
    const before = t.sent.length;
    instrument.setName('3');
    expect(
      (
        await t.editAssignment({
          type: 'pasteInstrument',
          instrument: createInstrumentSnapshot('imported', instrument),
        })
      ).status,
    ).toBe('committed');
    expect(t.status('3')).toMatchObject({
      state: 'reopen-audio',
      accepted: null,
      reason: { code: 'dependency' },
    });
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2]));
    expect(t.sent).toHaveLength(before);
  });

  it('waits for releasing voices without retrying an exhausted source budget', async () => {
    const t = setup();
    await t.commit(body(330));
    t.controls.waitingForRelease = 3;
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.prepared()).toHaveLength(4);
    expect(t.status().state).toBe('current');
    const prior = t.status().accepted;
    await t.commit(body(440));
    t.controls.exhaustedSources = true;
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.prepared()).toHaveLength(5);
    expect(t.status()).toMatchObject({
      state: 'reopen-audio',
      accepted: prior,
      reason: { code: 'capacity' },
    });
  });

  it('reconciles a delayed initialization refusal to the last sound and retries at the new native revision', async () => {
    const t = setup(200, undefined, true);
    await t.commit(body(330));
    const candidate = t.status().authored;
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.status()).toMatchObject({ state: 'current', accepted: candidate });
    t.failInitialization(1, true);
    await Promise.all([
      t.runtime.pollInitializationFailures(),
      t.runtime.pollInitializationFailures(),
    ]);
    expect(t.invalidatedCaptures()).toBe(1);
    expect(t.status()).toMatchObject({
      state: 'failed',
      accepted: { version: '1' },
      reason: { code: 'preparation-failure' },
    });
    await t.undo();
    expect(t.prepared()).toHaveLength(1);
    await t.redo();
    expect(t.prepared()).toHaveLength(1);
    await t.commit(body(440));
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.status()).toMatchObject({ state: 'current' });
    expect(t.sent.filter((r) => r.kind === 'prepare').at(-1)).toMatchObject({ baseRevision: 2n });
  });

  it('retires the audible Redo edge when its definition fails to initialize', async () => {
    const t = setup(200, undefined, true);
    await t.commit(body(330));
    const candidate = t.status().authored;
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    await t.undo();
    await t.redo();
    expect(t.status()).toMatchObject({ state: 'current', accepted: candidate });
    expect(t.prepared()).toHaveLength(3);

    t.failInitialization(1, true);
    await t.runtime.pollInitializationFailures();
    expect(t.status()).toMatchObject({
      state: 'failed',
      authored: candidate,
      accepted: { version: '1' },
    });

    await t.undo();
    await t.redo();
    expect(t.prepared()).toHaveLength(3);
    expect(t.status()).toMatchObject({
      state: 'edited',
      authored: candidate,
      accepted: { version: '1' },
    });
  });

  it('reads a native Unicode import once and commits it only after XML admission', async () => {
    const t = setup(200, undefined, true);
    t.history.checkpointSave();
    const source = new GenericInstrument();
    source.setName('海のベース');
    source.setText(body(230));
    const path = win32.join('D:\\', '音源”, score', '海.binstr');
    const before = t.history.read();
    const reads: string[] = [];
    const read = async (file: string) => {
      reads.push(file);
      return source.saveAsXML().toXml();
    };
    expect(
      await readArrangementInstrumentImport({ canceled: true, filePaths: [path] }, read),
    ).toBeNull();
    expect(
      await readArrangementInstrumentImport({ canceled: false, filePaths: [] }, read),
    ).toBeNull();
    expect(reads).toHaveLength(0);
    await expect(
      readArrangementInstrumentImport({ canceled: false, filePaths: [path] }, async () => {
        throw Object.assign(new Error('Permission denied'), { code: 'EACCES' });
      }),
    ).rejects.toMatchObject({ code: 'EACCES' });
    const bad = await readArrangementInstrumentImport(
      { canceled: false, filePaths: [path] },
      async () => '<instrument>',
    );
    expect(() => loadInstrumentFromXML(Element.parse(bad!))).toThrow();
    expect(t.history.read()).toEqual(before);
    expect(t.sent).toHaveLength(0);

    const xml = await readArrangementInstrumentImport({ canceled: false, filePaths: [path] }, read);
    expect(reads).toEqual([path]);
    const loaded = loadInstrumentFromXML(Element.parse(xml!))!;
    expect(
      (
        await t.editAssignment(
          { type: 'pasteInstrument', instrument: createInstrumentSnapshot('imported', loaded) },
          'Import Instrument',
        )
      ).status,
    ).toBe('committed');
    const imported = t.assignments().find((row) => row.arrangementId === '2')!.instr;
    expect(imported).not.toBe(loaded);
    expect(imported.getName()).toBe(source.getName());
    expect(t.status('2').state).toBe('current');
    expect(t.history.isDirty()).toBe(true);
    await t.undo();
    expect(t.runtime.acceptedColdPublicIds.size).toBe(0);
    expect(t.history.isDirty()).toBe(false);
    await t.redo();
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2]));
    expect(t.history.isDirty()).toBe(true);
  });

  it.each(['draft', 'accepted'] as const)(
    'keeps a recreated Track separate from the %s original owner',
    async (state) => {
      const t = setup(200, undefined, true, true);
      await t.editTrack({
        type: 'createTrackInstrument',
        track: t.trackRef(),
        instrumentType: 'generic',
      });
      await t.editTrack({
        type: 'updateTrackInstrument',
        track: t.trackRef(),
        patch: { text: body(310) },
      });
      if (state === 'accepted') {
        expect(t.applyTrack().status).toBe('accepted');
        await t.runtime.settled();
      }
      const prior = t.trackStatus();
      const { trackId, rootGroupId } = t.trackRef();
      await t.history.commitScopedMutation({
        rootFields: ['score'],
        label: 'Replace Track',
        mutator: (candidate) => {
          const group = candidate
            .getScore()
            .find(
              (g) => g instanceof TrackLayerGroup && g.getUniqueId() === rootGroupId,
            ) as TrackLayerGroup;
          const track = new ScoreTrack();
          track.setUniqueId(trackId);
          const next = new GenericInstrument();
          next.setText(body(420));
          track.setOwnedInstrument(next);
          group.splice(0, 1, track);
          return true;
        },
      });
      expect(t.runtime.acceptedTrackTargets.size).toBe(0);
      await t.runtime.settled();
      expect(
        t.runtime.apply({
          documentId: t.session.read().documentId!,
          generation: '1',
          owner: prior.owner,
          expectedVersion: prior.authored.version,
          correlation: 'obsolete-track-window',
        }),
      ).toMatchObject({ status: 'refused', reason: { code: 'stale' } });
      const group = t.session.read().data!.getScore().at(-1) as TrackLayerGroup;
      const freshOwner = {
        kind: 'track',
        key: getLiveOrchestraTrackKey(group, group[0]!),
      } as const;
      expect(freshOwner).not.toEqual(prior.owner);
      expect(
        t.runtime.apply({
          documentId: t.session.read().documentId!,
          generation: '1',
          owner: freshOwner,
          expectedVersion: prior.authored.version,
          correlation: 'recreated-track-window',
        }),
      ).toMatchObject({ status: 'refused', reason: { code: 'stale' } });
      const operations = t.sent.flatMap((r) =>
        r.kind === 'prepare' && 'operations' in r ? r.operations : [],
      );
      expect(operations.map(({ kind }) => kind)).toEqual(
        state === 'accepted' ? ['install', 'withdraw'] : [],
      );
      await t.undo();
      expect(t.trackStatus()).toMatchObject({
        owner: prior.owner,
        state: state === 'accepted' ? 'current' : 'edited',
      });
    },
  );

  it('uses the canonical Library drop for an independent Track replacement and replay', async () => {
    const t = setup(200, undefined, true, true);
    const adapter = createHistoryLibraryAdapter(t);
    const source = adapter.list('instrument')[0]!;
    const target = t.trackRef();
    const insert = await adapter.applyInsertion({
      key: source.key,
      mode: 'independent',
      target: {
        libraryType: 'instrument',
        projectSessionId: target.projectSessionId,
        label: 'Track Instrument',
        valid: true,
        targetRevision: String(target.projectRevision),
        destinationKind: 'trackInstrument',
        track: target,
      },
    });
    expect(insert.insertedIdentity).toBe(target.trackId);
    await t.runtime.settled();
    const saved = t.trackStatus();
    expect(saved).toMatchObject({ state: 'current' });
    const track = (t.session.read().data!.getScore().at(-1) as TrackLayerGroup)[0]!;
    expect(track.getInstrument()).not.toBe(t.assignments()[0]!.instr);
    await t.undo();
    expect(t.trackStatus().accepted).toBe(null);
    await t.redo();
    expect(t.trackStatus()).toMatchObject({
      owner: saved.owner,
      accepted: saved.accepted,
      state: 'current',
    });
  });

  it.each(['preparing', 'claimed'] as const)(
    'preserves sounding code through Save As while %s',
    async (state) => {
      const t = setup();
      const late = createDeferred<void>();
      if (state === 'preparing') t.controls.delay = late.promise;
      else t.controls.claimed = late.promise;
      await t.commit(body(330));
      expect(t.apply().status).toBe('accepted');
      await new Promise((resolve) => setImmediate(resolve));
      expect(t.sent.at(-1)?.kind).toBe(state === 'preparing' ? 'prepare' : 'publish');
      t.runtime.cancelForSaveAs();
      late.resolve();
      await t.runtime.settled();
      expect(t.status()).toMatchObject({
        state: 'edited',
        accepted: { version: '1' },
        pendingCorrelation: null,
      });
      expect(t.prepared().map((s) => s.split('\n')[0])).toEqual(
        (state === 'preparing' ? [330] : [330, 110]).map((n) => body(n).split('\n')[0]),
      );
      expect(t.apply().status).toBe('accepted');
      await t.runtime.settled();
      expect(t.status()).toMatchObject({ state: 'current', accepted: { version: '2' } });
    },
  );

  it('creates, clears, replaces and applies a Track instrument with its own audible Undo and Redo', async () => {
    const t = setup(200, undefined, true, true);
    const owner = t.trackStatus().owner;
    expect(t.trackStatus()).toMatchObject({ state: 'inactive', accepted: null });
    await t.editTrack({
      type: 'createTrackInstrument',
      track: t.trackRef(),
      instrumentType: 'generic',
    });
    await t.editTrack({
      type: 'updateTrackInstrument',
      track: t.trackRef(),
      patch: { text: body(310) },
    });
    expect(t.trackStatus()).toMatchObject({ owner, state: 'edited', accepted: null });
    expect(t.sent).toHaveLength(0);
    expect(t.applyTrack().status).toBe('accepted');
    await t.runtime.settled();
    const applied = t.trackStatus().accepted;
    expect(t.trackStatus()).toMatchObject({ owner, state: 'current', accepted: applied });
    const newInstrument = new GenericInstrument();
    newInstrument.setText(body(620));
    expect(
      await t.editTrack({
        type: 'replaceTrackInstrument',
        track: t.trackRef(),
        instrument: createInstrumentSnapshot('0', newInstrument),
      }),
    ).toMatchObject({ status: 'committed' });
    const replacement = t.trackStatus().accepted;
    expect(replacement).not.toEqual(applied);
    expect(t.trackStatus()).toMatchObject({ owner, state: 'current' });
    const clearing = createDeferred<void>();
    t.controls.claimed = clearing.promise;
    const clear = t.editTrack({ type: 'clearTrackInstrument', track: t.trackRef() });
    try {
      await vi.waitFor(() => expect(t.trackStatus().pendingCorrelation).toContain('track-clear'));
      const currentTrack = (t.session.read().data!.getScore().at(-1) as TrackLayerGroup)[0]!;
      expect(currentTrack.getInstrument()).toBeNull();
      expect(t.runtime.acceptedTrackTargets.get(t.trackRef().trackId)).toBe(5);
      expect(t.runtime.withdrawnPublicIds.has(5)).toBe(false);
    } finally {
      clearing.resolve();
      t.controls.claimed = undefined;
      await clear;
    }
    expect(t.trackStatus()).toMatchObject({ owner, state: 'inactive', accepted: null });
    expect(t.runtime.acceptedTrackTargets.has(t.trackRef().trackId)).toBe(false);
    expect(t.runtime.withdrawnPublicIds).toEqual(new Set([5]));
    await t.undo();
    expect(t.trackStatus()).toMatchObject({ owner, state: 'current', accepted: replacement });
    expect(t.runtime.withdrawnPublicIds.has(5)).toBe(false);
    await t.undo();
    expect(t.trackStatus()).toMatchObject({ owner, state: 'current', accepted: applied });
    await t.undo();
    expect(t.trackStatus()).toMatchObject({ owner, state: 'inactive', accepted: null });
    await t.redo();
    expect(t.trackStatus()).toMatchObject({ owner, state: 'current', accepted: applied });
    const score = t.runtime.projectForPlayback(t.session.read().data!).getScore();
    expect((score.at(-1) as TrackLayerGroup)[0]!.getInstrument()).toBeNull();
  });

  it('waits for an explicit Apply on a blank Add and automatically activates complete copies', async () => {
    const t = setup(200, undefined, true);
    const added = await t.editAssignment({ type: 'addInstrument', instrumentType: 'generic' });
    expect(added.status).toBe('committed');
    expect(t.status('2')).toMatchObject({ state: 'inactive', accepted: null });
    expect(t.sent).toHaveLength(0);
    await t.commit(body(220), undefined, '2');
    expect(t.status('2')).toMatchObject({ state: 'edited', accepted: null });
    expect(t.sent).toHaveLength(0);
    expect(t.apply('2').status).toBe('accepted');
    await t.runtime.settled();
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2]));
    const sourceKey = t.status('2').owner.key;
    const instrument = new GenericInstrument();
    instrument.setName('海 – Bass');
    instrument.setText(body(330));
    await t.editAssignment({
      type: 'pasteInstrument',
      instrument: createInstrumentSnapshot('0', instrument),
    });
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2, 3]));
    expect(t.status('3')).toMatchObject({ state: 'current' });
    await t.editAssignment({ type: 'duplicateAssignment', sourceAssignmentId: '2' });
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2, 3, 4]));
    expect(t.status('4').owner.key).not.toBe(sourceKey);
    expect(t.assignments().find((a) => a.arrangementId === '4')?.instr).not.toBe(
      t.assignments().find((a) => a.arrangementId === '2')?.instr,
    );
    await t.undo();
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2, 3]));
    await t.redo();
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([2, 3, 4]));
    expect(t.status('2').owner.key).toBe(sourceKey);
  });

  it('keeps drafts silent across renumber, disable, cut, and replay of exact owners', async () => {
    const t = setup(200, undefined, true);
    const owner = t.status('1').owner;
    await t.commit(body(990));
    const moved = await t.editAssignment(
      { type: 'updateAssignment', assignmentId: '1', nextAssignmentId: '3' },
      'Renumber Instrument',
    );
    expect(moved.status).toBe('committed');
    expect(t.status('3')).toMatchObject({ owner, state: 'edited' });
    const movedSound = t.status('3').accepted;
    expect(movedSound?.version).not.toBe('1');
    expect(t.runtime.withdrawnPublicIds).toEqual(new Set([1]));
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set([3]));
    expect(t.sent).toContainEqual(
      expect.objectContaining({
        kind: 'prepare',
        operations: [
          { kind: 'withdraw', target: 1, ownerKey: 1n },
          expect.objectContaining({
            kind: 'install',
            target: 3,
            ownerKey: 1n,
            source: expect.stringContaining('110'),
          }),
        ],
      }),
    );
    await t.editAssignment({ type: 'updateAssignment', assignmentId: '3', enabled: false });
    expect(t.status('3')).toMatchObject({ owner, state: 'inactive', accepted: null });
    await t.undo();
    expect(t.status('3')).toMatchObject({ owner, state: 'edited', accepted: movedSound });
    await t.editAssignment({ type: 'removeAssignment', assignmentId: '3' }, 'Cut Instrument');
    expect(t.runtime.acceptedColdPublicIds).toEqual(new Set());
    await t.undo();
    expect(t.status('3')).toMatchObject({ owner, state: 'edited' });
    await t.undo();
    expect(t.status('1')).toMatchObject({ owner, state: 'edited', accepted: { version: '1' } });
    expect(t.runtime.withdrawnPublicIds).toEqual(new Set([3]));
  });

  it('rejects conflicting IDs atomically and uses a new native owner on address reuse', async () => {
    const t = setup(200, undefined, true);
    await t.editAssignment({ type: 'duplicateAssignment', sourceAssignmentId: '1' });
    const original = t.status('1').owner;
    const before = t.history.read();
    const count = t.sent.length;
    const conflict = await t.editAssignment({
      type: 'updateAssignment',
      assignmentId: '1',
      nextAssignmentId: '2',
      enabled: false,
    });
    expect(conflict.status).toBe('invalid');
    expect(t.history.read()).toEqual(before);
    expect(t.status('1')).toMatchObject({ owner: original, state: 'current' });
    expect(t.sent).toHaveLength(count);
    await t.editAssignment({ type: 'removeAssignment', assignmentId: '1' });
    await t.editAssignment({ type: 'duplicateAssignment', sourceAssignmentId: '2' });
    await t.editAssignment({ type: 'updateAssignment', assignmentId: '3', nextAssignmentId: '1' });
    expect(t.status('1').owner).not.toEqual(original);
    const reuse = t.sent.filter((r) => r.kind === 'prepare').at(-1)!;
    expect(reuse).toMatchObject({
      operations: [
        { kind: 'withdraw', target: 3, ownerKey: 3n },
        { kind: 'install', target: 1, ownerKey: 3n, expectedOwnerKey: 0n },
      ],
    });
  });

  it('retains undoable sounds when byte pressure evicts an older document edit', async () => {
    const measured = setup();
    await measured.meta('Older instrument name');
    await measured.commit(body(330));
    measured.apply();
    await measured.runtime.settled();
    await measured.meta('Later instrument name');
    const limit =
      measured.history.getEntries().reduce((n, e) => n + e.retainedBytes, 0) +
      measured.runtime.retainedBytes -
      1;
    const t = setup(200, limit);
    await t.meta('Older instrument name');
    await t.commit(body(330));
    t.history.checkpointSave();
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    const accepted = t.status().accepted;
    expect(accepted).toEqual(t.status().authored);

    await t.meta('Later instrument name');
    expect(t.history.read().retainedBytes).toBeLessThanOrEqual(limit);
    expect(t.history.getEntries().map((entry) => entry.label)).toEqual([
      'Edit Instrument',
      'Rename',
    ]);
    await t.undo();
    expect(t.history.isDirty()).toBe(false);
    await t.undo();
    expect(t.history.isDirty()).toBe(true);
    expect(t.status()).toMatchObject({ state: 'current', accepted: { version: '1' } });
    expect(
      (
        t.session.read().data!.getArrangement().getInstrumentById('1') as GenericInstrument
      ).getText(),
    ).toBe(body(110));
    await t.redo();
    expect(t.history.isDirty()).toBe(false);
    expect(t.status()).toMatchObject({ state: 'current', accepted });
  });

  it('restores an undone sound when new typing erases the redo entry before a claimed reply', async () => {
    const t = setup();
    const late = createDeferred<void>();
    t.controls.claimed = late.promise;
    await t.commit(body(330));
    t.apply();
    await new Promise((resolve) => setImmediate(resolve));
    expect(t.sent.at(-1)?.kind).toBe('publish');
    await t.undoDocument();
    await t.commit(body(440));
    expect(t.history.read().canRedo).toBe(false);
    late.resolve();
    await t.runtime.settled();
    expect(t.status()).toMatchObject({ state: 'edited', accepted: { version: '1' } });
    expect(t.prepared().map((s) => s.split('\n')[0])).toEqual(
      [330, 110].map((n) => body(n).split('\n')[0]),
    );
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.status().state).toBe('current');
    expect(t.prepared()).toHaveLength(3);
  });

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
  it('preserves a definite local preparation refusal without inspecting the engine', async () => {
    const t = setup();
    t.controls.prepareError = new OrchestraFailure(
      'invalid',
      'Orchestra edit exceeds the encoding budget.',
    );
    await t.commit(body(330));
    expect(t.apply().status).toBe('accepted');
    await t.runtime.settled();
    expect(t.status().reason).toMatchObject({
      message: 'Orchestra edit exceeds the encoding budget.',
    });
    expect(t.sent.map(({ kind }) => kind)).toEqual(['status', 'prepare']);
  });

  it.each(['preparing', 'reversing'] as const)(
    'restores the Redo sound while an earlier Apply is %s',
    async (phase) => {
      const t = setup();
      const first = createDeferred<void>();
      const reverse = createDeferred<void>();
      if (phase === 'preparing') t.controls.delay = first.promise;
      else t.controls.claimed = first.promise;
      await t.commit(body(330));
      expect(t.apply().status).toBe('accepted');
      const expected = phase === 'preparing' ? 'prepare' : 'publish';
      await vi.waitFor(() => expect(t.sent.at(-1)?.kind).toBe(expected));
      await t.undoDocument();
      if (phase === 'reversing') {
        t.controls.claimed = reverse.promise;
        first.resolve();
        await vi.waitFor(() => expect(t.sent.filter((r) => r.kind === 'publish')).toHaveLength(2));
      }
      const redone = t.redo();
      await vi.waitFor(() => expect(t.status().authored.version).toBe('2'));
      first.resolve();
      reverse.resolve();
      await redone;
      expect(t.status()).toMatchObject({ state: 'current', accepted: { version: '2' } });
      expect(t.prepared().map((text) => text.split('\n')[0])).toEqual(
        (phase === 'preparing' ? [330, 330] : [330, 110, 330]).map((n) => body(n).split('\n')[0]),
      );
    },
  );

  it('reactivates the previous sound after Undo removes a draft edited while disabled', async () => {
    const t = setup(200, undefined, true);
    await t.editAssignment({ type: 'updateAssignment', assignmentId: '1', enabled: false });
    await t.commit(body(330));
    await t.undo();
    await t.editAssignment({ type: 'updateAssignment', assignmentId: '1', enabled: true });
    expect(t.status().accepted).not.toBeNull();
    expect(t.status().reason?.code).not.toBe('draft');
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
