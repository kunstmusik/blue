import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { afterAll, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import type {
  EngineStateSnapshot,
  MixerRevisionStatus,
  RuntimeScoreCandidate,
  RuntimeScoreControl,
  RuntimeScoreOwner,
} from '@blue/engine-client';
import {
  AudioClip,
  BlueData,
  CurveType,
  Effect,
  GenericInstrument,
  GenericScore,
  Parameter,
  PianoNote,
  PianoRoll,
  PolyObject,
  TimeBehavior,
  TimeDuration,
  TimePosition,
  TrackLayerGroup,
  describeLiveMixerEffect,
  prepareRuntimeScore,
} from '@blue/data';
import { EngineBridge, parseCSD, type RuntimeScoreClipsObservation } from './engine-bridge';
import { RuntimeScoreFixedChannels } from './runtime-score-candidate';
import { preflightSharedPlayback, RuntimeScorePublisher } from './runtime-score-publication';
import * as renderCommand from './render-command';
import { applyRuntimeChannelValuesBatch } from './project-runtime-reconciliation';
import type { EngineRuntimeService } from './engine-runtime';
import { createDeferred } from './project-history-test-support';
import { EngineSession, type EngineSessionCreationRequest } from './engine-session';
import { mixerEffectIdentity } from './live-mixer-project';
import type { LiveMixerStartup } from './live-mixer-reconciliation';
import * as workbenchWindowHost from './workbench-window-host';
import { RUNTIME_SCORE_STATUS_CHANNEL } from '../shared/runtime-score-playback';
import {
  FakeChildProcess,
  FakeEngineClient,
  FakeProcessRegistry,
} from './engine-session.test-support';

const { showErrorBox } = vi.hoisted(() => ({ showErrorBox: vi.fn() }));

vi.mock('electron', () => ({
  BrowserWindow: class BrowserWindow {},
  dialog: { showErrorBox },
}));

afterAll(renderCommand.cleanupTempCsdSnapshots);

function windowStub() {
  return { webContents: { send: vi.fn() } } as never;
}

describe('shared playback preflight', () => {
  const format = { sampleRate: 48_000, ksmps: 64, channels: 2, zeroDbFS: 1 };
  const options = {
    handshake: true,
    engine: { readiness: 'ready' as const, format },
    realtime: format,
  };

  it('reports old sidecars and unavailable output distinctly', () => {
    expect(preflightSharedPlayback({ ...options, handshake: false })).toMatchObject({
      code: 'protocol',
    });
    expect(
      preflightSharedPlayback({
        ...options,
        engine: { ...options.engine, readiness: 'unavailable-device' },
      }),
    ).toMatchObject({ code: 'device' });
    expect(preflightSharedPlayback(options)).toEqual({ eligible: true });
  });

  it('accepts other realtime formats and detects a different compiled format', () => {
    const alternate = { ...format, sampleRate: 96_000, ksmps: 1 };
    expect(
      preflightSharedPlayback({
        ...options,
        realtime: alternate,
        engine: { ...options.engine, format: alternate },
      }),
    ).toEqual({ eligible: true });
    expect(preflightSharedPlayback({ ...options, realtime: alternate })).toMatchObject({
      code: 'profile',
    });
  });

  it.each([65, 128, 256])('accepts a stock Csound layout with %i outputs', (channels) => {
    expect(preflightSharedPlayback({ ...options, realtime: { ...format, channels } })).toEqual({
      eligible: true,
    });
  });

  it.each([
    [257, 64],
    [128, 16777216],
  ])('declines unsafe Csound buffers (%i channels, ksmps %i)', (channels, ksmps) => {
    const realtime = { ...format, channels, ksmps };
    expect(
      preflightSharedPlayback({
        ...options,
        engine: { ...options.engine, format: realtime },
        realtime,
      }),
    ).toMatchObject({ code: 'profile' });
  });

  it('preserves ordinary playback on an unsupported compiled program or ABI', () => {
    expect(
      preflightSharedPlayback({
        ...options,
        engine: { ...options.engine, readiness: 'incompatible-runtime' },
      }),
    ).toMatchObject({ code: 'runtime' });
    expect(
      preflightSharedPlayback({
        ...options,
        engine: { ...options.engine, readiness: 'unsupported-program' },
      }),
    ).toMatchObject({ code: 'program' });
  });
});

it('ignores CSD tag examples in a generated file header', () => {
  const result = parseCSD(
    [
      '; Add flags before <CsInstruments> in the generated file.',
      '; <CsOptions>',
      '; -n',
      '; </CsOptions>',
      '<CsoundSynthesizer>',
      '<CsOptions>-odac</CsOptions>',
      '<CsInstruments>',
      'sr = 44100',
      '</CsInstruments>',
      '<CsScore>f 0 1</CsScore>',
      '</CsoundSynthesizer>',
    ].join('\n'),
  );
  expect(result).toEqual({ orchestra: 'sr = 44100', score: 'f 0 1', options: ['-odac'] });
});

describe('EngineBridge runtime selection and lifecycle', () => {
  beforeEach(() => showErrorBox.mockClear());

  it('flushes fixed startup values before automation definitions in authored order', async () => {
    const parameters = ['first', 'automated', 'last'].map((name) => {
      const parameter = new Parameter();
      parameter.setCompilationVarName(name);
      parameter.setFixedValue(0.5);
      return parameter;
    });
    parameters[1]!.setPoints([
      { time: 0, value: 0.1 },
      { time: 4, value: 0.9 },
    ]);
    parameters[1]!.setAutomationEnabled(true);
    const inactivePoints = vi.spyOn(parameters[0]!, 'getPoints');
    const order: string[] = [];
    const client = {
      clearAutomations: async () => ({ ok: true, message: '' }),
      setChannels: async (entries: readonly { name: string; value: number }[]) => {
        order.push(...entries.map((entry) => entry.name));
        return { ok: true, message: '' };
      },
      createAutomation: async (name: string) => {
        order.push(name);
        return { ok: true, message: '' };
      },
    };
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    await (
      bridge as unknown as {
        sendAutomationDefinitions(client: unknown, parameters: Parameter[]): Promise<void>;
      }
    ).sendAutomationDefinitions(client, parameters);
    expect(order).toEqual(['first', 'automated', 'last']);
    expect(inactivePoints).not.toHaveBeenCalled();
    inactivePoints.mockRestore();
  });

  it.each([true, false])(
    'batches fixed startup channels with legacy fallback (batch succeeds: %s)',
    async (batchOk) => {
      const bridge = new EngineBridge(windowStub(), 'blue-engine');
      const parameters = Array.from({ length: 300 }, (_, i) => {
        const parameter = new Parameter();
        parameter.setCompilationVarName(`channel_${i}`);
        parameter.setFixedValue(i / 300);
        return parameter;
      });
      const client = {
        clearAutomations: vi.fn(async () => ({ ok: true, message: '' })),
        setChannels: vi.fn(async (_entries: readonly { name: string; value: number }[]) => ({
          ok: batchOk,
          message: batchOk ? '' : 'unsupported',
        })),
        createChannel: vi.fn(async () => ({ ok: true, message: '' })),
        setChannel: vi.fn(async () => ({ ok: true, message: '' })),
      };
      await (
        bridge as unknown as {
          sendAutomationDefinitions(client: unknown, parameters: Parameter[]): Promise<void>;
        }
      ).sendAutomationDefinitions(client, parameters);
      expect(client.setChannels.mock.calls.map(([entries]) => entries.length)).toEqual([256, 44]);
      expect(client.createChannel).toHaveBeenCalledTimes(batchOk ? 0 : 300);
      expect(client.setChannel).not.toHaveBeenCalled();
      expect(
        client.setChannels.mock.calls.flatMap(([entries]) => entries).map((entry) => entry.name),
      ).toEqual(parameters.map((p) => p.getCompilationVarName()));
    },
  );

  it('coalesces all interleaved startup fixed channels and batches automated definitions when supported', async () => {
    const parameters = ['fixed_0', 'auto_0', 'fixed_1', 'auto_1'].map((name) => {
      const parameter = new Parameter();
      parameter.setCompilationVarName(name);
      parameter.setFixedValue(0.5);
      return parameter;
    });
    for (const idx of [1, 3]) {
      parameters[idx]!.setPoints([
        { time: 0, value: 0.1 },
        { time: 4, value: 0.9 },
      ]);
      parameters[idx]!.setAutomationEnabled(true);
    }

    const client = {
      clearAutomations: vi.fn(async () => ({ ok: true, message: '' })),
      setChannels: vi.fn(async (_entries: readonly { name: string; value: number }[]) => ({
        ok: true,
        message: '',
      })),
      createChannel: vi.fn(async () => ({ ok: true, message: '' })),
      setChannel: vi.fn(async () => ({ ok: true, message: '' })),
      createAutomations: vi.fn(async (_entries: readonly { name: string }[]) => ({
        ok: true,
        ids: [1, 2],
      })),
      createAutomation: vi.fn(async () => ({ ok: true, message: '' })),
    };

    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    await (
      bridge as unknown as {
        sendAutomationDefinitions(client: unknown, parameters: Parameter[]): Promise<void>;
      }
    ).sendAutomationDefinitions(client, parameters);

    expect(client.setChannels).toHaveBeenCalledTimes(1);
    expect(client.setChannels.mock.calls[0]?.[0]).toEqual([
      { name: 'fixed_0', value: 0.5 },
      { name: 'fixed_1', value: 0.5 },
    ]);
    expect(client.createAutomations).toHaveBeenCalledTimes(1);
    expect(client.createAutomations.mock.calls[0]?.[0].map((entry) => entry.name)).toEqual([
      'auto_0',
      'auto_1',
    ]);
    expect(client.createAutomation).not.toHaveBeenCalled();

    // Rejecting createAutomations falls back cleanly to per-item createAutomation.
    client.createAutomations.mockResolvedValueOnce({
      ok: false,
      message: 'unsupported',
    } as never);
    await (
      bridge as unknown as {
        sendAutomationDefinitions(client: unknown, parameters: Parameter[]): Promise<void>;
      }
    ).sendAutomationDefinitions(client, parameters);
    expect(client.createAutomation).toHaveBeenCalledTimes(2);
  });

  it('batches syncAutomationParameters via updateAutomations with missing-channel fallback and disable restore', async () => {
    const p1 = new Parameter();
    p1.setCompilationVarName('auto_0');
    p1.setAutomationEnabled(true);
    p1.setPoints([
      { time: 0, value: 0.1 },
      { time: 2, value: 0.9 },
    ]);

    const p2 = new Parameter();
    p2.setCompilationVarName('auto_1');
    p2.setAutomationEnabled(true);
    p2.setPoints([
      { time: 0, value: 0.2 },
      { time: 2, value: 0.8 },
    ]);

    const pDisabled = new Parameter();
    pDisabled.setCompilationVarName('fixed_0');
    pDisabled.setFixedValue(0.42);
    pDisabled.setAutomationEnabled(false);

    const client = {
      updateAutomations: vi.fn(async (_entries: readonly { name: string }[]) => ({
        ok: true,
        message: '',
      })),
      updateAutomation: vi.fn(async () => ({ ok: true, message: '' })),
      createAutomation: vi.fn(async (_name: string) => ({ ok: true, message: '' })),
      deleteAutomation: vi.fn(async () => ({ ok: true, message: '' })),
      setChannel: vi.fn(async () => ({ ok: true, message: '' })),
      createChannel: vi.fn(async () => ({ ok: true, message: '' })),
    };

    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    (bridge as unknown as { activeSession: { getClient: () => typeof client } }).activeSession = {
      getClient: () => client,
    };

    await bridge.syncAutomationParameters([p1, p2, pDisabled]);

    expect(client.updateAutomations).toHaveBeenCalledTimes(1);
    expect(client.updateAutomations.mock.calls[0]?.[0].map((e) => e.name)).toEqual([
      'auto_0',
      'auto_1',
    ]);
    expect(client.updateAutomation).not.toHaveBeenCalled();
    expect(client.deleteAutomation).toHaveBeenCalledWith('fixed_0');
    expect(client.setChannel).toHaveBeenCalledWith('fixed_0', 0.42);

    // Fallback when one entry in updateAutomations is newly enabled (AUTOMATION_NOT_FOUND)
    client.updateAutomations.mockResolvedValueOnce({
      ok: false,
      message: '[AUTOMATION_NOT_FOUND] no automation for channel',
    });
    client.updateAutomation.mockResolvedValueOnce({ ok: true, message: '' }).mockResolvedValueOnce({
      ok: false,
      message: '[AUTOMATION_NOT_FOUND] no automation for channel',
    });
    await bridge.syncAutomationParameters([p1, p2]);
    expect(client.updateAutomation).toHaveBeenCalledTimes(2);
    expect(client.createAutomation).toHaveBeenCalledTimes(1);
    expect(client.createAutomation.mock.calls[0]?.[0]).toBe('auto_1');
  });

  it('skips stale batch fallback for channels superseded by a newer automation edit', async () => {
    vi.useFakeTimers();
    try {
      const makeParam = (varName: string, value: number) => {
        const param = new Parameter();
        param.setCompilationVarName(varName);
        param.setAutomationEnabled(true);
        param.setPoints([
          { time: 0, value },
          { time: 2, value },
        ]);
        return param;
      };

      const oldA = makeParam('auto_0', 0.1);
      const oldB = makeParam('auto_1', 0.2);
      const newerA = makeParam('auto_0', 0.9);

      let resolveBatch!: (value: { ok: boolean; message: string }) => void;
      const client = {
        updateAutomations: vi.fn(
          () =>
            new Promise<{ ok: boolean; message: string }>((resolve) => {
              resolveBatch = resolve;
            }),
        ),
        updateAutomation: vi.fn(
          async (
            _name: string,
            _curve: number,
            _enabled: boolean,
            _resolutionDecimal: string,
            _points: Array<{ time: number; value: number }>,
          ) => ({ ok: true, message: '' }),
        ),
        createAutomation: vi.fn(async () => ({ ok: true, message: '' })),
        deleteAutomation: vi.fn(async () => ({ ok: true, message: '' })),
        setChannel: vi.fn(async () => ({ ok: true, message: '' })),
        createChannel: vi.fn(async () => ({ ok: true, message: '' })),
      };

      const bridge = new EngineBridge(windowStub(), 'blue-engine');
      (bridge as unknown as { activeSession: { getClient: () => typeof client } }).activeSession = {
        getClient: () => client,
      };

      // Hold the older batch open while a newer value (0.9) arrives for auto_0.
      const batchPromise = bridge.syncAutomationParameters([oldA, oldB]);
      await bridge.syncAutomationParameter(newerA, undefined, { coalesce: false });

      resolveBatch({ ok: false, message: 'batch failed' });
      await batchPromise;

      // Only the newer edit (0.9) ran for auto_0; stale fallback (0.1) never ran for auto_0,
      // while non-superseded sibling auto_1 still fell back cleanly.
      expect(
        client.updateAutomation.mock.calls.map(([name, , , , points]) => [name, points[0]?.value]),
      ).toEqual([
        ['auto_0', 0.9],
        ['auto_1', 0.2],
      ]);

      // Also guard when the newer edit is still coalesced on a timer when the old batch fails.
      client.updateAutomation.mockClear();
      let rejectBatch!: (err: Error) => void;
      client.updateAutomations.mockImplementationOnce(
        () =>
          new Promise<{ ok: boolean; message: string }>((_resolve, reject) => {
            rejectBatch = reject;
          }),
      );
      const staleBatchPromise = bridge.syncAutomationParameters([oldA, oldB]);
      await bridge.syncAutomationParameter(newerA);
      rejectBatch(new Error('transport failed'));
      await staleBatchPromise;
      expect(
        client.updateAutomation.mock.calls.map(([name, , , , points]) => [name, points[0]?.value]),
      ).toEqual([['auto_1', 0.2]]);

      await vi.advanceTimersByTimeAsync(50);
      expect(
        client.updateAutomation.mock.calls.map(([name, , , , points]) => [name, points[0]?.value]),
      ).toEqual([
        ['auto_1', 0.2],
        ['auto_0', 0.9],
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('cancels pending coalesced sync timer when coalesce is false and deduplicates legacy startup parameters', async () => {
    vi.useFakeTimers();
    try {
      const bridge = new EngineBridge(windowStub(), 'blue-engine');
      const client = {
        clearAutomations: vi.fn(async () => ({ ok: true, message: '' })),
        setChannels: vi.fn(async (_entries: readonly { name: string; value: number }[]) => ({
          ok: true,
          message: '',
        })),
        createChannel: vi.fn(async () => ({ ok: true, message: '' })),
        setChannel: vi.fn(async () => ({ ok: true, message: '' })),
        createAutomation: vi.fn(async () => ({ ok: true, message: '' })),
        updateAutomation: vi.fn(
          async (
            _name: string,
            _curve: number,
            _enabled: boolean,
            _resolutionDecimal: string,
            _points: Array<{ time: number; value: number }>,
          ) => ({ ok: true, message: '' }),
        ),
        deleteAutomation: vi.fn(async () => ({ ok: true, message: '' })),
      };
      (bridge as unknown as { activeSession: { getClient: () => typeof client } }).activeSession = {
        getClient: () => client,
      };

      const staleParam = new Parameter();
      staleParam.setCompilationVarName('chan_dup');
      staleParam.setFixedValue(0.25);

      const latestParam = new Parameter();
      latestParam.setCompilationVarName('chan_dup');
      latestParam.setFixedValue(0.75);

      await (
        bridge as unknown as {
          sendAutomationDefinitions(client: unknown, parameters: Parameter[]): Promise<void>;
        }
      ).sendAutomationDefinitions(client, [staleParam, latestParam]);
      expect(client.setChannels).toHaveBeenCalledTimes(1);
      expect(client.setChannels.mock.calls[0]?.[0]).toEqual([{ name: 'chan_dup', value: 0.75 }]);

      const autoFirst = new Parameter();
      autoFirst.setCompilationVarName('auto_live');
      autoFirst.setAutomationEnabled(true);
      autoFirst.setPoints([
        { time: 0, value: 0.1 },
        { time: 2, value: 0.2 },
      ]);

      const autoQueuedStale = new Parameter();
      autoQueuedStale.setCompilationVarName('auto_live');
      autoQueuedStale.setAutomationEnabled(true);
      autoQueuedStale.setPoints([
        { time: 0, value: 0.3 },
        { time: 2, value: 0.4 },
      ]);

      const autoImmediate = new Parameter();
      autoImmediate.setCompilationVarName('auto_live');
      autoImmediate.setAutomationEnabled(true);
      autoImmediate.setPoints([
        { time: 0, value: 0.8 },
        { time: 2, value: 0.9 },
      ]);

      await bridge.syncAutomationParameter(autoFirst);
      await bridge.syncAutomationParameter(autoQueuedStale);
      await bridge.syncAutomationParameter(autoImmediate, undefined, { coalesce: false });
      await vi.advanceTimersByTimeAsync(100);

      expect(client.updateAutomation).toHaveBeenCalledTimes(2);
      expect(client.updateAutomation.mock.calls[1]?.[4]).toEqual([
        { time: 0, value: 0.8 },
        { time: 2, value: 0.9 },
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps one health poll outstanding and resumes after failure', async () => {
    vi.useFakeTimers();
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const internals = bridge as unknown as {
      activeSession: { getClient(): typeof client };
      playbackSessionId: number;
      awaitingPlaybackTerminalState: boolean;
      startStatePolling(id: number): void;
      clearStatePolling(): void;
    };
    let reject!: (error: Error) => void;
    const client = {
      getEngineState: vi.fn(() => new Promise<never>((_resolve, fail) => (reject = fail))),
    };
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      internals.activeSession = { getClient: () => client };
      internals.playbackSessionId = 1;
      internals.awaitingPlaybackTerminalState = true;
      internals.startStatePolling(1);
      await vi.advanceTimersByTimeAsync(2000);
      expect(client.getEngineState).toHaveBeenCalledOnce();
      reject(new Error('slow transport failed'));
      await vi.advanceTimersByTimeAsync(250);
      expect(client.getEngineState).toHaveBeenCalledTimes(2);
      expect(warning).toHaveBeenCalledOnce();
      internals.clearStatePolling();
      await vi.advanceTimersByTimeAsync(1000);
      expect(client.getEngineState).toHaveBeenCalledTimes(2);
    } finally {
      internals.clearStatePolling();
      warning.mockRestore();
      vi.useRealTimers();
    }
  });

  it.each(['success', 'failure'] as const)(
    'ignores an old poll %s without releasing the replacement poll',
    async (outcome) => {
      vi.useFakeTimers();
      const bridge = new EngineBridge(windowStub(), 'blue-engine');
      let resolve!: (value: unknown) => void;
      let reject!: (error: Error) => void;
      const oldClient = {
        getEngineState: vi.fn(
          () =>
            new Promise((ok, fail) => {
              resolve = ok;
              reject = fail;
            }),
        ),
      };
      const nextClient = { getEngineState: vi.fn(() => new Promise(() => {})) };
      const internals = bridge as unknown as {
        activeSession: { getClient(): unknown };
        playbackSessionId: number;
        awaitingPlaybackTerminalState: boolean;
        startStatePolling(id: number): void;
        clearStatePolling(): void;
        handleEngineState: ReturnType<typeof vi.fn>;
      };
      const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
      internals.handleEngineState = vi.fn();
      try {
        internals.activeSession = { getClient: () => oldClient };
        internals.playbackSessionId = 1;
        internals.awaitingPlaybackTerminalState = true;
        internals.startStatePolling(1);
        await vi.advanceTimersByTimeAsync(250);
        expect(oldClient.getEngineState).toHaveBeenCalledOnce();
        internals.clearStatePolling();
        internals.activeSession = { getClient: () => nextClient };
        internals.playbackSessionId = 2;
        internals.startStatePolling(2);
        await vi.advanceTimersByTimeAsync(250);
        expect(nextClient.getEngineState).toHaveBeenCalledOnce();
        if (outcome === 'success') resolve({ ok: true, state: { state: 'stopped' } });
        else reject(new Error('old transport failed'));
        await vi.advanceTimersByTimeAsync(1000);
        expect(internals.handleEngineState).not.toHaveBeenCalled();
        expect(warning).not.toHaveBeenCalled();
        expect(nextClient.getEngineState).toHaveBeenCalledOnce();
      } finally {
        internals.clearStatePolling();
        warning.mockRestore();
        vi.useRealTimers();
      }
    },
  );

  it('counts channel control commands and entries without sampling the engine', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const client = {
      setChannel: vi.fn(async () => ({ ok: true, message: '' })),
      getChannel: vi.fn(async () => ({ ok: true, value: 0.5, message: '' })),
      setChannels: vi.fn(async () => ({ ok: true, message: '' })),
      getChannels: vi.fn(async () => ({ ok: true, values: [1, 2, 3], message: '' })),
    };
    (
      bridge as unknown as {
        activeSession: { getClient(): typeof client } | null;
      }
    ).activeSession = { getClient: () => client };

    await bridge.setChannel('one', 1);
    await bridge.setChannels([
      { name: 'two', value: 2 },
      { name: 'three', value: 3 },
    ]);
    await bridge.getChannel('one');
    await bridge.getChannels(['one', 'two', 'three']);

    expect(bridge.getControlTrafficSnapshot()).toEqual({
      readCommands: 2,
      readEntries: 4,
      writeCommands: 2,
      writeEntries: 3,
    });
  });

  it('reports a native channel rejection while applying its valid batch sibling', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const client = {
      setChannel: vi.fn(async (name: string) =>
        name === 'missing'
          ? { ok: false, message: 'Channel not found: missing' }
          : { ok: true, message: '' },
      ),
    };
    (bridge as unknown as { activeSession: { getClient(): typeof client } }).activeSession = {
      getClient: () => client,
    };

    const result = await applyRuntimeChannelValuesBatch(
      ['missing', 'valid'].map((channel) => ({
        kind: 'channel-value',
        ownerKey: channel,
        parameterId: channel,
        channel,
        value: 0.5,
      })),
      {
        setChannels: async () => ({ ok: false, message: 'Channel not found: missing' }),
        setChannel: (name, value) => bridge.setChannel(name, value),
      },
    );

    expect(client.setChannel.mock.calls.map(([name]) => name)).toEqual(['missing', 'valid']);
    expect(result).toEqual({ status: 'rejected', message: 'Channel not found: missing' });
  });

  it('does not search PATH for a legacy relative engine name', () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    expect((bridge as unknown as { findEngine(): string | null }).findEngine()).toBeNull();
  });

  it('accepts only an existing absolute legacy constructor path', () => {
    const root = mkdtempSync(path.join(tmpdir(), 'blue-bridge-engine-'));
    const executablePath = path.join(root, 'blue-engine');
    writeFileSync(executablePath, 'fixture');
    const bridge = new EngineBridge(windowStub(), executablePath);
    expect((bridge as unknown as { findEngine(): string | null }).findEngine()).toBe(
      executablePath,
    );
  });

  it('gates process startup on the runtime probe and reports missing Csound', async () => {
    const runtime = {
      probe: vi.fn(async () => ({
        ok: false,
        selection: {
          source: 'development',
          executablePath: '/workspace/native/blue-engine/dist/darwin-arm64/blue-engine',
          expectedProtocolVersion: 2,
          artifactSha256: 'hash',
          diagnostic: null,
        },
        report: null,
        errorCode: 'CSOUND_UNAVAILABLE',
        message: 'Csound 7 was not found',
        durationMs: 1,
      })),
    } as unknown as EngineRuntimeService;
    const bridge = new EngineBridge(
      windowStub(),
      undefined,
      undefined,
      undefined,
      'realtime',
      runtime,
    );

    await expect(bridge.startEngine()).resolves.toMatchObject({
      ok: false,
      failureCategory: 'runtime-unavailable',
      errorMessage: 'Csound 7 was not found',
    });
    expect(runtime.probe).toHaveBeenCalledOnce();
    expect(showErrorBox).not.toHaveBeenCalled();
  });

  it('does not notify the warning callback for an expected terminal source error', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const warning = vi.fn();
    bridge.setPlaybackErrorWarningCallback(warning);

    const internals = bridge as unknown as {
      awaitingPlaybackTerminalState: boolean;
      finalizePlaybackFromEngine: (
        snapshot: EngineStateSnapshot,
        source: 'pubsub' | 'poll',
      ) => Promise<void>;
    };
    internals.awaitingPlaybackTerminalState = true;

    await internals.finalizePlaybackFromEngine(
      {
        state: 'stopped',
        stopReason: 'error',
        engineCreated: true,
        running: false,
        sampleFrames: 0,
        sampleRate: 44100,
        ksmps: 64,
        sequence: 1,
        lastError: 'invalid orchestra',
      },
      'pubsub',
    );

    expect(warning).not.toHaveBeenCalled();
  });

  it('notifies the configured warning callback for an unexpected terminal engine error', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const warning = vi.fn();
    bridge.setPlaybackErrorWarningCallback(warning);

    const internals = bridge as unknown as {
      awaitingPlaybackTerminalState: boolean;
      finalizePlaybackFromEngine: (
        snapshot: EngineStateSnapshot,
        source: 'pubsub' | 'poll',
      ) => Promise<void>;
    };
    internals.awaitingPlaybackTerminalState = true;

    await internals.finalizePlaybackFromEngine(
      {
        state: 'stopped',
        stopReason: 'error',
        engineCreated: true,
        running: false,
        sampleFrames: 0,
        sampleRate: 44100,
        ksmps: 64,
        sequence: 1,
        lastError: 'audio device disconnected',
      },
      'pubsub',
    );

    expect(warning).toHaveBeenCalledWith('Engine error: audio device disconnected');
  });

  it('classifies orchestra compilation failures as project errors without warning', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const warning = vi.fn();
    const compileOrc = vi.fn(async () => ({ ok: false, message: 'Failed to compile orchestra' }));
    bridge.setPlaybackErrorWarningCallback(warning);

    const fakeClient = new FakeEngineClient();
    fakeClient.compileOrc = compileOrc as any;

    const fakeSession = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => new FakeChildProcess() as any,
        createClient: () => fakeClient as any,
        registerManifest: async () => '/tmp/manifest.json',
        removeManifest: async () => {},
      },
    );
    await fakeSession.spawn();
    await fakeSession.awaitReady();

    const internals = bridge as unknown as {
      activeSession: EngineSession | null;
      startEngine: () => Promise<{ ok: boolean }>;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = fakeSession;

    await expect(
      bridge.playCSD(
        '<CsoundSynthesizer><CsInstruments>asdf</CsInstruments><CsScore>e</CsScore></CsoundSynthesizer>',
      ),
    ).resolves.toMatchObject({
      ok: false,
      failureKind: 'project',
      failureCategory: 'unexpected',
    });

    expect(compileOrc).toHaveBeenCalledWith('asdf');
    expect(warning).not.toHaveBeenCalled();
  });

  it.each([
    'no-protocol',
    'no-extension',
    'incompatible-extension',
    'unsupported-session',
    'unqualified',
    'ready',
    'superseded',
  ] as const)('qualifies Runtime Score startup before enabling audio (%s)', async (profile) => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const child = new FakeChildProcess();
    const fakeClient = new FakeEngineClient();
    let current = true;
    const runtime = {
      supportsRuntimeScore: vi.fn(() => profile !== 'no-protocol'),
      getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => {
        if (profile === 'superseded') current = false;
        const readiness =
          profile === 'no-extension' ||
          profile === 'incompatible-extension' ||
          profile === 'unsupported-session' ||
          profile === 'unqualified'
            ? profile
            : 'ready';
        return {
          ok: true,
          status: {
            readiness,
            owner: owner ?? { sessionId: 0n, generation: 15n },
            transport: 'playing',
            frame: 0n,
            positionBeat: 1,
            positionSeconds: 1,
            acceptedRevision: 3n,
            appliedRevision: 3n,
            lastDispatchError: 0,
          },
        };
      }),
      publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
        ok: true,
        result: { identity: candidate.revision, code: 'admitted', effectiveFrame: 0n },
      })),
      controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => ({
        ok: true,
        result: { identity: control.commandId, code: 'applied', effectiveFrame: 0n },
      })),
    };
    Object.assign(fakeClient, runtime);
    const session = new EngineSession(
      { kind: 'realtime', enginePath: 'blue-engine' },
      {
        spawn: () => child as never,
        createClient: () => fakeClient as never,
        registerManifest: async () => '/tmp/runtime-fixture.json',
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
    const result = await bridge.playCSD(
      '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>',
      undefined,
      undefined,
      undefined,
      [],
      undefined,
      undefined,
      {
        candidate: {
          revision: 3n,
          endBeat: 8,
          tailSeconds: 0,
          tempo: [{ beat: 0, bpm: 60, linear: false }],
          events: [],
          automations: [],
        },
        startBeat: 1,
        loop: { startBeat: 1, endBeat: 2 },
        documentId: 'project',
        isCurrent: () => current,
      },
    );
    if (profile === 'ready') {
      expect(result.ok).toBe(true);
      expect(runtime.publishRuntimeScore).toHaveBeenCalledWith(
        expect.objectContaining({
          owner: { sessionId: 1n, generation: 15n },
          expectedAppliedRevision: 0n,
          revision: 3n,
        }),
      );
      expect(
        runtime.controlRuntimeScore.mock.calls.map(([control]) => [
          control.kind,
          control.commandId,
        ]),
      ).toEqual([['play', 1n]]);
      expect(runtime.publishRuntimeScore).toHaveBeenCalledWith(
        expect.objectContaining({ loop: { enabled: true, startBeat: 1, endBeat: 2 } }),
      );
      expect(fakeClient.startCallCount).toBe(1);
      expect(bridge.hasRuntimeScorePlayback()).toBe(true);
      await bridge.dispose();
    } else {
      expect(result.ok).toBe(false);
      if (profile === 'superseded') expect(result.fenced).toBe(true);
      else expect(result.runtimeFallbackReason).toBeTruthy();
      expect(fakeClient.startCallCount).toBe(0);
      expect(runtime.publishRuntimeScore).not.toHaveBeenCalled();
      expect(child.killed).toBe(true);
      expect(bridge.getActiveSession()).toBeNull();
    }
  });

  it('waits for the stopped engine state before resolving stop', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const stoppedState = {
      state: 'stopped',
      stopReason: 'stop-requested',
      engineCreated: true,
      running: false,
      sampleFrames: 0,
      sampleRate: 44100,
      ksmps: 64,
      sequence: 1,
      lastError: '',
    } satisfies EngineStateSnapshot;

    let resolveState!: (value: {
      ok: boolean;
      state: EngineStateSnapshot;
      message: string;
    }) => void;
    const stateReady = new Promise<{ ok: boolean; state: EngineStateSnapshot; message: string }>(
      (resolve) => {
        resolveState = resolve;
      },
    );

    const fakeClient = new FakeEngineClient();
    fakeClient.stop = vi.fn().mockResolvedValue({ ok: true, message: '' }) as any;
    fakeClient.getEngineState = vi.fn().mockReturnValue(stateReady) as any;

    const fakeSession = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => new FakeChildProcess() as any,
        createClient: () => fakeClient as any,
        registerManifest: async () => '/tmp/manifest.json',
        removeManifest: async () => {},
      },
    );
    await fakeSession.spawn();
    await fakeSession.awaitReady();

    const internals = bridge as unknown as {
      activeSession: EngineSession | null;
      isPlaying: boolean;
      awaitingPlaybackTerminalState: boolean;
    };
    internals.activeSession = fakeSession;
    internals.isPlaying = true;
    internals.awaitingPlaybackTerminalState = true;

    let settled = false;
    const stopPromise = bridge.stopPlayback().then(() => {
      settled = true;
    });

    await vi.waitFor(() => {
      expect(fakeClient.stop).toHaveBeenCalledOnce();
      expect(fakeClient.getEngineState).toHaveBeenCalledOnce();
    });
    expect(settled).toBe(false);

    resolveState({ ok: true, state: stoppedState, message: '' });
    await stopPromise;

    expect(settled).toBe(true);
    expect(bridge.getClient()).toBeNull();
  });

  it('preserves current-client authority and isolates replaced sessions on killAndWait', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const child = new FakeChildProcess(999);
    const registry = new FakeProcessRegistry();
    const fakeClient = new FakeEngineClient();

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => fakeClient as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
      },
    );
    await session.spawn();
    await session.awaitReady();

    const internals = bridge as unknown as { activeSession: EngineSession | null };
    internals.activeSession = session;

    expect(bridge.getClient()).not.toBeNull();

    await bridge.killAndWait();

    expect(fakeClient.stopCallCount).toBe(1);
    expect(bridge.getClient()).toBeNull();
    expect(bridge.getActiveSession()).toBeNull();
    expect(session.getState()).toBe('exited');
  });

  it('sends client.stop when stopEngine is called on an active command-accepting session even if isPlaying is false', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const child = new FakeChildProcess(777);
    const registry = new FakeProcessRegistry();
    const fakeClient = new FakeEngineClient();

    const session = new EngineSession(
      { kind: 'blue-live', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => fakeClient as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
      },
    );
    await session.spawn();
    await session.awaitReady();

    const internals = bridge as unknown as {
      activeSession: EngineSession | null;
      isPlaying: boolean;
    };
    internals.activeSession = session;
    internals.isPlaying = false;

    await bridge.stopEngine();

    expect(fakeClient.stopCallCount).toBe(1);
    expect(bridge.getClient()).toBeNull();
    expect(session.getState()).toBe('exited');
  });

  it('reports a stop failure after killing the failed session', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const fakeClient = new FakeEngineClient();
    fakeClient.stopResponse = { ok: false, message: 'stop failed' };
    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => new FakeChildProcess(778) as any,
        createClient: () => fakeClient as any,
        registerManifest: async () => '/tmp/manifest.json',
        removeManifest: async () => {},
      },
    );
    await session.spawn();
    await session.awaitReady();

    const sendPlaybackStatus = vi.fn();
    const internals = bridge as unknown as {
      activeSession: EngineSession | null;
      isPlaying: boolean;
      sendPlaybackStatus: (status: string, message?: string) => void;
    };
    internals.activeSession = session;
    internals.isPlaying = true;
    internals.sendPlaybackStatus = sendPlaybackStatus;

    await bridge.stopEngine();

    expect(sendPlaybackStatus).toHaveBeenCalledWith('error', 'Engine stop failed: stop failed');
  });

  it('bounds a stuck protocol stop before hard cleanup', async () => {
    vi.useFakeTimers();
    try {
      const bridge = new EngineBridge(windowStub(), 'blue-engine');
      const child = new FakeChildProcess(779);
      const fakeClient = new FakeEngineClient();
      const stop = vi.fn(() => new Promise<{ ok: boolean; message: string }>(() => {}));
      fakeClient.stop = stop as any;
      const session = new EngineSession(
        { kind: 'realtime', enginePath: '/bin/blue-engine' },
        {
          spawn: () => child as any,
          createClient: () => fakeClient as any,
          registerManifest: async () => '/tmp/manifest.json',
          removeManifest: async () => {},
        },
      );
      await session.spawn();
      await session.awaitReady();

      (bridge as unknown as { activeSession: EngineSession | null }).activeSession = session;

      const cleanup = bridge.killAndWait();
      await Promise.resolve();
      expect(stop).toHaveBeenCalledOnce();

      await vi.runAllTimersAsync();
      await cleanup;

      expect(child.killSignalsReceived).toContain('SIGTERM');
      expect(session.getState()).toBe('exited');
    } finally {
      vi.useRealTimers();
    }
  });

  it('finalizes natural playback completion and shuts down active session cleanly', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const completedCallback = vi.fn();
    bridge.setPlaybackCompleteCallback(completedCallback);

    const child = new FakeChildProcess(888);
    const registry = new FakeProcessRegistry();
    const fakeClient = new FakeEngineClient();

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => fakeClient as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
      },
    );
    await session.spawn();
    await session.awaitReady();

    const internals = bridge as unknown as {
      activeSession: EngineSession | null;
      isPlaying: boolean;
      awaitingPlaybackTerminalState: boolean;
      handleEngineState: (
        snapshot: EngineStateSnapshot,
        source: 'pubsub' | 'poll',
      ) => Promise<void>;
    };
    internals.activeSession = session;
    internals.isPlaying = true;
    internals.awaitingPlaybackTerminalState = true;

    await internals.handleEngineState(
      {
        state: 'stopped',
        stopReason: 'completed',
        engineCreated: true,
        running: false,
        sampleFrames: 441000,
        sampleRate: 44100,
        ksmps: 64,
        sequence: 10,
        lastError: '',
      },
      'pubsub',
    );

    expect(completedCallback).toHaveBeenCalledWith('completed');
    expect(bridge.isCurrentlyPlaying()).toBe(false);
    expect(bridge.getActiveSession()).toBeNull();
  });

  it('cleans the active bridge when the child exits without a terminal state', async () => {
    const child = new FakeChildProcess(889);
    const registry = new FakeProcessRegistry();
    const createSession = vi.fn(
      (request: EngineSessionCreationRequest) =>
        new EngineSession(request, {
          spawn: () => child as any,
          createClient: () => new FakeEngineClient() as any,
          registerManifest: (manifest) => registry.registerEngineProcess(manifest),
          removeManifest: (manifestPath) => registry.removeEngineProcessRecord(manifestPath),
        }),
    );

    const bridgeWithDependencies = new EngineBridge(
      windowStub(),
      '/bin/blue-engine',
      5555,
      5556,
      'realtime',
      undefined,
      {
        createSession,
        allocateEndpoints: async () => ({
          controlPort: 5555,
          pubPort: 5556,
          controlEndpoint: 'tcp://127.0.0.1:5555',
          pubEndpoint: 'tcp://127.0.0.1:5556',
        }),
      },
    );
    (
      bridgeWithDependencies as unknown as { ownerLivenessSupported: boolean }
    ).ownerLivenessSupported = true;

    const startInternals = bridgeWithDependencies as unknown as {
      startEngineWithTransport: (
        enginePath: string,
        transport: 'tcp' | 'ipc',
      ) => Promise<{ ok: boolean }>;
    };
    await expect(
      startInternals.startEngineWithTransport('/bin/blue-engine', 'tcp'),
    ).resolves.toMatchObject({ ok: true });

    child.emitExit(1, null);
    await vi.waitFor(() => expect(bridgeWithDependencies.getActiveSession()).toBeNull());

    expect(bridgeWithDependencies.isCurrentlyPlaying()).toBe(false);
    expect(registry.getAllRecords().size).toBe(0);
  });

  it('negotiates --owner-pid by retrying without it when a legacy engine rejects the option', async () => {
    const requests: EngineSessionCreationRequest[] = [];
    let firstSession = true;

    const createSession = (request: EngineSessionCreationRequest): EngineSession => {
      requests.push(request);
      const child = new FakeChildProcess(firstSession ? 7101 : 7102);
      const legacyEngine = firstSession;
      firstSession = false;
      return new EngineSession(request, {
        spawn: () => {
          if (legacyEngine) {
            // Legacy engine exits before readiness, rejecting the unknown flag.
            // Emitted asynchronously so the session attaches its listeners first.
            queueMicrotask(() => {
              child.emitStderr('Unknown option: --owner-pid');
              child.emitExit(64, null);
            });
          }
          return child as any;
        },
        createClient: () => new FakeEngineClient() as any,
        registerManifest: async () => `/tmp/manifest-${child.pid}.json`,
        removeManifest: async () => {},
      });
    };

    const bridge = new EngineBridge(
      windowStub(),
      '/bin/blue-engine',
      5555,
      5556,
      'realtime',
      undefined,
      {
        createSession,
        allocateEndpoints: async () => ({
          controlPort: 5555,
          pubPort: 5556,
          controlEndpoint: 'tcp://127.0.0.1:5555',
          pubEndpoint: 'tcp://127.0.0.1:5556',
        }),
      },
    );

    (bridge as unknown as { ownerLivenessSupported: boolean }).ownerLivenessSupported = true;

    const internals = bridge as unknown as {
      startEngineWithTransport: (
        enginePath: string,
        transport: 'tcp' | 'ipc',
      ) => Promise<{ ok: boolean; retryWithoutOwnerPid: boolean; errorMessage: string }>;
    };

    const first = await internals.startEngineWithTransport('/bin/blue-engine', 'tcp');
    expect(first.ok).toBe(false);
    expect(first.retryWithoutOwnerPid).toBe(true);

    const second = await internals.startEngineWithTransport('/bin/blue-engine', 'tcp');
    expect(second.ok).toBe(true);

    expect(requests).toHaveLength(2);
    expect(requests[0].ownerLivenessCapability).toBe(true);
    expect(requests[1].ownerLivenessCapability).toBe(false);
  });

  it('fails the transport attempt when isolated TCP endpoint allocation is exhausted', async () => {
    const createSession = vi.fn(
      (request: EngineSessionCreationRequest) => new EngineSession(request),
    );
    const allocateEndpoints = async () => {
      throw new Error(
        'Exhausted available TCP endpoint pairs after 20 attempts starting from port 5555',
      );
    };

    const bridge = new EngineBridge(
      windowStub(),
      '/bin/blue-engine',
      5555,
      5556,
      'realtime',
      undefined,
      { createSession, allocateEndpoints },
    );

    const internals = bridge as unknown as {
      startEngineWithTransport: (
        enginePath: string,
        transport: 'tcp' | 'ipc',
      ) => Promise<{ ok: boolean; errorMessage: string }>;
    };

    const result = await internals.startEngineWithTransport('/bin/blue-engine', 'tcp');

    expect(result.ok).toBe(false);
    expect(result.errorMessage).toContain('address-contention');
    expect(result.errorMessage).toContain('Exhausted available TCP endpoint pairs');
    // No session may be spawned against a fixed fallback pair another owner could hold.
    expect(createSession).not.toHaveBeenCalled();
  });

  it('records a structured lifecycle report to the output tab when startup fails', async () => {
    const outputs: string[] = [];
    const createSession = (request: EngineSessionCreationRequest): EngineSession =>
      new EngineSession(request, {
        spawn: () => new FakeChildProcess(7201) as any,
        createClient: () => {
          throw new Error('connect ECONNREFUSED');
        },
        registerManifest: async () => '/tmp/manifest-7201.json',
        removeManifest: async () => {},
      });

    const bridge = new EngineBridge(
      windowStub(),
      '/bin/blue-engine',
      5555,
      5556,
      'realtime',
      undefined,
      {
        createSession,
        allocateEndpoints: async () => ({
          controlPort: 5555,
          pubPort: 5556,
          controlEndpoint: 'tcp://127.0.0.1:5555',
          pubEndpoint: 'tcp://127.0.0.1:5556',
        }),
      },
    );
    bridge.setOutputCallback((text) => outputs.push(text));

    const internals = bridge as unknown as {
      startEngineWithTransport: (
        enginePath: string,
        transport: 'tcp' | 'ipc',
      ) => Promise<{ ok: boolean; errorMessage: string }>;
    };

    const result = await internals.startEngineWithTransport('/bin/blue-engine', 'tcp');
    expect(result.ok).toBe(false);

    const report = outputs.find((text) => text.includes('=== Blue Engine Diagnostic Report ==='));
    expect(report).toBeTruthy();
    expect(report).toContain('Owner PID:');
    expect(report).toContain('Session State:');
    expect(report).toContain('Client Connection:');
    expect(report).toContain('Startup failed:');

    expect(bridge.getLastDiagnosticReport()?.trim()).toBe(report?.trim());
  });

  it('keeps metering on for direct-call device trials and enables live edits for the paired run', async () => {
    const runtime = {
      probe: vi.fn(async () => ({
        ok: true,
        report: {
          engine: { features: ['live-mixer-v2', 'mixer-metering-v1'] },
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
    );
    const reference = new EngineBridge(
      windowStub(),
      undefined,
      undefined,
      undefined,
      'realtime',
      runtime,
      { liveMixerEnabled: false },
    );
    expect(await reference.probeLiveMixerRevisionSupport()).toBe(false);
    expect(await reference.probeMixerMeteringSupport()).toBe(true);
    expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
  });

  it('negotiates routing and Orchestra on each probe and falls back for an older mixer', async () => {
    const features = ['live-mixer-v2', 'live-mixer-instr-v1', 'runtime-score-shared-v1'];
    const runtime = {
      probe: vi.fn(async () => ({
        ok: true,
        report: { engine: { features }, csound: { runtimeScoreHost: 'available' } },
      })),
    } as unknown as EngineRuntimeService;
    const bridge = new EngineBridge(
      windowStub(),
      undefined,
      undefined,
      undefined,
      'realtime',
      runtime,
    );
    features.push('live-mixer-routing-v1', 'live-orchestra-v1', 'live-orchestra-structural-v1');
    expect(await bridge.probeLiveMixerRevisionSupport(true)).toBe(true);
    expect(bridge.getLiveMixerCompileOptions()).toMatchObject({
      coldBank: true,
      coldInstrumentBank: true,
      routing: true,
    });
    expect(bridge.supportsLiveOrchestra()).toBe(true);
    expect(bridge.supportsLiveOrchestraStructural()).toBe(true);

    features.splice(3);
    expect(await bridge.probeLiveMixerRevisionSupport(true)).toBe(true);
    expect(bridge.getLiveMixerCompileOptions().routing).toBeFalsy();
    expect(bridge.supportsLiveOrchestra()).toBe(false);
    expect(bridge.supportsLiveOrchestraStructural()).toBe(false);
  });

  it('names the installed Csound version when required live mixer playback is incompatible', async () => {
    const runtime = {
      probe: vi.fn(async () => ({
        ok: true,
        report: {
          engine: { features: ['live-mixer-v2', 'live-mixer-instr-v1'] },
          csound: { runtimeScoreHost: 'incompatible-abi', major: 7, minor: 2, patch: 0 },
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
    );
    await expect(bridge.probeLiveMixerRevisionSupport()).resolves.toBe(false);
    await expect(bridge.probeLiveMixerRevisionSupport(true)).rejects.toThrow(
      /found Csound 7\.2\.0.*double-precision Csound 7.*Csound Library Override/,
    );
  });

  it('probes mixer-metering-v1 capability and falls back gracefully when unsupported', async () => {
    // 1. Engine without mixer-metering-v1 feature
    const runtimeWithoutMetering = {
      probe: vi.fn(async () => ({
        ok: true,
        report: {
          engine: {
            features: ['realtime-csound-v1'],
          },
        },
      })),
    } as unknown as EngineRuntimeService;

    const bridge1 = new EngineBridge(
      windowStub(),
      undefined,
      undefined,
      undefined,
      'realtime',
      runtimeWithoutMetering,
    );

    const supported1 = await bridge1.probeMixerMeteringSupport();
    expect(supported1).toBe(false);
    expect(bridge1.isMixerMeteringSupported()).toBe(false);

    // 2. Engine with mixer-metering-v1 feature
    const runtimeWithMetering = {
      probe: vi.fn(async () => ({
        ok: true,
        report: {
          engine: {
            features: ['realtime-csound-v1', 'mixer-metering-v1'],
          },
        },
      })),
    } as unknown as EngineRuntimeService;

    const bridge2 = new EngineBridge(
      windowStub(),
      undefined,
      undefined,
      undefined,
      'realtime',
      runtimeWithMetering,
    );

    const supported2 = await bridge2.probeMixerMeteringSupport();
    expect(supported2).toBe(true);
    expect(bridge2.isMixerMeteringSupported()).toBe(true);
  });

  it('enforces MCP playback fence across async playCSD steps, cleans up partial sessions, and preserves started performances (T062)', async () => {
    const sampleCsd = `<CsoundSynthesizer>
<CsInstruments>
sr = 44100
ksmps = 32
nchnls = 2
0dbfs = 1
instr 1
a1 oscili 0.2, 440
outs a1, a1
endin
</CsInstruments>
<CsScore>
i1 0 1
</CsScore>
</CsoundSynthesizer>`;

    const createWiredBridge = (clientOverrides: Partial<FakeEngineClient> = {}) => {
      const fakeClient = new FakeEngineClient();
      Object.assign(fakeClient, clientOverrides);
      const child = new FakeChildProcess(888);
      const registry = new FakeProcessRegistry();
      let createdSession: EngineSession | null = null;

      const bridge = new EngineBridge(
        windowStub(),
        'blue-engine',
        undefined,
        undefined,
        'realtime',
        undefined,
        {
          allocateEndpoints: async () => ({
            controlEndpoint: 'tcp://127.0.0.1:45555',
            pubEndpoint: 'tcp://127.0.0.1:45556',
            controlPort: 45555,
            pubPort: 45556,
          }),
          createSession: (request: EngineSessionCreationRequest) => {
            createdSession = new EngineSession(request, {
              spawn: () => child as never,
              createClient: () => fakeClient as never,
              registerManifest: (m) => registry.registerEngineProcess(m),
              removeManifest: (p) => registry.removeEngineProcessRecord(p),
            });
            return createdSession;
          },
        },
      );
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
      };
      internals.startEngine = async () => {
        const sess = new EngineSession(
          { kind: 'realtime', enginePath: 'blue-engine' },
          {
            spawn: () => child as never,
            createClient: () => fakeClient as never,
            registerManifest: (m) => registry.registerEngineProcess(m),
            removeManifest: (p) => registry.removeEngineProcessRecord(p),
          },
        );
        await sess.spawn();
        await sess.awaitReady();
        createdSession = sess;
        (bridge as unknown as { activeSession: EngineSession | null }).activeSession = sess;
        return { ok: true };
      };
      return { bridge, fakeClient, getSession: () => createdSession };
    };

    // 1. Revoked during setOption
    {
      let allowed = true;
      const { bridge, fakeClient } = createWiredBridge({
        setOption: vi.fn(async () => {
          allowed = false;
          return { ok: true, message: '' };
        }) as never,
      });
      const compileSpy = vi.spyOn(fakeClient, 'compileOrc');
      const startSpy = vi.spyOn(fakeClient, 'start');
      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        ['-d', '-m0'],
        undefined,
        {
          check: () =>
            allowed ? { ok: true } : { ok: false, code: 'CONFLICT', message: 'Stale receipt' },
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true, failureKind: 'project' });
      expect(compileSpy).not.toHaveBeenCalled();
      expect(startSpy).not.toHaveBeenCalled();
      expect(bridge.getActiveSession()).toBeNull();
      expect(bridge.isCurrentlyPlaying()).toBe(false);
    }

    // 2. Revoked during compileOrc -> readScore and start are never invoked, engine is killed
    {
      let allowed = true;
      const { bridge, fakeClient } = createWiredBridge({
        compileOrc: vi.fn(async () => {
          allowed = false;
          return { ok: true, message: '' };
        }) as never,
      });
      const readScoreSpy = vi.spyOn(fakeClient, 'readScore');
      const startSpy = vi.spyOn(fakeClient, 'start');
      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        ['-d'],
        undefined,
        {
          check: () =>
            allowed ? { ok: true } : { ok: false, code: 'ACCESS_DENIED', message: 'Revoked' },
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true, failureKind: 'project' });
      expect(readScoreSpy).not.toHaveBeenCalled();
      expect(startSpy).not.toHaveBeenCalled();
      expect(bridge.getActiveSession()).toBeNull();
    }

    // 3. Revoked during readScore -> client.start() is never invoked, engine is killed
    {
      let allowed = true;
      const { bridge, fakeClient } = createWiredBridge({
        readScore: vi.fn(async () => {
          allowed = false;
          return { ok: true, message: '' };
        }) as never,
      });
      const startSpy = vi.spyOn(fakeClient, 'start');
      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        ['-d'],
        undefined,
        {
          check: () =>
            allowed ? { ok: true } : { ok: false, code: 'ACCESS_DENIED', message: 'Revoked' },
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true, failureKind: 'project' });
      expect(startSpy).not.toHaveBeenCalled();
      expect(bridge.getActiveSession()).toBeNull();
    }

    // 4. Revocation AFTER client.start() succeeds preserves { ok: true }
    {
      let allowed = true;
      const { bridge, fakeClient } = createWiredBridge({
        start: vi.fn(async () => {
          allowed = false;
          return { ok: true, message: '' };
        }) as never,
      });
      const stopSpy = vi.spyOn(fakeClient, 'stop');
      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        ['-d'],
        undefined,
        {
          check: () =>
            allowed ? { ok: true } : { ok: false, code: 'ACCESS_DENIED', message: 'Late revoke' },
        },
      );
      expect(res).toEqual({ ok: true });
      expect(stopSpy).not.toHaveBeenCalled();
      expect(bridge.isCurrentlyPlaying()).toBe(true);
      await bridge.stopPlayback();
    }

    // Cancel an exclusive preview while the engine's START reply is pending.
    {
      let allowed = true;
      const { bridge } = createWiredBridge({
        start: vi.fn(async () => {
          allowed = false;
          return { ok: true, message: '' };
        }) as never,
      });
      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        ['-d'],
        undefined,
        {
          cancelPendingStart: true,
          check: () =>
            allowed
              ? { ok: true }
              : { ok: false, code: 'CANCELLED', message: 'Audition cancelled' },
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true, failureKind: 'project' });
      expect(bridge.getActiveSession()).toBeNull();
      expect(bridge.isCurrentlyPlaying()).toBe(false);
    }

    // An external Stop clears the lock before the pending engine reply.
    for (const step of ['compileOrc', 'start'] as const) {
      const entered = createDeferred<void>();
      const resume = createDeferred<void>();
      const { bridge } = createWiredBridge({
        [step]: vi.fn(async () => {
          entered.resolve();
          await resume.promise;
          return { ok: true, message: '' };
        }),
      });
      const broadcast = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
      try {
        const pending = bridge.playCSD(
          sampleCsd,
          undefined,
          undefined,
          undefined,
          ['-d'],
          undefined,
          {
            cancelPendingStart: true,
            check: () => ({ ok: true }),
          },
        );
        await entered.promise;
        await bridge.stopPlayback();
        resume.resolve();
        await expect(pending).resolves.toMatchObject({ ok: false, fenced: true });
        expect(bridge.getActiveSession()).toBeNull();
        expect(broadcast.mock.calls.filter(([name]) => name === 'playback-status')).toEqual([
          ['playback-status', { status: 'stopped' }],
        ]);
      } finally {
        resume.resolve();
        broadcast.mockRestore();
      }
    }

    // 5. Ordinary UI playback without a fence continues normally
    {
      const { bridge } = createWiredBridge();
      const res = await bridge.playCSD(sampleCsd, undefined, undefined, undefined, ['-d']);
      expect(res).toEqual({ ok: true });
      expect(bridge.isCurrentlyPlaying()).toBe(true);
      await bridge.stopPlayback();
    }
  });

  function createRuntimeBridge(
    clientOverrides: Record<string, unknown> = {},
    kind: 'realtime' | 'blue-live' = 'realtime',
    engineRuntime?: EngineRuntimeService,
  ) {
    const child = new FakeChildProcess();
    const fakeClient = new FakeEngineClient();
    Object.assign(fakeClient, {
      supportsRuntimeScore: vi.fn(() => true),
      getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
        ok: true,
        status: {
          readiness: 'ready' as const,
          owner: owner ?? { sessionId: 0n, generation: 21n },
          transport: 'playing' as const,
          frame: 10n,
          positionBeat: 1,
          positionSeconds: 1,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastDispatchError: 0,
        },
      })),
      publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
        ok: true,
        result: { identity: candidate.revision, code: 'admitted' as const, effectiveFrame: 10n },
      })),
      controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => ({
        ok: true,
        result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 10n },
      })),
      ...clientOverrides,
    });
    const session = new EngineSession(
      { kind, enginePath: 'blue-engine' },
      {
        spawn: () => child as never,
        createClient: () => fakeClient as never,
        registerManifest: async () => '/tmp/runtime-score-test.json',
        removeManifest: async () => {},
      },
    );
    const bridge = new EngineBridge(
      windowStub(),
      'blue-engine',
      undefined,
      undefined,
      kind,
      engineRuntime,
      {
        createSession: () => session,
        allocateEndpoints: async () => ({
          controlPort: 5555,
          pubPort: 5556,
          controlEndpoint: 'tcp://127.0.0.1:5555',
          pubEndpoint: 'tcp://127.0.0.1:5556',
        }),
      },
    );
    return { bridge, child, fakeClient, session };
  }

  const runtimeCsd =
    '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>';
  const runtimeStartup = {
    candidate: {
      revision: 1n,
      endBeat: 8,
      tailSeconds: 0,
      tempo: [{ beat: 0, bpm: 60, linear: false }],
      events: [],
      automations: [],
    },
    startBeat: 0,
    loop: null,
    documentId: 'runtime-test',
    isCurrent: () => true,
  };

  it.each([true, false])(
    'cleans up an unconfirmed staged Mixer automation only after an uncertain reply (%s)',
    async (uncertain) => {
      const status: MixerRevisionStatus = {
        configured: true,
        ready: true,
        tail: false,
        cold: false,
        engineGeneration: 1n,
        audibleRevision: 0n,
        maxSites: 4,
        maxEntries: 4,
        maxReceipts: 4,
      };
      const createAutomations = vi.fn(async () => ({
        ok: false,
        message: 'Automation install failed',
        ...(uncertain ? { uncertain: true as const } : {}),
      }));
      const deleteAutomation = vi.fn(async () => ({ ok: true }));
      const { bridge, fakeClient, session } = createRuntimeBridge({
        supportsLiveMixerRevision: () => true,
        getMixerRevisionStatus: async () => ({ ok: true, status }),
        createAutomations,
        deleteAutomation,
      });
      const data = new BlueData();
      const effect = new Effect();
      const parameter = new Parameter();
      parameter.setPoints([
        { time: 0, value: 0.25 },
        { time: 1, value: 0.75 },
      ]);
      parameter.setAutomationEnabled(true);
      effect.addParameter(parameter);
      data.getMixer().getMaster().getPreEffects().push(effect);
      Object.assign(bridge, { activeSession: session, liveMixerData: data });
      const internals = bridge as unknown as {
        startLiveMixer(
          startup: LiveMixerStartup,
          client: typeof fakeClient,
          session: EngineSession,
          usesProjectBeat: boolean,
        ): Promise<void>;
        liveMixer: {
          options: {
            stageColdAutomation(
              owners: readonly { id: string; bindings: ReadonlyMap<string, string> }[],
              stillDesired: () => boolean,
            ): Promise<unknown>;
          };
        };
      };

      await internals.startLiveMixer(
        { documentId: 'doc', revision: 0, endpoint: [], owners: new Map() },
        fakeClient,
        session,
        true,
      );
      const owner = {
        id: mixerEffectIdentity(effect),
        bindings: new Map([[parameter.getUniqueId(), 'effect_gain']]),
      };
      await expect(
        internals.liveMixer.options.stageColdAutomation([owner], () => true),
      ).resolves.toBe(false);
      expect(createAutomations).toHaveBeenCalledOnce();
      if (uncertain) {
        expect(deleteAutomation).toHaveBeenCalledExactlyOnceWith(
          'effect_gain',
          expect.any(Function),
        );
      } else {
        expect(deleteAutomation).not.toHaveBeenCalled();
      }
    },
  );

  it.each(['ready', 'timeout', 'routing-declined', 'routing-unready'])(
    'retains staged Mixer controls past 250 ms until startup is %s',
    async (outcome) => {
      const status: MixerRevisionStatus = {
        configured: true,
        ready: false,
        tail: false,
        cold: false,
        engineGeneration: 1n,
        audibleRevision: 0n,
        maxSites: 4,
        maxEntries: 4,
        maxReceipts: 4,
      };
      const getMixerRevisionStatus = vi.fn(async () => ({ ok: true, status }));
      const setChannels = vi.fn(async () => ({ ok: true }));
      const { bridge, session } = createRuntimeBridge({
        getMixerRevisionStatus,
        getMixerRoutingStatus: async () =>
          outcome === 'routing-unready'
            ? { ok: true, status }
            : { ok: false, message: 'Routing declined by peer' },
        setChannels,
        supportsLiveMixerRevision: () => true,
        supportsLiveMixerInstruments: () => false,
      });
      await session.spawn();
      await session.awaitReady();
      vi.spyOn(bridge, 'startEngine').mockImplementation(async () => {
        Object.assign(bridge, { activeSession: session });
        return { ok: true };
      });
      const effect = new Effect();
      const id = effect.getRuntimeIdentity();
      const entry = {
        id,
        kind: 'effect' as const,
        enabled: true,
        definitionKey: describeLiveMixerEffect(effect),
      };
      const endPreparation = bridge.beginMixerPreparation('doc');
      expect(bridge.reconcileLiveMixer(new BlueData(), 'doc', 1, true, [], true)).toBe(true);
      expect(bridge.handledLiveMixerRevision(1)).toBe(true);
      vi.useFakeTimers();
      try {
        const started = bridge.playCSD(
          runtimeCsd,
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          undefined,
          undefined,
          {
            ...(outcome.startsWith('routing-') && {
              routing: { version: 1 as const, namedIngress: [], strips: [], sends: [] },
            }),
            documentId: 'doc',
            revision: 0,
            endpoint: [{ key: 'master:pre', entries: [entry] }],
            owners: new Map([[id, { entry, token: 0, bindings: new Map([['gain', 'channel']]) }]]),
          },
        );
        await vi.waitFor(() => expect(getMixerRevisionStatus).toHaveBeenCalled());
        await bridge.writeLiveMixerEffectValues(effect, [{ parameterId: 'gain', value: 0.75 }]);
        await vi.advanceTimersByTimeAsync(400);
        expect(bridge.hasLiveMixerRevision()).toBe(false);
        expect(bridge.acceptsLiveMixerEdits('doc')).toBe(true);
        if (outcome.startsWith('routing-')) {
          const rejected = expect(started).rejects.toThrow(
            outcome === 'routing-unready'
              ? 'routing layout did not match'
              : 'Routing declined by peer',
          );
          getMixerRevisionStatus.mockResolvedValue({
            ok: true,
            status: { ...status, ready: true },
          });
          await vi.advanceTimersByTimeAsync(20);
          await rejected;
          expect(bridge.getActiveSession()).toBeNull();
          expect(setChannels).not.toHaveBeenCalled();
        } else if (outcome === 'ready') {
          getMixerRevisionStatus.mockResolvedValue({
            ok: true,
            status: { ...status, ready: true },
          });
          await vi.advanceTimersByTimeAsync(20);
          await expect(started).resolves.toMatchObject({ ok: true });
          expect(setChannels).toHaveBeenCalledWith(
            [{ name: 'channel', value: 0.75 }],
            expect.objectContaining({ canSend: expect.any(Function) }),
          );
        } else {
          const rejected = expect(started).rejects.toThrow(/did not confirm Live Mixer readiness/);
          await vi.advanceTimersByTimeAsync(1200);
          await rejected;
          expect(bridge.getActiveSession()).toBeNull();
          expect(setChannels).not.toHaveBeenCalled();
        }
      } finally {
        endPreparation();
        vi.useRealTimers();
        await bridge.killAndWait();
      }
    },
  );

  it.each(['Score', 'Clips'])(
    'keeps replacement %s playback when discarding an old Clips startup',
    async (source) => {
      const { bridge, session } = createRuntimeBridge({
        supportsRuntimeScoreClips: () => true,
        getRuntimeScoreClipsStatus: async (owner?: RuntimeScoreOwner) => ({
          ok: true,
          status: {
            readiness: 'ready',
            owner: owner ?? { sessionId: 0n, generation: 21n },
            appliedRevision: 1n,
            frame: 10n,
            activeInstanceIds: [],
            queuedInstanceIds: [],
          },
        }),
      });
      await session.spawn();
      await session.awaitReady();
      vi.spyOn(bridge, 'startEngine').mockImplementation(async () => {
        Object.assign(bridge, { activeSession: session });
        return { ok: true };
      });
      const oldObservation = vi.fn();
      const observation = vi.fn();
      const readersClosed = vi.fn();
      const startup =
        source === 'Clips'
          ? { ...runtimeStartup, onClipsStatus: observation, onClipsReadersClosed: readersClosed }
          : undefined;
      try {
        await expect(
          bridge.playCSD(
            runtimeCsd,
            undefined,
            undefined,
            undefined,
            [],
            undefined,
            undefined,
            startup,
          ),
        ).resolves.toEqual({ ok: true });

        expect(bridge.discardClipsStartup(oldObservation)).toBeUndefined();
        expect(bridge.getActiveSession()).toBe(session);
        expect(bridge.isCurrentlyPlaying()).toBe(true);
        expect(readersClosed).not.toHaveBeenCalled();
        if (startup) {
          await expect(bridge.discardClipsStartup(observation)).resolves.toBe(true);
          expect(bridge.getActiveSession()).toBeNull();
          expect(bridge.isCurrentlyPlaying()).toBe(false);
          expect(readersClosed).toHaveBeenCalledOnce();
          expect(bridge.discardClipsStartup(observation)).toBeUndefined();
        }
      } finally {
        await bridge.dispose();
      }
    },
  );

  it.each([
    { host: 'unsupported-mode', mode: 'clips', succeeds: false },
    { host: 'incompatible-abi', mode: 'clips', succeeds: false },
    { host: 'not-present', mode: 'clips', succeeds: false },
    { host: 'available', mode: 'clips', succeeds: true },
    { host: undefined, mode: 'clips', succeeds: true },
    { host: 'unsupported-mode', mode: 'runtime-score', succeeds: true },
    { host: 'unsupported-mode', mode: 'ordinary-score', succeeds: true },
    { host: 'unsupported-mode', mode: 'blue-live', succeeds: true },
  ])('uses the probed voice host for $mode (status $host)', async ({ host, mode, succeeds }) => {
    const engineRuntime = {
      probe: vi.fn(async () => ({
        ok: true,
        selection: { executablePath: 'blue-engine' },
        report: {
          engine: { features: ['runtime-score-clips-v5'] },
          csound: host ? { runtimeScoreHost: host } : {},
        },
      })),
    } as unknown as EngineRuntimeService;
    const { bridge, fakeClient } = createRuntimeBridge(
      {
        supportsRuntimeScoreClips: () => true,
        getRuntimeScoreClipsStatus: async (owner?: RuntimeScoreOwner) => ({
          ok: true,
          status: {
            readiness: 'ready',
            owner: owner ?? { sessionId: 0n, generation: 21n },
            appliedRevision: 1n,
            frame: 10n,
            activeInstanceIds: [],
            queuedInstanceIds: [],
          },
        }),
      },
      mode === 'blue-live' ? 'blue-live' : 'realtime',
      engineRuntime,
    );
    const onClipsReadersClosed = vi.fn();
    const startup =
      mode === 'clips'
        ? {
            ...runtimeStartup,
            candidate: { ...runtimeStartup.candidate, clips: [] },
            onClipsStatus: vi.fn(),
            onClipsReadersClosed,
          }
        : mode === 'runtime-score'
          ? runtimeStartup
          : undefined;
    try {
      if (mode === 'blue-live') {
        await expect(bridge.startEngine()).resolves.toMatchObject({ ok: true });
        expect(fakeClient.createEngineCallCount).toBe(1);
        return;
      }
      const result = await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        startup,
      );
      if (succeeds) {
        expect(result).toEqual({ ok: true });
        expect(fakeClient.compiledOrcs).toHaveLength(1);
      } else {
        expect(result).toMatchObject({
          ok: false,
          runtimeFallbackReason: expect.stringMatching(
            /Project audio.*Csound 7.*Csound Library Override/,
          ),
        });
        expect(fakeClient.createEngineCallCount).toBe(0);
        expect(fakeClient.compiledOrcs).toEqual([]);
        expect(onClipsReadersClosed).toHaveBeenCalledOnce();
      }
    } finally {
      await bridge.dispose();
    }
  });

  async function wireRuntimeTest(clientOverrides: Record<string, unknown>) {
    const fixture = createRuntimeBridge(clientOverrides);
    await fixture.session.spawn();
    await fixture.session.awaitReady();
    const internals = fixture.bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
      runtimeScoreSession: unknown;
      refreshRuntimeScoreStatus(runtime: unknown): Promise<unknown>;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = fixture.session;
    return { ...fixture, internals };
  }

  it('fences Stop while a CSD snapshot is being written before any session exists', async () => {
    const bridge = new EngineBridge(windowStub(), 'blue-engine');
    const start = vi.spyOn(bridge, 'startEngine');
    let release!: () => void;
    const snapshot = vi.spyOn(renderCommand, 'writeTempCsdSnapshot').mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          release = () => resolve(null);
        }),
    );
    try {
      const play = bridge.playCSD(runtimeCsd);
      await vi.waitFor(() => expect(snapshot).toHaveBeenCalled());
      await bridge.stopPlayback();
      release();
      await expect(play).resolves.toMatchObject({ ok: false, fenced: true });
      expect(start).not.toHaveBeenCalled();
    } finally {
      snapshot.mockRestore();
    }
  });

  it('rechecks ownership after fallback shutdown before returning permission to render', async () => {
    let current = true;
    const { bridge, session } = await wireRuntimeTest({ supportsRuntimeScore: () => false });
    const shutdown = session.shutdown.bind(session);
    vi.spyOn(session, 'shutdown').mockImplementation(async (...args) => {
      const result = await shutdown(...args);
      current = false;
      return result;
    });
    const result = await bridge.playCSD(
      runtimeCsd,
      undefined,
      undefined,
      undefined,
      [],
      undefined,
      undefined,
      { ...runtimeStartup, isCurrent: () => current },
    );
    expect(result).toMatchObject({ ok: false, fenced: true });
    expect(result.runtimeFallbackReason).toBeUndefined();
  });

  it.each([false, true])(
    'follows the startup Play dependency through its boundary (rejected %s)',
    async (reject) => {
      let lookups = 0;
      const status = vi.fn(async (owner?: RuntimeScoreOwner, commandId = 0n) => {
        if (commandId) lookups++;
        const waiting = lookups === 1;
        return {
          ok: true,
          status: {
            owner: owner ?? { sessionId: 0n, generation: 7n },
            readiness: 'ready',
            transport: waiting || reject ? 'stopped' : 'playing',
            frame: 10n,
            acceptedRevision: 1n,
            appliedRevision: waiting || reject ? 0n : 1n,
            result: {
              identity: commandId,
              code: waiting ? 'admitted' : reject ? 'dependency' : 'applied',
            },
            lastDispatchError: 0,
          },
        };
      });
      const controls = vi.fn(async (control: RuntimeScoreControl) => ({
        ok: true,
        result: { identity: control.commandId, code: 'admitted', effectiveFrame: 0n },
      }));
      const { bridge, fakeClient } = await wireRuntimeTest({
        getRuntimeScoreStatus: status,
        controlRuntimeScore: controls,
      });
      const broadcast = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
      try {
        const result = await bridge.playCSD(
          runtimeCsd,
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          { ...runtimeStartup, loop: { startBeat: 0, endBeat: reject ? 0.00001 : 4 } },
        );
        expect(controls.mock.calls.map(([control]) => control.kind)).toEqual(['play']);
        expect(fakeClient.startCallCount).toBe(1);
        expect(lookups).toBeGreaterThanOrEqual(2);
        expect(broadcast).toHaveBeenCalledWith(
          RUNTIME_SCORE_STATUS_CHANNEL,
          expect.objectContaining({ transport: 'starting' }),
        );
        if (reject) expect(result.runtimeFallbackReason).toMatch(/play.*dependency/i);
        else {
          expect(result.ok).toBe(true);
          expect(broadcast).not.toHaveBeenCalledWith(
            RUNTIME_SCORE_STATUS_CHANNEL,
            expect.objectContaining({ transport: 'stopped' }),
          );
        }
      } finally {
        await bridge.dispose();
        broadcast.mockRestore();
      }
    },
  );

  it('resolves the original uncertain gesture seek without sending a second command (T082)', async () => {
    const { bridge, fakeClient } = await wireRuntimeTest({});
    try {
      await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        runtimeStartup,
      );
      const control = vi.fn(async () => ({ ok: false, ambiguous: true, message: 'Reply lost' }));
      const status = vi.fn(async (owner: RuntimeScoreOwner, commandId: bigint) => ({
        ok: true,
        status: {
          owner,
          readiness: 'ready',
          transport: 'playing',
          frame: 64n,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          result: { identity: commandId, code: 'applied' },
          lastDispatchError: 0,
        },
      }));
      Object.assign(fakeClient, { controlRuntimeScore: control, getRuntimeScoreStatus: status });
      const uncertain = vi.fn();
      expect(
        (
          await bridge.runtimeScoreControl(
            { sessionId: 1, type: 'seek', positionBeat: 4 },
            uncertain,
          )
        ).status,
      ).toBe('rejected');
      const id = uncertain.mock.calls[0]?.[0];
      expect(id).toEqual(expect.any(BigInt));
      expect(
        await bridge.getRuntimeScoreCommandOutcome(1, id, {
          positionBeat: 4,
          isCurrent: () => true,
        }),
      ).toBe('applied');
      expect(await bridge.getRuntimeScoreCommandOutcome(2, id, 'abandon')).toBe('unknown');
      expect(status).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 1n }), id);
      expect(control).toHaveBeenCalledTimes(1);
    } finally {
      await bridge.dispose();
    }
  });

  it('retries an unseen current ruler seek under its original ID and fences an unseen cancelled seek (T089)', async () => {
    const { bridge, fakeClient } = await wireRuntimeTest({});
    try {
      await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        runtimeStartup,
      );
      const status = (owner: RuntimeScoreOwner, id: bigint, lastCommandId: bigint) => ({
        ok: true,
        status: {
          owner,
          readiness: 'ready',
          transport: 'playing',
          frame: 64n,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastCommandId,
          result: { identity: id, code: 'not-seen' },
          lastDispatchError: 0,
        },
      });
      const observe = vi.fn(async (owner: RuntimeScoreOwner, id: bigint) => status(owner, id, 1n));
      let confirmed = false;
      const abandon = vi.fn(async (owner: RuntimeScoreOwner, id: bigint) =>
        status(owner, id, confirmed ? id : 1n),
      );
      let first = true;
      const control = vi.fn(async (seek: RuntimeScoreControl) => {
        if (first) {
          first = false;
          return { ok: false, ambiguous: true, message: 'Seek reply lost' };
        }
        return {
          ok: true,
          result: { identity: seek.commandId, code: 'applied', effectiveFrame: 64n },
        };
      });
      Object.assign(fakeClient, {
        getRuntimeScoreStatus: observe,
        resolveRuntimeScoreCommand: abandon,
        controlRuntimeScore: control,
      });
      const lost = vi.fn();
      expect(
        (await bridge.runtimeScoreControl({ sessionId: 1, type: 'seek', positionBeat: 4 }, lost))
          .status,
      ).toBe('rejected');
      expect(lost).toHaveBeenCalledExactlyOnceWith(2n);
      expect(
        await bridge.getRuntimeScoreCommandOutcome(1, 2n, {
          positionBeat: 4,
          isCurrent: () => true,
        }),
      ).toBe('applied');
      expect(control.mock.calls[1]).toEqual(control.mock.calls[0]);
      expect(await bridge.getRuntimeScoreCommandOutcome(1, 3n, 'abandon')).toBe('unknown');
      confirmed = true;
      expect(await bridge.getRuntimeScoreCommandOutcome(1, 3n, 'abandon')).toBe('not-applied');
      expect(abandon).toHaveBeenLastCalledWith(expect.objectContaining({ sessionId: 1n }), 3n);
      expect(control).toHaveBeenCalledTimes(2);
    } finally {
      await bridge.dispose();
    }
  });

  it('returns a live boundary rejection for the specific admitted command ID', async () => {
    const { bridge, fakeClient } = await wireRuntimeTest({});
    await bridge.playCSD(
      runtimeCsd,
      undefined,
      undefined,
      undefined,
      [],
      undefined,
      undefined,
      runtimeStartup,
    );
    const status = vi.fn(async (owner: RuntimeScoreOwner, commandId: bigint) => ({
      ok: true,
      status: {
        owner,
        readiness: 'ready',
        transport: 'playing',
        frame: 16n,
        acceptedRevision: 1n,
        appliedRevision: 1n,
        result: { identity: commandId, code: 'rejected' },
        lastDispatchError: 0,
      },
    }));
    Object.assign(fakeClient, {
      getRuntimeScoreStatus: status,
      controlRuntimeScore: async (control: RuntimeScoreControl) => ({
        ok: true,
        result: { identity: control.commandId, code: 'admitted', effectiveFrame: 0n },
      }),
    });
    await expect(
      bridge.runtimeScoreControl({ sessionId: 1, type: 'pause' }),
    ).resolves.toMatchObject({
      status: 'rejected',
      reason: expect.stringMatching(/pause.*rejected/i),
    });
    expect(status).toHaveBeenCalledWith({ sessionId: 1n, generation: 21n }, 2n);
    await bridge.dispose();
  });

  it.each(['rejected', 'unavailable'] as const)(
    'replays an admitted revision at its predecessor and classifies %s',
    async (code) => {
      const { bridge, fakeClient } = await wireRuntimeTest({});
      await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        runtimeStartup,
      );
      const publish = vi
        .fn()
        .mockResolvedValueOnce({ ok: true, result: { identity: 2n, code: 'admitted' } })
        .mockResolvedValueOnce(
          code === 'rejected'
            ? { ok: true, result: { identity: 2n, code } }
            : { ok: false, message: 'Connection lost' },
        );
      Object.assign(fakeClient, { publishRuntimeScore: publish });
      try {
        const result = await bridge.publishRuntimeScoreRevision(
          { ...runtimeStartup.candidate, revision: 2n },
          () => true,
        );
        expect(result.ok).toBe(false);
        expect(result).toMatchObject(
          code === 'rejected'
            ? { message: expect.stringMatching(/rejected/i) }
            : { ambiguous: true },
        );
        if (code === 'rejected') expect(result).not.toHaveProperty('ambiguous');
        expect(publish.mock.calls[0][0]).toEqual(publish.mock.calls[1][0]);
      } finally {
        await bridge.dispose();
      }
    },
  );

  it.each([
    ['Move cutoff automation', { kind: 'missing-channel', channel: 'lost_cutoff' }, /lost_cutoff/i],
    ['Stack note starts', { kind: 'starts-per-block', limit: 64 }, /64.*starts.*block/i],
  ] as const)(
    'projects %s and its rejection cause while its predecessor plays',
    async (label, rejection, detail) => {
      const { bridge, fakeClient, internals } = await wireRuntimeTest({});
      const broadcast = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
      const publisher = new RuntimeScorePublisher();
      try {
        await bridge.playCSD(
          runtimeCsd,
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          runtimeStartup,
        );
        const rejected = {
          ok: true,
          result: { identity: 2n, code: 'rejected', effectiveFrame: 0n, rejection },
        };
        const publish = vi.fn().mockResolvedValue(rejected);
        if (rejection.kind === 'starts-per-block')
          publish.mockResolvedValueOnce({ ok: true, result: { identity: 2n, code: 'admitted' } });
        Object.assign(fakeClient, { publishRuntimeScore: publish });
        const lookup = vi.fn(async () => ({
          ok: true,
          status: {
            owner: { sessionId: 1n, generation: 21n },
            acceptedRevision: 1n,
            appliedRevision: 1n,
            frame: 12n,
            transport: 'playing',
            lastDispatchError: 0,
            result: rejected.result,
          },
        }));
        Object.assign(fakeClient, { resolveRuntimeScorePublication: lookup });
        publisher.start({
          documentId: 'score',
          revision: 1n,
          prepare: (revision, editLabel) => ({
            ok: true,
            snapshot: { ...runtimeStartup.candidate, revision, editLabel },
          }),
          submit: (candidate, current) => bridge.publishRuntimeScoreRevision(candidate, current),
          report: (revision, diagnostic) =>
            bridge.reportRuntimeScorePreparation(revision, diagnostic),
        });
        publisher.onCommit('score', 1, label);
        await vi.waitFor(() =>
          expect(broadcast).toHaveBeenLastCalledWith(
            RUNTIME_SCORE_STATUS_CHANNEL,
            expect.objectContaining({
              appliedRevision: 1,
              requestedRevision: 2,
              diagnostic: { kind: 'failed', reason: expect.stringMatching(detail) },
            }),
          ),
        );
        const projection = broadcast.mock.lastCall?.[1] as { diagnostic: { reason: string } };
        expect(projection.diagnostic.reason).toContain(label);
        expect(projection.diagnostic.reason).toMatch(/stop and play|spread|reduce/i);
        const nextLabel = 'Retry ' + label;
        rejected.result.identity = 3n;
        publish.mockResolvedValueOnce({ ok: false, ambiguous: true, message: 'reply unavailable' });
        publisher.onCommit('score', 2, nextLabel);
        await vi.waitFor(() => expect(publish.mock.lastCall?.[0]?.revision).toBe(3n));
        await internals.refreshRuntimeScoreStatus(internals.runtimeScoreSession);
        expect(lookup).toHaveBeenCalledWith({ sessionId: 1n, generation: 21n }, 3n);
        const recovered = broadcast.mock.lastCall?.[1] as typeof projection;
        expect(recovered).toMatchObject({ requestedRevision: 3, appliedRevision: 1 });
        expect(recovered.diagnostic.reason).toContain(nextLabel);
        expect(recovered.diagnostic.reason).toMatch(detail);
      } finally {
        publisher.stop();
        await bridge.dispose();
        broadcast.mockRestore();
      }
    },
  );

  it.each(['pan write', 'predecessor lookup', 'engine send'] as const)(
    'publishes only current notes before first send and settles a sent edit across a held %s',
    async (hold) => {
      const { bridge, fakeClient } = await wireRuntimeTest({});
      const publisher = new RuntimeScorePublisher();
      let release!: () => void;
      const held = new Promise<void>((resolve) => {
        release = resolve;
      });
      try {
        await bridge.playCSD(
          runtimeCsd,
          undefined,
          undefined,
          undefined,
          [],
          undefined,
          undefined,
          runtimeStartup,
        );
        const fixedChannels = [{ name: 'pan', value: 0 }];
        const fixed = new RuntimeScoreFixedChannels({ ...runtimeStartup.candidate, fixedChannels });
        const pan = hold === 'pan write' ? fixed.beginLive(fixedChannels) : undefined;
        await pan?.ready();
        const sent: RuntimeScoreCandidate[] = [];
        const results = new Map<bigint, boolean>();
        let appliedRevision = 1n;
        let reached!: () => void;
        const waiting = new Promise<void>((resolve) => {
          reached = resolve;
        });
        Object.assign(fakeClient, {
          getRuntimeScoreStatus: async (owner: RuntimeScoreOwner) => {
            if (hold === 'predecessor lookup') {
              reached();
              await held;
            }
            return {
              ok: true,
              status: {
                owner,
                readiness: 'ready',
                transport: 'playing',
                frame: 64n,
                acceptedRevision: appliedRevision,
                appliedRevision,
                lastDispatchError: 0,
              },
            };
          },
          publishRuntimeScore: async (candidate: RuntimeScoreCandidate) => {
            sent.push(candidate);
            if (hold === 'engine send') {
              reached();
              await held;
            }
            appliedRevision = candidate.revision;
            return {
              ok: true,
              result: { identity: candidate.revision, code: 'admitted', effectiveFrame: 0n },
            };
          },
        });
        const report = vi.fn();
        publisher.start({
          documentId: 'doc',
          revision: 1n,
          report,
          prepare: (revision) => ({
            ok: true,
            snapshot: {
              ...runtimeStartup.candidate,
              revision,
              events:
                revision === 2n ? [{ key: 1n, startBeat: 4, endBeat: 5, pfields: [1, 4, 1] }] : [],
              fixedChannels: [{ name: 'pan', value: 0.75 }],
            },
          }),
          submit: async (snapshot, canSend) => {
            const result = fixed.publish(
              snapshot,
              (selected) => bridge.publishRuntimeScoreRevision(selected, canSend),
              async () => 'unknown',
            );
            if (hold === 'pan write') reached();
            const settled = await result;
            results.set(snapshot.revision, settled.ok);
            return settled;
          },
        });
        publisher.onCommit('doc', 1, 'Add note and change pan');
        await waiting;
        publisher.onCommit('doc', 2, 'Delete note');
        pan?.finish();
        release();
        await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(3n));
        expect(sent.map((c) => [c.revision, c.events.length])).toEqual(
          hold === 'engine send'
            ? [
                [2n, 1],
                [3n, 0],
              ]
            : [[3n, 0]],
        );
        expect(sent.at(-1)?.expectedAppliedRevision).toBe(hold === 'engine send' ? 2n : 1n);
        expect(results.get(2n)).toBe(hold === 'engine send');
        expect(sent.flatMap((c) => c.fixedChannels ?? [])).toEqual([{ name: 'pan', value: 0.75 }]);
      } finally {
        release();
        publisher.stop();
        await bridge.dispose();
      }
    },
  );

  it('looks up the reserved Score revision within its original performance', async () => {
    const { bridge, fakeClient } = await wireRuntimeTest({});
    try {
      await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        runtimeStartup,
      );
      const sessionId = bridge.getRuntimeScoreSessionId()!;
      const lookup = vi.fn();
      Object.assign(fakeClient, { resolveRuntimeScorePublication: lookup });
      const owner = { sessionId: BigInt(sessionId), generation: 21n };
      const status = (code: string, identity = 2n, generation = 21n) => ({
        ok: true,
        status: { owner: { ...owner, generation }, result: { identity, code } },
      });
      lookup
        .mockResolvedValueOnce({ ok: false, message: 'unavailable' })
        .mockResolvedValueOnce(status('admitted'))
        .mockResolvedValueOnce(status('applied'))
        .mockResolvedValueOnce(status('not-seen'))
        .mockResolvedValueOnce(status('rejected'))
        .mockResolvedValueOnce(status('expired'))
        .mockResolvedValueOnce(status('not-seen', 3n))
        .mockResolvedValueOnce(status('not-seen', 2n, 22n));
      for (const expected of [
        'unknown',
        'unknown',
        'applied',
        'not-applied',
        'not-applied',
        'unknown',
        'unknown',
        'unknown',
      ]) {
        await expect(bridge.getRuntimeScoreRevisionOutcome(sessionId, 2n)).resolves.toBe(expected);
        expect(lookup).toHaveBeenLastCalledWith(owner, 2n);
      }
      await expect(bridge.getRuntimeScoreRevisionOutcome(sessionId + 1, 2n)).resolves.toBe(
        'unknown',
      );
      expect(lookup).toHaveBeenCalledTimes(8);
    } finally {
      await bridge.dispose();
    }
  });

  it('recovers the polling connection without losing a labelled edit diagnostic', async () => {
    const { bridge, fakeClient, internals } = await wireRuntimeTest({});
    const broadcast = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
    try {
      await bridge.playCSD(
        runtimeCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        undefined,
        runtimeStartup,
      );
      const diagnostic = { kind: 'failed' as const, reason: 'Move note: Stop and play to apply.' };
      bridge.reportRuntimeScorePreparation(2n, diagnostic);
      const status = (fakeClient as unknown as { getRuntimeScoreStatus: ReturnType<typeof vi.fn> })
        .getRuntimeScoreStatus;
      status.mockResolvedValueOnce({ ok: false, message: 'Timed out' });
      await internals.refreshRuntimeScoreStatus(internals.runtimeScoreSession);
      expect(broadcast).toHaveBeenLastCalledWith(
        RUNTIME_SCORE_STATUS_CHANNEL,
        expect.objectContaining({ diagnostic, connectionError: 'Timed out', appliedRevision: 1 }),
      );
      await internals.refreshRuntimeScoreStatus(internals.runtimeScoreSession);
      const healthy = broadcast.mock.lastCall?.[1];
      expect(healthy).toMatchObject({ diagnostic, appliedRevision: 1 });
      expect(healthy).not.toHaveProperty('connectionError');
      status.mockResolvedValueOnce({
        ok: true,
        status: {
          owner: { sessionId: 1n, generation: 21n },
          frame: 30n,
          acceptedRevision: 2n,
          appliedRevision: 2n,
          transport: 'playing',
          lastDispatchError: 0,
        },
      });
      await internals.refreshRuntimeScoreStatus(internals.runtimeScoreSession);
      expect(broadcast.mock.lastCall?.[1]).toMatchObject({
        appliedRevision: 2,
        diagnostic: undefined,
      });
    } finally {
      await bridge.dispose();
      broadcast.mockRestore();
    }
  });

  function createEligibleScoreData(): BlueData {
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
    note.duration = 1;
    note.initFields(roll.getFieldDefinitions());
    roll.addNote(note);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);
    return data;
  }

  it('plays the whole CSD and sends the range fallback reason when the render end cuts a project tempo ramp (T097)', async () => {
    const data = createEligibleScoreData();
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setEnabled(true);
    tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    const roll = (data.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
    roll.getNotes()[0]!.setStart(1);
    data.setRenderEndTime(2);
    const prepared = prepareRuntimeScore(data);
    if (prepared.eligible) throw new Error('The clipped ramp was admitted to Runtime Score');
    expect(prepared.reason).toMatch(/linear project tempo ramp/i);

    const publish = vi.fn();
    const { bridge, fakeClient } = await wireRuntimeTest({ publishRuntimeScore: publish });
    const output = vi.fn();
    bridge.setOutputCallback(output);
    const broadcast = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
    try {
      expect(await bridge.playCSD(data.toCSD())).toMatchObject({ ok: true });
      bridge.sendRuntimeScoreFallback('ramp-project', prepared.reason);
      expect(output).toHaveBeenCalledWith(
        `Using standard Score playback. ${prepared.reason}\n`,
        'stdout',
      );
      expect(fakeClient.startCallCount).toBe(1);
      expect(publish).not.toHaveBeenCalled();
      expect(bridge.hasRuntimeScorePlayback()).toBe(false);
      expect(broadcast).toHaveBeenCalledWith(
        RUNTIME_SCORE_STATUS_CHANNEL,
        expect.objectContaining({
          path: 'static',
          documentId: 'ramp-project',
          reason: prepared.reason,
        }),
      );
    } finally {
      await bridge.dispose();
      broadcast.mockRestore();
    }
  });

  it.each([
    { label: 'unextended library', readiness: 'no-extension' as const, mutate: () => {} },
    { label: 'partial mock', readiness: 'incompatible-extension' as const, mutate: () => {} },
    { label: 'qualified host', readiness: 'ready' as const, mutate: () => {} },
    {
      label: 'held/tied note',
      readiness: 'ready' as const,
      mutate: (data: BlueData) => {
        const roll = (data.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        const held = new PianoNote();
        held.start = 1;
        held.duration = -1;
        held.initFields(roll.getFieldDefinitions());
        roll.addNote(held);
      },
    },
    {
      label: 'file-backed AudioClip',
      readiness: 'ready' as const,
      mutate: (data: BlueData) => {
        data.getMixer().setPanningEnabled(false);
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        const clip = new AudioClip();
        clip.setAudioFile('/tmp/sample.wav');
        clip.setStartTime(TimePosition.beats(0));
        clip.setSubjectiveDuration(TimeDuration.beats(2));
        track.push(clip);
        data.getScore().push(group);
      },
    },
    {
      label: 'unsupported GenericScore',
      readiness: 'ready' as const,
      mutate: (data: BlueData) => {
        const score = new GenericScore();
        score.setScoreText('i 1 0 1 440 0.1');
        (data.getScore()[0] as PolyObject)[0]!.push(score);
      },
    },
  ])(
    'decides readiness/eligibility before session activation and sends fallback reason to renderer ($label)',
    async ({ readiness, mutate }) => {
      const broadcastSpy = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
      try {
        const data = createEligibleScoreData();
        mutate(data);
        const prepared = prepareRuntimeScore(data);
        const { bridge, child, fakeClient, session } = createRuntimeBridge({
          getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
            ok: true,
            status: {
              readiness,
              owner: owner ?? { sessionId: 0n, generation: 21n },
              transport: 'stopped' as const,
              frame: 0n,
              positionBeat: 0,
              positionSeconds: 0,
              acceptedRevision: 0n,
              appliedRevision: 0n,
              lastDispatchError: 0,
            },
          })),
        });
        await session.spawn();
        await session.awaitReady();
        const internals = bridge as unknown as {
          startEngine: () => Promise<{ ok: boolean }>;
          activeSession: EngineSession;
        };
        internals.startEngine = vi.fn(async () => ({ ok: true }));
        internals.activeSession = session;

        if (!prepared.eligible) {
          bridge.sendRuntimeScoreFallback('doc-1', prepared.reason);
          expect(fakeClient.startCallCount).toBe(0);
          expect(bridge.hasRuntimeScorePlayback()).toBe(false);
          expect(broadcastSpy).toHaveBeenCalledWith(
            RUNTIME_SCORE_STATUS_CHANNEL,
            expect.objectContaining({
              path: 'static',
              documentId: 'doc-1',
              reason: prepared.reason,
            }),
          );
          await bridge.dispose();
          return;
        }

        const result = await bridge.playCSD(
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
            documentId: 'doc-1',
            isCurrent: () => true,
          },
        );

        if (readiness === 'ready') {
          expect(result).toEqual({ ok: true });
          expect(bridge.hasRuntimeScorePlayback()).toBe(true);
          await bridge.dispose();
        } else {
          expect(result.ok).toBe(false);
          expect(result.runtimeFallbackReason).toBeTruthy();
          expect(fakeClient.startCallCount).toBe(0);
          expect(child.killed).toBe(true);
          expect(bridge.hasRuntimeScorePlayback()).toBe(false);
          bridge.sendRuntimeScoreFallback('doc-1', result.runtimeFallbackReason!);
          expect(broadcastSpy).toHaveBeenCalledWith(
            RUNTIME_SCORE_STATUS_CHANNEL,
            expect.objectContaining({
              path: 'static',
              documentId: 'doc-1',
              reason: result.runtimeFallbackReason,
            }),
          );
        }
      } finally {
        broadcastSpy.mockRestore();
      }
    },
  );

  it('rejects Runtime Score startup on a blue-live bridge without dispatching', async () => {
    const { bridge, child, fakeClient, session } = createRuntimeBridge({}, 'blue-live');
    await session.spawn();
    await session.awaitReady();
    const internals = bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = session;

    const result = await bridge.playCSD(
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
        documentId: 'doc-live',
        isCurrent: () => true,
      },
    );
    expect(result.ok).toBe(false);
    expect(result.runtimeFallbackReason).toContain('Blue Live');
    expect(fakeClient.startCallCount).toBe(0);
    expect(child.killed).toBe(true);
    expect(bridge.hasRuntimeScorePlayback()).toBe(false);
  });

  it('surfaces ambiguous EngineClient replies on startup, publication, and controls without corrupting session state', async () => {
    const broadcastSpy = vi.spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows');
    try {
      // 1. Ambiguous startup publish falls back cleanly without leaving a partial session
      {
        const { bridge, child, fakeClient, session } = createRuntimeBridge({
          publishRuntimeScore: vi.fn(async () => ({
            ok: false as const,
            ambiguous: true as const,
            message: 'Lost status reply after publish timeout',
          })),
        });
        await session.spawn();
        await session.awaitReady();
        const internals = bridge as unknown as {
          startEngine: () => Promise<{ ok: boolean }>;
          activeSession: EngineSession;
        };
        internals.startEngine = vi.fn(async () => ({ ok: true }));
        internals.activeSession = session;

        const startupResult = await bridge.playCSD(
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
            documentId: 'doc-ambig',
            isCurrent: () => true,
          },
        );
        expect(startupResult.ok).toBe(false);
        expect(startupResult.runtimeFallbackReason).toContain(
          'Lost status reply after publish timeout',
        );
        expect(fakeClient.startCallCount).toBe(0);
        expect(child.killed).toBe(true);
        expect(bridge.hasRuntimeScorePlayback()).toBe(false);
        expect(bridge.getActiveSession()).toBeNull();
      }

      // 2. Ambiguous publication and control on active session surface uncertain errors while preserving session state
      let appliedRevision = 1n;
      let nextPublishAmbiguous = true;
      let nextControlAmbiguous = true;
      const { bridge, session } = createRuntimeBridge({
        getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
          ok: true as const,
          status: {
            readiness: 'ready' as const,
            owner: owner ?? { sessionId: 0n, generation: 21n },
            transport: 'playing' as const,
            frame: 10n,
            positionBeat: 1,
            positionSeconds: 1,
            acceptedRevision: appliedRevision,
            appliedRevision,
            lastDispatchError: 0,
          },
        })),
        publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => {
          if (candidate.revision === 2n && nextPublishAmbiguous) {
            nextPublishAmbiguous = false;
            return {
              ok: false as const,
              ambiguous: true as const,
              message: 'Publish timed out; outcome expired',
            };
          }
          appliedRevision = candidate.revision;
          return {
            ok: true as const,
            result: { identity: candidate.revision, code: 'applied' as const, effectiveFrame: 20n },
          };
        }),
        controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => {
          if (control.kind === 'pause' && nextControlAmbiguous) {
            nextControlAmbiguous = false;
            return {
              ok: false as const,
              ambiguous: true as const,
              message: 'Control timed out; status unavailable',
            };
          }
          return {
            ok: true as const,
            result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 12n },
          };
        }),
      });
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const started = await bridge.playCSD(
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
          documentId: 'doc-ambig',
          isCurrent: () => true,
        },
      );
      expect(started).toEqual({ ok: true });
      const activeSessionId = bridge.getRuntimeScoreSessionId();
      expect(activeSessionId).toBe(1);

      const pubRes = await bridge.publishRuntimeScoreRevision(
        {
          revision: 2n,
          endBeat: 4,
          tailSeconds: 0,
          tempo: [{ beat: 0, bpm: 60, linear: false }],
          events: [],
          automations: [],
        },
        () => true,
      );
      expect(pubRes).toMatchObject({
        ok: false,
        ambiguous: true,
        message: expect.stringContaining('Publish timed out; outcome expired'),
      });
      expect(bridge.hasRuntimeScorePlayback()).toBe(true);
      expect(bridge.getRuntimeScoreSessionId()).toBe(activeSessionId);
      expect(broadcastSpy).toHaveBeenCalledWith(
        RUNTIME_SCORE_STATUS_CHANNEL,
        expect.objectContaining({
          path: 'runtime',
          sessionId: activeSessionId,
          appliedRevision: 1,
          diagnostic: {
            kind: 'failed',
            reason: expect.stringContaining('Publish timed out; outcome expired'),
          },
        }),
      );

      // Publication slot is not wedged: a follow-up revision succeeds cleanly.
      const recoveredPub = await bridge.publishRuntimeScoreRevision(
        {
          revision: 3n,
          endBeat: 4,
          tailSeconds: 0,
          tempo: [{ beat: 0, bpm: 60, linear: false }],
          events: [],
          automations: [],
        },
        () => true,
      );
      expect(recoveredPub).toEqual({ ok: true, appliedRevision: 3n });

      const ctrlRes = await bridge.runtimeScoreControl({
        sessionId: activeSessionId!,
        type: 'pause',
      });
      expect(ctrlRes).toEqual({
        status: 'rejected',
        reason: expect.stringContaining('Control timed out; status unavailable'),
      });
      expect(bridge.hasRuntimeScorePlayback()).toBe(true);
      expect(bridge.getRuntimeScoreSessionId()).toBe(activeSessionId);

      // Subsequent control still operates on the intact session.
      await expect(
        bridge.runtimeScoreControl({ sessionId: activeSessionId!, type: 'pause' }),
      ).resolves.toEqual({ status: 'applied' });

      await bridge.dispose();
    } finally {
      broadcastSpy.mockRestore();
    }
  });

  it('broadcasts terminal stopped Runtime Score status before clearing session on unexpected exit, killEngine, and failed stopEngine (T047)', async () => {
    const sampleCsd =
      '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>';
    const makeRuntimeStartup = () => ({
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
      documentId: 'doc-t047',
      isCurrent: () => true,
    });

    // 1. Unexpected engine exit broadcasts transport: 'stopped' with failed diagnostic before clearing session
    {
      const child = new FakeChildProcess(9910);
      const registry = new FakeProcessRegistry();
      const fakeClient = new FakeEngineClient();
      Object.assign(fakeClient, {
        supportsRuntimeScore: vi.fn(() => true),
        getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
          ok: true as const,
          status: {
            readiness: 'ready' as const,
            owner: owner ?? { sessionId: 0n, generation: 5n },
            transport: 'playing' as const,
            frame: 10n,
            positionBeat: 1,
            positionSeconds: 1,
            acceptedRevision: 1n,
            appliedRevision: 1n,
            lastDispatchError: 0,
          },
        })),
        publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => ({
          ok: true as const,
          result: { identity: candidate.revision, code: 'applied' as const, effectiveFrame: 10n },
        })),
        controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => ({
          ok: true as const,
          result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 10n },
        })),
      });
      const bridge = new EngineBridge(
        windowStub(),
        '/bin/blue-engine',
        5555,
        5556,
        'realtime',
        undefined,
        {
          createSession: (request: EngineSessionCreationRequest) =>
            new EngineSession(request, {
              spawn: () => child as never,
              createClient: () => fakeClient as never,
              registerManifest: (m) => registry.registerEngineProcess(m),
              removeManifest: (p) => registry.removeEngineProcessRecord(p),
            }),
          allocateEndpoints: async () => ({
            controlPort: 5555,
            pubPort: 5556,
            controlEndpoint: 'tcp://127.0.0.1:5555',
            pubEndpoint: 'tcp://127.0.0.1:5556',
          }),
        },
      );
      (bridge as unknown as { findEngine: () => string }).findEngine = () => '/bin/blue-engine';
      const observations: Array<{ payload: unknown; hasSessionDuringBroadcast: boolean }> = [];
      const broadcastSpy = vi
        .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
        .mockImplementation((channel, payload) => {
          if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
            observations.push({
              payload,
              hasSessionDuringBroadcast: bridge.hasRuntimeScorePlayback(),
            });
          }
        });
      try {
        await expect(
          bridge.playCSD(
            sampleCsd,
            undefined,
            undefined,
            undefined,
            [],
            undefined,
            undefined,
            makeRuntimeStartup(),
          ),
        ).resolves.toEqual({ ok: true });

        child.emit('exit', 1, 'SIGKILL');
        await vi.waitFor(() =>
          expect(
            observations.some(
              (entry) =>
                (entry.payload as { transport?: string }).transport === 'stopped' &&
                entry.hasSessionDuringBroadcast,
            ),
          ).toBe(true),
        );
        expect(observations.at(-1)?.payload).toMatchObject({
          path: 'runtime',
          transport: 'stopped',
          diagnostic: { kind: 'failed', reason: expect.stringContaining('Engine exited') },
        });
        expect(bridge.hasRuntimeScorePlayback()).toBe(false);
      } finally {
        broadcastSpy.mockRestore();
      }
    }

    // 2. Direct killEngine() broadcasts transport: 'stopped' with unavailable diagnostic before clearing session
    {
      const { bridge, session } = createRuntimeBridge();
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
        killEngine: () => Promise<boolean>;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const observations: Array<{ payload: unknown; hasSessionDuringBroadcast: boolean }> = [];
      const broadcastSpy = vi
        .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
        .mockImplementation((channel, payload) => {
          if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
            observations.push({
              payload,
              hasSessionDuringBroadcast: bridge.hasRuntimeScorePlayback(),
            });
          }
        });
      try {
        await expect(
          bridge.playCSD(
            sampleCsd,
            undefined,
            undefined,
            undefined,
            [],
            undefined,
            undefined,
            makeRuntimeStartup(),
          ),
        ).resolves.toEqual({ ok: true });

        await internals.killEngine();
        expect(observations.at(-1)).toMatchObject({
          hasSessionDuringBroadcast: true,
          payload: {
            path: 'runtime',
            transport: 'stopped',
            diagnostic: { kind: 'unavailable', reason: expect.any(String) },
          },
        });
        expect(bridge.hasRuntimeScorePlayback()).toBe(false);
      } finally {
        broadcastSpy.mockRestore();
      }
    }

    // 3. Failed stopEngine() broadcasts transport: 'stopped' with failed diagnostic before clearing session
    {
      const { bridge, session } = createRuntimeBridge({
        stop: vi.fn(async () => ({ ok: false, message: 'stop rejected' })),
      });
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const observations: Array<{ payload: unknown; hasSessionDuringBroadcast: boolean }> = [];
      const broadcastSpy = vi
        .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
        .mockImplementation((channel, payload) => {
          if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
            observations.push({
              payload,
              hasSessionDuringBroadcast: bridge.hasRuntimeScorePlayback(),
            });
          }
        });
      try {
        await expect(
          bridge.playCSD(
            sampleCsd,
            undefined,
            undefined,
            undefined,
            [],
            undefined,
            undefined,
            makeRuntimeStartup(),
          ),
        ).resolves.toEqual({ ok: true });

        await bridge.stopEngine();
        expect(observations.at(-1)).toMatchObject({
          hasSessionDuringBroadcast: true,
          payload: {
            path: 'runtime',
            transport: 'stopped',
            diagnostic: { kind: 'failed', reason: 'Engine stop failed: stop rejected' },
          },
        });
        expect(bridge.hasRuntimeScorePlayback()).toBe(false);
      } finally {
        broadcastSpy.mockRestore();
      }
    }
  });

  it('distinguishes explicit stopped from natural completed across Runtime Score controls, polling, and stopEngine (T053)', async () => {
    const sampleCsd =
      '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>';
    let polledTransport: 'playing' | 'stopped' | 'completed' = 'playing';
    const { bridge, session } = createRuntimeBridge({
      getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
        ok: true as const,
        status: {
          readiness: 'ready' as const,
          owner: owner ?? { sessionId: 0n, generation: 21n },
          transport: polledTransport,
          frame: 20n,
          positionBeat: 2,
          positionSeconds: 2,
          acceptedRevision: 1n,
          appliedRevision: 1n,
          lastDispatchError: 0,
        },
      })),
    });
    await session.spawn();
    await session.awaitReady();
    const internals = bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
      handleEngineState: (
        snapshot: EngineStateSnapshot,
        source: 'pubsub' | 'poll',
      ) => Promise<void>;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = session;

    const emitted: Array<{ transport?: string }> = [];
    const broadcastSpy = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation((channel, payload) => {
        if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
          emitted.push(payload as { transport?: string });
        }
      });
    try {
      await expect(
        bridge.playCSD(sampleCsd, undefined, undefined, undefined, [], undefined, undefined, {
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
          documentId: 'doc-t053',
          isCurrent: () => true,
        }),
      ).resolves.toEqual({ ok: true });

      const sessionId = bridge.getRuntimeScoreSessionId()!;
      await expect(bridge.runtimeScoreControl({ sessionId, type: 'stop' })).resolves.toEqual({
        status: 'applied',
      });
      // Even if a stale poll or engine state still says completed after explicit stop, project 'stopped'
      polledTransport = 'completed';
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
      expect(emitted.some((entry) => entry.transport === 'completed')).toBe(false);
      expect(emitted.at(-1)).toMatchObject({ path: 'runtime', transport: 'stopped' });
    } finally {
      broadcastSpy.mockRestore();
    }
  });

  it('guards runtimeFallback and post-await errors with isCurrent and fence so obsolete projects return fenced without fallback (T054)', async () => {
    const sampleCsd =
      '<CsoundSynthesizer><CsInstruments>sr=48000</CsInstruments><CsScore>f 0 3600</CsScore></CsoundSynthesizer>';

    // 1. Replacement (runtime.isCurrent -> false) during failing publishRuntimeScore kills engine & returns fenced
    {
      let isCurrentProject = true;
      const { bridge, child, fakeClient, session } = createRuntimeBridge({
        publishRuntimeScore: vi.fn(async () => {
          isCurrentProject = false;
          return {
            ok: false as const,
            result: { identity: 1n, code: 'rejected' as const, effectiveFrame: 0n },
          };
        }),
      });
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const res = await bridge.playCSD(
        sampleCsd,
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
          documentId: 'doc-t054-replace',
          isCurrent: () => isCurrentProject,
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true });
      expect(res.runtimeFallbackReason).toBeUndefined();
      expect(fakeClient.startCallCount).toBe(0);
      expect(child.killed).toBe(true);
      expect(bridge.getActiveSession()).toBeNull();
    }

    // 2. Thrown error after fence revocation during compileOrc kills engine & returns fenced without runtimeFallbackReason
    {
      let fenceOk = true;
      const { bridge, child, fakeClient, session } = createRuntimeBridge({
        compileOrc: vi.fn(async () => {
          fenceOk = false;
          throw new Error('socket closed mid-compile');
        }),
      });
      await session.spawn();
      await session.awaitReady();
      const internals = bridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      };
      internals.startEngine = vi.fn(async () => ({ ok: true }));
      internals.activeSession = session;

      const res = await bridge.playCSD(
        sampleCsd,
        undefined,
        undefined,
        undefined,
        [],
        undefined,
        { check: () => (fenceOk ? { ok: true } : { ok: false, message: 'Project replaced' }) },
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
          documentId: 'doc-t054-catch',
          isCurrent: () => true,
        },
      );
      expect(res).toMatchObject({ ok: false, fenced: true });
      expect(res.runtimeFallbackReason).toBeUndefined();
      expect(fakeClient.startCallCount).toBe(0);
      expect(child.killed).toBe(true);
      expect(bridge.getActiveSession()).toBeNull();
    }
  });

  it('emits pre-poll reportRuntimeScorePreparation updates when runtime.status is null (T058)', async () => {
    let releaseFirstPoll!: () => void;
    let pollCount = 0;
    const { bridge, session } = createRuntimeBridge({
      getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => {
        pollCount += 1;
        if (pollCount === 1) {
          // Startup readiness check resolves immediately
          return {
            ok: true as const,
            status: {
              readiness: 'ready' as const,
              owner: owner ?? { sessionId: 0n, generation: 21n },
              transport: 'stopped' as const,
              frame: 0n,
              positionBeat: 0,
              positionSeconds: 0,
              acceptedRevision: 0n,
              appliedRevision: 0n,
              lastDispatchError: 0,
            },
          };
        }
        // Post-start status poll stays pending until released so runtime.status === null
        await new Promise<void>((resolve) => {
          releaseFirstPoll = resolve;
        });
        return {
          ok: true as const,
          status: {
            readiness: 'ready' as const,
            owner: owner ?? { sessionId: 0n, generation: 21n },
            transport: 'playing' as const,
            frame: 10n,
            positionBeat: 0.5,
            positionSeconds: 0.5,
            acceptedRevision: 1n,
            appliedRevision: 1n,
            lastDispatchError: 0,
          },
        };
      }),
    });
    await session.spawn();
    await session.awaitReady();
    const internals = bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = session;

    const emitted: unknown[] = [];
    const broadcastSpy = vi
      .spyOn(workbenchWindowHost, 'broadcastToWorkbenchWindows')
      .mockImplementation((channel, payload) => {
        if (channel === RUNTIME_SCORE_STATUS_CHANNEL) {
          emitted.push(payload);
        }
      });
    try {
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
              revision: 1n,
              endBeat: 4,
              tailSeconds: 0,
              tempo: [{ beat: 0, bpm: 60, linear: false }],
              events: [],
              automations: [],
            },
            startBeat: 0,
            loop: null,
            documentId: 'doc-t058',
            isCurrent: () => true,
          },
        ),
      ).resolves.toEqual({ ok: true });

      bridge.reportRuntimeScorePreparation(2n, {
        kind: 'pending',
        reason: 'Preparing Move note',
      });
      bridge.reportRuntimeScorePreparation(3n, {
        kind: 'failed',
        reason: 'Add GenericScore: Stop and play to apply.',
      });

      expect(emitted).toEqual([
        expect.objectContaining({
          path: 'runtime',
          transport: 'playing',
          appliedRevision: null,
          requestedRevision: 2,
          diagnostic: { kind: 'pending', reason: 'Preparing Move note' },
        }),
        expect.objectContaining({
          path: 'runtime',
          transport: 'playing',
          appliedRevision: null,
          requestedRevision: 3,
          diagnostic: {
            kind: 'failed',
            reason: 'Add GenericScore: Stop and play to apply.',
          },
        }),
      ]);

      releaseFirstPoll?.();
      await bridge.dispose();
    } finally {
      broadcastSpy.mockRestore();
    }
  });

  it('negotiates 0x35 vs 0x34 Clips polling and emits identical-membership frame updates cleanly (T015, T021)', async () => {
    vi.useFakeTimers();
    const getFeedback = vi.fn(async (owner?: RuntimeScoreOwner) => ({
      ok: true as const,
      feedback: {
        readiness: 'ready' as const,
        owner: owner ?? { sessionId: 0n, generation: 21n },
        appliedRevision: 1n,
        frame:
          getFeedback.mock.calls.length <= 2
            ? 0n
            : getFeedback.mock.calls.length <= 4
              ? 12000n
              : 24000n,
        rows: [
          {
            instanceId: 7n,
            state: 'active' as const,
            audibleRevision: 1n,
            phaseFrames: BigInt(((getFeedback.mock.calls.length - 1) * 12000) % 48000),
            cycleFrames: 48000n,
            stopRevision: 0n,
            stopFrame: 0n,
          },
        ],
      },
    }));
    const getLegacyStatus = vi.fn(async (owner?: RuntimeScoreOwner) => ({
      ok: true as const,
      status: {
        readiness: 'ready' as const,
        owner: owner ?? { sessionId: 0n, generation: 21n },
        appliedRevision: 1n,
        frame: 0n,
        activeInstanceIds: [7n],
        queuedInstanceIds: [],
      },
    }));
    let engineStopped = false;
    const v6 = createRuntimeBridge({
      supportsRuntimeScoreClips: vi.fn(() => true),
      supportsRuntimeScoreClipsFeedback: vi.fn(() => true),
      getRuntimeScoreClipsFeedback: getFeedback,
      getRuntimeScoreClipsStatus: getLegacyStatus,
      stop: vi.fn(async () => {
        engineStopped = true;
        return { ok: true as const, message: '' };
      }),
      getEngineState: vi.fn(async () => ({
        ok: true as const,
        state: {
          state: (engineStopped ? 'stopped' : 'playing') as 'stopped' | 'playing',
          running: !engineStopped,
          sampleRate: 48000,
          ksmps: 64,
          sampleFrames: 0,
          sequence: 1,
        },
      })),
    });
    await v6.session.spawn();
    await v6.session.awaitReady();
    const v6Internals = v6.bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    v6Internals.startEngine = vi.fn(async () => ({ ok: true }));
    v6Internals.activeSession = v6.session;

    const observedV6: Array<{ status: RuntimeScoreClipsObservation | null; error?: string }> = [];
    try {
      await expect(
        v6.bridge.playCSD(runtimeCsd, undefined, undefined, undefined, [], undefined, undefined, {
          candidate: { ...runtimeStartup.candidate, clips: [] },
          startBeat: 0,
          loop: null,
          documentId: 'doc-clips-v6',
          isCurrent: () => true,
          onClipsStatus: (status, error) => observedV6.push({ status, error }),
        }),
      ).resolves.toEqual({ ok: true });

      expect(getLegacyStatus).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(250);
      await vi.advanceTimersByTimeAsync(250);

      expect(getLegacyStatus).not.toHaveBeenCalled();
      expect(observedV6.length).toBeGreaterThanOrEqual(3);
      expect(observedV6[1]?.status).toMatchObject({
        capability: 'feedback-v1',
        sampleRate: 48000,
        frame: 12000n,
        activeInstanceIds: [7n],
      });
      expect(observedV6[2]?.status).toMatchObject({
        capability: 'feedback-v1',
        frame: 12000n,
        observedAtMs: observedV6[1]?.status?.observedAtMs,
      });
      await vi.advanceTimersByTimeAsync(250);
      expect(observedV6[3]?.status).toMatchObject({
        capability: 'feedback-v1',
        sampleRate: 48000,
        frame: 24000n,
        activeInstanceIds: [7n],
      });

      vi.useRealTimers();
      await v6.bridge.stopEngine();
      expect(observedV6.at(-1)).toEqual({ status: null, error: undefined });
    } finally {
      await v6.bridge.dispose();
      vi.useRealTimers();
    }

    const v5 = createRuntimeBridge({
      supportsRuntimeScoreClips: vi.fn(() => true),
      supportsRuntimeScoreClipsFeedback: vi.fn(() => false),
      getRuntimeScoreClipsStatus: getLegacyStatus,
    });
    await v5.session.spawn();
    await v5.session.awaitReady();
    const v5Internals = v5.bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    v5Internals.startEngine = vi.fn(async () => ({ ok: true }));
    v5Internals.activeSession = v5.session;
    const observedV5: Array<RuntimeScoreClipsObservation | null> = [];
    try {
      await expect(
        v5.bridge.playCSD(runtimeCsd, undefined, undefined, undefined, [], undefined, undefined, {
          candidate: { ...runtimeStartup.candidate, clips: [] },
          startBeat: 0,
          loop: null,
          documentId: 'doc-clips-v5',
          isCurrent: () => true,
          onClipsStatus: (status) => observedV5.push(status),
        }),
      ).resolves.toEqual({ ok: true });

      expect(getLegacyStatus).toHaveBeenCalled();
      expect(observedV5[0]).toMatchObject({
        capability: 'v5-fallback',
        sampleRate: 48000,
        activeInstanceIds: [7n],
      });
      expect(observedV5[0]?.rows).toBeUndefined();
    } finally {
      await v5.bridge.dispose();
    }
  });

  it('prevents overlapping polls and marks feedback stale after two missed 250 ms samples (T015, T021)', async () => {
    vi.useFakeTimers();
    let releaseHungPoll: (() => void) | undefined;
    let pollStep = 0;
    const getFeedback = vi.fn(async (owner?: RuntimeScoreOwner) => {
      pollStep += 1;
      if (pollStep === 4) {
        await new Promise<void>((resolve) => {
          releaseHungPoll = resolve;
        });
      }
      return {
        ok: true as const,
        feedback: {
          readiness: 'ready' as const,
          owner: owner ?? { sessionId: 0n, generation: 21n },
          appliedRevision: 1n,
          frame: BigInt(pollStep * 12000),
          rows: [
            {
              instanceId: 3n,
              state: 'active' as const,
              audibleRevision: 1n,
              phaseFrames: 0n,
              cycleFrames: 48000n,
              stopRevision: 0n,
              stopFrame: 0n,
            },
          ],
        },
      };
    });
    const { bridge, session } = createRuntimeBridge({
      supportsRuntimeScoreClips: vi.fn(() => true),
      supportsRuntimeScoreClipsFeedback: vi.fn(() => true),
      getRuntimeScoreClipsFeedback: getFeedback,
    });
    await session.spawn();
    await session.awaitReady();
    const internals = bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = session;

    const observed: Array<RuntimeScoreClipsObservation | null> = [];
    try {
      await expect(
        bridge.playCSD(runtimeCsd, undefined, undefined, undefined, [], undefined, undefined, {
          candidate: { ...runtimeStartup.candidate, clips: [] },
          startBeat: 0,
          loop: null,
          documentId: 'doc-clips-overlap',
          isCurrent: () => true,
          onClipsStatus: (status) => observed.push(status),
        }),
      ).resolves.toEqual({ ok: true });

      // Poll #1 (250ms): succeeds cleanly (call 3, frame 36000n).
      await vi.advanceTimersByTimeAsync(250);
      expect(observed.at(-1)?.stale).toBeUndefined();
      const countBeforeHang = getFeedback.mock.calls.length;

      // Poll #2 (500ms): starts call 4 and hangs; single-flight skips Poll #3 (750ms) and marks stale (>= 500ms elapsed since Poll #1).
      await vi.advanceTimersByTimeAsync(250);
      expect(getFeedback.mock.calls.length).toBe(countBeforeHang + 1);
      expect(observed.at(-1)?.stale).toBeUndefined();

      await vi.advanceTimersByTimeAsync(250);
      expect(getFeedback.mock.calls.length).toBe(countBeforeHang + 1);
      expect(observed.at(-1)).toMatchObject({
        stale: true,
        frame: 36000n,
        unavailableReason: expect.stringContaining('missed two poll intervals'),
      });

      // Recovery once hung poll finishes and next tick succeeds.
      releaseHungPoll?.();
      await vi.advanceTimersByTimeAsync(250);
      expect(observed.at(-1)?.stale).toBeUndefined();
      expect(observed.at(-1)?.frame).toBe(60000n);
    } finally {
      releaseHungPoll?.();
      await bridge.dispose();
      vi.useRealTimers();
    }
  });

  it('rejects stale feedback owners and surfaces malformed or failed 0x35 polls as stale without fabricating transitions (T015, T021)', async () => {
    vi.useFakeTimers();
    let mode: 'ok' | 'stale-owner' | 'malformed' | 'rpc-fail' = 'ok';
    const getFeedback = vi.fn(async (owner?: RuntimeScoreOwner) => {
      if (mode === 'rpc-fail') {
        return { ok: false as const, message: 'ZMQ timeout' };
      }
      if (mode === 'stale-owner') {
        return {
          ok: true as const,
          feedback: {
            readiness: 'ready' as const,
            owner: { sessionId: 999n, generation: 21n },
            appliedRevision: 9n,
            frame: 999999n,
            rows: [],
          },
        };
      }
      if (mode === 'malformed') {
        return {
          ok: true as const,
          feedback: {
            readiness: 'ready' as const,
            owner: owner ?? { sessionId: 0n, generation: 21n },
            appliedRevision: 1n,
            frame: 24000n,
            rows: [
              {
                instanceId: 5n,
                state: 'active' as const,
                audibleRevision: 1n,
                phaseFrames: 48000n,
                cycleFrames: 48000n,
                stopRevision: 0n,
                stopFrame: 0n,
              },
            ],
          },
        };
      }
      return {
        ok: true as const,
        feedback: {
          readiness: 'ready' as const,
          owner: owner ?? { sessionId: 0n, generation: 21n },
          appliedRevision: 1n,
          frame: 12000n,
          rows: [
            {
              instanceId: 5n,
              state: 'active' as const,
              audibleRevision: 1n,
              phaseFrames: 12000n,
              cycleFrames: 48000n,
              stopRevision: 0n,
              stopFrame: 0n,
            },
          ],
        },
      };
    });
    const { bridge, session } = createRuntimeBridge({
      supportsRuntimeScoreClips: vi.fn(() => true),
      supportsRuntimeScoreClipsFeedback: vi.fn(() => true),
      getRuntimeScoreClipsFeedback: getFeedback,
    });
    await session.spawn();
    await session.awaitReady();
    const internals = bridge as unknown as {
      startEngine: () => Promise<{ ok: boolean }>;
      activeSession: EngineSession;
    };
    internals.startEngine = vi.fn(async () => ({ ok: true }));
    internals.activeSession = session;

    const observed: Array<RuntimeScoreClipsObservation | null> = [];
    try {
      await expect(
        bridge.playCSD(runtimeCsd, undefined, undefined, undefined, [], undefined, undefined, {
          candidate: { ...runtimeStartup.candidate, clips: [] },
          startBeat: 0,
          loop: null,
          documentId: 'doc-clips-stale',
          isCurrent: () => true,
          onClipsStatus: (status) => observed.push(status),
        }),
      ).resolves.toEqual({ ok: true });

      const countAfterOk = observed.length;
      mode = 'stale-owner';
      await vi.advanceTimersByTimeAsync(250);
      expect(observed.length).toBe(countAfterOk);

      mode = 'malformed';
      await vi.advanceTimersByTimeAsync(250);
      expect(observed.at(-1)).toMatchObject({
        stale: true,
        frame: 12000n,
        activeInstanceIds: [5n],
        unavailableReason: expect.stringContaining('invalid phase'),
      });

      mode = 'rpc-fail';
      await vi.advanceTimersByTimeAsync(250);
      expect(observed.at(-1)).toMatchObject({
        stale: true,
        frame: 12000n,
        activeInstanceIds: [5n],
        unavailableReason: 'ZMQ timeout',
      });
    } finally {
      await bridge.dispose();
      vi.useRealTimers();
    }
  });
});
