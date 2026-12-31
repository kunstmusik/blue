import { describe, expect, it, vi } from 'vite-plus/test';
import {
  EngineSession,
  classifyProcessError,
  formatLifecycleDiagnosticReport,
  isSessionActive,
  validateSessionAuthority,
} from './engine-session';
import {
  FakeChildProcess,
  FakeEngineClient,
  ControllableClock,
  FakeProcessRegistry,
} from './engine-session.test-support';

describe('EngineSession lifecycle and ordering', () => {
  it.each([
    { kind: 'realtime', stdin: 'pipe' },
    { kind: 'blue-live', stdin: 'ignore' },
  ] as const)('starts $kind with $stdin for stdin', async ({ kind, stdin }) => {
    const child = new FakeChildProcess(200);
    const spawn = vi.fn(() => child as never);
    const session = new EngineSession(
      { kind, enginePath: 'blue-engine', transport: 'ipc' },
      { spawn, registerManifest: async () => 'test', removeManifest: async () => {} },
    );
    await session.spawn();
    expect(spawn).toHaveBeenCalledWith(
      'blue-engine',
      expect.any(Array),
      expect.objectContaining({
        stdio: [stdin, 'pipe', 'pipe'],
      }),
    );
    child.emitExit(0, null);
    await session.shutdown('test-complete');
  });

  it('starts the realtime child with the verified library in its private environment', async () => {
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(200);
    const library = '/configured/stock/csound';
    const spawn = vi.fn(() => child as never);
    const session = new EngineSession(
      { kind: 'realtime', enginePath: 'blue-engine', csoundLibraryPath: library },
      {
        spawn,
        registerManifest: (record) => registry.registerEngineProcess(record),
        removeManifest: (file) => registry.removeEngineProcessRecord(file),
      },
    );
    const initial = process.env.LIBCSOUND_PATH;
    await session.spawn();
    expect(spawn).toHaveBeenCalledWith(
      'blue-engine',
      expect.not.arrayContaining(['--csound-library']),
      expect.objectContaining({
        env: expect.objectContaining({ LIBCSOUND_PATH: library, PATH: process.env.PATH }),
      }),
    );
    expect(process.env.LIBCSOUND_PATH).toBe(initial);
    child.emitExit(0, null);
    await session.shutdown('test-complete');
  });

  it('passes the local client endpoints explicitly to the TCP listener', () => {
    const session = new EngineSession({
      kind: 'realtime',
      enginePath: 'blue-engine',
      transport: 'tcp',
      port: 5100,
      pubPort: 5200,
    });
    expect(session.spawnArgs).toEqual([
      '--control-endpoint',
      'tcp://127.0.0.1:5100',
      '--pub-endpoint',
      'tcp://127.0.0.1:5200',
      '--shm',
      session.shmName,
      '--curve-stdin-v1',
    ]);
  });

  it('delivers fresh private TCP credentials then EOF for realtime and Blue Live', async () => {
    const registry = new FakeProcessRegistry();
    const keys = new Set<string>();
    for (const kind of ['realtime', 'blue-live'] as const) {
      const child = new FakeChildProcess();
      const clock = new ControllableClock();
      const clearTimeout = vi.spyOn(clock, 'clearTimeout');
      let bootstrap = '';
      child.stdin.on('data', (chunk: Buffer) => {
        bootstrap += chunk.toString('latin1');
      });
      const spawn = vi.fn(() => child as never);
      const session = new EngineSession(
        { kind, enginePath: 'blue-engine', transport: 'tcp' },
        {
          spawn,
          clock,
          createClient: (options) => {
            expect(clearTimeout).toHaveBeenCalledTimes(1);
            expect(options.curve).toBeDefined();
            expect(JSON.stringify(options.curve)).toBe('{}');
            return new FakeEngineClient(options) as never;
          },
          registerManifest: (record) => registry.registerEngineProcess(record),
          removeManifest: (file) => registry.removeEngineProcessRecord(file),
        },
      );
      await session.spawn();
      expect(await session.awaitReady()).toEqual({ status: 'ready' });
      expect(spawn).toHaveBeenCalledWith(
        'blue-engine',
        expect.arrayContaining(['--curve-stdin-v1']),
        expect.objectContaining({ stdio: ['pipe', 'pipe', 'pipe'] }),
      );
      expect(child.stdin.writableFinished).toBe(true);
      expect(/^[!-~]{80}$/.test(bootstrap)).toBe(true);
      const recorded = JSON.stringify([
        spawn.mock.calls,
        [...registry.getAllRecords().values()],
        session.getDiagnostics(),
      ]);
      for (const key of [bootstrap.slice(0, 40), bootstrap.slice(40)]) {
        expect(recorded.includes(key)).toBe(false);
        keys.add(key);
      }
      await session.shutdown();
    }
    expect(keys.size).toBe(4);
  });

  it('reports an incompatible older engine without falling back to plaintext', async () => {
    const child = new FakeChildProcess();
    const createClient = vi.fn();
    const session = new EngineSession(
      { kind: 'blue-live', enginePath: 'blue-engine', transport: 'tcp' },
      {
        spawn: () => child as never,
        createClient,
        registerManifest: async () => 'test',
        removeManifest: async () => {},
      },
    );
    await session.spawn();
    child.emitStderr('Unknown option: --curve-stdin-v1');
    child.emitExit(64);
    expect(await session.awaitReady()).toMatchObject({
      status: 'failed',
      errorMessage: expect.stringContaining('Update Blue Engine'),
    });
    expect(createClient).not.toHaveBeenCalled();
    expect(await session.shutdown()).toMatchObject({ status: 'exited', exitCode: 64 });
  });

  it('reaps a TCP child on bootstrap pipe failure without creating a client or exposing a native error', async () => {
    const child = new FakeChildProcess();
    child.stdin.destroy();
    const createClient = vi.fn();
    const registry = new FakeProcessRegistry();
    const session = new EngineSession(
      { kind: 'realtime', enginePath: 'blue-engine', transport: 'tcp' },
      {
        spawn: () => child as never,
        createClient,
        registerManifest: (record) => registry.registerEngineProcess(record),
        removeManifest: (file) => registry.removeEngineProcessRecord(file),
      },
    );
    await session.spawn();
    expect(await session.awaitReady()).toMatchObject({
      status: 'failed',
      errorMessage: expect.stringContaining('CURVE'),
    });
    expect(createClient).not.toHaveBeenCalled();
    expect(child.killed).toBe(true);
    expect(registry.getAllRecords().size).toBe(0);
  });

  it('times out a stalled TCP bootstrap and ignores late stdin completion', async () => {
    const child = new FakeChildProcess();
    let finish!: () => void;
    child.stdin._final = (callback) => {
      finish = callback;
    };
    const clock = new ControllableClock();
    const createClient = vi.fn();
    const registry = new FakeProcessRegistry();
    const session = new EngineSession(
      { kind: 'realtime', enginePath: 'blue-engine', transport: 'tcp' },
      {
        spawn: () => child as never,
        clock,
        createClient,
        registerManifest: (record) => registry.registerEngineProcess(record),
        removeManifest: (file) => registry.removeEngineProcessRecord(file),
      },
    );

    await session.spawn();
    const ready = session.awaitReady();
    await clock.advanceBy(7999);
    expect(child.killed).toBe(false);
    expect(child.stdin.writableFinished).toBe(false);
    expect(createClient).not.toHaveBeenCalled();
    await clock.advanceBy(1);
    await expect(ready).resolves.toMatchObject({
      status: 'failed',
      failureCategory: 'readiness-timeout',
      errorMessage: expect.stringContaining('CURVE'),
    });
    expect(child.killSignalsReceived).toEqual(['SIGTERM']);
    expect(registry.getAllRecords().size).toBe(0);

    finish();
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(child.stdin.writableFinished).toBe(true);
    expect(createClient).not.toHaveBeenCalled();
  });

  it('fences out older sessions so delayed exit does not mutate active replacement', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();

    const child1 = new FakeChildProcess(101);
    child1.onKillBehavior = () => {}; // child1 ignores initial kill and stays running

    const child2 = new FakeChildProcess(102);

    const session1 = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine', generation: 1 },
      {
        spawn: () => child1 as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session1.spawn();
    await session1.awaitReady();

    expect(session1.getState()).toBe('ready');

    // Replace session1 with session2
    let activeSession = session1;
    expect(isSessionActive(session1, activeSession)).toBe(true);

    const session2 = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine', generation: 2 },
      {
        spawn: () => child2 as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session2.spawn();
    await session2.awaitReady();
    activeSession = session2;

    expect(isSessionActive(session1, activeSession)).toBe(false);
    expect(isSessionActive(session2, activeSession)).toBe(true);
    expect(validateSessionAuthority(session1, activeSession)).toBe(false);
    expect(validateSessionAuthority(session2, activeSession)).toBe(true);

    // Old child1 emits output and errors after replacement
    child1.emitStderr('old stderr after replacement');
    expect(session2.getStderr()).toBe('');

    // Old child1 exits late
    child1.emitExit(0, 'SIGTERM');

    // session2 must remain in ready/active state and not be affected by session1 exit
    expect(session2.getState()).toBe('ready');
    expect(isSessionActive(session2, activeSession)).toBe(true);
  });

  it('handles exit before manifest registration without leaking records', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();

    let resolveRegistration!: (val: string) => void;
    const delayedRegistration = new Promise<string>((resolve) => {
      resolveRegistration = resolve;
    });

    const child = new FakeChildProcess(201);

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: async (m) => {
          const path = await registry.registerEngineProcess(m);
          await delayedRegistration;
          return path;
        },
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();

    // Child exits immediately before registration finishes
    child.emitExit(1, null);

    const shutdownPromise = session.shutdown('immediate-exit');

    // Now resolve registration
    resolveRegistration('/tmp/fake-manifest-201.json');

    const result = await shutdownPromise;
    expect(result.status).toBe('exited');
    expect(result.exitCode).toBe(1);

    // Manifest should have been cleaned up
    expect(registry.getAllRecords().size).toBe(0);
  });

  it('handles disconnect errors gracefully during shutdown', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(301);
    const client = new FakeEngineClient();
    client.disconnect = async () => {
      throw new Error('ZMQ socket busy or destroyed');
    };

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => client as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();
    await session.awaitReady();

    const shutdownResult = await session.shutdown('normal');
    expect(shutdownResult.status).toBe('exited');
  });

  it('awaits socket teardown before completing app shutdown', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(302);
    const client = new FakeEngineClient();
    let releaseDisconnect!: () => void;
    const disconnect = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          releaseDisconnect = resolve;
        }),
    );
    client.disconnect = disconnect;

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => client as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();
    await session.awaitReady();

    let settled = false;
    const shutdownPromise = session.shutdown('app-quit').then((result) => {
      settled = true;
      return result;
    });

    await Promise.resolve();
    expect(disconnect).toHaveBeenCalledWith(false);
    expect(settled).toBe(false);

    releaseDisconnect();

    await expect(shutdownPromise).resolves.toMatchObject({ status: 'exited' });
    expect(settled).toBe(true);
  });

  it('performs idempotent shutdown with single signal sequence', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(401);

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();
    await session.awaitReady();

    // Call shutdown multiple times concurrently
    const p1 = session.shutdown('first');
    const p2 = session.shutdown('second');
    const p3 = session.shutdown('third');

    const [r1, r2, r3] = await Promise.all([p1, p2, p3]);
    expect(r1).toEqual(r2);
    expect(r2).toEqual(r3);
    expect(child.killSignalsReceived).toEqual(['SIGTERM']);
  });

  it('escalates to SIGKILL after graceful timeout when process does not exit', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(501);

    // Ignore SIGTERM; exit only on SIGKILL
    child.onKillBehavior = (signal) => {
      if (signal === 'SIGKILL') {
        child.emitExit(null, 'SIGKILL');
      }
    };

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
        gracefulShutdownTimeoutMs: 1000,
        forceShutdownTimeoutMs: 1000,
      },
    );

    await session.spawn();
    await session.awaitReady();

    const shutdownPromise = session.shutdown('unresponsive');

    // Advance clock past graceful timeout to trigger escalation
    await clock.advanceBy(1100);

    const result = await shutdownPromise;
    expect(child.killSignalsReceived).toEqual(['SIGTERM', 'SIGKILL']);
    expect(result.status).toBe('exited');
    expect(result.signalCode).toBe('SIGKILL');
  });

  it('retains manifest record on unconfirmed exit cleanup failure', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(601);

    // Process completely refuses to exit even on SIGKILL
    child.onKillBehavior = () => {};

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
        gracefulShutdownTimeoutMs: 500,
        forceShutdownTimeoutMs: 500,
      },
    );

    await session.spawn();
    await session.awaitReady();

    const shutdownPromise = session.shutdown('stuck');

    // Advance clock past graceful and force timeouts
    await clock.advanceBy(1200);

    const result = await shutdownPromise;
    expect(result.status).toBe('cleanup-failed');
    expect(result.failureCategory).toBe('cleanup-failed');

    // Manifest should NOT be deleted if exit was unconfirmed
    expect(registry.getAllRecords().size).toBe(1);
  });

  it('classifies runtime library load failures ahead of generic not-found engine failures', () => {
    expect(classifyProcessError(null, 'dlopen: library not found')).toBe('runtime-unavailable');
    expect(classifyProcessError(null, 'Csound shared library not found')).toBe(
      'runtime-unavailable',
    );
    expect(classifyProcessError(new Error('Csound 7 was not found'))).toBe('runtime-unavailable');
    expect(classifyProcessError(new Error('spawn blue-engine ENOENT'))).toBe('engine-unavailable');
    expect(classifyProcessError(new Error('blue-engine not found in PATH'))).toBe(
      'engine-unavailable',
    );
    expect(classifyProcessError(null, '', 127)).toBe('engine-unavailable');
  });

  it('classifies bind collisions with or without the Windows stderr line', () => {
    expect(classifyProcessError(null, '', 73)).toBe('address-contention');
    expect(
      classifyProcessError(
        null,
        'Failed to bind control socket to tcp://127.0.0.1:5555: Address in use',
      ),
    ).toBe('address-contention');
  });

  it('completes shutdown cleanly when called before spawn instead of reporting cleanup failure', async () => {
    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      { registerManifest: async () => '/tmp/never-written.json', removeManifest: async () => {} },
    );

    const result = await session.shutdown('never-spawned');

    expect(result.status).toBe('exited');
    expect(result.failureCategory).toBeUndefined();
    expect(session.getState()).toBe('exited');
  });

  it('bounds captured stdout and stderr buffers to a fixed tail', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(701);

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();
    await session.awaitReady();

    child.emitStderr('e'.repeat(20000));
    child.emitStdout('o'.repeat(40000));

    expect(session.getStderr().length).toBeLessThanOrEqual(8192);
    expect(session.getStdout().length).toBeLessThanOrEqual(16384);
    // The most recent output is retained, not the head.
    expect(session.getStderr()).toMatch(/^e+$/);
  });

  it('fails readiness immediately when the process exits during startup', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(702);

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
      },
    );

    await session.spawn();
    queueMicrotask(() => child.emitExit(64, null));

    const result = await session.awaitReady();

    expect(result.status).toBe('failed');
    expect(result.errorMessage).toContain('exited before becoming ready');
    expect(session.getState()).not.toBe('connecting');
  });

  it('reports owner, session state, and client connection in the diagnostic report', async () => {
    const clock = new ControllableClock();
    const registry = new FakeProcessRegistry();
    const child = new FakeChildProcess(703);

    const session = new EngineSession(
      { kind: 'realtime', enginePath: '/bin/blue-engine' },
      {
        spawn: () => child as any,
        createClient: () => new FakeEngineClient() as any,
        registerManifest: (m) => registry.registerEngineProcess(m),
        removeManifest: (p) => registry.removeEngineProcessRecord(p),
        clock,
        ownerPid: 4242,
      },
    );

    await session.spawn();
    await session.awaitReady();

    const diagnostics = session.getDiagnostics();
    expect(diagnostics.ownerPid).toBe(4242);
    expect(diagnostics.sessionState).toBe('ready');
    expect(diagnostics.clientConnected).toBe(true);

    const formatted = formatLifecycleDiagnosticReport(diagnostics);
    expect(formatted).toContain('Owner PID: 4242');
    expect(formatted).toContain('Session State: ready');
    expect(formatted).toContain('Client Connection: connected');
  });
});
