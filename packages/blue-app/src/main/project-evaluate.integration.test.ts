import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { GenericScore, ScoreTrack, TrackLayerGroup } from '@blue/data';
import type { EngineClient, ProjectPerformanceReply } from '@blue/engine-client';
import { afterEach, beforeEach, it, expect, vi } from 'vite-plus/test';
import { codeEvaluationTarget } from '../shared/clip-playback';
import type { EvaluateCodeRequest } from '../shared/project-performance';
import { createProjectPerformanceFixture } from '../test-support/project-performance';
import { createDeferred } from './project-history-test-support';
import { evaluateOrdinaryProject, projectEvaluator } from './project-performance';
import { performanceHost, skipNative } from './project-performance-test-support';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: {},
  shell: {},
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

let directory: string;
beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), 'project-evaluate-'));
  setSettingsFilePathForTesting(join(directory, 'settings.json'));
  clearSettingsCache();
  vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
});
afterEach(async () => {
  vi.unstubAllEnvs();
  clearSettingsCache();
  await rm(directory, { force: true, recursive: true });
});

it('reports an uncertain evaluation once if the connection drops after send', async () => {
  let current = true;
  const owner = { sessionId: 31n, generation: 75n };
  const response = createDeferred<ProjectPerformanceReply>();
  const projectEvaluate = vi.fn<EngineClient['projectEvaluate']>(() => response.promise);
  const evaluate = projectEvaluator({ projectEvaluate }, owner, () => current);
  const request: EvaluateCodeRequest = {
    requestId: 1,
    sourcePanelId: 'BlueLiveLiveCodeTab',
    editorKind: 'orc',
    text: '  chnset 1, "applied" \r\n  ',
    fence: null,
  };
  const pending = evaluate(request);
  const [command, isCurrent] = projectEvaluate.mock.calls[0]!;
  expect(command).toEqual({
    identity: { session: owner.sessionId, generation: owner.generation, request: 1n },
    language: 'orchestra',
    text: request.text,
  });
  expect(isCurrent?.()).toBe(true);
  current = false;
  expect(isCurrent?.()).toBe(false);
  response.resolve({ ok: false, message: 'Connection closed', uncertain: true });
  await expect(pending).resolves.toMatchObject({
    ok: false,
    routedTo: 'shared',
    disposition: 'unknown',
    message: expect.stringContaining('may have received'),
  });
  expect(projectEvaluate).toHaveBeenCalledOnce();
});

it('distinguishes a pre-send rejection from an uncertain completion', async () => {
  const projectEvaluate = vi.fn<EngineClient['projectEvaluate']>(async (_command, isCurrent) => {
    expect(isCurrent?.()).toBe(false);
    return { ok: false, message: 'Project audio changed before the request could be sent.' };
  });
  const evaluate = projectEvaluator(
    { projectEvaluate },
    { sessionId: 31n, generation: 75n },
    () => false,
  );
  await expect(
    evaluate({
      requestId: 1,
      sourcePanelId: 'GlobalScoreTopComponent',
      editorKind: 'sco',
      text: 'i1 0 1',
      fence: null,
    }),
  ).resolves.toMatchObject({ ok: false, routedTo: 'none', disposition: 'rejected' });
  expect(projectEvaluate).toHaveBeenCalledOnce();
});

it('fences a queued shared evaluation when the editor reloads while audio stays current', async () => {
  const queued = createDeferred<void>();
  const send = vi.fn();
  let editorCurrent = true;
  const projectEvaluate = vi.fn<EngineClient['projectEvaluate']>(async (_command, canSend) => {
    await queued.promise;
    if (!canSend?.()) return { ok: false, message: 'Editor document changed.' };
    send();
    return { ok: false, uncertain: true, message: 'Connection closed.' };
  });
  const evaluate = projectEvaluator(
    { projectEvaluate },
    { sessionId: 31n, generation: 75n },
    () => true,
  );
  const pending = evaluate(
    {
      requestId: 1,
      sourcePanelId: 'GlobalScoreTopComponent',
      editorKind: 'sco',
      text: 'i1 0 1',
      fence: null,
    },
    () => editorCurrent,
  );
  editorCurrent = false;
  queued.resolve();
  await expect(pending).resolves.toMatchObject({
    ok: false,
    routedTo: 'none',
    disposition: 'rejected',
    message: 'Editor document changed.',
  });
  expect(send).not.toHaveBeenCalled();
});

