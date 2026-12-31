import { spawn } from 'node:child_process';
import { EventEmitter, once } from 'node:events';
import { curveKeyPair, Request, Subscriber } from 'zeromq';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  CMD_CREATE_OWNED_ENGINE,
  CMD_PROJECT_INPUT_BATCH,
  EngineClient,
  EngineCurve,
  type EngineStateSnapshot,
  type ProjectPerformanceReceipt,
} from '@blue/engine-client';
import { expect, it, vi } from 'vite-plus/test';
import { EngineBridge } from './engine-bridge';
import { allocateTcpEndpointPair } from './engine-endpoints';
import { EngineRuntimeService } from './engine-runtime';
import { performanceHost, skipNative } from './project-performance-test-support';
import { createPerformanceOwners } from './ipc/project-performance';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showErrorBox: vi.fn() },
}));

const enginePath = process.env.BLUE_ENGINE_PATH;
const required = process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1';
const root = fileURLToPath(new URL('../../../../', import.meta.url));

// Deliberately invalid frames must reach the handler through the owner's
// authenticated request queue. A separate, untrusted socket cannot do that.
function sendInvalidFrame(client: EngineClient, frame: Buffer) {
  const transport = client as unknown as {
    sendRaw(command: number, payload: Buffer): Promise<{ ok: boolean; message: string }>;
  };
  return transport.sendRaw(frame.readUInt8(), frame);
}

