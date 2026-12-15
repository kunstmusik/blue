import { performanceHost, skipNative } from './project-performance-test-support';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import type { ProjectPerformanceReceipt } from '@blue/engine-client';
import { decodeWavFile } from '@blue/data/test-support';
import { mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));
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
        const { bridge, start, project, media, shared } = performanceHost(
          directory,
          lifetime,
          data,
        );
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

for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const) {
  it.skipIf(skipNative)(
    `keeps 100 overlapping performance cycles independent under ${lifetime}`,
    async () => {
      const { data } = createProjectPerformanceFixture({ kind: 'shared', sampleRate: 44100 });
      const host = performanceHost(directory, lifetime, data);
      try {
        await host.power();
        const input = host.shared.performance!;
        const client = host.bridge.getClient()!;
        const receipts: ProjectPerformanceReceipt[] = [];
        const read = client.readProjectInputReceipts.bind(client);
        vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
          const result = await read(...args);
          if (result.ok) receipts.push(...result.receipts);
          return result;
        });
        const note = {
          liveObjectId: 'held',
          instrument: 1.125,
          startSeconds: 0,
          durationSeconds: -1,
          pfields: [220, 0.001],
        };
        const wait = async (check: () => void) =>
          vi.waitFor(
            async () => {
              await input.poll();
              check();
            },
            { timeout: 4000, interval: 10 },
          );
        for (let group = 0; group < 5; group++) {
          const a = Array.from({ length: 20 }, () => ({ ...note }));
          const before = receipts.length;
          expect(await input.submit(a, 2n)).toEqual({ ok: true });
          expect(await input.submit(a, 3n)).toEqual({ ok: true });
          const count = (disposition: string) =>
            receipts.slice(before).filter((r) => r.disposition === disposition).length;
          await wait(() => expect(count('started')).toBe(40));
          expect(await input.release(2n)).toEqual({ ok: true });
          await wait(() => expect(count('finished')).toBe(20));
          expect(input.active).toBe(true);
          const delayed = input.submit([{ ...note, startSeconds: 10 }], 4n);
          expect(await input.panic()).toEqual({ ok: true });
          await delayed;
          await wait(() => expect(input.active).toBe(false));
          expect(count('started')).toBe(40);
          expect(count('finished')).toBe(40);
        }
        expect(
          new Set(receipts.filter((r) => r.disposition === 'started').map((r) => r.token)).size,
        ).toBe(200);
        expect(host.start).toHaveBeenCalledOnce();
        host.project.replace(data.deepCopy(), join(directory, 'next.blue'));
        host.shared.syncProject();
        expect((await input.submit([note], 2n)).ok).toBe(false);
      } finally {
        await host.dispose();
      }
    },
    30000,
  );
}

import { PianoRollAuditions, resolveRollNote } from './piano-roll-audition';
import { createScoreDocumentSnapshot } from '../shared/project-editor';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import type { ProjectDocumentPatch } from '../shared/project-editor';