for (const mode of ['alwaysOn', 'renderOnPlay'] as const) {
  for (const state of ['parked', 'score', 'clips', 'combined'] as const) {
    it.skipIf(skipNative)(
      `evaluates the three editors on ${mode} ${state} without restarting`,
      async () => {
        const { data, sceneId, clipId } = createProjectPerformanceFixture({
          kind: 'shared',
          sampleRate: 48000,
        });
        const timelineTrackId = 'performance-evaluate-score-track';
        if (state === 'combined') {
          // Preserve an independent Score track when the Clip takes over the first track.
          const group = data.getScore().find((entry) => entry instanceof TrackLayerGroup)!;
          const timelineTrack = new ScoreTrack();
          timelineTrack.setUniqueId(timelineTrackId);
          const control = group[0]![0];
          if (!(control instanceof GenericScore))
            throw new Error('Expected the Score control voice');
          timelineTrack.push(control.deepCopy());
          group.push(timelineTrack);
        }
        data.getClips().launchQuantization = 'None';
        const host = performanceHost(directory, mode, data);
        const { shared, bridge } = host;
        const messages: string[] = [];
        bridge.setOutputCallback((text) => messages.push(text));
        try {
          await host.power();
          if (state === 'score' || state === 'combined') expect(await shared.play()).toBe(true);
          if (state === 'clips' || state === 'combined') {
            expect(
              await shared.command({
                ...shared.status().fence!,
                type: 'launch',
                sceneId: sceneId!,
                clipId: clipId!,
              }),
            ).toEqual({ ok: true });
            await vi.waitFor(() => expect(shared.status().tracks[0]?.source).toBe('clip'));
          }
          expect(shared.status().scoreParticipating).toBe(
            state === 'score' || state === 'combined',
          );
          if (state === 'parked') expect(shared.status().transport).toBe('stopped');
          if (state === 'combined') {
            expect(shared.status().tracks).toContainEqual(
              expect.objectContaining({ trackId: timelineTrackId, source: 'score' }),
            );
          }
          const client = bridge.getClient()!;
          const send = vi.spyOn(client, 'projectEvaluate');
          const restartCompile = vi.spyOn(client, 'compileOrc');
          const startupScore = vi.spyOn(client, 'readScore');
          const apply = vi.spyOn(client, 'sendOrchestraRevision');
          const saved = data.saveToString();
          const fence = shared.status().fence!;
          let requestId = 0;
          const observedValue = 'project-evaluated-score-value';
          const unknownOrchestraOpcodes = ['BlueLiveMissingEvalOpcode', 'GlobalMissingEvalOpcode'];
          const unknownInstrument = 'BlueFixtureMissingEvalInstrument';
          const orchestra = `  \t; Café\r\nchn_k "${observedValue}", 3\r\ninstr 180\r\n chnset p4, "${observedValue}"\r\nendin\r\n  `;
          for (const sourcePanelId of [
            'BlueLiveLiveCodeTab',
            'GlobalOrchestraTopComponent',
            'GlobalScoreTopComponent',
          ] as const) {
            const score = sourcePanelId === 'GlobalScoreTopComponent';
            const missingOpcode =
              unknownOrchestraOpcodes[sourcePanelId === 'BlueLiveLiveCodeTab' ? 0 : 1]!;
            for (const invalid of [false, true]) {
              const text = score
                ? invalid
                  ? `  i "${unknownInstrument}" 0 0.1\n`
                  : '  i180 0 .05 71  \n'
                : invalid
                  ? `  instr 180\n aSignal = ${missingOpcode}()\nendin  `
                  : orchestra;
              const request: EvaluateCodeRequest = {
                requestId: ++requestId,
                sourcePanelId,
                editorKind: score ? 'sco' : 'orc',
                text,
                fence,
              };
              const result = await shared.evaluate(request);
              expect(send).toHaveBeenCalledTimes(requestId);
              expect(send.mock.calls.at(-1)![0]).toMatchObject({
                text,
                language: score ? 'score' : 'orchestra',
              });
              if (score) {
                expect(result, result.message).toMatchObject({
                  ok: true,
                  disposition: 'submitted',
                });
              } else if (invalid) {
                expect(result).toMatchObject({ ok: false, disposition: 'runtime-failure' });
                expect(result.message).toBeTruthy();
              } else {
                expect(result, result.message).toMatchObject({
                  ok: true,
                  disposition: 'evaluated',
                });
              }
            }
          }
          await vi.waitFor(
            async () => {
              expect(
                await bridge.getChannels([observedValue, 'performance-startup-count']),
              ).toEqual({ ok: true, values: [71, 1] });
              const output = messages.join('');
              expect(output).toContain(unknownOrchestraOpcodes[0]);
              expect(output).toContain(unknownOrchestraOpcodes[1]);
              expect(output).toContain(unknownInstrument);
            },
            { timeout: 3000 },
          );
          expect(data.saveToString()).toBe(saved);
          expect(host.start).toHaveBeenCalledOnce();
          expect(restartCompile).not.toHaveBeenCalled();
          expect(startupScore).not.toHaveBeenCalled();
          expect(apply.mock.calls.every(([request]) => request.kind === 'status')).toBe(true);
          expect(shared.status().fence).toMatchObject({
            generation: fence.generation,
            runToken: fence.runToken,
          });

          const request = {
            requestId: 7,
            sourcePanelId: 'BlueLiveLiveCodeTab',
            editorKind: 'orc',
            text: 'iFixture = 1',
          } satisfies Omit<EvaluateCodeRequest, 'fence'>;
          expect(
            await shared.evaluate({ ...request, fence: { ...fence, generation: '0' } }),
          ).toMatchObject({ ok: false, disposition: 'rejected' });
          await shared.command({ ...shared.status().fence!, type: 'audio-off' });
          expect(await shared.evaluate({ ...request, requestId: 8, fence })).toMatchObject({
            ok: false,
            disposition: 'rejected',
          });
          expect(send).toHaveBeenCalledTimes(6);
        } finally {
          await host.dispose();
        }
      },
      30000,
    );
  }
}

