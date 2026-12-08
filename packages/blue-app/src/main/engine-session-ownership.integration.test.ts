import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CMD_CREATE_OWNED_ENGINE } from '@blue/engine-client';
import { expect, it, vi } from 'vite-plus/test';
import { Request } from 'zeromq';
import { EngineBridge } from './engine-bridge';
import { allocateTcpEndpointPair } from './engine-endpoints';
import { EngineRuntimeService } from './engine-runtime';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showErrorBox: vi.fn() },
}));

const enginePath = process.env.BLUE_ENGINE_PATH;
const required = process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1';
const root = fileURLToPath(new URL('../../../../', import.meta.url));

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

      // Model reconnecting to another launch after the read-only check. The
      // actual receiver must reject the fenced CREATE without touching state.
      const wrongEndpoint = new Request({ linger: 0, sendTimeout: 2000, receiveTimeout: 2000 });
      try {
        wrongEndpoint.connect(rightful.endpoints.controlEndpoint);
        const token = Buffer.from(independent.shmName, 'utf8');
        const message = Buffer.alloc(5 + 16 + token.length);
        message.writeUInt8(CMD_CREATE_OWNED_ENGINE, 0);
        message.writeUInt32LE(16 + token.length, 1);
        token.copy(message, 5 + 16);
        await wrongEndpoint.send(message);
        const [failure] = await wrongEndpoint.receive();
        expect(failure?.readUInt8()).toBe(1);
        expect(failure?.subarray(5).toString()).toContain('Endpoint contention');
      } finally {
        wrongEndpoint.close();
      }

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