for (const lifetime of ['renderOnPlay', 'alwaysOn'] as const) {
  for (const pitchEncoding of ['frequency', 'pch', 'midi'] as const) {
    it.skipIf(skipNative)(
      `auditions ${pitchEncoding} on a running Clip and Score in ${lifetime}`,
      async () => {
        const { data, expected, clipId, sceneId } = createProjectPerformanceFixture({
          kind: 'tuned-roll',
          pitchEncoding,
        });
        data.getClips().launchQuantization = 'None';
        const target = createScoreDocumentSnapshot(data).layerGroups.find(
          (g) => g.layers[0]?.items.length === 2,
        )!.layers[0]!.items[1]!.editorTarget!;
        const host = performanceHost(directory, lifetime, data);
        const { shared } = host;
        try {
          await host.power();
          expect(await shared.play()).toBe(true);
          expect(
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              clipId: clipId!,
              sceneId: sceneId!,
            }),
          ).toEqual({ ok: true });
          await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'));
          const input = shared.performance!;
          const original = data.saveToString();
          const handler = new PianoRollAuditions(input);
          const client = host.bridge.getClient()!;
          const send = vi.spyOn(client, 'projectInputBatch');
          const receipts: ProjectPerformanceReceipt[] = [];
          const read = client.readProjectInputReceipts.bind(client);
          vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
            const result = await read(...args);
            if (result.ok) receipts.push(...result.receipts);
            return result;
          });
          for (const gestureId of ['header', 'body', 'draw', 'move']) {
            const noteIndex = ['body', 'move'].includes(gestureId) ? 0 : undefined;
            const request = {
              target,
              sessionId: input.getStatus().sessionId,
              documentRevision: 0,
              gestureId,
              sequence: 1,
              type: 'begin' as const,
              inputEpoch: String(input.cancellationEpoch),
              octave: 8,
              scaleDegree: 3,
              noteIndex,
            };
            const result = await handler.handle(
              2n,
              request,
              () => true,
              () => resolveRollNote(data, request, input.targets),
            );
            expect(result, result.message).toEqual({ ok: true });
            const row = send.mock.calls.at(-1)![0].rows[0]!;
            expect(row).toMatchObject({
              instrument: 2,
              onsetFrames: 0n,
              duration: -1,
              pfields:
                noteIndex === undefined ? expected.defaultRollFields : expected.authoredRollFields,
            });
            await vi.waitFor(
              async () => {
                await input.poll();
                expect(
                  receipts.some((r) => r.token === row.token && r.disposition === 'started'),
                ).toBe(true);
              },
              { interval: 5 },
            );
            expect(
              await handler.handle(
                2n,
                { ...request, type: 'end', sequence: 2 },
                () => true,
                () => {
                  throw new Error('End must not regenerate the note');
                },
              ),
            ).toEqual({ ok: true });
          }
          await vi.waitFor(() => expect(input.active).toBe(false));
          for (const disposition of ['started', 'released', 'finished'])
            expect(receipts.filter((r) => r.disposition === disposition)).toHaveLength(4);
          expect(shared.status().tracks[0]?.source).toBe('clip');
          expect(shared.status().scoreParticipating).toBe(true);
          expect(data.saveToString()).toEqual(original);
        } finally {
          await host.dispose();
        }
      },
      20000,
    );
  }
  it.skipIf(skipNative)(
    `keeps activation ownership through Apply, disable, mixer edits and Undo in ${lifetime}`,
    async () => {
      const { data } = createProjectPerformanceFixture({ kind: 'shared' });
      const host = performanceHost(directory, lifetime, data);
      const { project, shared } = host;
      const history = new ProjectHistory({
        session: project,
        publishUpdated: () => {},
        reconciliation: new ProjectRuntimeReconciliation({
          onRuntimeScoreCommit: () => {
            shared.onProjectEdit();
          },
          onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
        }),
      });
      const context = new MockHistoryContext('input-test');
      const commit = async (label: string, patch: ProjectDocumentPatch) =>
        expect(
          (
            await history.commit(
              context.nextCommitRequest(
                project.read().documentId!,
                project.read().revision,
                label,
                [patch],
              ),
            )
          ).status,
        ).toBe('committed');
      try {
        await host.power();
        const input = shared.performance!;
        const note = {
          liveObjectId: 'held',
          instrument: 2,
          startSeconds: 0,
          durationSeconds: -1,
          pfields: [220, 0.001],
        };
        expect(await input.submit([note], 2n)).toEqual({ ok: true });
        const status = () => shared.readLiveOrchestra()!;
        const row = () => status().owners.find((t) => t.publicId === '2')!;
        await commit('Edit Instrument', {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: '2',
            patch: { text: 'aTone oscili p5, p4 * 2\nblueMixerOut aTone, aTone' },
          },
        });
        expect(
          shared.applyLiveOrchestra({
            documentId: status().documentId,
            generation: status().generation,
            owner: row().owner,
            expectedVersion: row().authored.version,
            correlation: 'held-note',
          }),
        ).toMatchObject({ status: 'accepted' });
        await vi.waitFor(() => expect(row().state).toBe('current'), { timeout: 3000 });
        await commit('Mute return', {
          mixer: { type: 'updateChannel', channelId: 'Performance Return', patch: { muted: true } },
        });
        await commit('Disable Instrument', {
          orchestra: { type: 'updateAssignment', assignmentId: '2', enabled: false },
        });
        await vi.waitFor(() => expect(row().accepted).toBeNull(), { timeout: 3000 });
        expect((await input.submit([note], 3n)).ok).toBe(false);
        await history.undo(
          context.nextUndoRequest(project.read().documentId!, project.read().revision),
        );
        await vi.waitFor(() => expect(row().state).toBe('current'), { timeout: 3000 });
        expect(await input.submit([note], 3n)).toEqual({ ok: true });
        expect(await input.release(2n)).toEqual({ ok: true });
        expect(input.active).toBe(true);
        expect(await input.release(3n)).toEqual({ ok: true });
        await vi.waitFor(() => expect(input.active).toBe(false));
        expect(host.start).toHaveBeenCalledOnce();
      } finally {
        await host.dispose();
      }
    },
    30000,
  );
}
