import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import type { ProjectPerformanceReceipt } from '@blue/engine-client';
import { decodeWavFile } from '@blue/data/test-support';
import { mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { ProjectSession } from './project-session';
import { SharedProjectPlayback } from './shared-project-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const engine = process.env.BLUE_ENGINE_PATH;
let directory: string;
beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'project-input-'));
  setSettingsFilePathForTesting(join(directory, 'settings.json'));
  clearSettingsCache();
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
});
afterEach(async () => {
  vi.unstubAllEnvs();
  clearSettingsCache();
  await rm(directory, { force: true, recursive: true });
});

// Use the generated disk orchestra with an independently authored score. Keep the
// leading silence and all samples through the fixed comparison end, including tails.
async function compareLiveMaster(csd: string, path: string, rate: number, origin: number) {
  const time = (offset: number) => origin / rate + offset;
  const reference = csd.replace(
    /<CsScore>[\s\S]*?<\/CsScore>/,
    `<CsScore>
i1.125 ${time(0)} 0.25 220 0.0625
i2 ${time(0)} 0.5 277 0.0625
i1.25 ${time(0.25)} 0.375 330 0.03125
e
</CsScore>`,
  );
  const source = join(directory, 'reference.csd');
  const output = join(directory, 'reference.wav');
  await writeFile(source, reference);
  await promisify(execFile)('csound', ['-d', '-m0', '--format=wav:double', '-o', output, source], {
    cwd: directory,
  });
  const disk = await decodeWavFile(output);
  const pcm = await readFile(path);
  expect(pcm.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(pcm.readUInt32LE(8)).toBe(rate);
  expect(pcm.readUInt32LE(12)).toBe(2);
  expect(disk.samples.some((v) => v !== 0)).toBe(true);
  const count = (origin + Math.ceil(rate * 0.72)) * 2;
  expect((pcm.length - 16) / 8).toBeGreaterThanOrEqual(count);
  for (let i = 0; i < count; i++) {
    const actual = pcm.readDoubleLE(16 + 8 * i);
    const expected = disk.samples[i] ?? 0;
    if (actual !== expected)
      throw new Error(
        `Master sample ${i} at ${rate} Hz: expected ${expected}, got ${actual} (origin ${origin})`,
      );
  }
}

for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const) {
  for (const scenario of ['zero-track', 'shared', 'stock-only', 'automatic'] as const) {
    const automatic = scenario === 'automatic';
    const kind = automatic ? 'shared' : scenario;
    it.skipIf(!engine && process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS !== '1')(
      `plays ${scenario} Live cells on one ${lifetime} project host`,
      async () => {
        if (!engine) throw new Error('Set BLUE_ENGINE_PATH');
        const { data, sceneId, clipId, settings } = createProjectPerformanceFixture({
          kind,
          sampleRate: lifetime === 'alwaysOn' ? 44100 : 48000,
        });
        const master = join(directory, 'master.bluemast');
        const compare = kind === 'zero-track' && process.env.BLUE_COMPARE_SHARED_PCM === '1';
        if (compare) vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', master);
        const disk = compare ? data.toDiskCSD() : '';
        data.getClips().launchQuantization = 'None';
        const saved = data.saveToString();
        const service = new EngineRuntimeService({
          isPackaged: false,
          repoRoot: root,
          resourcesPath: root,
          getSettingsEnginePath: () => engine,
          getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
        });
        const bridge = new EngineBridge(
          {
            isDestroyed: () => false,
            webContents: { isDestroyed: () => false, send: vi.fn() },
          } as never,
          engine,
          undefined,
          undefined,
          'realtime',
          service,
        );
        const start = vi.spyOn(bridge, 'startSharedPlayback');
        const project = new ProjectSession();
        project.replace(data, join(directory, 'performance.blue'));
        const media = new ClipStretchPreparation({
          executeCsound: (request, hooks) => service.executeCsound(request, hooks),
        });
        updateProjectAudioLifetime(lifetime);
        const shared = new SharedProjectPlayback({
          enabled: () => true,
          readProject: () => project.read(),
          bridge: () => bridge,
          projectDirectory: () => directory,
          engineOptions: () => ['-+rtaudio=null', '-odac', '-d', '-m0'],
          prepareMedia: media,
          notify: () => {},
        });
        const broken = createProjectPerformanceFixture({
          kind,
          sampleRate: settings.sampleRate,
        }).data;
        broken.getLiveData().getLiveObjectBins().getLiveObject(1, 3)!.setEnabled(true);
        let canonical = broken;
        const controller = new BlueLiveTriggerController({
          getCanonicalProject: () => canonical,
          getProjectSessionId: () => project.read().sessionId,
          getDocumentRevision: () => project.read().revision,
          getBlueLiveSession: () => shared.performance,
          getJavaScriptSession: () => null,
          getJavaRuntimeSessionManager: () => null,
          getCurrentFilePath: () => null,
        });
        try {
          shared.syncProject();
          if (lifetime === 'renderOnPlay') expect(shared.status().readiness).toBe('off');
          if (automatic) expect(await shared.play()).toBe(true);
          else {
            const powered = await shared.command({ ...shared.status().fence!, type: 'audio-on' });
            expect(powered, JSON.stringify(shared.status())).toEqual({ ok: true });
          }
          const input = shared.performance;
          expect(input?.isRunning(), JSON.stringify(shared.status())).toBe(true);
          expect(await bridge.getChannels(['performance-startup-count'])).toEqual({
            ok: true,
            values: [1],
          });
          expect(shared.status().liveOnly).toBe(kind === 'stock-only');
          if (kind === 'stock-only') {
            expect(await shared.play()).toBe(false);
            expect(
              await shared.command({ ...shared.status().fence!, type: 'join-score' }),
            ).toMatchObject({ ok: false, reason: expect.stringContaining('Live-only') });
          }
          const client = bridge.getClient()!;
          const receipts: ProjectPerformanceReceipt[] = [];
          const read = client.readProjectInputReceipts.bind(client);
          vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
            const result = await read(...args);
            if (result.ok) receipts.push(...result.receipts);
            return result;
          });
          if (scenario === 'shared') {
            expect(await shared.play()).toBe(true);
            const launch = await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: sceneId!,
              clipId: clipId!,
            });
            expect(launch).toEqual({ ok: true });
            await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'), {
              timeout: 3000,
            });
          }
          expect(
            await controller.trigger({ mode: 'selected', liveObjectId: 'performance-invalid' }),
          ).toMatchObject({ ok: false });
          expect(await controller.trigger({ mode: 'enabled' })).toMatchObject({ ok: false });
          expect(input!.active).toBe(false);
          canonical = data;
          expect(await controller.trigger({ mode: 'enabled' })).toMatchObject({
            ok: true,
            noteCount: 3,
          });
          expect(input!.active).toBe(true);
          expect(await shared.yieldForExclusive('audition')).toBe(false);
          if (scenario === 'shared') {
            await vi.waitFor(() =>
              expect(
                receipts.filter((r) => r.disposition === 'started').length,
              ).toBeGreaterThanOrEqual(2),
            );
            expect(shared.status().tracks[0]?.source).toBe('clip');
            expect(await shared.command({ ...shared.status().fence!, type: 'return-all' })).toEqual(
              { ok: true },
            );
            await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('score'));
          }
          if (automatic) {
            expect(await shared.stop()).toBe(true);
            expect(input!.active).toBe(true);
          }
          await vi.waitFor(() => expect(input!.active).toBe(false), { timeout: 4000 });
          const starts = receipts.filter((r) => r.disposition === 'started');
          expect(
            starts,
            JSON.stringify(receipts, (_, v) => (typeof v === 'bigint' ? String(v) : v)),
          ).toHaveLength(3);
          const origin = Number(starts[0]!.frame);
          expect(starts.map((r) => Number(r.frame) - origin)).toEqual([
            0,
            0,
            Math.round((settings.sampleRate * 0.25) / 64) * 64,
          ]);
          expect(new Set(starts.map((r) => r.token)).size).toBe(3);
          expect(receipts.filter((r) => r.disposition === 'finished')).toHaveLength(3);
          if (compare)
            await vi.waitFor(async () =>
              expect(Number((await shared.observe())?.frame)).toBeGreaterThan(
                origin + settings.sampleRate * 0.75,
              ),
            );
          if (scenario === 'shared') expect(await shared.stop()).toBe(true);
          if (automatic && lifetime === 'renderOnPlay') {
            await vi.waitFor(() => expect(shared.status().readiness).toBe('off'), {
              timeout: 3000,
            });
            expect(input!.isRunning()).toBe(false);
          } else {
            expect(shared.performance).toBe(input);
            if (kind === 'shared')
              expect(
                await controller.trigger({ mode: 'selected', liveObjectId: 'performance-first' }),
              ).toMatchObject({ ok: true, noteCount: 2 });
          }
          expect(data.saveToString()).toBe(saved);
          expect(start).toHaveBeenCalledOnce();
          expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
            ok: true,
          });
          expect(input!.isRunning()).toBe(false);
          if (compare) await compareLiveMaster(disk, master, settings.sampleRate, origin);
        } finally {
          await shared.dispose();
          await bridge.stopEngine(false);
          await media.dispose();
        }
      },
      30000,
    );
  }
}
