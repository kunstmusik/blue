import { ProjectAudioRollbackError } from './project-audio-coordinator';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { RuntimeScoreSharedResult, RuntimeScoreSharedSnapshot } from '@blue/engine-client';
import {
  ProjectAudioCoordinator,
  type ProjectAudioCoordinatorDeps,
  type ProjectAudioFence,
  type ProjectAudioHost,
  type ProjectAudioSnapshot,
} from './project-audio-coordinator';
import { makeProjectAudioHost, parkedProjectAudio } from '../test-support/project-audio';

const revision = 137n;
const documentId = 'project';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function runtime(generation: bigint): RuntimeScoreSharedSnapshot {
  return parkedProjectAudio({ sessionId: 1n, generation: generation + 1000n }, revision);
}

function makeHost(generation: bigint) {
  return makeProjectAudioHost(runtime(generation));
}

function fence(coordinator: ProjectAudioCoordinator): ProjectAudioFence {
  const { documentId, generation } = coordinator.snapshot();
  if (documentId === null) throw new Error('Expected an open project.');
  return { documentId, generation };
}

function header(snapshot: ProjectAudioSnapshot, commandId: bigint) {
  const native = snapshot.native;
  if (!native) throw new Error('Expected a ready host.');
  return {
    owner: native.owner,
    requiredAppliedRevision: native.appliedRevision,
    runToken: native.runToken,
    commandId,
  };
}

function fixture(lifetime: 'alwaysOn' | 'renderOnPlay') {
  const hosts: ReturnType<typeof makeHost>[] = [];
  const start = vi.fn(
    async ({ generation }: Parameters<ProjectAudioCoordinatorDeps['start']>[0]) => {
      const host = makeHost(generation);
      hosts.push(host);
      return host;
    },
  );
  const coordinator = new ProjectAudioCoordinator({ start });
  coordinator.setProject(documentId, lifetime);
  return { coordinator, start, hosts };
}