it.skipIf(skipNative)(
  'retires an explicitly ended host and restores authored state on Power on',
  async () => {
    const { data } = createProjectPerformanceFixture({ kind: 'shared', sampleRate: 48000 });
    const host = performanceHost(directory, 'alwaysOn', data);
    const { shared, bridge } = host;
    try {
      await host.power();
      const fence = shared.status().fence!;
      expect(
        await shared.evaluate({
          requestId: 1,
          sourcePanelId: 'GlobalOrchestraTopComponent',
          editorKind: 'orc',
          text: 'chn_k "exit-probe-control", 3\ninstr 181\nexitnow 0\nendin\n',
          fence,
        }),
      ).toMatchObject({ ok: true, disposition: 'evaluated' });
      expect(
        await shared.evaluate({
          requestId: 2,
          sourcePanelId: 'GlobalScoreTopComponent',
          editorKind: 'sco',
          text: 'i181 0 1\n',
          fence,
        }),
      ).toMatchObject({ ok: true, disposition: 'submitted' });
      await vi.waitFor(() => expect(shared.status().readiness).toBe('failed'), { timeout: 3000 });
      expect(host.start).toHaveBeenCalledOnce();
      expect(
        await shared.evaluate({
          requestId: 3,
          sourcePanelId: 'GlobalScoreTopComponent',
          editorKind: 'sco',
          text: 'i181 0 1\n',
          fence,
        }),
      ).toMatchObject({ ok: false, disposition: 'rejected' });

      await host.power();
      expect(host.start).toHaveBeenCalledTimes(2);
      expect(shared.status().fence!.generation).not.toBe(fence.generation);
      expect(await bridge.getChannels(['performance-startup-count'])).toEqual({
        ok: true,
        values: [1],
      });
      expect(await bridge.getChannels(['exit-probe-control'])).toMatchObject({ ok: false });
    } finally {
      await host.dispose();
    }
  },
  30000,
);

