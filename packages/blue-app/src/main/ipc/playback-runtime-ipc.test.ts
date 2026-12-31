import { afterAll, describe, expect, it, vi } from 'vite-plus/test';
import { EventEmitter } from 'node:events';
import type { IpcMainInvokeEvent, WebContents } from 'electron';
import {
  AudioClip,
  BlueData,
  GenericInstrument,
  GenericScore,
  PianoNote,
  PianoRoll,
  PolyObject,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  prepareRuntimeScore,
} from '@blue/data';
import type {
  RuntimeScoreCandidate,
  RuntimeScoreControl,
  RuntimeScoreOwner,
} from '@blue/engine-client';
import {
  PLAYBACK_RUNTIME_IPC_CHANNELS,
  createAudioAttemptGate,
  createClipEligibilityHandlers,
  createAuditionDispatcher,
  createLiveOrchestraHandlers,
  registerPlaybackRuntimeIpc,
  type PlaybackRuntimeListenerChannel,
} from './playback-runtime-ipc';
import {
  LIVE_ORCHESTRA_STATUS,
  type LiveOrchestraApplyRequest,
  type LiveOrchestraStatusSnapshot,
} from '../../shared/live-orchestra';
import type { ClipEligibilityRequest, ClipEligibilityResult } from '../../shared/clip-playback';
import {
  RUNTIME_SCORE_CONTROL_CHANNEL,
  RUNTIME_SCORE_STATUS_CHANNEL,
  type RuntimeScoreControlRequest,
  type RuntimeScoreControlResult,
  type RuntimeScorePlaybackStatus,
} from '../../shared/runtime-score-playback';
import type { IpcMainEventListener } from './ipc-registration';
import {
  createHandlerRecord,
  expectIdempotentReverseDisposal,
  FakeRegistrarIpcMain,
} from './ipc-registrar-test-utils';
import { EngineBridge } from '../engine-bridge';
import { cleanupTempCsdSnapshots } from '../render-command';
import { EngineSession } from '../engine-session';
import { FakeChildProcess, FakeEngineClient } from '../engine-session.test-support';
import { createDeferred } from '../project-history-test-support';
import * as workbenchWindowHost from '../workbench-window-host';

afterAll(cleanupTempCsdSnapshots);

vi.mock('electron', () => ({
  BrowserWindow: class BrowserWindow {},
  ipcMain: {},
  dialog: { showErrorBox: vi.fn() },
}));

const LISTENER_CHANNELS = [
  'sync-audition-score-object-availability',
  'sync-follow-playback-state',
] as const satisfies readonly PlaybackRuntimeListenerChannel[];

const HANDLER_CHANNELS = PLAYBACK_RUNTIME_IPC_CHANNELS.filter(
  (channel) => !LISTENER_CHANNELS.includes(channel as PlaybackRuntimeListenerChannel),
);

