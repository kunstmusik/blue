import type {
  EngineMeterListener,
  RuntimeScoreSharedCandidate,
  RuntimeScoreSharedControl,
  RuntimeScoreSharedSnapshot,
} from '@blue/engine-client';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { MeterBindingMapPayload } from '../shared/meter-types';
import { EngineBridge } from './engine-bridge';
import type { EngineRuntimeService } from './engine-runtime';
import { EngineSession } from './engine-session';
import {
  FakeChildProcess,
  FakeEngineClient,
  FakeProcessRegistry,
} from './engine-session.test-support';
import { ProjectAudioCoordinator } from './project-audio-coordinator';
import { makeProjectAudioHost, parkedProjectAudio } from '../test-support/project-audio';
import * as workbenchWindowHost from './workbench-window-host';

vi.mock('electron', () => ({
  BrowserWindow: class BrowserWindow {},
  dialog: { showErrorBox: vi.fn() },
}));

vi.mock('./render-command', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./render-command')>()),
  writeTempCsdSnapshot: vi.fn(async () => null),
}));

const meterBindingMap = {
  nchnls: 2,
  entries: [{ kind: 'master', csdKey: 'Master', stripId: 'master', displayName: 'Master' }],
} satisfies MeterBindingMapPayload;

const testCsd = '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments></CsoundSynthesizer>';

const meterReading = {
  sequence: 1,
  nchnls: 2,
  channels: [{ csdKey: 'Master', rms: [0.3, 0.2], peak: [0.8, 0.6] }],
};

function fakeSharedSession() {
  const child = new FakeChildProcess();
  const unsubscribe = vi.fn();
  let listener: EngineMeterListener | undefined;
  const host = makeProjectAudioHost(parkedProjectAudio({ sessionId: 0n, generation: 1n }, 0n));
  const client = Object.assign(new FakeEngineClient(), {
    onEngineMeters: vi.fn((next: EngineMeterListener) => {
      listener = next;
      return unsubscribe;
    }),
    supportsRuntimeScoreShared: () => true,
    getRuntimeScoreSharedSnapshot: async () => ({ ok: true, snapshot: await host.read() }),
    publishRuntimeScoreShared: async (candidate: RuntimeScoreSharedCandidate) => {
      host.patch({
        owner: candidate.owner,
        acceptedRevision: candidate.revision,
        appliedRevision: candidate.revision,
      });
      return { ok: true, result: { code: 'applied' } };
    },
    controlRuntimeScoreShared: async (command: RuntimeScoreSharedControl) => ({
      ok: true,
      result: await host.control(command),
    }),
  });
  return {
    child,
    client,
    unsubscribe,
    // Keep the captured callback so tests can deliver a frame from a retired session.
    frame: (sequence: number) => listener?.({ ...meterReading, sequence }),
  };
}

function fixture() {
  const sessions: ReturnType<typeof fakeSharedSession>[] = [];
  const registry = new FakeProcessRegistry();
  const runtime = {
    probe: vi.fn(async () => ({
      ok: true,
      selection: { executablePath: '/bin/blue-engine' },
      report: {
        engine: { features: ['mixer-metering-v1'] },
        csound: { runtimeScoreHost: 'available' },
      },
    })),
  } as unknown as EngineRuntimeService;
  const bridge = new EngineBridge(
    windowStub(),
    undefined,
    undefined,
    undefined,
    'realtime',
    runtime,
    {
      createSession: (request) => {
        const host = fakeSharedSession();
        sessions.push(host);
        return new EngineSession(request, {
          spawn: () => host.child as never,
          createClient: () => host.client as never,
          registerManifest: (manifest) => registry.registerEngineProcess(manifest),
          removeManifest: (record) => registry.removeEngineProcessRecord(record),
        });
      },
    },
  );
  const start = (generation: bigint, signal?: AbortSignal) =>
    bridge.startSharedPlayback({
      csd: testCsd,
      meterBindingMap,
      startup: {
        sessionId: generation,
        isCurrent: () => !signal?.aborted,
        prepare: (_initial, owner) => ({
          owner,
          expectedAppliedRevision: 0n,
          revision: 1n,
          endBeat: 8,
          tailSeconds: 0,
          tempo: [{ beat: 0, bpm: 60, linear: false }],
          events: [],
          automations: [],
          trackKeys: [],
          scoreTrackKeys: [],
          scoreOrder: [],
        }),
      },
    });
  return { bridge, sessions, start };
}

function windowStub() {
  return { webContents: { send: vi.fn() } } as never;
}

function controlHeader(native: RuntimeScoreSharedSnapshot, commandId: bigint) {
  return {
    owner: native.owner,
    requiredAppliedRevision: native.appliedRevision,
    runToken: native.runToken,
    commandId,
  };
}