it.skipIf(skipNative)(
  'retires only the crashed sidecar and leaves evaluation rejected until explicit Power',
  async () => {
    const { data } = createProjectPerformanceFixture({ kind: 'shared', sampleRate: 48000 });
    const host = performanceHost(directory, 'alwaysOn', data);
    const { shared, bridge } = host;
    try {
      await host.power();
      const fence = shared.status().fence!;
      const child = bridge.getActiveSession()?.getChildProcess();
      expect(child?.kill('SIGKILL')).toBe(true);
      await vi.waitFor(() => expect(shared.status().readiness).toBe('failed'), { timeout: 3000 });
      expect(shared.status().reason).toContain('Engine exited');
      expect(host.start).toHaveBeenCalledOnce();

      await expect(
        shared.evaluate({
          requestId: 1,
          sourcePanelId: 'GlobalOrchestraTopComponent',
          editorKind: 'orc',
          text: 'chn_k "retired-host", 3',
          fence,
        }),
      ).resolves.toMatchObject({ ok: false, disposition: 'rejected' });
      await host.power();
      expect(host.start).toHaveBeenCalledTimes(2);
      expect(shared.status().fence!.generation).not.toBe(fence.generation);
      expect(await bridge.getChannels(['performance-startup-count'])).toEqual({
        ok: true,
        values: [1],
      });
    } finally {
      await host.dispose();
    }
  },
  30000,
);

it.skipIf(skipNative)(
  'evaluates an active ordinary Score through the existing orchestra and score commands',
  async () => {
    const { data } = createProjectPerformanceFixture({ kind: 'zero-track' });
    const host = performanceHost(directory, 'renderOnPlay', data);
    const { bridge, shared } = host;
    const csd = `<CsoundSynthesizer>
<CsOptions>
</CsOptions>
<CsInstruments>
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
</CsInstruments>
<CsScore>
f0 z
</CsScore>
</CsoundSynthesizer>`;
    try {
      const started = await bridge.playCSD(csd, undefined, undefined, directory, [
        '-+rtaudio=null',
        '-odac',
        '-d',
        '-m0',
      ]);
      expect(started, started.errorMessage).toMatchObject({ ok: true });
      const session = bridge.getActiveSession()!;
      const client = session.getClient()!;
      const current = () => bridge.getActiveSession() === session && bridge.isCurrentlyPlaying();
      expect(codeEvaluationTarget(current(), shared.status())).toBe('realtime');
      const fence = shared.status().fence!;
      expect(fence.sessionId).toBe(host.project.read().sessionId);
      const ordinary = { fence, ordinary: true };
      const submit = (
        request: Pick<EvaluateCodeRequest, 'editorKind' | 'text' | 'sourcePanelId' | 'requestId'>,
      ) => evaluateOrdinaryProject(client, { ...ordinary, ...request }, current);

      await expect(
        submit({
          requestId: 1,
          editorKind: 'orc',
          sourcePanelId: 'GlobalOrchestraTopComponent',
          text: 'chn_k "ordinary-evaluate", 3\ninstr 180\nchnset p4, "ordinary-evaluate"\nendin\n',
        }),
      ).resolves.toMatchObject({ ok: true, disposition: 'evaluated', routedTo: 'realtime' });
      await expect(
        submit({
          requestId: 2,
          editorKind: 'sco',
          sourcePanelId: 'GlobalScoreTopComponent',
          text: 'i180 0 .05 73\n',
        }),
      ).resolves.toMatchObject({ ok: true, disposition: 'submitted', routedTo: 'realtime' });
      await vi.waitFor(async () =>
        expect(await bridge.getChannels(['ordinary-evaluate'])).toEqual({ ok: true, values: [73] }),
      );
      await expect(
        submit({
          requestId: 3,
          editorKind: 'orc',
          sourcePanelId: 'GlobalOrchestraTopComponent',
          text: 'missingOrdinaryEvaluateOpcode\n',
        }),
      ).resolves.toMatchObject({ ok: false, disposition: 'runtime-failure', routedTo: 'realtime' });
      expect(current()).toBe(true);
    } finally {
      await host.dispose();
    }
  },
  30000,
);