describe('playback/runtime IPC registrar', () => {
  it('validates Apply before exposing canonical status or changing audio, including exact detached bindings', async () => {
    const arrangement = { kind: 'arrangement', key: '1' } as const;
    const track = { kind: 'track', key: '2:3' } as const;
    const snapshot: LiveOrchestraStatusSnapshot = {
      documentId: 'doc-1',
      generation: '4',
      sequence: '2',
      owners: [arrangement, track].map((owner) => ({
        owner,
        publicId: 'Lead',
        authored: { version: '7', label: 'Version 7' },
        accepted: null,
        pendingCorrelation: null,
        activity: true,
        state: 'edited',
      })),
    };
    const apply = vi.fn((request: LiveOrchestraApplyRequest) => ({
      status: 'accepted' as const,
      correlation: request.correlation,
    }));
    const makeSender = () => ({
      mainFrame: { isDestroyed: () => false, detached: false },
      isDestroyed: vi.fn(() => false),
      isCrashed: () => false,
      send: vi.fn(),
    });
    const docked = makeSender();
    const detached = makeSender();
    const foreign = makeSender();
    const asSender = (sender: ReturnType<typeof makeSender>) => sender as unknown as WebContents;
    const eventFor = (sender: ReturnType<typeof makeSender>, senderFrame = sender.mainFrame) =>
      ({ sender, senderFrame }) as unknown as IpcMainInvokeEvent;
    const handlers = createLiveOrchestraHandlers({
      read: () => snapshot,
      apply,
      binding: (sender) => {
        if (sender === asSender(docked)) return 'project';
        if (sender === asSender(detached)) return track;
        return null;
      },
    });
    const request: LiveOrchestraApplyRequest = {
      documentId: 'doc-1',
      generation: '4',
      owner: arrangement,
      expectedVersion: '7',
      correlation: 'apply-1',
    };

    expect(handlers.read(eventFor(docked))).toBe(snapshot);
    expect(handlers.read(eventFor(detached))?.owners).toEqual([snapshot.owners[1]]);
    expect(handlers.read(eventFor(foreign))).toBeNull();
    expect(handlers.read(eventFor(docked, { ...docked.mainFrame }))).toBeNull();
    for (const [event, payload] of [
      [eventFor(foreign), request],
      [eventFor(detached), request],
      [eventFor(docked), { ...request, generation: '3' }],
      [eventFor(docked), { ...request, documentId: 'other' }],
      [eventFor(docked), { ...request, expectedVersion: '6' }],
      [eventFor(docked), { ...request, source: 'aTone oscili 1, 440' }],
      [eventFor(docked, { ...docked.mainFrame }), request],
    ] as const) {
      expect(await handlers.apply(event, payload)).toMatchObject({ status: 'refused' });
    }
    expect(apply).not.toHaveBeenCalled();
    expect(await handlers.apply(eventFor(detached), { ...request, owner: track })).toEqual({
      status: 'accepted',
      correlation: 'apply-1',
    });
    handlers.publish(asSender(foreign), snapshot);
    expect(foreign.send).not.toHaveBeenCalled();
    handlers.publish(asSender(detached), snapshot);
    expect(detached.send.mock.calls).toEqual([
      [LIVE_ORCHESTRA_STATUS, { ...snapshot, owners: [snapshot.owners[1]] }],
    ]);
    detached.isDestroyed.mockReturnValue(true);
    expect(handlers.read(eventFor(detached))).toBeNull();
    expect(await handlers.apply(eventFor(detached), { ...request, owner: track })).toMatchObject({
      status: 'refused',
    });
    handlers.publish(asSender(detached), null);
    expect(detached.send).toHaveBeenCalledTimes(1);
    handlers.publish(asSender(docked), null);
    expect(docked.send).toHaveBeenCalledWith(LIVE_ORCHESTRA_STATUS, null);
  });

  it('owns each eligibility read by sender and request ID until settlement', async () => {
    const sender = new EventEmitter();
    const other = new EventEmitter();
    const eventFor = (sender: EventEmitter) => ({ sender }) as unknown as IpcMainInvokeEvent;
    const request = { documentId: 'doc', sessionId: 7, revision: 8, sceneId: 'scene' };
    const passed = {
      ...request,
      mediaAnchor: null,
      status: 'passed',
      reasons: [],
      deferredChecks: [],
    } satisfies ClipEligibilityResult;
    const docked = createDeferred<ClipEligibilityResult>();
    const floated = createDeferred<ClipEligibilityResult>();
    const assess = vi
      .fn<
        (request: ClipEligibilityRequest, signal: AbortSignal) => Promise<ClipEligibilityResult>
      >()
      .mockReturnValueOnce(docked.promise)
      .mockReturnValueOnce(floated.promise);
    const handlers = createClipEligibilityHandlers(assess);

    const first = handlers.read(eventFor(sender), request, 'docked');
    const second = handlers.read(eventFor(sender), request, 'floated');
    expect(sender.listenerCount('destroyed')).toBe(1);
    await expect(handlers.read(eventFor(sender), request, '')).rejects.toThrow('invalid');
    await expect(
      handlers.read(eventFor(sender), { ...request, sceneId: '' }, 'invalid'),
    ).rejects.toThrow('invalid');
    await expect(handlers.read(eventFor(sender), request, 'docked')).rejects.toThrow(
      'already running',
    );
    const [firstSignal, secondSignal] = assess.mock.calls.map(([, signal]) => signal);
    handlers.cancel(eventFor(other), 'docked');
    expect(firstSignal?.aborted).toBe(false);
    handlers.cancel(eventFor(sender), 'docked');
    expect(firstSignal?.aborted).toBe(true);
    expect(secondSignal?.aborted).toBe(false);

    docked.resolve(passed);
    expect(await first).toEqual(passed);
    expect(sender.listenerCount('destroyed')).toBe(1);
    handlers.cancel(eventFor(sender), 'docked');
    expect(secondSignal?.aborted).toBe(false);
    sender.emit('destroyed');
    expect(secondSignal?.aborted).toBe(true);
    floated.resolve(passed);
    expect(await second).toEqual(passed);
    expect(sender.listenerCount('destroyed')).toBe(0);
  });

  it('registers the exact invoke/listener sequence and exact teardown', () => {
    const ipcMain = new FakeRegistrarIpcMain();
    const listeners = Object.fromEntries(
      LISTENER_CHANNELS.map((channel) => [channel, vi.fn()]),
    ) as unknown as Record<PlaybackRuntimeListenerChannel, IpcMainEventListener>;
    const dispose = registerPlaybackRuntimeIpc({
      ipcMain,
      handlers: createHandlerRecord(HANDLER_CHANNELS),
      listeners,
    });

    expect(ipcMain.registrations).toEqual(
      PLAYBACK_RUNTIME_IPC_CHANNELS.map((channel) =>
        LISTENER_CHANNELS.includes(channel as PlaybackRuntimeListenerChannel)
          ? `on:${channel}`
          : `handle:${channel}`,
      ),
    );
    expect(ipcMain.listeners.get(LISTENER_CHANNELS[0])).toBe(listeners[LISTENER_CHANNELS[0]]);
    expectIdempotentReverseDisposal(ipcMain, dispose);
  });

  it('preserves runtime results, mutual-exclusion/cancellation statuses, event targets, and listener payloads', async () => {
    const ipcMain = new FakeRegistrarIpcMain();
    const handlers = createHandlerRecord(HANDLER_CHANNELS);
    const eventTargets: string[] = [];
    handlers['toggle-play'] = vi.fn(async () => ({ started: false, reason: 'render-active' }));
    handlers['repl-console:evaluate'] = vi.fn((_event, request) => ({
      ok: true,
      value: request.code,
    }));
    handlers['send-bsb-realtime-control-update'] = vi.fn((_event, update) => update);
    handlers['render-to-disk'] = vi.fn((_event, request) => ({
      ok: false,
      operationId: request.operationId,
      cancelled: true,
    }));
    const listeners = {
      'sync-audition-score-object-availability': vi.fn((event: { sender: string }) =>
        eventTargets.push(event.sender),
      ),
      'sync-follow-playback-state': vi.fn((event: { sender: string }) =>
        eventTargets.push(event.sender),
      ),
    };
    registerPlaybackRuntimeIpc({ ipcMain, handlers, listeners });

    await expect(ipcMain.handlers.get('toggle-play')?.({})).resolves.toEqual({
      started: false,
      reason: 'render-active',
    });
    expect(ipcMain.handlers.has('blue-live:get-status')).toBe(false);
    expect(ipcMain.handlers.get('repl-console:evaluate')?.({}, { code: '2 + 2' })).toEqual({
      ok: true,
      value: '2 + 2',
    });
    expect(ipcMain.handlers.get('send-bsb-realtime-control-update')?.({}, { value: 0.5 })).toEqual({
      value: 0.5,
    });
    expect(ipcMain.handlers.get('render-to-disk')?.({}, { operationId: 'render-1' })).toEqual({
      ok: false,
      operationId: 'render-1',
      cancelled: true,
    });
    ipcMain.listeners.get('sync-follow-playback-state')?.({ sender: 'main-renderer' }, true);
    expect(eventTargets).toEqual(['main-renderer']);
  });

  it('validates renderer controls and reports admission independently of application', async () => {
    const ipcMain = new FakeRegistrarIpcMain();
    const handlers = createHandlerRecord(HANDLER_CHANNELS);
    const route = vi.fn(
      (_event: unknown, request: RuntimeScoreControlRequest): RuntimeScoreControlResult =>
        request.sessionId === 7
          ? { status: 'applied' }
          : { status: 'unavailable', reason: 'Start Runtime Score playback first.' },
    );
    handlers[RUNTIME_SCORE_CONTROL_CHANNEL] = route;
    registerPlaybackRuntimeIpc({
      ipcMain,
      handlers,
      listeners: {
        'sync-audition-score-object-availability': vi.fn(),
        'sync-follow-playback-state': vi.fn(),
      },
    });

    const invoke = ipcMain.handlers.get(RUNTIME_SCORE_CONTROL_CHANNEL)!;
    const event = { sender: 'main-renderer' };
    const pause = { type: 'pause', sessionId: 7 } satisfies RuntimeScoreControlRequest;
    const seek = {
      type: 'seek',
      sessionId: 7,
      positionBeat: 6.125,
    } satisfies RuntimeScoreControlRequest;
    await expect(Promise.resolve(invoke(event, pause))).resolves.toEqual({ status: 'applied' });
    await expect(Promise.resolve(invoke(event, seek))).resolves.toEqual({ status: 'applied' });
    await expect(Promise.resolve(invoke(event, { type: 'pause', sessionId: 6 }))).resolves.toEqual({
      status: 'unavailable',
      reason: 'Start Runtime Score playback first.',
    });
    for (const request of [
      { type: 'seek', sessionId: 7, positionBeat: Infinity },
      { type: 'seek', sessionId: 7, positionBeat: -1 },
      { type: 'pause', sessionId: 7, handle: '17' },
      { type: 'pause', sessionId: '7' },
      { type: 'set-loop', sessionId: 7, loop: { startBeat: 4, endBeat: 4 } },
    ]) {
      await expect(Promise.resolve(invoke(event, request))).resolves.toMatchObject({
        status: 'rejected',
        reason: expect.any(String),
      });
    }
    expect(route).toHaveBeenCalledTimes(3);
    expect(route).toHaveBeenCalledWith(event, seek);
  });

  it('preserves runtime errors', () => {
    const ipcMain = new FakeRegistrarIpcMain();
    const handlers = createHandlerRecord(HANDLER_CHANNELS);
    handlers['engine:evaluate-code'] = vi.fn(() => {
      throw new Error('engine unavailable');
    });
    registerPlaybackRuntimeIpc({
      ipcMain,
      handlers,
      listeners: {
        'sync-audition-score-object-availability': vi.fn(),
        'sync-follow-playback-state': vi.fn(),
      },
    });
    expect(() => ipcMain.handlers.get('engine:evaluate-code')?.({}, 'i1 0 1')).toThrow(
      'engine unavailable',
    );
  });

  it('projects transport intent separately from applied state, ignores out-of-order status, and emits completion (T015)', async () => {
    const emitted: RuntimeScorePlaybackStatus[] = [];
    const broadcastSpy = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation((channel, payload) => {
        if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
          emitted.push(payload as RuntimeScorePlaybackStatus);
        }
      });
    try {
      const bridge = new EngineBridge({ webContents: { send: vi.fn() } } as never, 'blue-engine');
      const child = new FakeChildProcess();
      const fakeClient = new FakeEngineClient();
      const statusResponses = [
        {
          readiness: 'ready' as const,
          owner: { sessionId: 0n, generation: 9n },
          transport: 'stopped' as const,
          frame: 0n,
          positionBeat: 0,
          positionSeconds: 0,
          acceptedRevision: 0n,
          appliedRevision: 0n,
          lastDispatchError: 0,
        },
        {
          readiness: 'ready' as const,
          owner: { sessionId: 1n, generation: 9n },
          transport: 'playing' as const,
          frame: 100n,
          positionBeat: 2,
          positionSeconds: 1,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastDispatchError: 0,
        },
        // Out-of-order stale frame (50 < 100) must be ignored
        {
          readiness: 'ready' as const,
          owner: { sessionId: 1n, generation: 9n },
          transport: 'playing' as const,
          frame: 50n,
          positionBeat: 1,
          positionSeconds: 0.5,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastDispatchError: 0,
        },
        // Applied paused state arrives after admission
        {
          readiness: 'ready' as const,
          owner: { sessionId: 1n, generation: 9n },
          transport: 'paused' as const,
          frame: 120n,
          positionBeat: 2.5,
          positionSeconds: 1.25,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastCommandId: 2n,
          lastDispatchError: 0,
        },
      ];
      let statusIdx = 0;
      Object.assign(fakeClient, {
        supportsRuntimeScore: () => true,
        getRuntimeScoreStatus: vi.fn(async () => ({
          ok: true as const,
          status: statusResponses[Math.min(statusIdx++, statusResponses.length - 1)]!,
        })),
        publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
          ok: true as const,
          result: { identity: candidate.revision, code: 'admitted' as const, effectiveFrame: 0n },
        })),
        controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => ({
          ok: true as const,
          result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 100n },
        })),
      });

      const session = new EngineSession(
        { kind: 'realtime', enginePath: 'blue-engine' },
        {
          spawn: () => child as never,
          createClient: () => fakeClient as never,
          registerManifest: async () => '/tmp/ipc-runtime-test.json',
          removeManifest: async () => {},
        },
      );
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
        pollEngineState: (sessionId: number) => Promise<void>;
        handleEngineState: (snapshot: unknown, source: 'pubsub' | 'poll') => Promise<void>;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const ipcMain = new FakeRegistrarIpcMain();
      const handlers = createHandlerRecord(HANDLER_CHANNELS);
      handlers[RUNTIME_SCORE_CONTROL_CHANNEL] = (_event, request: RuntimeScoreControlRequest) =>
        bridge.runtimeScoreControl(request);
      registerPlaybackRuntimeIpc({
        ipcMain,
        handlers,
        listeners: {
          'sync-audition-score-object-availability': vi.fn(),
          'sync-follow-playback-state': vi.fn(),
        },
      });

      const startResult = await bridge.playCSD(
        '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>',
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        {
          candidate: {
            revision: 1n,
            endBeat: 4,
            tailSeconds: 0,
            tempo: [{ beat: 0, bpm: 60, linear: false }],
            events: [],
            automations: [],
          },
          startBeat: 0,
          loop: null,
          documentId: 'doc-ipc',
          isCurrent: () => true,
        },
      );
      expect(startResult).toEqual({ ok: true });
      await vi.waitFor(() => expect(emitted.length).toBeGreaterThanOrEqual(1));

      // Pause intent is admitted immediately while applied transport advances via status polls
      const invokeControl = ipcMain.handlers.get(RUNTIME_SCORE_CONTROL_CHANNEL)!;
      await expect(
        invokeControl({ sender: 'renderer' }, { type: 'pause', sessionId: 1 }),
      ).resolves.toEqual({ status: 'applied' });
      await vi.waitFor(() =>
        expect(
          emitted.some((entry) => entry.path === 'runtime' && entry.transport === 'paused'),
        ).toBe(true),
      );
      // Out-of-order frame 50 (positionBeat 1) must not appear after frame 100 (positionBeat 2)
      const runtimeFrames = emitted.filter(
        (entry): entry is Extract<RuntimeScorePlaybackStatus, { path: 'runtime' }> =>
          entry.path === 'runtime',
      );
      expect(runtimeFrames.some((entry) => entry.positionBeat === 1)).toBe(false);

      // Terminal completion reaches renderer cleanly
      await internals.handleEngineState(
        {
          state: 'stopped',
          stopReason: 'completed',
          engineCreated: true,
          running: false,
          sampleFrames: 48000,
          sampleRate: 48000,
          ksmps: 64,
          sequence: 2,
          lastError: '',
        },
        'pubsub',
      );
      expect(emitted.at(-1)).toMatchObject({
        path: 'runtime',
        sessionId: 1,
        transport: 'completed',
      });

      // Controls on completed session return unavailable
      await expect(
        invokeControl({ sender: 'renderer' }, { type: 'resume', sessionId: 1 }),
      ).resolves.toMatchObject({ status: 'unavailable' });

      await bridge.dispose();
    } finally {
      broadcastSpy.mockRestore();
    }
  });

  it.each([
    {
      label: 'unextended library',
      readiness: 'no-extension' as const,
      content: 'eligible' as const,
    },
    {
      label: 'partial mock',
      readiness: 'incompatible-extension' as const,
      content: 'eligible' as const,
    },
    { label: 'qualified host', readiness: 'ready' as const, content: 'eligible' as const },
    { label: 'held/tied note', readiness: 'ready' as const, content: 'held' as const },
    { label: 'file-backed AudioClip', readiness: 'ready' as const, content: 'audio-clip' as const },
    {
      label: 'unsupported GenericScore',
      readiness: 'ready' as const,
      content: 'generic-score' as const,
    },
  ])(
    'delivers readiness and content fallback decisions to the renderer ($label) (T033)',
    async ({ readiness, content }) => {
      const emitted: RuntimeScorePlaybackStatus[] = [];
      const broadcastSpy = vi
        .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
        .mockImplementation((channel, payload) => {
          if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
            emitted.push(payload as RuntimeScorePlaybackStatus);
          }
        });
      try {
        const data = new BlueData();
        data.getMixer().setEnabled(false);
        const instrument = new GenericInstrument();
        instrument.setText('aout oscili p5, p4\nouts aout, aout');
        data.getArrangement().addInstrument(instrument, '1');
        const roll = new PianoRoll();
        roll.setTimeBehavior(TimeBehavior.NONE);
        roll.setSubjectiveDuration(TimeDuration.beats(4));
        const note = new PianoNote();
        note.start = 0;
        note.duration = content === 'held' ? -1 : 1;
        note.initFields(roll.getFieldDefinitions());
        roll.addNote(note);
        (data.getScore()[0] as PolyObject)[0]!.push(roll);

        if (content === 'audio-clip') {
          data.getMixer().setPanningEnabled(false);
          const group = new TrackLayerGroup();
          const track = group.newLayerAt(0);
          const clip = new AudioClip();
          clip.setAudioFile('/tmp/loop.wav');
          clip.setStartTime(TimePosition.beats(0));
          clip.setSubjectiveDuration(TimeDuration.beats(2));
          track.push(clip);
          data.getScore().push(group);
        } else if (content === 'generic-score') {
          const score = new GenericScore();
          score.setScoreText('i 1 0 1 440 0.1');
          (data.getScore()[0] as PolyObject)[0]!.push(score);
        }

        const bridge = new EngineBridge({ webContents: { send: vi.fn() } } as never, 'blue-engine');
        const child = new FakeChildProcess();
        const fakeClient = new FakeEngineClient();
        Object.assign(fakeClient, {
          supportsRuntimeScore: () => true,
          getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
            ok: true as const,
            status: {
              readiness,
              owner: owner ?? { sessionId: 0n, generation: 14n },
              transport: 'stopped' as const,
              frame: 0n,
              positionBeat: 0,
              positionSeconds: 0,
              acceptedRevision: 0n,
              appliedRevision: 0n,
              lastDispatchError: 0,
            },
          })),
          publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
            ok: true as const,
            result: { identity: candidate.revision, code: 'admitted' as const, effectiveFrame: 0n },
          })),
          controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => ({
            ok: true as const,
            result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 0n },
          })),
        });
        const session = new EngineSession(
          { kind: 'realtime', enginePath: 'blue-engine' },
          {
            spawn: () => child as never,
            createClient: () => fakeClient as never,
            registerManifest: async () => '/tmp/ipc-t033.json',
            removeManifest: async () => {},
          },
        );
        await session.spawn();
        await session.awaitReady();
        const internals = bridge as unknown as {
          startEngine: () => Promise<{ ok: boolean }>;
          activeSession: EngineSession;
        };
        internals.startEngine = vi.fn(async () => ({ ok: true }));
        internals.activeSession = session;

        const prepared = prepareRuntimeScore(data);
        if (!prepared.eligible) {
          bridge.sendRuntimeScoreFallback('doc-matrix', prepared.reason);
          expect(fakeClient.startCallCount).toBe(0);
          expect(emitted.at(-1)).toMatchObject({
            path: 'static',
            documentId: 'doc-matrix',
            reason: prepared.reason,
          });
          await bridge.dispose();
          return;
        }

        const res = await bridge.playCSD(
          prepared.startup.csdText,
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          {
            candidate: {
              revision: 1n,
              endBeat: prepared.endBeat,
              tailSeconds: prepared.tailSeconds,
              tempo: prepared.tempo,
              events: prepared.events.map(({ startBeat, endBeat, pfields }, idx) => ({
                startBeat,
                endBeat,
                pfields,
                key: BigInt(idx + 1),
              })),
              automations: [],
            },
            startBeat: prepared.startBeat,
            loop: null,
            documentId: 'doc-matrix',
            isCurrent: () => true,
          },
        );

        if (readiness === 'ready') {
          expect(res).toEqual({ ok: true });
          expect(bridge.hasRuntimeScorePlayback()).toBe(true);
          await bridge.dispose();
        } else {
          expect(res.ok).toBe(false);
          expect(res.runtimeFallbackReason).toBeTruthy();
          expect(fakeClient.startCallCount).toBe(0);
          expect(child.killed).toBe(true);
          bridge.sendRuntimeScoreFallback('doc-matrix', res.runtimeFallbackReason!);
          expect(emitted.at(-1)).toMatchObject({
            path: 'static',
            documentId: 'doc-matrix',
            reason: res.runtimeFallbackReason,
          });
        }
      } finally {
        broadcastSpy.mockRestore();
      }
    },
  );

  it('routes explicit seek without changing Score revision and projects controlFailure without failing appliedRevision (T051)', async () => {
    const emitted: RuntimeScorePlaybackStatus[] = [];
    const broadcastSpy = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation((channel, payload) => {
        if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
          emitted.push(payload as RuntimeScorePlaybackStatus);
        }
      });
    try {
      const bridge = new EngineBridge({ webContents: { send: vi.fn() } } as never, 'blue-engine');
      const child = new FakeChildProcess();
      const fakeClient = new FakeEngineClient();
      const controls: RuntimeScoreControl[] = [];
      Object.assign(fakeClient, {
        supportsRuntimeScore: () => true,
        getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
          ok: true as const,
          status: {
            readiness: 'ready' as const,
            owner: owner ?? { sessionId: 0n, generation: 15n },
            transport: 'playing' as const,
            frame: 40n,
            positionBeat: 4,
            positionSeconds: 4,
            acceptedRevision: 2n,
            appliedRevision: 2n,
            lastDispatchError: 0,
          },
        })),
        publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
          ok: true as const,
          result: { identity: candidate.revision, code: 'applied' as const, effectiveFrame: 40n },
        })),
        controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => {
          controls.push(control);
          return {
            ok: true as const,
            result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 40n },
          };
        }),
      });
      const session = new EngineSession(
        { kind: 'realtime', enginePath: 'blue-engine' },
        {
          spawn: () => child as never,
          createClient: () => fakeClient as never,
          registerManifest: async () => '/tmp/ipc-t051.json',
          removeManifest: async () => {},
        },
      );
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const ipcMain = new FakeRegistrarIpcMain();
      const handlers = createHandlerRecord(HANDLER_CHANNELS);
      handlers[RUNTIME_SCORE_CONTROL_CHANNEL] = (_event, request: RuntimeScoreControlRequest) =>
        bridge.runtimeScoreControl(request);
      registerPlaybackRuntimeIpc({
        ipcMain,
        handlers,
        listeners: {
          'sync-audition-score-object-availability': vi.fn(),
          'sync-follow-playback-state': vi.fn(),
        },
      });

      await expect(
        bridge.playCSD(
          '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>',
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          {
            candidate: {
              revision: 2n,
              endBeat: 8,
              tailSeconds: 0,
              tempo: [{ beat: 0, bpm: 60, linear: false }],
              events: [],
              automations: [],
            },
            startBeat: 0,
            loop: null,
            documentId: 'doc-t051-ipc',
            isCurrent: () => true,
          },
        ),
      ).resolves.toEqual({ ok: true });

      const invokeControl = ipcMain.handlers.get(RUNTIME_SCORE_CONTROL_CHANNEL)!;
      await expect(
        invokeControl({ sender: 'renderer' }, { type: 'seek', sessionId: 1, positionBeat: 0 }),
      ).resolves.toEqual({ status: 'applied' });
      expect(controls.at(-1)).toMatchObject({ kind: 'seek', positionBeat: 0 });

      bridge.reportRuntimeScoreControlFailure(1, 'Loop window rejected');
      const failureStatus = emitted.at(-1);
      expect(failureStatus).toMatchObject({
        path: 'runtime',
        sessionId: 1,
        appliedRevision: 2,
        controlFailure: 'Loop window rejected',
      });
      expect(
        failureStatus?.path === 'runtime' ? failureStatus.diagnostic : undefined,
      ).toBeUndefined();

      // A subsequent admitted seek clears controlFailure
      await expect(
        invokeControl({ sender: 'renderer' }, { type: 'seek', sessionId: 1, positionBeat: 3 }),
      ).resolves.toEqual({ status: 'applied' });
      await vi.waitFor(() => {
        const latest = emitted.at(-1);
        expect(latest?.path === 'runtime' ? latest.controlFailure : 'present').toBeUndefined();
      });

      await bridge.dispose();
    } finally {
      broadcastSpy.mockRestore();
    }
  });
});