it.runIf(Boolean(required || enginePath)).each([false, true])(
  'retries a collided TCP startup without changing the rightful engine (no SHM: %s)',
  async (disableSharedMemory) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a Blue Engine sidecar.');
    vi.stubEnv('BLUE_ENGINE_TRANSPORT', 'tcp');
    vi.stubEnv('BLUE_ENGINE_DISABLE_SHARED_MEMORY', disableSharedMemory ? '1' : '0');
    const directory = await mkdtemp(join(tmpdir(), 'blue-tcp-owner-'));
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const collidedPair = await allocateTcpEndpointPair({ basePort: 13555 });
    const window = {
      isDestroyed: () => false,
      webContents: { isDestroyed: () => false, send: vi.fn() },
    } as never;
    function bridge(allocateEndpoints: typeof allocateTcpEndpointPair) {
      const owner = new EngineBridge(
        window,
        enginePath,
        collidedPair.controlPort,
        collidedPair.pubPort,
        'realtime',
        runtime,
        { allocateEndpoints },
      );
      owner.setWorkingDirectory(directory);
      return owner;
    }
    const first = bridge(async () => collidedPair);
    // The pair was free when both allocators inspected it. Once the first
    // child binds, the second real child must fail and pick another pair.
    const allocate = vi.fn(allocateTcpEndpointPair).mockResolvedValueOnce(collidedPair);
    const second = bridge(allocate);
    try {
      expect(await first.startEngine()).toMatchObject({ ok: true });
      const rightful = first.getActiveSession()!;
      const client = first.getClient()!;
      expect(
        await client.compileOrc('gkOwner chnexport "owner", 3\ngkOwner init 0.125\n'),
      ).toMatchObject({ ok: true });
      const before = await client.getEngineState();
      expect(before).toMatchObject({ ok: true, state: { engineCreated: true } });
      const shmName = await client.getShmName();
      expect(shmName.ok).toBe(true);
      expect(shmName.message.replace(/^\//, '')).toBe(disableSharedMemory ? '' : rightful.shmName);

      expect(await second.startEngine()).toMatchObject({ ok: true });
      expect(allocate).toHaveBeenCalledTimes(2);
      const independent = second.getActiveSession()!;
      expect(independent.getEnginePid()).not.toBe(rightful.getEnginePid());
      expect(independent.endpoints.controlEndpoint).not.toBe(rightful.endpoints.controlEndpoint);
      expect(await second.getClient()!.getEngineState()).toMatchObject({
        ok: true,
        state: { engineCreated: true },
      });

      // Authentication does not replace the fenced CREATE ownership check.
      const token = Buffer.from(independent.shmName, 'utf8');
      const message = Buffer.alloc(5 + 16 + token.length);
      message.writeUInt8(CMD_CREATE_OWNED_ENGINE, 0);
      message.writeUInt32LE(16 + token.length, 1);
      token.copy(message, 5 + 16);
      expect(await sendInvalidFrame(client, message)).toMatchObject({
        ok: false,
        message: expect.stringContaining('Endpoint contention'),
      });

      expect(first.getActiveSession()).toBe(rightful);
      expect(await client.getEngineState()).toEqual(before);
    } finally {
      await Promise.all([first.stopEngine(false), second.stopEngine(false)]);
      await rm(directory, { recursive: true, force: true });
      vi.unstubAllEnvs();
    }
  },
  25_000,
);

it.runIf(Boolean(required || enginePath))(
  'rejects plaintext and unrelated CURVE clients on both sockets while the owner remains connected',
  async () => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a Blue Engine sidecar.');
    const { controlEndpoint: endpoint, pubEndpoint } = await allocateTcpEndpointPair({
      basePort: 14700,
    });
    const curve = new EngineCurve();
    const name = `blue-auth-${process.pid}`;
    const client = new EngineClient({ endpoint, pubEndpoint, curve });
    const child = spawn(
      enginePath,
      [
        '--control-endpoint',
        endpoint,
        '--pub-endpoint',
        pubEndpoint,
        '--curve-stdin-v1',
        '--owner-pid',
        String(process.pid),
        '--disable-shared-memory',
        '--shm',
        name,
      ],
      { stdio: ['pipe', 'ignore', 'ignore'], windowsHide: true },
    );
    const exited = once(child, 'close');
    child.stdin.on('error', () => {
      /* Connection below also fails on early child exit. */
    });
    child.stdin.end(curve.takeBootstrap());
    const states: EngineStateSnapshot[] = [];
    const unsubscribe = client.onEngineState((state) => states.push(state));
    try {
      await client.connect();
      const owner = { name, hasLegacyReadySignal: () => false };
      // Request replies can precede subscription delivery. Only cycle this
      // disposable owner during setup. Keep all commands outside the event wait.
      let ready: EngineStateSnapshot | undefined;
      const deadline = performance.now() + 5000;
      for (let attempt = 0; attempt < 10 && performance.now() < deadline; attempt++) {
        if (attempt > 0) expect(await client.destroyEngine()).toMatchObject({ ok: true });
        expect(await client.createEngine(owner)).toMatchObject({ ok: true });
        const current = await client.getEngineState();
        expect(current).toMatchObject({
          ok: true,
          state: { state: 'ready', engineCreated: true },
        });
        const until = Math.min(deadline, performance.now() + 250);
        const matchingReady = () =>
          states.find((state) => state.sequence === current.state!.sequence);
        await vi.waitUntil(() => matchingReady() !== undefined || performance.now() >= until);
        ready = matchingReady();
        if (!ready) continue;
        expect(ready).toEqual(current.state);
        break;
      }
      if (!ready) throw new Error('Owner did not receive its ready state notification.');
      for (const authenticatedProtocol of [false, true]) {
        const request = new Request();
        const subscriber = new Subscriber();
        try {
          const connected = vi.fn();
          const denied = vi.fn();
          const admitted = vi.fn();
          for (const socket of [request, subscriber]) {
            socket.linger = 0;
            socket.reconnectInterval = -1;
            if (authenticatedProtocol) {
              // Pin the correct server, then present an unrelated client identity.
              curve.configure(socket);
              const other = curveKeyPair();
              socket.curvePublicKey = other.publicKey;
              socket.curveSecretKey = other.secretKey;
            }
            socket.events.on('handshake', admitted);
            // A mechanism mismatch may be reported as a peer disconnect
            // instead of a local protocol error. Require both TCP connections.
            socket.events.on('connect', connected);
            socket.events.on('disconnect', denied);
          }
          subscriber.subscribe('engine.state');
          request.connect(endpoint);
          subscriber.connect(pubEndpoint);
          await vi.waitFor(() => expect(denied).toHaveBeenCalledTimes(2), { timeout: 5000 });
          expect(connected).toHaveBeenCalledTimes(2);
          expect(admitted).not.toHaveBeenCalled();
          const current = await client.getEngineState();
          expect(current.ok).toBe(true);
          expect(current.state).toEqual(ready);
        } finally {
          request.close();
          subscriber.close();
        }
      }
      const destroyedSequence = ready.sequence + 1;
      states.length = 0;
      expect(await client.destroyEngine()).toMatchObject({ ok: true });
      const destroyed = await vi.waitUntil(() =>
        states.find((state) => state.sequence === destroyedSequence),
      );
      expect(destroyed).toMatchObject({
        state: 'empty',
        stopReason: 'destroyed',
        engineCreated: false,
        running: false,
      });
    } finally {
      unsubscribe();
      await client.disconnect(false);
      child.kill();
      await exited;
    }
  },
  25_000,
);