describe('project audio coordinator', () => {
  it('retires a completed Csound Score before arming the next Always On host', async () => {
    const first = makeHost(1n);
    const second = makeHost(2n);
    const closed = deferred<void>();
    first.dispose.mockReturnValueOnce(closed.promise);
    const start = vi
      .fn<ProjectAudioCoordinatorDeps['start']>()
      .mockResolvedValueOnce({ ...first, singleRun: true })
      .mockResolvedValueOnce({ ...second, singleRun: true });
    const coordinator = new ProjectAudioCoordinator({ start });
    coordinator.setProject(documentId, 'alwaysOn');
    const initial = fence(coordinator);
    await coordinator.acquire(initial);
    first.read.mockResolvedValueOnce({ ...runtime(1n), transport: 'completed' });
    await coordinator.refresh(initial);
    expect(await coordinator.replaceCompletedHost(initial, true)).toBe(true);
    expect(await coordinator.replaceCompletedHost(initial, true)).toBe(false);
    expect(start).toHaveBeenCalledTimes(1);
    closed.resolve();
    await vi.waitFor(() => expect(coordinator.snapshot().readiness).toBe('ready'));
    expect(start).toHaveBeenCalledTimes(2);
    expect(coordinator.snapshot().native?.transport).toBe('stopped');
    await coordinator.audioOff(fence(coordinator));
  });
  it('rearms cold audio after a preparation failure without opening a graph', async () => {
    const { coordinator, start } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    start.mockRejectedValueOnce(new Error('Realtime and Disk synthesis settings differ.'));
    expect(await coordinator.acquire(owner)).toMatchObject({ readiness: 'failed' });
    expect(await coordinator.audioOn(owner)).toMatchObject({ readiness: 'idle', diagnostic: null });
    expect(start).toHaveBeenCalledTimes(1);
    expect(await coordinator.acquire(owner)).toMatchObject({ readiness: 'ready' });
  });

  it.each(['retry', 'audio off', 'switch project'])(
    'retries a failed startup cleanup before opening another host on %s',
    async (action) => {
      const { coordinator, start } = fixture('renderOnPlay');
      const failed = makeHost(1n);
      failed.read.mockRejectedValueOnce(new Error('Invalid initial snapshot'));
      failed.dispose.mockRejectedValueOnce(new Error('Device busy'));
      start.mockResolvedValueOnce(failed);
      expect(await coordinator.powerOn(fence(coordinator))).toMatchObject({
        readiness: 'failed',
        diagnostic: 'Device busy',
      });
      const closed = deferred<void>();
      failed.dispose.mockReturnValueOnce(closed.promise);
      const recover = async () => {
        if (action === 'switch project') coordinator.setProject('other', 'renderOnPlay');
        if (action === 'audio off')
          expect(await coordinator.audioOff(fence(coordinator))).toBe(true);
        return coordinator.powerOn(fence(coordinator));
      };
      const pending = recover();
      await vi.waitFor(() => expect(failed.dispose).toHaveBeenCalledTimes(2));
      expect(start).toHaveBeenCalledOnce();
      closed.resolve();
      expect(await pending).toMatchObject({ readiness: 'ready', diagnostic: null });
      expect(start).toHaveBeenCalledTimes(2);
    },
  );

  it('never starts a second device while a previous host still fails to close', async () => {
    const { coordinator, hosts, start } = fixture('renderOnPlay');
    await coordinator.acquire(fence(coordinator));
    const host = hosts[0]!;
    host.dispose.mockRejectedValue(new Error('Still busy'));
    expect(await coordinator.audioOff(fence(coordinator))).toBe(false);
    expect(await coordinator.powerOn(fence(coordinator))).toMatchObject({
      readiness: 'failed',
      diagnostic: 'Still busy',
    });
    expect(host.dispose).toHaveBeenCalledTimes(2);
    expect(start).toHaveBeenCalledOnce();
    host.dispose.mockResolvedValue(undefined);
    expect(await coordinator.powerOn(fence(coordinator))).toMatchObject({ readiness: 'ready' });
    expect(host.dispose).toHaveBeenCalledTimes(3);
    expect(start).toHaveBeenCalledTimes(2);
  });

  it('keeps a device release failure visible when cold audio is rearmed', async () => {
    const { coordinator, start, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    await coordinator.acquire(owner);
    hosts[0]!.dispose.mockRejectedValueOnce(new Error('The device could not be closed.'));
    expect(await coordinator.audioOff(owner)).toBe(false);
    expect(await coordinator.audioOn(fence(coordinator))).toMatchObject({
      readiness: 'failed',
      diagnostic: 'The device could not be closed.',
    });
    expect(start).toHaveBeenCalledTimes(1);
  });

  it('shares a cold Play and Launch preparation and leaves Render on Play idle while editing', async () => {
    const { coordinator, start, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    expect(coordinator.snapshot().readiness).toBe('idle');
    expect(start).not.toHaveBeenCalled();
    const play = coordinator.acquire(owner);
    const launch = coordinator.acquire(owner);
    const [first, second] = await Promise.all([play, launch]);
    expect(first?.native).toMatchObject({
      transport: 'stopped',
      runToken: 0n,
      scoreParticipating: false,
    });
    expect(second).toEqual(first);
    expect(start).toHaveBeenCalledExactlyOnceWith({
      ...owner,
      lifetime: 'renderOnPlay',
      signal: expect.any(AbortSignal),
    });

    await expect(
      coordinator.control(owner, { ...header(first!, 1n), kind: 'play', positionBeat: 3 }),
    ).resolves.toMatchObject({
      status: 'processed',
      result: { code: 'applied' },
    });
    const playing = coordinator.snapshot();
    expect(playing.native).toMatchObject({ transport: 'playing', runToken: 1n });
    await coordinator.control(owner, {
      ...header(playing, 2n),
      kind: 'reserve',
      grid: 'bar',
      changes: [
        { trackKey: 1, source: { kind: 'clip', instanceId: 77n }, entry: 'triggerFromStart' },
      ],
    });
    expect(hosts[0]?.control).toHaveBeenCalledTimes(2);
    expect(start).toHaveBeenCalledTimes(1);
  });

  it('parks an Always On host, starts a fresh run on the same graph, and rejects delayed source commands', async () => {
    const { coordinator, start, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const parked = await coordinator.audioOn(owner);
    expect(parked?.native).toMatchObject({
      transport: 'stopped',
      runToken: 0n,
      appliedRevision: revision,
    });
    const host = hosts[0]!;
    expect(host.control).not.toHaveBeenCalled();

    await coordinator.control(owner, { ...header(parked!, 1n), kind: 'play', positionBeat: 0 });
    const firstRun = coordinator.snapshot();
    await coordinator.stop(owner, { ...header(firstRun, 2n), kind: 'stop' });
    const stopped = coordinator.snapshot();
    expect(stopped).toMatchObject({
      generation: owner.generation,
      readiness: 'ready',
      native: { transport: 'stopped', runToken: 2n },
    });
    expect(host.dispose).not.toHaveBeenCalled();

    await coordinator.control(owner, { ...header(stopped, 3n), kind: 'play', positionBeat: 12 });
    const running = coordinator.snapshot();
    expect(running.native).toMatchObject({
      transport: 'playing',
      runToken: 3n,
      appliedRevision: revision,
    });
    for (const source of [{ kind: 'clip', instanceId: 42n }, { kind: 'score' }] as const) {
      await expect(
        coordinator.control(owner, {
          ...header(firstRun, 4n),
          kind: 'reserve',
          grid: 'bar',
          changes: [{ trackKey: 1, source, entry: 'triggerFromStart' }],
        }),
      ).resolves.toMatchObject({ status: 'stale' });
    }
    await expect(
      coordinator.control(owner, { ...header(firstRun, 5n), kind: 'cancel', targetCommandId: 1n }),
    ).resolves.toMatchObject({ status: 'stale' });
    expect(host.control).toHaveBeenCalledTimes(3);
    expect(start).toHaveBeenCalledTimes(1);
  });

  it('checks accepted native ownership and current applied revision immediately before forwarding', async () => {
    const { coordinator, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    const parked = (await coordinator.acquire(owner))!;
    const host = hosts[0]!;
    host.patch({ acceptedRevision: revision + 1n, appliedRevision: revision + 1n });
    await expect(
      coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 0 }),
    ).resolves.toMatchObject({ status: 'stale' });
    expect(host.control).not.toHaveBeenCalled();
    expect(coordinator.snapshot().native?.appliedRevision).toBe(revision + 1n);
  });

  it('retires a host that reports a different native owner without forwarding the command', async () => {
    const { coordinator, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    const parked = (await coordinator.acquire(owner))!;
    const host = hosts[0]!;
    host.patch({ owner: { ...parked.native!.owner, sessionId: 2n } });
    await expect(
      coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 0 }),
    ).resolves.toMatchObject({
      status: 'unavailable',
      reason: expect.stringContaining('ownership'),
    });
    expect(host.control).not.toHaveBeenCalled();
    expect(host.dispose).toHaveBeenCalledTimes(1);
    expect(coordinator.snapshot()).toMatchObject({
      readiness: 'failed',
      generation: owner.generation + 1n,
    });
  });

  it('returns a retained native result for a repeated command after it advances the run token', async () => {
    const { coordinator, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const parked = (await coordinator.audioOn(owner))!;
    const play = { ...header(parked, 1n), kind: 'play', positionBeat: 2 } as const;
    const firstResult = await coordinator.control(owner, play);
    expect(await coordinator.control(owner, play)).toEqual(firstResult);
    expect(hosts[0]?.control).toHaveBeenCalledTimes(2);
    expect(coordinator.snapshot().native?.runToken).toBe(1n);
  });

  it('keeps a running graph after a native refusal and retires it on a terminal host fault', async () => {
    const { coordinator, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const parked = (await coordinator.audioOn(owner))!;
    const play = { ...header(parked, 1n), kind: 'play', positionBeat: 2 } as const;
    await coordinator.control(owner, play);
    const playing = coordinator.snapshot();
    const host = hosts[0]!;
    const reserve = {
      ...header(playing, 2n),
      kind: 'reserve',
      grid: 'bar',
      changes: [
        { trackKey: 1, source: { kind: 'clip', instanceId: 42n }, entry: 'triggerFromStart' },
      ],
    } as const;
    const failure = (reason: 'capacity' | 'host-fault'): RuntimeScoreSharedResult => ({
      identity: reserve.commandId,
      kind: reserve.kind,
      code: 'rejected',
      runToken: reserve.runToken,
      revision: reserve.requiredAppliedRevision,
      targetCommandId: reserve.commandId,
      effective: { frame: 64n, order: 0 },
      reason,
      members: [],
    });
    host.control.mockResolvedValueOnce(failure('capacity'));
    await expect(coordinator.control(owner, reserve)).resolves.toMatchObject({
      result: { reason: 'capacity' },
    });
    expect(coordinator.snapshot()).toMatchObject({
      generation: owner.generation,
      native: { transport: 'playing' },
    });
    expect(host.dispose).not.toHaveBeenCalled();

    host.control.mockResolvedValueOnce(failure('host-fault'));
    await expect(coordinator.control(owner, reserve)).resolves.toMatchObject({
      result: { reason: 'host-fault' },
    });
    expect(coordinator.snapshot()).toMatchObject({
      generation: owner.generation + 1n,
      readiness: 'failed',
      diagnostic: expect.stringMatching(/frame 64.*Audio On.*Play/),
      native: null,
    });
    expect(host.dispose).toHaveBeenCalledTimes(1);
  });

  it.each(['renderOnPlay', 'alwaysOn'] as const)(
    'retires a terminal %s host first observed after Play has applied',
    async (lifetime) => {
      const { coordinator, hosts } = fixture(lifetime);
      const owner = fence(coordinator);
      const parked = (await coordinator.acquire(owner))!;
      const play = { ...header(parked, 1n), kind: 'play', positionBeat: 0 } as const;
      await expect(coordinator.control(owner, play)).resolves.toMatchObject({
        status: 'processed',
        result: { code: 'applied' },
      });
      hosts[0]!.patch({ readiness: 'host-fault', frame: 1536n, transport: 'stopped' });
      await expect(coordinator.refresh(owner)).resolves.toMatchObject({
        readiness: 'failed',
        generation: owner.generation + 1n,
        native: null,
        diagnostic: expect.stringMatching(/frame 1536.*Audio On.*Play/),
      });
      await expect(coordinator.refresh(owner)).resolves.toBeNull();
      expect(hosts[0]!.dispose).toHaveBeenCalledTimes(1);
      expect(hosts).toHaveLength(1);
      const next = fence(coordinator);
      await expect(coordinator.acquire(next)).resolves.toMatchObject({
        generation: next.generation,
        readiness: 'ready',
        diagnostic: null,
      });
      expect(hosts).toHaveLength(2);
    },
  );

  it('drains the natural ending before releasing the device at the last cold use', async () => {
    const { coordinator, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    const parked = (await coordinator.acquire(owner))!;
    await coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 0 });
    const host = hosts[0]!;
    host.patch({ transport: 'draining' });
    expect((await coordinator.refresh(owner))?.native?.transport).toBe('draining');
    expect(host.dispose).not.toHaveBeenCalled();
    host.patch({ transport: 'completed', scoreParticipating: false });
    await coordinator.refresh(owner);
    expect(coordinator.snapshot()).toMatchObject({
      readiness: 'idle',
      generation: owner.generation + 1n,
    });
    expect(host.dispose).toHaveBeenCalledTimes(1);
  });

  it('releases a cold graph if its first musical start is declined', async () => {
    const { coordinator, hosts } = fixture('renderOnPlay');
    const owner = fence(coordinator);
    const parked = (await coordinator.acquire(owner))!;
    const host = hosts[0]!;
    host.control.mockResolvedValueOnce({
      identity: 1n,
      kind: 'play',
      code: 'rejected',
      runToken: 0n,
      revision,
      targetCommandId: 1n,
      reason: 'unready',
      members: [],
    });
    await expect(
      coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 2 }),
    ).resolves.toMatchObject({ result: { code: 'rejected' } });
    expect(coordinator.snapshot()).toMatchObject({ readiness: 'idle', native: null });
    expect(host.dispose).toHaveBeenCalledTimes(1);
  });

  it('defers lifetime changes until transport stops and protects the parked graph until then', async () => {
    const { coordinator, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const parked = (await coordinator.audioOn(owner))!;
    await coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 0 });
    coordinator.setDesiredLifetime(documentId, 'renderOnPlay');
    expect(coordinator.snapshot()).toMatchObject({
      desiredLifetime: 'renderOnPlay',
      effectiveLifetime: 'alwaysOn',
    });
    expect(hosts[0]?.dispose).not.toHaveBeenCalled();
    await coordinator.stop(owner, { ...header(coordinator.snapshot(), 2n), kind: 'stop' });
    expect(coordinator.snapshot()).toMatchObject({
      readiness: 'idle',
      effectiveLifetime: 'renderOnPlay',
    });
    expect(hosts[0]?.dispose).toHaveBeenCalledTimes(1);
  });

  it('releases a quiet warm start that finishes after switching to Render on Play', async () => {
    const { coordinator, start } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const host = makeHost(owner.generation);
    const reading = deferred<void>();
    const firstRead = deferred<RuntimeScoreSharedSnapshot>();
    start.mockResolvedValueOnce(host);
    host.read.mockImplementationOnce(() => {
      reading.resolve();
      return firstRead.promise;
    });
    const preparing = coordinator.audioOn(owner);
    await reading.promise;
    const signal = start.mock.calls[0]![0].signal;
    const publish = vi.fn();
    const unsubscribe = coordinator.subscribe(publish);

    coordinator.setDesiredLifetime(documentId, 'renderOnPlay');
    firstRead.resolve(runtime(owner.generation));
    expect(await preparing).toBeNull();
    expect(signal.aborted).toBe(true);
    expect(host.dispose).toHaveBeenCalledTimes(1);
    expect(start).toHaveBeenCalledTimes(1);
    expect(coordinator.snapshot()).toMatchObject({
      generation: owner.generation + 1n,
      effectiveLifetime: 'renderOnPlay',
      readiness: 'idle',
      native: null,
    });
    expect(publish.mock.calls.every(([snapshot]) => snapshot.native === null)).toBe(true);
    unsubscribe();
  });

  it('preserves an explicit Play or Launch that claimed the pending warm start', async () => {
    const { coordinator, start } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const pending = deferred<ReturnType<typeof makeHost>>();
    start.mockReturnValueOnce(pending.promise);
    const explicit = coordinator.acquire(owner);
    coordinator.setDesiredLifetime(documentId, 'renderOnPlay');
    const host = makeHost(owner.generation);
    pending.resolve(host);

    const parked = (await explicit)!;
    expect(parked).toMatchObject({
      generation: owner.generation,
      readiness: 'ready',
      effectiveLifetime: 'renderOnPlay',
    });
    expect(start.mock.calls[0]![0].signal.aborted).toBe(false);
    expect(start).toHaveBeenCalledTimes(1);
    expect(host.dispose).not.toHaveBeenCalled();
    await coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 1 });
    expect(coordinator.snapshot().native?.transport).toBe('playing');
    await coordinator.stop(owner, { ...header(coordinator.snapshot(), 2n), kind: 'stop' });
    expect(host.dispose).toHaveBeenCalledTimes(1);
  });

  it.each(['renderOnPlay', 'alwaysOn'] as const)(
    'fences a %s startup when the selected output changes and waits for its late device release',
    async (lifetime) => {
      const { coordinator, start } = fixture(lifetime);
      const owner = fence(coordinator);
      const pending = deferred<ReturnType<typeof makeHost>>();
      const started = deferred<AbortSignal>();
      start.mockImplementationOnce(({ signal }) => {
        started.resolve(signal);
        return pending.promise;
      });
      const previous = coordinator.acquire(owner);
      const previousSignal = await started.promise;
      const replacement = coordinator.replaceOutput(owner);
      expect(previousSignal.aborted).toBe(true);
      const next = fence(coordinator);
      expect(next.generation).toBe(owner.generation + 1n);
      expect(await coordinator.replaceOutput(owner)).toBe(false);

      const late = makeHost(owner.generation);
      const releasing = deferred<void>();
      const released = deferred<void>();
      late.dispose.mockImplementationOnce(() => {
        releasing.resolve();
        return released.promise;
      });
      pending.resolve(late);
      await releasing.promise;
      expect(start).toHaveBeenCalledTimes(1);
      released.resolve();
      expect(await previous).toBeNull();
      expect(await replacement).toBe(true);
      expect(late.dispose).toHaveBeenCalledTimes(1);
      expect(late.read).not.toHaveBeenCalled();
      expect(await coordinator.audioOn(next)).toMatchObject({
        readiness: lifetime === 'alwaysOn' ? 'ready' : 'idle',
      });
      expect(start).toHaveBeenCalledTimes(lifetime === 'alwaysOn' ? 2 : 1);
    },
  );

  it.each(['parked', 'rolling'] as const)(
    'replaces a %s warm output and rejects stale command completions',
    async (mode) => {
      const { coordinator, start, hosts } = fixture('alwaysOn');
      const owner = fence(coordinator);
      const parked = (await coordinator.audioOn(owner))!;
      const host = hosts[0]!;
      coordinator.setProject(documentId, 'alwaysOn');
      expect(fence(coordinator)).toEqual(owner);
      expect(start).toHaveBeenCalledTimes(1);
      if (mode === 'rolling') {
        await coordinator.control(owner, { ...header(parked, 1n), kind: 'play', positionBeat: 0 });
      }
      const queued = {
        ...header(coordinator.snapshot(), 2n),
        kind: 'set-loop',
        loop: null,
      } as const;
      const entered = deferred<void>();
      const late = deferred<RuntimeScoreSharedResult>();
      host.control.mockImplementationOnce(() => {
        entered.resolve();
        return late.promise;
      });
      const pending = coordinator.control(owner, queued);
      await entered.promise;
      expect(await coordinator.replaceOutput(owner)).toBe(true);
      const next = fence(coordinator);
      expect(await coordinator.audioOn(next)).toMatchObject({
        readiness: 'ready',
        native: { transport: 'stopped' },
      });
      late.resolve(await host.control(queued));
      expect(await pending).toMatchObject({ status: 'stale' });
      expect(await coordinator.control(owner, queued)).toMatchObject({ status: 'stale' });
      expect(host.dispose).toHaveBeenCalledTimes(1);
      expect(hosts[1]?.control).not.toHaveBeenCalled();
    },
  );

  it('reports a device release failure and blocks replacement warmup', async () => {
    const { coordinator, start, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    await coordinator.audioOn(owner);
    hosts[0]!.dispose.mockRejectedValueOnce(new Error('Unable to release the old audio output.'));
    expect(await coordinator.replaceOutput(owner)).toBe(false);
    expect(await coordinator.audioOn(fence(coordinator))).toMatchObject({
      native: null,
      readiness: 'failed',
      diagnostic: 'Unable to release the old audio output.',
    });
    expect(start).toHaveBeenCalledTimes(1);
    expect(hosts[0]?.dispose).toHaveBeenCalledTimes(1);
  });

  it('cancels superseded preparation and waits for its late device release before opening a new project', async () => {
    const started = deferred<AbortSignal>();
    const pending = deferred<ProjectAudioHost>();
    const releasing = deferred<void>();
    const released = deferred<void>();
    const start = vi.fn(
      async ({ documentId, generation, signal }: ProjectAudioFence & { signal: AbortSignal }) => {
        if (documentId === 'old') {
          started.resolve(signal);
          return pending.promise;
        }
        return makeHost(generation);
      },
    );
    const coordinator = new ProjectAudioCoordinator({ start });
    coordinator.setProject('old', 'renderOnPlay');
    const old = fence(coordinator);
    const abandoned = coordinator.acquire(old);
    const signal = await started.promise;

    coordinator.setProject('new', 'alwaysOn');
    const next = fence(coordinator);
    const preparingNew = coordinator.audioOn(next);
    expect(signal.aborted).toBe(true);
    expect(start).toHaveBeenCalledTimes(1);
    const late = makeHost(old.generation);
    late.dispose.mockImplementation(() => {
      releasing.resolve();
      return released.promise;
    });
    pending.resolve(late);
    await releasing.promise;
    expect(late.dispose).toHaveBeenCalledTimes(1);
    expect(start).toHaveBeenCalledTimes(1);
    released.resolve();
    expect(await abandoned).toBeNull();
    expect(await preparingNew).toMatchObject({ documentId: 'new', readiness: 'ready' });
    expect(start).toHaveBeenCalledTimes(2);
    expect(late.control).not.toHaveBeenCalled();
  });

  it('keeps explicit Off across preference updates until an explicit use or Audio On', async () => {
    const { coordinator, start, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    await coordinator.audioOn(owner);
    const activeSignal = start.mock.calls[0]![0].signal;
    expect(activeSignal.aborted).toBe(false);
    expect(await coordinator.audioOff(owner)).toBe(true);
    expect(activeSignal.aborted).toBe(true);
    expect(hosts[0]?.dispose).toHaveBeenCalledTimes(1);
    coordinator.setDesiredLifetime(documentId, 'renderOnPlay');
    coordinator.setDesiredLifetime(documentId, 'alwaysOn');
    expect(await coordinator.replaceOutput(fence(coordinator))).toBe(true);
    expect(await coordinator.acquire(owner)).toBeNull();
    expect(coordinator.snapshot()).toMatchObject({ enabled: false, readiness: 'idle' });
    expect(start).toHaveBeenCalledTimes(1);
    const current = fence(coordinator);
    expect(await coordinator.acquire(current)).toMatchObject({ enabled: true, readiness: 'ready' });
    expect(start).toHaveBeenCalledTimes(2);
  });

  it('cancels a cold preparation on Stop without applying queued playback', async () => {
    const started = deferred<void>();
    const pending = deferred<ProjectAudioHost>();
    const start = vi.fn(async () => {
      started.resolve();
      return pending.promise;
    });
    const coordinator = new ProjectAudioCoordinator({ start });
    coordinator.setProject(documentId, 'renderOnPlay');
    const owner = fence(coordinator);
    const acquire = coordinator.acquire(owner);
    await started.promise;
    await coordinator.stop(owner);
    expect(coordinator.snapshot()).toMatchObject({
      readiness: 'idle',
      generation: owner.generation + 1n,
    });
    const late = makeHost(owner.generation);
    pending.resolve(late);
    expect(await acquire).toBeNull();
    expect(late.control).not.toHaveBeenCalled();
    expect(late.dispose).toHaveBeenCalledTimes(1);
  });

  it('ignores a late command response after Audio Off and permits an explicit new activation', async () => {
    const { coordinator, hosts } = fixture('alwaysOn');
    const owner = fence(coordinator);
    const parked = (await coordinator.audioOn(owner))!;
    const host = hosts[0]!;
    const entered = deferred<void>();
    const pending = deferred<RuntimeScoreSharedResult>();
    const play = { ...header(parked, 1n), kind: 'play', positionBeat: 2 } as const;
    host.control.mockImplementationOnce(() => {
      entered.resolve();
      return pending.promise;
    });
    const staleControl = coordinator.control(owner, play);
    await entered.promise;
    await coordinator.audioOff(owner);
    const rearmed = fence(coordinator);
    expect(await coordinator.acquire(rearmed)).toMatchObject({
      readiness: 'ready',
      generation: rearmed.generation,
    });
    pending.resolve(await host.control(play));
    expect(await staleControl).toMatchObject({ status: 'stale' });
    expect(coordinator.snapshot().native).toMatchObject({ transport: 'stopped', runToken: 0n });
    expect(host.dispose).toHaveBeenCalledTimes(1);
  });
});

