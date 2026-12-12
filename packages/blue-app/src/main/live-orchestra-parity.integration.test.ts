import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { BlueData } from '@blue/data';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import type { ProjectDocumentPatch } from '../shared/project-editor';
import {
  makeLiveOrchestraFixture,
  orchestraTestBodies,
  orchestraTestTiming,
} from '../../../blue-data/src/blue-data/live-orchestra-fixtures';
import {
  buildSharedPlaybackReference,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import { TimePosition } from '../../../blue-data/src/time/time-position';
import { TrackLayerGroup } from '../../../blue-data/src/score/track/track-layer-group';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { SharedProjectPlayback } from './shared-project-playback';

vi.mock('electron', () => ({ BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const sidecar = process.env.BLUE_ENGINE_PATH;
const enabled =
  process.env.BLUE_REQUIRE_LIVE_ORCHESTRA_TESTS === '1' ||
  (process.env.BLUE_TEST_LIVE_ORCHESTRA === '1' && sidecar && existsSync(sidecar));
const run = promisify(execFile);
const { sampleRate, quantum } = orchestraTestTiming;
const framesPerBeat = sampleRate / 2;

type CapturedOrchestraAction = Omit<
  Extract<PerformedTimelineAction, { kind: 'orchestra' }>,
  'frame'
> & {
  readonly frame: string;
};

afterEach(() => {
  vi.unstubAllEnvs();
  clearSettingsCache();
});

const scenarios = (
  [
    { profile: 'Score', mixing: false, sparse: false },
    { profile: 'Score', mixing: true, sparse: true },
    { profile: 'Clips', mixing: false, sparse: false },
    { profile: 'Clips', mixing: true, sparse: true },
    { profile: 'Score and Clips', mixing: false, sparse: false },
    { profile: 'Score and Clips', mixing: true, sparse: false },
  ] as const
).flatMap((scenario) =>
  ['renderOnPlay', 'alwaysOn'].map((lifetime) => ({
    ...scenario,
    lifetime: lifetime as 'renderOnPlay' | 'alwaysOn',
  })),
);

it.runIf(Boolean(enabled)).each(scenarios)(
  'nulls a performed $profile body edit ($lifetime, mixer $mixing, sparse $sparse)',
  async ({ profile, mixing, sparse, lifetime }) => {
    expect(
      sidecar && existsSync(sidecar),
      'Set BLUE_ENGINE_PATH to the staged Orchestra sidecar.',
    ).toBeTruthy();
    const evidenceRoot = process.env.BLUE_SHARED_TEST_CAPTURE_ROOT;
    if (evidenceRoot) await mkdir(evidenceRoot, { recursive: true });
    const directory = await mkdtemp(join(evidenceRoot ?? tmpdir(), 'blue-live-orchestra-'));
    const masterPath = join(directory, 'master.raw');
    vi.stubEnv('BLUE_TEST_LIVE_ORCHESTRA', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', masterPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);

    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => sidecar!,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(
      {} as never,
      sidecar,
      undefined,
      undefined,
      'realtime',
      runtime,
    );
    let diagnostics = '';
    bridge.setOutputCallback((message) => {
      diagnostics = (diagnostics + message).slice(-8192);
    });
    const media = new ClipStretchPreparation({
      executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
    });
    const fixture = makeLiveOrchestraFixture({ mixing, sparse });
    const { data, sceneId, leadId, drumId, drumTrack, group, drumClipId } = fixture;
    const drumTrackId = drumTrack.getUniqueId();
    const leadTrackId = fixture.leadTrack.getUniqueId();
    const mixed = profile === 'Score and Clips';
    const clipsOnly = profile === 'Clips';
    const scene = data.getClips().getScene(sceneId)!;
    if (mixed)
      scene.cells.splice(
        scene.cells.findIndex(({ trackId }) => trackId === leadTrackId),
        1,
      );
    if (clipsOnly) data.getMixer().setExtraRenderTime(0);
    data.getClips().launchQuantization = 'None';
    const endFrame = 1200 * quantum;
    if (!clipsOnly) data.setRenderEndTime(endFrame / framesPerBeat);
    const session = new ProjectSession();
    const xml = data.saveToString();
    session.replace(BlueData.loadFromString(xml), join(directory, 'project.blue'));
    const shared = new SharedProjectPlayback({
      enabled: () => true,
      readProject: () => session.read(),
      bridge: () => bridge,
      projectDirectory: () => directory,
      engineOptions: () => ['-+rtaudio=null', '-odac', '-m0', '-d'],
      prepareMedia: media,
      notify: () => {},
    });
    const history = new ProjectHistory({
      session,
      publishUpdated: () => {},
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: () => {
          shared.onProjectEdit();
        },
        onLiveOrchestraCommit: (commit) => shared.onOrchestraCommit(commit),
      }),
    });
    const context = new MockHistoryContext('orchestra-parity');
    const commit = async (label: string, patch: ProjectDocumentPatch) => {
      const { documentId, revision } = session.read();
      expect(
        (await history.commit(context.nextCommitRequest(documentId!, revision, label, [patch])))
          .status,
      ).toBe('committed');
    };
    const edit = (text: string) =>
      commit('Edit Instrument', {
        orchestra: { type: 'updateInstrument', assignmentId: leadId, patch: { text } },
      });
    const status = () => shared.readLiveOrchestra();
    const lead = () => status()?.owners.find(({ publicId }) => publicId === leadId);
    const submit = (correlation: string) =>
      shared.applyLiveOrchestra({
        documentId: status()!.documentId,
        generation: status()!.generation,
        owner: lead()!.owner,
        expectedVersion: lead()!.authored.version,
        correlation,
      });
    const format = (raw: Buffer) => ({
      sampleRate: raw.readUInt32LE(8),
      channels: raw.readUInt32LE(12),
      samples: Float64Array.from({ length: (raw.length - 16) / 8 }, (_, index) =>
        raw.readDoubleLE(16 + index * 8),
      ),
    });
    const observed = async () => (await shared.observe())!;
    const applied = async () =>
      (await observed()).records
        .map(({ result }) => result)
        .filter(({ code }) => code === 'applied');

    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      expect(bridge.supportsLiveOrchestra()).toBe(true);
      shared.syncProject();
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(() => expect(shared.status().readiness, diagnostics).toBe('ready'), {
          interval: 5,
        });
        await vi.waitFor(
          async () => expect((await observed()).frame).toBeGreaterThan(16n * BigInt(quantum)),
          { interval: 5 },
        );
      }
      if (clipsOnly) {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
      } else {
        expect(await shared.play(), `${shared.status().reason ?? ''}\n${diagnostics}`).toBe(true);
      }
      expect(lead(), JSON.stringify(status())).toMatchObject({
        state: 'current',
        accepted: expect.anything(),
      });
      const requested = await vi.waitFor(
        async () => {
          const result = (await applied()).find(
            ({ kind }) => kind === (clipsOnly ? 'reserve' : 'play'),
          );
          expect(result?.effective).toBeDefined();
          return result!;
        },
        { interval: 5 },
      );
      const origin = requested.effective!.frame;
      const original = lead()!.accepted;
      const invalid = 'aLead = unfinished\nblueMixerOut aLead, aLead';
      await edit(invalid);
      expect(lead()).toMatchObject({ state: 'edited', accepted: original });
      const savedDraft = session.read().data!.saveToString();
      await writeFile(join(directory, 'project.blue'), savedDraft);
      history.checkpointSave();
      expect(history.isDirty()).toBe(false);
      // This is a local DSP error, so the compiler decides. Rejecting a
      // definition must leave the accepted attacks and transport intact.
      expect(submit('invalid-body')).toMatchObject({ status: 'accepted' });
      await vi.waitFor(
        () =>
          expect(lead(), diagnostics).toMatchObject({
            state: 'failed',
            reason: { code: 'compile-failure' },
            accepted: original,
          }),
        { interval: 5, timeout: 3000 },
      );

      let acceptedScoreRevision: bigint | undefined;
      let revised = data;
      if (mixed) {
        const revisionBefore = BigInt(shared.status().fence!.appliedRevision);
        const track = {
          rootGroupId: group.getUniqueId(),
          trackId: drumTrackId,
          projectSessionId: session.read().sessionId,
          projectRevision: session.read().revision,
        };
        await commit('Move Score drums one block', {
          score: {
            type: 'moveTrackItems',
            moves: [
              {
                source: { track, objectIndex: 0 },
                destination: track,
                targetStartBeats: quantum / framesPerBeat,
              },
            ],
          },
        });
        await vi.waitFor(
          () =>
            expect(BigInt(shared.status().fence!.appliedRevision)).toBeGreaterThan(revisionBefore),
          { interval: 5 },
        );
        acceptedScoreRevision = BigInt(shared.status().fence!.appliedRevision);
        revised = data.deepCopy('history');
        const revisedGroup = revised
          .getScore()
          .find((candidate) => candidate instanceof TrackLayerGroup)!;
        revisedGroup[0]![0]!.setStartTime(TimePosition.beats(quantum / framesPerBeat));
        expect(
          await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }, true),
        ).toEqual({ ok: true });
        await vi.waitFor(
          () =>
            expect(
              shared.status().tracks.find(({ trackId }) => trackId === drumTrackId)?.source,
            ).toBe('clip'),
          { interval: 5 },
        );
        expect(lead()!.accepted).toEqual(original);
      }

      await edit(orchestraTestBodies.revision);
      expect(submit('valid-body')).toMatchObject({ status: 'accepted' });
      await vi.waitFor(
        () =>
          expect(lead(), JSON.stringify(status()) + diagnostics).toMatchObject({
            state: 'current',
          }),
        { interval: 5, timeout: 3000 },
      );
      expect(lead()!.accepted).not.toEqual(original);
      const records = await applied();
      const actions: PerformedTimelineAction[] = [];
      const relative = (frame: bigint) => Number(frame - origin);
      if (mixed) {
        const publication = records.find(
          ({ kind, revision }) => kind === 'publish' && revision === acceptedScoreRevision,
        )!;
        const launch = records.find(({ kind }) => kind === 'reserve')!;
        expect(publication.effective).toBeDefined();
        expect(launch.effective).toBeDefined();
        actions.push(
          {
            kind: 'revision',
            frame: relative(publication.effective!.frame),
            order: publication.effective!.order,
            revision: acceptedScoreRevision!,
          },
          {
            kind: 'source',
            frame: relative(launch.effective!.frame),
            order: launch.effective!.order,
            changes: [
              { trackId: drumTrackId, source: { kind: 'clip', sceneId, clipId: drumClipId } },
            ],
          },
        );
      }
      if (clipsOnly) {
        actions.push({
          kind: 'source',
          frame: 0,
          order: requested.effective!.order,
          changes: [
            { trackId: drumTrackId, source: { kind: 'clip', sceneId, clipId: drumClipId } },
            { trackId: leadTrackId, source: { kind: 'clip', sceneId, clipId: fixture.leadClipId } },
          ],
        });
        const through = (await observed()).frame + 256n * BigInt(quantum);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(through), {
          interval: 10,
        });
        expect(
          await shared.command({ ...shared.status().fence!, type: 'stop-all-clips' }, true),
        ).toEqual({ ok: true });
        const stopped = await vi.waitFor(
          async () => {
            const result = (await applied()).find(({ kind }) => kind === 'stop-all-clips');
            expect(result?.effective).toBeDefined();
            return result!;
          },
          { interval: 10 },
        );
        actions.push({
          kind: 'source',
          frame: relative(stopped.effective!.frame),
          order: stopped.effective!.order,
          changes: [drumTrackId, leadTrackId].map((trackId) => ({
            trackId,
            source: { kind: 'stopped' },
          })),
        });
        const tail = stopped.effective!.frame + 384n * BigInt(quantum);
        await vi.waitFor(async () => expect((await observed()).frame).toBeGreaterThan(tail), {
          interval: 10,
        });
      } else {
        await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
          timeout: 8000,
        });
      }
      if (clipsOnly || lifetime === 'alwaysOn') {
        expect(
          await shared.command({ ...shared.status().fence!, type: 'audio-off' }, true),
        ).toEqual({ ok: true });
      }
      await vi.waitFor(() => expect(existsSync(`${masterPath}.actions.json`)).toBe(true), {
        timeout: 3000,
      });
      const captured = JSON.parse(await readFile(`${masterPath}.actions.json`, 'utf8')) as {
        orchestra: readonly CapturedOrchestraAction[];
        overflow: boolean;
      };
      expect(captured.overflow).toBe(false);
      expect(captured.orchestra).toEqual([
        {
          kind: 'orchestra',
          frame: expect.any(String),
          order: expect.any(Number),
          publicId: +leadId,
          body: orchestraTestBodies.revision,
        },
      ]);
      const change = {
        ...captured.orchestra[0]!,
        frame: relative(BigInt(captured.orchestra[0]!.frame)),
      };
      const raw = await readFile(masterPath);
      expect(raw.subarray(0, 8).toString()).toBe('BLUEMAST');
      const audio = format(raw);
      // Clips has no authored end. Its manually closed capture supplies the
      // exclusive stream endpoint as well as the explicitly recorded releases.
      const performedEnd = clipsOnly
        ? audio.samples.length / audio.channels - Number(origin)
        : endFrame;
      const render = async (name: string, orchestra: typeof change) => {
        const evidence = [...actions, orchestra].sort(
          (a, b) => a.frame - b.frame || a.order - b.order,
        );
        const reference = buildSharedPlaybackReference(
          data,
          {
            initialBeat: 0,
            scoreParticipating: !clipsOnly,
            endFrame: performedEnd,
            actions: evidence,
            revisions: acceptedScoreRevision
              ? new Map([[acceptedScoreRevision, revised]])
              : undefined,
          },
          undefined,
          Number(origin),
        );
        const stockDirectory = join(directory, name);
        await mkdir(stockDirectory);
        await writeFile(join(stockDirectory, 'render.csd'), reference.csdText);
        await run(
          'csound',
          ['-d', '-m0', '--format=wav:double', '-o', 'render.wav', 'render.csd'],
          { cwd: stockDirectory },
        );
        return decodeWavFile(join(stockDirectory, 'render.wav'));
      };
      assertExactRenderAudio(await render('correct-orchestra', change), audio);
      const wrong = await render('wrong-owner', { ...change, publicId: +drumId });
      expect(() => assertExactRenderAudio(wrong, audio)).toThrow(/frame \d+/);
      const late = await render('wrong-time', { ...change, frame: performedEnd - quantum });
      expect(() => assertExactRenderAudio(late, audio)).toThrow(/frame \d+/);
    } finally {
      await shared.dispose();
      await bridge.stopEngine(false);
      await media.dispose();
      if (!evidenceRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  20_000,
);