it.skipIf(skipNative)(
  'retires only a detached window owner and fences its late requests after a lost device',
  async () => {
    const directory = await mkdtemp(join(tmpdir(), 'blue-input-owner-'));
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const { data } = createProjectPerformanceFixture({ kind: 'zero-track', sampleRate: 48000 });
    const app = performanceHost(directory, 'renderOnPlay', data);
    const view = () => Object.assign(new EventEmitter(), { isDestroyed: () => false });
    const primary = view();
    const detached = view();
    const disconnect = vi.fn();
    const assign = createPerformanceOwners(disconnect);
    try {
      await app.power();
      const input = app.shared.performance!;
      const primaryOwner = assign(primary as never, input);
      const detachedOwner = assign(detached as never, input);
      expect(detachedOwner.id).not.toBe(primaryOwner.id);

      const client = app.bridge.getClient()!;
      const receipts: ProjectPerformanceReceipt[] = [];
      const read = client.readProjectInputReceipts.bind(client);
      vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
        const response = await read(...args);
        if (response.ok) receipts.push(...response.receipts);
        return response;
      });
      const held = {
        liveObjectId: 'input-owner',
        instrument: 1.06,
        startSeconds: 0,
        durationSeconds: -1,
        pfields: [262, 0.03125],
      };
      const overlap = input.allocateToken();
      const peer = input.allocateToken();
      expect(await input.submit([held], primaryOwner.id, primaryOwner.current, peer)).toEqual({
        ok: true,
      });
      expect(await input.submit([held], detachedOwner.id, detachedOwner.current, overlap)).toEqual({
        ok: true,
      });
      await vi.waitFor(() =>
        expect(receipts.filter((r) => r.disposition === 'started')).toHaveLength(2),
      );

      // Invalid structured data must leave the running catalog and both voices intact.
      const malformed = Buffer.alloc(6);
      malformed[0] = CMD_PROJECT_INPUT_BATCH;
      malformed.writeUInt32LE(1, 1);
      expect(await sendInvalidFrame(client, malformed)).toMatchObject({
        ok: false,
        message: expect.stringContaining('Invalid project input batch'),
      });
      expect(input.isRunning()).toBe(true);
      detached.emit('render-process-gone');
      expect(detachedOwner.current()).toBe(false);
      expect(primaryOwner.current()).toBe(true);
      expect(disconnect).toHaveBeenCalledExactlyOnceWith(input, detachedOwner.id);
      await vi.waitFor(() =>
        expect(receipts).toContainEqual(
          expect.objectContaining({ token: overlap, disposition: 'finished' }),
        ),
      );
      expect(receipts.some((r) => r.token === peer && r.disposition === 'released')).toBe(false);
      expect((await input.submit([held], detachedOwner.id, detachedOwner.current)).ok).toBe(false);
      expect(input.active).toBe(true);

      // Simulate loss of the engine child/device while the primary note is held.
      await app.bridge.stopEngine(false);
      await vi.waitFor(() => expect(app.shared.performance).toBe(null));
      const replacement = createProjectPerformanceFixture({
        kind: 'zero-track',
        sampleRate: 44100,
      }).data;
      app.project.replace(replacement, join(directory, 'new-owner.blue'));
      await app.power();
      const fresh = app.shared.performance!;
      const current = assign(primary as never, fresh);
      expect(fresh).not.toBe(input);
      expect(current.id).not.toBe(primaryOwner.id);
      expect(primaryOwner.current()).toBe(false);
      expect((await input.submit([held], primaryOwner.id, primaryOwner.current)).ok).toBe(false);
      expect(fresh.active).toBe(false);
      expect(
        await fresh.submit([{ ...held, durationSeconds: 0.125 }], current.id, current.current),
      ).toEqual({ ok: true });
      await vi.waitFor(() => expect(fresh.active).toBe(false));
    } finally {
      await app.dispose();
      clearSettingsCache();
      vi.unstubAllEnvs();
      await rm(directory, { recursive: true, force: true });
    }
  },
  30_000,
);