describe('Project Audio power and performance uses', () => {
  it('shares preparation with transport and holds across Stop and mode changes', async () => {
    const { coordinator: c, start } = fixture('renderOnPlay');
    const f = fence(c);
    expect(start).not.toHaveBeenCalled();
    await Promise.all([c.acquire(f), c.powerOn(f), c.stop(f)]);
    c.setDesiredLifetime(documentId, 'alwaysOn');
    c.setDesiredLifetime(documentId, 'renderOnPlay');
    await c.releaseIfIdle(f);
    expect(c.snapshot()).toMatchObject({ powerHeld: true, readiness: 'ready' });
    expect(start).toHaveBeenCalledTimes(1);
    await c.audioOff(f);
    expect(c.snapshot()).toMatchObject({ powerHeld: false, readiness: 'idle' });
  });
  it('drains only after the last automatic use and ignores stale releases', async () => {
    const { coordinator: c } = fixture('renderOnPlay');
    const f = fence(c);
    await c.acquire(f);
    const a = c.retainInput(f)!;
    const b = c.retainInput(f)!;
    await c.stop(f);
    a();
    a();
    await c.refresh(f);
    expect(c.snapshot()).toMatchObject({ inputUses: 1, readiness: 'ready' });
    b();
    await c.refresh(f);
    expect(c.snapshot().readiness).toBe('idle');
    const next = fence(c);
    await c.acquire(next);
    const late = c.retainInput(next)!;
    await c.audioOff(next);
    await c.powerOn(fence(c));
    late();
    expect(c.retainInput(next)).toBeNull();
    expect(c.snapshot()).toMatchObject({ inputUses: 0, readiness: 'ready' });
  });
  it('waits for an abandoned power start and its device release before replacement', async () => {
    const { coordinator: c, start } = fixture('renderOnPlay');
    const delayed = deferred<ProjectAudioHost>();
    start.mockImplementationOnce(
      async () => (await delayed.promise) as ReturnType<typeof makeHost>,
    );
    const f = fence(c);
    const pending = c.powerOn(f);
    await vi.waitFor(() => expect(start).toHaveBeenCalledOnce());
    const old = makeHost(f.generation);
    const closed = deferred<void>();
    old.dispose.mockReturnValueOnce(closed.promise);
    const off = c.audioOff(f);
    const second = c.powerOn(fence(c));
    delayed.resolve(old);
    await vi.waitFor(() => expect(old.dispose).toHaveBeenCalledOnce());
    expect(start).toHaveBeenCalledTimes(1);
    closed.resolve();
    expect(await pending).toBeNull();
    await off;
    expect(await second).toMatchObject({ powerHeld: true, readiness: 'ready' });
  });
});

it('retains failed partial startup leases until retry actually closes the host', async () => {
  const media = vi.fn();
  const dispose = vi
    .fn()
    .mockRejectedValueOnce(new Error('still open'))
    .mockImplementation(async () => media());
  const start = vi
    .fn<ProjectAudioCoordinatorDeps['start']>()
    .mockRejectedValueOnce(new ProjectAudioRollbackError({ dispose }, new Error('rollback')))
    .mockImplementation(async ({ generation }) => makeHost(generation));
  const coordinator = new ProjectAudioCoordinator({ start });
  coordinator.setProject(documentId, 'renderOnPlay');
  await coordinator.acquire(fence(coordinator));
  await coordinator.acquire(fence(coordinator));
  expect(media).not.toHaveBeenCalled();
  expect(start).toHaveBeenCalledTimes(1);
  await coordinator.acquire(fence(coordinator));
  expect(start).toHaveBeenCalledTimes(2);
  expect(media).toHaveBeenCalledTimes(1);
});
