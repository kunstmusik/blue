import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdir, mkdtemp, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import type { ProjectPerformanceReceipt } from '@blue/engine-client';
import { decodeWavFile } from '@blue/data/test-support';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { performanceHost, skipNative } from './project-performance-test-support';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));
const root = process.env.BLUE_SHARED_TEST_CAPTURE_ROOT;
let directory: string;
beforeEach(async () => {
  if (root) await mkdir(root, { recursive: true });
  directory = await mkdtemp(join(root || tmpdir(), 'performance-pcm-'));
  setSettingsFilePathForTesting(join(directory, 'settings.json'));
  clearSettingsCache();
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
  vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', join(directory, 'master.bluemast'));
});
afterEach(async () => {
  clearSettingsCache();
  vi.unstubAllEnvs();
  if (!root) await rm(directory, { recursive: true, force: true });
});
const serialize = (value: unknown) =>
  JSON.stringify(value, (_, x) => (typeof x === 'bigint' ? String(x) : x), 2);
async function compare(csd: string, frames: number, rate: number) {
  await writeFile(join(directory, 'reference.csd'), csd);
  const { stderr } = await promisify(execFile)(
    'csound',
    ['-d', '--format=wav:double', '-o', 'reference.wav', 'reference.csd'],
    { cwd: directory },
  );
  await writeFile(join(directory, 'csound.log'), stderr);
  const disk = await decodeWavFile(join(directory, 'reference.wav'));
  const raw = await readFile(join(directory, 'master.bluemast'));
  expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(raw.readUInt32LE(8)).toBe(rate);
  expect(raw.readUInt32LE(12)).toBe(2);
  expect(raw.length).toBeGreaterThanOrEqual(16 + 16 * frames);
  expect(disk.samples.length).toBeGreaterThanOrEqual(frames * 2);
  expect(disk.samples.some((x) => x !== 0)).toBe(true);
  for (let i = 0; i < frames * 2; i++) {
    const live = raw.readDoubleLE(16 + 8 * i);
    const expected = disk.samples[i];
    if (live !== expected) {
      const error =
        'Mismatch at frame ' +
        Math.floor(i / 2) +
        ' channel ' +
        (i % 2) +
        ', got ' +
        live +
        ' expected ' +
        expected;
      await writeFile(join(directory, 'mismatch.txt'), error);
      throw new Error(error + ' in ' + directory);
    }
  }
}
for (const lifetime of ['alwaysOn', 'renderOnPlay'] as const) {
  for (const [kind, rate, ksmps] of [
    ['shared', 44100, 64],
    ['shared', 48000, 64],
    ['zero-track', 32000, 32],
    ['stock-only', 48000, 64],
  ] as const) {
    it.skipIf(skipNative)(
      `matches ${lifetime} ${kind} performance against one disk render at ${rate}/${ksmps}`,
      async () => {
        const { data, roll, settings } = createProjectPerformanceFixture({
          kind,
          sampleRate: rate,
          ksmps,
        });
        const disk = data.toDiskCSD();
        const saved = data.saveToString();
        await writeFile(join(directory, 'normal.csd'), disk);
        const host = performanceHost(directory, lifetime, data);
        const { shared, bridge } = host;
        try {
          await host.power();
          const input = shared.performance!;
          const client = bridge.getClient()!;
          const events: ProjectPerformanceReceipt[] = [];
          const read = client.readProjectInputReceipts.bind(client);
          vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
            const result = await read(...args);
            if (result.ok) events.push(...result.receipts);
            return result;
          });
          const send = vi.spyOn(client, 'projectInputBatch');
          const evaluate = vi.spyOn(client, 'projectEvaluate');
          const lines: string[] = [];
          const sec = (frame: number) => frame / rate;
          const wait = async (check: () => void) =>
            vi.waitFor(
              async () => {
                await input.poll();
                check();
              },
              { interval: 10, timeout: 4000 },
            );
          if (kind === 'shared') {
            expect(await shared.play()).toBe(true);
            const start = (await shared.observe())!.records.find(
              (r) => r.result.kind === 'play' && r.result.code === 'applied',
            )!.result.effective!.frame;
            lines.push('i1.125 ' + sec(Number(start)) + ' 1 220 0.125');
          }
          const held = roll.prepareAudition(8, 3, 0);
          const named = kind === 'stock-only';
          expect(held).toMatchObject({
            instrument: named ? 'perf_named' : 2,
            pfields: [300, 0.0625, 29],
            durationSeconds: -1,
          });
          const voice = {
            liveObjectId: 'control',
            instrument: 1.06,
            startSeconds: 0,
            durationSeconds: 0.25,
            pfields: [220, 0.0625],
          };
          expect(
            await input.submit(
              [
                voice,
                held,
                { ...voice, instrument: 1.25, startSeconds: 0.25, pfields: [330, 0.03125] },
              ],
              2n,
            ),
          ).toEqual({ ok: true });
          const marks = (disposition: string) =>
            events.filter((e) => e.disposition === disposition);
          await wait(() => expect(marks('started').length).toBeGreaterThanOrEqual(2));
          const origin = Number(marks('started')[0]!.frame);
          const preview = send.mock.calls[0]![0].rows[1]!.token;
          expect(marks('started')[1]).toMatchObject({ frame: BigInt(origin), token: preview });
          const definition = named ? '' : 'instr 785\naSig oscili p5, p4\nouts aSig, aSig\nendin\n';
          if (!named)
            expect(
              await shared.evaluate({
                editorKind: 'orc',
                sourcePanelId: 'GlobalOrchestraTopComponent',
                requestId: 1,
                text: definition,
                fence: shared.status().fence!,
              }),
            ).toMatchObject({ ok: true });
          const evalVoice = named ? 'i1' : 'i785';
          const text = evalVoice + ' 0 0.125 440 0.03125\n';
          expect(
            await shared.evaluate({
              editorKind: 'sco',
              sourcePanelId: 'GlobalScoreTopComponent',
              requestId: 2,
              text,
              fence: shared.status().fence!,
            }),
          ).toMatchObject({ ok: true });
          const result = await evaluate.mock.results.at(-1)!.value;
          if (!result.ok) throw new Error(result.message);
          const evalFrame = Number(result.receipt.frame);
          let version = '';
          if (kind === 'shared') {
            // Keep the previous held note. The later Apply has a distinct timbre
            // and writes through the same mixer channel in the independent CSD.
            const history = new ProjectHistory({
              session: host.project,
              publishUpdated: () => {},
              reconciliation: new ProjectRuntimeReconciliation({
                onRuntimeScoreCommit: () => {
                  shared.onProjectEdit();
                },
                onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
              }),
            });
            const context = new MockHistoryContext('performance-parity');
            const doc = host.project.read();
            const commit = await history.commit(
              context.nextCommitRequest(doc.documentId!, doc.revision, 'Edit Instrument', [
                {
                  orchestra: {
                    type: 'updateInstrument',
                    assignmentId: '2',
                    patch: { text: 'aTone oscili p5, p4 * 2\nblueMixerOut aTone, aTone * 0.625' },
                  },
                },
              ]),
            );
            expect(commit.status).toBe('committed');
            const status = () => shared.readLiveOrchestra()!;
            const row = () => status().owners.find((t) => t.publicId === '2')!;
            expect(
              shared.applyLiveOrchestra({
                documentId: status().documentId,
                generation: status().generation,
                owner: row().owner,
                expectedVersion: row().authored.version,
                correlation: 'parity',
              }),
            ).toMatchObject({ status: 'accepted' });
            await vi.waitFor(() => expect(row().state).toBe('current'), { timeout: 3000 });
            await shared.whenEditsSettled();
            expect(await input.submit([{ ...held, durationSeconds: 0.125 }], 3n)).toEqual({
              ok: true,
            });
            const applied = send.mock.calls[1]![0].rows[0]!.token;
            await wait(() => expect(marks('started').some((r) => r.token === applied)).toBe(true));
            const frame = Number(marks('started').find((r) => r.token === applied)!.frame);
            lines.push('i4 ' + sec(frame) + ' .125 300 .0625 29');
            version =
              'instr 4\naTone oscili p5, p4 * 2\nga_bluemix_1_0 += aTone\nga_bluemix_1_1 += aTone * 0.625\nendin\n';
          }
          expect(await input.release(2n, preview)).toEqual({ ok: true });
          await wait(() => expect(marks('finished')).toHaveLength(version ? 4 : 3));
          const end = Number(marks('released').find((r) => r.token === preview)!.frame);
          expect(end).toBeGreaterThan(origin);
          expect(
            Number(
              marks('started').find((r) => r.token === send.mock.calls[0]![0].rows[2]!.token)!
                .frame,
            ) - origin,
          ).toBe(Math.round((rate * 0.25) / ksmps) * ksmps);
          lines.push(
            'i1.06 ' + sec(origin) + ' .25 220 .0625',
            (named ? 'i "perf_named"' : 'i2') + ' ' + sec(origin) + ' -1 300 .0625 29',
            (named ? 'i "-perf_named"' : 'i-2') + ' ' + sec(end) + ' 0',
            'i1.25 ' + (sec(origin) + 0.25) + ' .25 330 .03125',
            evalVoice + ' ' + sec(evalFrame) + ' .125 440 .03125',
          );
          const count = Math.max(origin + Math.ceil(rate * 1.3), end + rate, evalFrame + rate);
          await vi.waitFor(
            async () =>
              expect(Number((await shared.observe())!.frame)).toBeGreaterThan(count + ksmps),
            { timeout: 4000 },
          );
          await writeFile(
            join(directory, 'events.json'),
            serialize({
              lifetime,
              kind,
              settings,
              count,
              events,
              result,
              requests: send.mock.calls.map(([batch]) => batch),
              snapshot: await shared.observe(),
              engine: process.env.BLUE_ENGINE_PATH,
              library: process.env.CSOUND_LIBRARY_PATH,
              plugins: process.env.OPCODE7DIR64,
              revision: process.env.GITHUB_SHA,
            }),
          );
          expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
            ok: true,
          });
          if (!version) {
            expect(data.saveToString()).toBe(saved);
            expect(data.toDiskCSD()).toBe(disk);
          }
          const reference = disk
            .replace('</CsInstruments>', version + definition + '</CsInstruments>')
            .replace(/<CsScore>[\s\S]*?<\/CsScore>/, (section) =>
              section
                .replace(/^\s*(?:i\s*1(?:\.\d+)?\s|t\s*0).*$/gm, '')
                .replace(
                  '<CsScore>',
                  '<CsScore>\n' + lines.join('\n') + '\nf0 ' + (sec(count) + 0.25) + '\n',
                ),
            );
          await compare(reference, count, rate);
        } finally {
          await host.dispose();
        }
      },
      20000,
    );
  }
}
