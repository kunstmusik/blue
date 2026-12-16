import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { promisify } from 'node:util';
import { mkdir, mkdtemp, readdir, rm, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import {
  AutomationCurve,
  Effect,
  Parameter,
  readProjectXml,
  ScoreTrack,
  TrackLayerGroup,
} from '@blue/data';
import type { ProjectPerformanceReceipt } from '@blue/engine-client';
import { buildSharedPlaybackReference, decodeWavFile } from '@blue/data/test-support';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { diskScoreTime, performanceHost, skipNative } from './project-performance-test-support';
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
const run = promisify(execFile);
async function writeEvidence(evidence: object) {
  const engine = process.env.BLUE_ENGINE_PATH;
  const plugins = process.env.OPCODE7DIR64;
  await writeFile(
    join(directory, 'events.json'),
    serialize({
      ...evidence,
      engine,
      engineSha256: engine
        ? createHash('sha256')
            .update(await readFile(engine))
            .digest('hex')
        : undefined,
      library: process.env.CSOUND_LIBRARY_PATH,
      plugins: plugins ? { path: plugins, files: (await readdir(plugins)).sort() } : undefined,
      revision: process.env.GITHUB_SHA,
    }),
  );
}

async function compare(csd: string, frames: number, rate: number) {
  await writeFile(join(directory, 'reference.csd'), csd);
  try {
    const { stdout, stderr } = await run(
      'csound',
      ['-d', '--format=wav:double', '-o', 'reference.wav', 'reference.csd'],
      { cwd: directory },
    );
    await writeFile(join(directory, 'csound.log'), stdout + stderr);
  } catch (error) {
    const failed = error as { stdout?: string; stderr?: string };
    await writeFile(join(directory, 'csound.log'), (failed.stdout ?? '') + (failed.stderr ?? ''));
    throw error;
  }
  const disk = await decodeWavFile(join(directory, 'reference.wav'));
  const raw = await readFile(join(directory, 'master.bluemast'));
  expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
  expect(raw.readUInt32LE(8)).toBe(rate);
  expect(raw.readUInt32LE(12)).toBe(2);
  expect(disk).toMatchObject({ sampleRate: rate, channels: 2, bitsPerSample: 64, isFloat: true });
  const masterFrames = (raw.length - 16) / 16;
  const diskFrames = disk.samples.length / 2;
  await writeFile(join(directory, 'frames.json'), serialize({ frames, masterFrames, diskFrames }));
  expect(Number.isInteger(masterFrames)).toBe(true);
  expect(masterFrames).toBeGreaterThanOrEqual(frames);
  expect(diskFrames).toBeGreaterThanOrEqual(frames);
  expect(disk.samples.subarray(0, frames * 2).some((x) => x !== 0)).toBe(true);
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
        const { data, roll, settings, expected } = createProjectPerformanceFixture({
          kind,
          sampleRate: rate,
          ksmps,
        });
        const disk = data.toDiskCSD();
        const saved = data.saveToString();
        await Promise.all([
          writeFile(join(directory, 'normal.csd'), disk),
          writeFile(join(directory, 'normal.blue'), saved),
        ]);
        const host = performanceHost(directory, lifetime, data);
        const { shared, bridge, project } = host;
        const authoredState = project.read();
        const expectNoPerformanceChanges = () => {
          const current = project.read();
          expect(current).toMatchObject({
            revision: authoredState.revision,
            stateId: authoredState.stateId,
          });
          expect(current.data!.saveToString()).toBe(saved);
          expect(current.data!.toDiskCSD()).toBe(disk);
        };
        try {
          await host.power();
          expect(await bridge.getChannels(['performance-startup-count'])).toEqual({
            ok: true,
            values: [1],
          });
          expect(shared.status().transport).toBe('stopped');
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
          const sec = (frame: number) => diskScoreTime(frame, rate);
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
            pfields: expected.authoredRollFields,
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
                { ...voice, instrument: 1.5, startSeconds: 0.75, pfields: [110, 0.25] },
              ],
              2n,
            ),
          ).toEqual({ ok: true });
          const marks = (disposition: ProjectPerformanceReceipt['disposition']) =>
            events.filter((e) => e.disposition === disposition);
          expect(send).toHaveBeenCalledTimes(1);
          const batch = send.mock.calls[0]![0];
          expect(batch).toMatchObject({
            owner: 2n,
            rows: [
              {
                instrument: 1.06,
                target: 1,
                onsetFrames: 0n,
                duration: 0.25,
                pfields: [220, 0.0625],
              },
              {
                instrument: named ? 'perf_named' : 2,
                ...(named ? {} : { target: 2 }),
                onsetFrames: 0n,
                duration: -1,
                pfields: expected.authoredRollFields,
              },
              {
                instrument: 1.25,
                target: 1,
                onsetFrames: BigInt(rate / 4),
                duration: 0.25,
                pfields: [330, 0.03125],
              },
              {
                instrument: 1.5,
                target: 1,
                onsetFrames: BigInt(rate * 0.75),
                duration: 0.25,
                pfields: [110, 0.25],
              },
            ],
          });
          await wait(() =>
            expect(
              marks('started')
                .slice(0, 2)
                .map(({ token }) => token),
            ).toEqual(batch.rows.slice(0, 2).map(({ token }) => token)),
          );
          const origin = Number(marks('started')[0]!.frame);
          const [, preview, delayed, cancelled] = batch.rows;
          expect(marks('started')[1]).toMatchObject({
            frame: BigInt(origin),
            token: preview!.token,
          });
          const delayFrames = Math.round(rate / 4 / ksmps) * ksmps;
          expect(await input.release(2n, cancelled!.token)).toEqual({ ok: true });
          await wait(() =>
            expect(marks('cancelled')).toEqual([
              expect.objectContaining({ token: cancelled!.token }),
            ]),
          );
          expect(Number(marks('cancelled')[0]!.frame)).toBeLessThan(
            origin + Math.round((rate * 0.75) / ksmps) * ksmps,
          );
          // Use a free slot within the existing table. Growing it with active
          // UDOs can crash stock Csound 7.0 during reset (csound/csound#3540).
          const definition = named ? '' : 'instr 180\naSig oscili p5, p4\nouts aSig, aSig\nendin\n';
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
          const evalVoice = named ? 'i1' : 'i180';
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
          expectNoPerformanceChanges();
          let version = '';
          let appliedState = authoredState;
          let appliedSaved = saved;
          let appliedDisk = disk;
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
            appliedState = project.read();
            expect(appliedState.revision).toBe(authoredState.revision + 1);
            expect(appliedState.stateId).not.toBe(authoredState.stateId);
            appliedSaved = appliedState.data!.saveToString();
            appliedDisk = appliedState.data!.toDiskCSD();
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
          expect(await input.release(2n, preview!.token)).toEqual({ ok: true });
          await wait(() => expect(marks('finished')).toHaveLength(version ? 4 : 3));
          expect(marks('released')).toEqual([expect.objectContaining({ token: preview!.token })]);
          const end = Number(marks('released')[0]!.frame);
          const finished = Number(marks('finished').find((r) => r.token === preview!.token)!.frame);
          expect(end).toBeGreaterThan(origin);
          expect(finished - end).toBeGreaterThanOrEqual(Math.floor(rate / 16 / ksmps) * ksmps);
          const delayedStart = marks('started').find((r) => r.token === delayed!.token);
          expect(delayedStart?.frame).toBe(BigInt(origin + delayFrames));
          // Csound 7.0 does not act on a negative named i-statement in a disk
          // score. Use an ordinary release opcode on the sole active named
          // voice, preserving that voice's authored p1 and indefinite p3.
          const releaseDefinition = named
            ? 'instr ReleaseNamedVoice\niTarget nstrnum "perf_named"\nturnoff2_i iTarget, 0, 1\nendin\n'
            : '';
          lines.push(
            'i1.06 ' + sec(origin) + ' .25 220 .0625',
            (named ? 'i "perf_named"' : 'i2') + ' ' + sec(origin) + ' -1 300 .0625 29',
            named ? 'i "ReleaseNamedVoice" ' + sec(end) + ' .001' : 'i-2 ' + sec(end) + ' 0',
            'i1.25 ' + sec(origin + rate / 4) + ' .25 330 .03125',
            evalVoice + ' ' + sec(evalFrame) + ' .125 440 .03125',
          );
          const count = Math.max(origin + Math.ceil(rate * 1.3), end + rate, evalFrame + rate);
          await vi.waitFor(
            async () =>
              expect(Number((await shared.observe())!.frame)).toBeGreaterThan(count + ksmps),
            { timeout: 4000 },
          );
          expect(marks('started').map(({ token }) => token)).not.toContain(cancelled!.token);
          await writeEvidence({
            lifetime,
            kind,
            settings,
            count,
            events,
            result,
            requests: send.mock.calls.map(([batch]) => batch),
            snapshot: await shared.observe(),
          });
          expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
            ok: true,
          });
          const current = project.read();
          expect(current.revision).toBe(appliedState.revision);
          expect(current.stateId).toBe(appliedState.stateId);
          expect(current.data!.saveToString()).toBe(appliedSaved);
          expect(current.data!.toDiskCSD()).toBe(appliedDisk);
          const reopened = readProjectXml(appliedSaved, {
            kind: 'project',
            label: 'Performance parity',
          });
          expect(reopened.ok).toBe(true);
          if (!reopened.ok) throw new Error('Could not reopen the performance parity fixture');
          expect(reopened.value.saveToString()).toBe(appliedSaved);
          expect(reopened.value.toDiskCSD()).toBe(appliedDisk);
          const reference = disk
            .replace(
              '</CsInstruments>',
              version + definition + releaseDefinition + '</CsInstruments>',
            )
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

  it.skipIf(skipNative)(
    `matches ${lifetime} Score, Clip and performance input through an automated return`,
    async () => {
      const rate = 48000;
      const ksmps = 64;
      const { data, settings, groupId, trackId, sceneId, clipId } = createProjectPerformanceFixture(
        { sampleRate: rate, ksmps },
      );
      const clips = data.getClips();
      clips.launchQuantization = 'None';
      const cell = clips.getCell(sceneId!, groupId!, trackId!)!;
      if (cell.kind !== 'clip') throw new Error('Missing authored Clip');
      const clipTrack = new ScoreTrack();
      const clipTrackId = 'performance-clip-track';
      clipTrack.setUniqueId(clipTrackId);
      const group = data
        .getScore()
        .find(
          (group): group is TrackLayerGroup =>
            group instanceof TrackLayerGroup && group.getUniqueId() === groupId,
        )!;
      group.push(clipTrack);
      clips.clearCell(sceneId!, groupId!, trackId!);
      clips.setCell(sceneId!, { ...cell, mode: 'oneShot', trackId: clipTrackId });
      const delay = data.getMixer().getSubChannels()[0]!.getPreEffects()[0];
      if (!(delay instanceof Effect)) throw new Error('Missing authored return effect');
      const gain = new Parameter();
      gain.setName('returnGain');
      gain.setUniqueId('performance-return-gain');
      gain.setFixedValue(0.5);
      gain.setCurve(AutomationCurve.STEP);
      gain.setPoints([
        { time: 0, value: 0.5 },
        { time: 0.5, value: 0.25 },
      ]);
      gain.setAutomationEnabled(true);
      delay.addParameter(gain);
      delay.setCode(
        'aout1 delay ain1 * <returnGain>, 0.125\naout2 delay ain2 * <returnGain>, 0.125',
      );

      const host = performanceHost(directory, lifetime, data);
      const { shared, bridge, project } = host;
      const saved = data.saveToString();
      const normal = data.toDiskCSD();
      const authored = project.read();
      await Promise.all([
        writeFile(join(directory, 'normal.blue'), saved),
        writeFile(join(directory, 'normal.csd'), normal),
      ]);
      try {
        // Retain the initial Score on its own Track while the Clip starts on another.
        shared.syncProject();
        if (lifetime === 'renderOnPlay') expect(shared.status().readiness).toBe('off');
        expect(await shared.play()).toBe(true);
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'launch',
            sceneId: sceneId!,
            clipId: clipId!,
          }),
        ).toEqual({ ok: true });
        const actions = await vi.waitFor(async () => {
          const snapshot = (await shared.observe())!;
          const records = snapshot.records.map(({ result }) => result);
          const play = records.find(
            (record) => record.kind === 'play' && record.code === 'applied',
          );
          const launch = records.find(
            (record) => record.kind === 'reserve' && record.code === 'applied',
          );
          if (!play?.effective || !launch?.effective)
            throw new Error('Missing applied source actions');
          return { play: play.effective, launch: launch.effective };
        });
        await vi.waitFor(() =>
          expect(shared.status()).toMatchObject({
            scoreParticipating: true,
            tracks: expect.arrayContaining([
              expect.objectContaining({ trackId: trackId!, source: 'score' }),
              expect.objectContaining({ trackId: clipTrackId, source: 'clip' }),
            ]),
          }),
        );
        const input = shared.performance!;
        const client = bridge.getClient()!;
        const read = client.readProjectInputReceipts.bind(client);
        const receipts: ProjectPerformanceReceipt[] = [];
        vi.spyOn(client, 'readProjectInputReceipts').mockImplementation(async (...args) => {
          const result = await read(...args);
          if (result.ok) receipts.push(...result.receipts);
          return result;
        });
        const duration = (ksmps * 96) / rate;
        expect(
          await input.submit(
            [
              {
                liveObjectId: 'return-oracle',
                instrument: 2.125,
                startSeconds: 0,
                durationSeconds: duration,
                pfields: [300, 0.0625, 29],
              },
            ],
            2n,
          ),
        ).toEqual({ ok: true });
        await vi.waitFor(async () => {
          await input.poll();
          expect(receipts.map((receipt) => receipt.disposition)).toEqual(['started', 'finished']);
        });
        const scoreFrame = Number(actions.play.frame);
        const clipFrame = Number(actions.launch.frame);
        const onset = Number(receipts[0]!.frame);
        expect(onset).toBeGreaterThanOrEqual(clipFrame);
        expect(onset).toBeLessThan(scoreFrame + rate);
        const frames = Math.max(scoreFrame, clipFrame) + 1.5 * rate;
        await vi.waitFor(
          async () => {
            expect(Number((await shared.observe())!.frame)).toBeGreaterThan(frames + ksmps);
          },
          { timeout: 4000 },
        );
        await writeEvidence({ lifetime, settings, actions, receipts, frames });
        expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
          ok: true,
        });
        expect(project.read()).toMatchObject({
          revision: authored.revision,
          stateId: authored.stateId,
        });
        expect(data.saveToString()).toBe(saved);
        expect(data.toDiskCSD()).toBe(normal);
        const beatsPerSecond = settings.tempo / 60;
        const reference = buildSharedPlaybackReference(
          data,
          {
            initialBeat: 0,
            scoreParticipating: true,
            endFrame: Math.ceil((frames - scoreFrame) / ksmps) * ksmps,
            actions: [
              {
                kind: 'source',
                frame: clipFrame - scoreFrame,
                order: actions.launch.order,
                changes: [
                  {
                    trackId: clipTrackId,
                    source: { kind: 'clip', sceneId: sceneId!, clipId: clipId! },
                  },
                ],
              },
            ],
          },
          undefined,
          scoreFrame,
        ).csdText.replace(
          '<CsScore>',
          `<CsScore>\ni2.125 ${diskScoreTime(onset, rate) * beatsPerSecond} ${duration * beatsPerSecond} 300 0.0625 29\n`,
        );
        await compare(reference, frames, rate);
      } finally {
        await host.dispose();
      }
    },
    20000,
  );
}