describe('shared engine meters', () => {
  it.each(['renderOnPlay', 'alwaysOn'] as const)(
    'follows the graph lifetime during Stop and Audio Off with %s',
    async (lifetime) => {
      const broadcast = vi
        .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
        .mockImplementation(() => {});
      const { bridge, sessions, start } = fixture();
      const coordinator = new ProjectAudioCoordinator({
        start: ({ generation, signal }) => start(generation, signal),
      });
      try {
        coordinator.setProject('project', lifetime);
        const fence = { documentId: 'project', generation: coordinator.snapshot().generation };
        const parked = (await coordinator.acquire(fence))!.native!;
        const session = sessions[0]!;
        const exit = bridge.getActiveSession()!.awaitExit();
        const play = { ...controlHeader(parked, 1n), kind: 'play', positionBeat: 0 } as const;
        await coordinator.control(fence, play);
        session.frame(1);
        expect(broadcast).toHaveBeenCalledWith('meter-binding-map', meterBindingMap);
        expect(broadcast).toHaveBeenCalledWith('meter-frame', meterReading);

        const stop = {
          ...controlHeader(coordinator.snapshot().native!, 2n),
          kind: 'stop',
        } as const;
        await expect(coordinator.stop(fence, stop)).resolves.toMatchObject({
          result: { code: 'applied' },
        });
        if (lifetime === 'alwaysOn') {
          expect(coordinator.snapshot().native?.transport).toBe('stopped');
          expect(broadcast).not.toHaveBeenCalledWith('meter-reset', {});
          session.frame(2);
          expect(broadcast).toHaveBeenLastCalledWith('meter-frame', {
            ...meterReading,
            sequence: 2,
          });
          await expect(coordinator.audioOff(fence)).resolves.toBe(true);
        }
        await exit;

        expect(session.unsubscribe).toHaveBeenCalledOnce();
        expect(broadcast).toHaveBeenLastCalledWith('meter-reset', {});
        session.frame(3);
        expect(broadcast).toHaveBeenLastCalledWith('meter-reset', {});
      } finally {
        await bridge.dispose();
        broadcast.mockRestore();
      }
    },
  );

  it('clears meters on an unexpected exit and ignores that session’s late frames and stop completion', async () => {
    const broadcast = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation(() => {});
    const { bridge, sessions, start } = fixture();
    try {
      const oldHandle = await start(1n);
      const old = sessions[0]!;
      old.frame(1);
      let finishStop!: (result: { ok: boolean; message: string }) => void;
      const oldStop = new Promise<{ ok: boolean; message: string }>((resolve) => {
        finishStop = resolve;
      });
      const pendingStop = vi.spyOn(old.client, 'stop').mockReturnValueOnce(oldStop);
      const disposing = oldHandle.dispose();
      expect(pendingStop).toHaveBeenCalledOnce();
      const exit = bridge.getActiveSession()!.awaitExit();
      old.child.emitExit(1);
      await exit;
      expect(old.unsubscribe).toHaveBeenCalledOnce();
      expect(broadcast).toHaveBeenLastCalledWith('meter-reset', {});

      await start(2n);
      const current = sessions[1]!;
      current.frame(1);
      old.frame(10);
      finishStop({ ok: true, message: '' });
      await disposing;

      expect(bridge.getClient()).toBe(current.client);
      expect(current.unsubscribe).not.toHaveBeenCalled();
      expect(broadcast.mock.calls.filter(([channel]) => channel === 'meter-reset')).toHaveLength(1);
      expect(broadcast).toHaveBeenLastCalledWith('meter-frame', meterReading);
    } finally {
      await bridge.dispose();
      broadcast.mockRestore();
    }
  });

  it('clears ordinary playback meters once when the performance completes', async () => {
    const broadcast = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation(() => {});
    const { bridge, sessions } = fixture();
    try {
      await expect(
        bridge.playCSD(testCsd, undefined, undefined, undefined, [], meterBindingMap),
      ).resolves.toEqual({ ok: true });
      const session = sessions[0]!;
      const exit = bridge.getActiveSession()!.awaitExit();
      session.frame(1);
      expect(broadcast).toHaveBeenLastCalledWith('meter-frame', meterReading);

      const state = session.client.currentState;
      session.client.emitState({
        ...state,
        state: 'stopped',
        running: false,
        stopReason: 'completed',
        sequence: state.sequence + 1,
      });
      await exit;
      session.frame(2);
      expect(session.unsubscribe).toHaveBeenCalledOnce();
      expect(broadcast.mock.calls.filter(([channel]) => channel.startsWith('meter-'))).toEqual([
        ['meter-binding-map', meterBindingMap],
        ['meter-frame', meterReading],
        ['meter-reset', {}],
      ]);
    } finally {
      await bridge.dispose();
      broadcast.mockRestore();
    }
  });
});