it('fences audition and apply attempts by sender, project and renderer caller', () => {
  const sender = new EventEmitter() as WebContents;
  const event = { sender } as IpcMainInvokeEvent;
  const gate = createAudioAttemptGate(
    (e) => e.sender === sender,
    () => ({ documentId: 'doc', sessionId: 5 }),
  );
  const request = { attemptId: 3, callerId: 'editor', sessionId: 5, documentId: 'doc' };
  expect(gate({} as IpcMainInvokeEvent, request)).toBe(false);
  expect(gate(event, { ...request, sessionId: 4 })).toBe(false);
  expect(gate(event, request)).toBe(true);
  expect(gate(event, request)).toBe(false);
  expect(gate(event, { ...request, attemptId: 2 })).toBe(false);
  expect(gate(event, { ...request, callerId: 'other' })).toBe(true);
});

describe('audition dispatch during exclusive startup', () => {
  const event = { sender: { id: 11 } } as IpcMainInvokeEvent;
  const other = { sender: { id: 12 } } as IpcMainInvokeEvent;
  const request = {
    documentId: 'doc',
    sessionId: 4,
    callerId: 'editor',
    attemptId: 1,
    operation: 'exclusive' as const,
    target: { timelineIds: ['note'] },
  };
  function setup() {
    const project = { documentId: 'doc', sessionId: 4, revision: 5, data: new BlueData() };
    const handoff = createDeferred<void>();
    const released = createDeferred<void>();
    const start = vi.fn(() => true);
    const deps = {
      allowed: () => true,
      read: () => project,
      available: vi.fn(() => true),
      canYield: () => true,
      confirm: vi.fn(async () => true),
      render: vi.fn(async (_target: unknown, current: () => boolean) => {
        handoff.resolve();
        await released.promise;
        return current() && start();
      }),
      shared: vi.fn(async () => ({
        disposition: 'superseded' as const,
        attemptId: 2,
        requestId: null,
      })),
      stop: vi.fn(async () => {}),
    };
    return { ...createAuditionDispatcher(deps), deps, handoff, released, start };
  }

  it('honors external Stop while the approved audition waits for Project Audio to close', async () => {
    const { dispatch, stop, deps, handoff, released, start } = setup();
    const pending = dispatch(event, request);
    await handoff.promise;
    await stop();
    expect(deps.stop).toHaveBeenCalledOnce();
    released.resolve();
    await expect(pending).resolves.toMatchObject({ disposition: 'cancelled' });
    expect(start).not.toHaveBeenCalled();
  });

  it.each(['pending start', 'previous engine', 'project change'] as const)(
    'revokes Play project across %s before opening a new session',
    async (where) => {
      const { restart, stop, deps } = setup();
      const closing = createDeferred<void>();
      const pending = createDeferred<boolean>();
      const start = vi.fn(async () => true);
      if (where !== 'pending start') deps.stop.mockReturnValueOnce(closing.promise);
      const result = restart({
        pending: where === 'pending start' ? pending.promise : null,
        join: () => null,
        needsStop: () => true,
        start,
      });
      if (where === 'project change') deps.read().sessionId++;
      else await stop();
      pending.resolve(true);
      closing.resolve();
      await expect(result).resolves.toBe(false);
      expect(start).not.toHaveBeenCalled();
    },
  );

  it('revokes ordinary Score startup and its failure reporting on Stop', async () => {
    const { captureStart, stop } = setup();
    const current = captureStart();
    expect(current()).toBe(true);
    const stopping = stop();
    expect(current()).toBe(false);
    await stopping;
    expect(captureStart()()).toBe(true);
  });

  it('starts the Score after its own handoff stop completes', async () => {
    const { restart, deps } = setup();
    const start = vi.fn(async (current: () => boolean) => current());
    await expect(
      restart({ pending: null, join: () => null, needsStop: () => true, start }),
    ).resolves.toBe(true);
    expect(deps.stop).toHaveBeenCalledOnce();
    expect(start).toHaveBeenCalledOnce();
  });

  it('dismisses a stale confirmation when Stop arrives before approval', async () => {
    const { dispatch, stop, deps } = setup();
    const approval = createDeferred<boolean>();
    deps.confirm.mockReturnValueOnce(approval.promise);
    const pending = dispatch(event, request);
    await stop();
    approval.resolve(true);
    await expect(pending).resolves.toMatchObject({ disposition: 'cancelled' });
    expect(deps.render).not.toHaveBeenCalled();
  });

  it.each(['start', 'exclusive'] as const)(
    'keeps an approved render when a later %s is unavailable',
    async (operation) => {
      const { dispatch, deps, handoff, released, start } = setup();
      const pending = dispatch(event, request);
      await handoff.promise;
      // During device release the engine has no active render yet.
      await expect(dispatch(other, { ...request, operation })).resolves.toMatchObject({
        disposition: 'unavailable',
      });
      deps.available.mockReturnValue(false);
      await expect(dispatch(event, { ...request, operation, attemptId: 2 })).resolves.toMatchObject(
        { disposition: 'unavailable' },
      );
      released.resolve();
      await expect(pending).resolves.toMatchObject({ disposition: 'accepted' });
      expect(start).toHaveBeenCalledOnce();
      expect(deps.confirm).toHaveBeenCalledOnce();
      expect(deps.shared).not.toHaveBeenCalled();
    },
  );

  it('only accepts a targeted cancel from the owner during preparation', async () => {
    const { dispatch, handoff, released, start } = setup();
    const pending = dispatch(event, request);
    await handoff.promise;
    const cancel = { ...request, operation: 'cancel' as const, targetAttemptId: 1, attemptId: 2 };
    await expect(dispatch(other, cancel)).resolves.toMatchObject({ disposition: 'superseded' });
    await expect(dispatch(event, { ...cancel, sessionId: 5 })).resolves.toMatchObject({
      disposition: 'superseded',
    });
    await expect(dispatch(event, { ...cancel, targetAttemptId: 9 })).resolves.toMatchObject({
      disposition: 'superseded',
    });
    await expect(dispatch(event, { ...cancel, attemptId: 3 })).resolves.toMatchObject({
      disposition: 'cancelled',
    });
    released.resolve();
    await expect(pending).resolves.toMatchObject({ disposition: 'cancelled' });
    expect(start).not.toHaveBeenCalled();
  });

  it('keeps the approved replacement when the old confirmation settles late', async () => {
    const { dispatch, deps, handoff, released } = setup();
    const old = createDeferred<boolean>();
    deps.confirm.mockReturnValueOnce(old.promise);
    const first = dispatch(event, request);
    const next = dispatch(event, { ...request, attemptId: 2 });
    await handoff.promise;
    old.resolve(true);
    await expect(first).resolves.toMatchObject({ disposition: 'cancelled' });
    released.resolve();
    await expect(next).resolves.toMatchObject({ disposition: 'accepted' });
    expect(deps.render).toHaveBeenCalledOnce();
  });

  it('reports a genuine exclusive render failure for a request that is still current', async () => {
    const { dispatch, deps } = setup();
    deps.render.mockResolvedValueOnce(false);
    await expect(dispatch(event, request)).resolves.toMatchObject({
      disposition: 'rejected',
      reason: expect.stringContaining('Check the Output panel'),
    });
  });
});
