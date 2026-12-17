import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { execFile } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { BlueData } from '@blue/data';
import type { RuntimeScoreSharedCandidate } from '@blue/engine-client';
import { beforeEach, afterEach, expect, it, vi } from 'vite-plus/test';
import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from '../../../blue-data/src/test-support/shared-playback-project';
import { createAudioLayoutManifest } from '../../../blue-data/src/score/audio/audio-layout';
import { AudioClip } from '../../../blue-data/src/score/audio/audio-clip';
import { Channel } from '../../../blue-data/src/mixer/channel';
import { BlueSynthBuilder } from '../../../blue-data/src/instruments/blue-synth-builder';
import { GenericInstrument } from '../../../blue-data/src/instruments/generic-instrument';
import { Track } from '../../../blue-data/src/score/track/track';
import { TrackLayerGroup } from '../../../blue-data/src/score/track/track-layer-group';
import { GenericScore } from '../../../blue-data/src/sound-objects/generic-score';
import { BlueData as ReferenceBlueData } from '../../../blue-data/src/blue-data';
import { TimeBehavior } from '../../../blue-data/src/sound-objects/time-behavior';
import { TimeDuration } from '../../../blue-data/src/time/time-duration';
import {
  assertExactRenderAudio,
  decodeWavFile,
} from '../../../blue-data/src/test-support/csd-render-fixtures';
import {
  buildSharedPlaybackReference,
  type PerformedScoreAction,
  type PerformedTimelineAction,
} from '../../../blue-data/src/blue-data/shared-playback-reference';
import type { ProjectAudioLifetime } from '../shared/program-settings';
import { prepareProjectClips } from './clip-playback';
import { ClipStretchPreparation, type ClipStretchLease } from './clip-stretch-preparation';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import {
  clearSettingsCache,
  setSettingsFilePathForTesting,
  updateProjectAudioLifetime,
} from './program-settings-store';
import { ProjectSession } from './project-session';
import { SharedProjectPlayback } from './shared-project-playback';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import { reconcileMixerWithArrangement, type ProjectDocumentPatch } from '../shared/project-editor';
import { getMixerChannelSnapshotId } from '../shared/project-editor/identity';

vi.mock('electron', () => ({ BrowserWindow: class {} }));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const root = fileURLToPath(new URL('../../../../', import.meta.url));
const sidecar = process.env.BLUE_ENGINE_PATH;
const enabled =
  process.env.BLUE_REQUIRE_SHARED_PLAYBACK_TESTS === '1' || (sidecar && existsSync(sidecar));
const compareMaster = process.env.BLUE_COMPARE_SHARED_PCM === '1';
const compareOriginal = process.env.BLUE_COMPARE_SHARED_STEM === '1';
const compareProcessed = process.env.BLUE_COMPARE_SHARED_PROCESSED === '1';
const sampleRate = process.env.BLUE_CHECK_SHARED_PLAYBACK_44100 === '1' ? 44_100 : 48_000;
const lifetimes = ['renderOnPlay', 'alwaysOn'] as const;
type ScenarioMedia = 'synth' | 'original' | 'sync' | 'repitch';
type ScenarioOperation =
  | 'handoff'
  | 'history'
  | 'transport'
  | 'late media'
  | 'clip reader'
  | 'immediate'
  | 'timeline';
interface PlaybackScenario {
  lifetime: ProjectAudioLifetime;
  media: ScenarioMedia;
  operation: ScenarioOperation;
}
const mediaCases: ScenarioMedia[] = ['synth'];
if (compareOriginal) mediaCases.push('original');
if (compareProcessed) mediaCases.push('sync', 'repitch');
const operations: ScenarioOperation[] = [];
if (!compareMaster) {
  if (process.env.BLUE_CHECK_SHARED_PLAYBACK_HISTORY === '1') operations.push('history');
  if (process.env.BLUE_CHECK_SHARED_PLAYBACK_TRANSPORT === '1') operations.push('transport');
  if (process.env.BLUE_CHECK_SHARED_PLAYBACK_LATE_MEDIA === '1') operations.push('late media');
  if (process.env.BLUE_CHECK_SHARED_PLAYBACK_CLIP_READER === '1') operations.push('clip reader');
  if (process.env.BLUE_CHECK_SHARED_PLAYBACK_IMMEDIATE === '1') operations.push('immediate');
  if (process.env.BLUE_COMPARE_SHARED_TIMELINE === '1') operations.push('timeline');
}
const scenarios = lifetimes.flatMap<PlaybackScenario>((lifetime) =>
  operations.length
    ? operations.flatMap((operation) =>
        (operation === 'timeline' ? mediaCases : ['synth' as const]).map((media) => ({
          lifetime,
          media,
          operation,
        })),
      )
    : mediaCases.map((media) => ({ lifetime, media, operation: 'handoff' as const })),
);
const run = promisify(execFile);

beforeEach(() => vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1'));
afterEach(() => {
  vi.unstubAllEnvs();
  clearSettingsCache();
});

it.runIf(Boolean(enabled)).each(scenarios)(
  'shares one sidecar in $lifetime, $media, $operation',
  async ({ lifetime, media, operation }) => {
    const checkHistory = operation === 'history';
    const checkTransport = operation === 'transport';
    const delayLaunchMedia = operation === 'late media';
    const checkClipReader = operation === 'clip reader';
    const checkImmediate = operation === 'immediate';
    const compareTimeline = operation === 'timeline';
    expect(
      sidecar && existsSync(sidecar),
      'Set BLUE_ENGINE_PATH to the built shared sidecar',
    ).toBeTruthy();
    const evidenceRoot = process.env.BLUE_SHARED_TEST_CAPTURE_ROOT;
    if (evidenceRoot) await mkdir(evidenceRoot, { recursive: true });
    const directory = await mkdtemp(join(evidenceRoot ?? tmpdir(), 'blue-shared-playback-'));
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    const masterPath = join(directory, 'native-master.raw');
    if (compareMaster || compareTimeline)
      vi.stubEnv('BLUE_SHARED_PLAYBACK_CAPTURE_PATH', masterPath);
    const service = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => sidecar!,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const priorInput =
      lifetime === 'alwaysOn' && (compareMaster || compareTimeline)
        ? [[1.125, 0, 0.03125, 241, 0.055]]
        : [];
    class FixtureBridge extends EngineBridge {
      lastPublished?: RuntimeScoreSharedCandidate;
      reviseBeforeStop = false;
      stopFences: { revision: bigint; runToken: bigint }[] = [];
      startupStripSlots = new Map<string, number>();

      override async startSharedPlayback(
        options: Parameters<EngineBridge['startSharedPlayback']>[0],
      ) {
        if (checkHistory)
          this.startupStripSlots = new Map(
            options.liveMixer?.routing?.strips.map(({ id, slot }) => [id, slot]),
          );
        if (priorInput.length) {
          // These raw warm-up events bypass the live Orchestra address map.
          expect(options.csd).toMatch(/^[ \t]*instr[ \t]+1\b/m);
          const rows = priorInput.map((fields) => `i${fields.join('\t')}`).join('\n');
          options = { ...options, csd: options.csd.replace('<CsScore>', `<CsScore>\n${rows}\n`) };
        }
        const handle = await super.startSharedPlayback(options);
        return {
          ...handle,
          control: async (command: Parameters<typeof handle.control>[0]) => {
            if (command.kind !== 'stop' || !checkHistory) return handle.control(command);
            this.stopFences.push({
              revision: command.requiredAppliedRevision,
              runToken: command.runToken,
            });
            if (!this.reviseBeforeStop) return handle.control(command);
            this.reviseBeforeStop = false;
            // A publication can apply after the coordinator has checked the
            // command's revision, before the native host consumes the Stop.
            const current = await handle.read();
            const candidate = this.lastPublished!;
            expect(candidate.revision).toBe(current.appliedRevision);
            const revision = current.appliedRevision + 1n;
            expect(
              await handle.publish({
                ...candidate,
                revision,
                expectedAppliedRevision: current.appliedRevision,
              }),
            ).toMatchObject({ code: 'ready' });
            await vi.waitFor(async () =>
              expect((await handle.read()).appliedRevision).toBe(revision),
            );
            const admission = await handle.control(command);
            await vi.waitFor(async () =>
              expect((await handle.read()).results).toContainEqual(
                expect.objectContaining({
                  identity: command.commandId,
                  code: 'stale',
                  reason: 'stale-revision',
                }),
              ),
            );
            return admission;
          },
          publish: async (candidate: RuntimeScoreSharedCandidate) => {
            const result = await handle.publish(candidate);
            if (result.code === 'ready' || result.code === 'applied')
              this.lastPublished = candidate;
            return result;
          },
        };
      }
    }
    const bridge = new FixtureBridge(
      {} as never,
      sidecar,
      undefined,
      undefined,
      'realtime',
      service,
    );
    const session = new ProjectSession();
    const stemPath =
      media !== 'synth' || delayLaunchMedia || checkClipReader || checkImmediate
        ? 'Original Stem.wav'
        : undefined;
    const stemRate = 44_100;
    const stem = stemPath ? createSharedPlaybackStemWav(stemRate) : undefined;
    if (stemPath && stem) await writeFile(join(directory, stemPath), stem);
    const fixture = createSharedPlaybackProject({ sampleRate, stemPath });
    if (priorInput.length) {
      // The raw i1.125 warm-up has no scheduler record. A pass-through Always On
      // section keeps this BSB at its public address in the shared orchestra.
      const source = fixture.data
        .getArrangement()
        .getArrangement()
        .find((a) => a.arrangementId === '1')!;
      if (!(source.instr instanceof GenericInstrument)) throw new Error('Missing warm-up voice.');
      const fixed = new BlueSynthBuilder();
      fixed.setName(source.instr.getName());
      fixed.setInstrumentText(source.instr.getText());
      fixed.setAlwaysOnInstrumentText('aLeft, aRight blueMixerIn\nblueMixerOut aLeft, aRight');
      source.instr = fixed;
    }
    if (checkImmediate) {
      fixture.data.getClips().launchQuantization = 'None';
      fixture.data.getClips().setCell(fixture.sceneId, {
        kind: 'stop',
        groupId: fixture.groupId,
        trackId: fixture.drumsTrackId,
      });
    }
    const readerScene = checkClipReader ? fixture.data.getClips().addScene() : undefined;
    if (readerScene) {
      const item = new AudioClip();
      item.setAudioFile(stemPath!);
      item.setAudioDuration(16);
      item.setNumChannels(2);
      item.editTiming(fixture.data.getScore().getTimeContext(), {
        kind: 'fitBpm',
        startSeconds: 0.25,
        endSeconds: 2.375,
        mode: 'repitch',
        bpm: 120,
      });
      fixture.data.getClips().launchMode = 'legatoFromProject';
      fixture.data.getClips().setCell(readerScene.id, {
        kind: 'clip',
        id: 'reader-fill',
        groupId: fixture.groupId,
        trackId: fixture.bassTrackId,
        mode: 'oneShot',
        item,
      });
    }
    const oneShotScene = checkTransport ? fixture.data.getClips().addScene() : undefined;
    const pendingDrums = checkTransport ? fixture.data.getClips().addScene() : undefined;
    if (oneShotScene) {
      const item = new GenericScore();
      item.setName('Short fill');
      item.setScoreText('i 1.125 0 0.125 164 0.1');
      item.setTimeBehavior(TimeBehavior.NONE);
      item.setSubjectiveDuration(TimeDuration.beats(0.5));
      fixture.data.getClips().setCell(oneShotScene.id, {
        kind: 'clip',
        id: 'short-fill',
        groupId: fixture.groupId,
        trackId: fixture.bassTrackId,
        mode: 'oneShot',
        item,
      });
    }
    if (pendingDrums) {
      const item = new GenericScore();
      item.setName('Drums override');
      item.setScoreText('i 1.125 0 0.125 196 0.1');
      item.setTimeBehavior(TimeBehavior.NONE);
      item.setSubjectiveDuration(TimeDuration.beats(2));
      fixture.data.getClips().setCell(pendingDrums.id, {
        kind: 'clip',
        id: 'drums-override',
        groupId: fixture.groupId,
        trackId: fixture.drumsTrackId,
        mode: 'oneShot',
        item,
      });
    }
    const parallelStemId = media === 'original' ? 'parallel-stem-reader' : undefined;
    if (parallelStemId) {
      const group = fixture.data
        .getScore()
        .find((candidate) => candidate instanceof TrackLayerGroup)!;
      const stemTrack = group.find((track) => track.getUniqueId() === fixture.stemTrackId)!;
      const item = AudioClip.copyFrom(stemTrack[0] as AudioClip);
      item.setName('Other stem reader');
      item.setFileStartTime(0.25);
      const track = new Track();
      track.setUniqueId(parallelStemId);
      track.setName(item.getName());
      track.push(item);
      group.push(track);
      const channel = new Channel();
      channel.setName(item.getName());
      channel.setAssociation(parallelStemId);
      fixture.data.getMixer().getChannels().push(channel);
    }
    if (media === 'sync' || media === 'repitch') {
      const score = fixture.data.getScore();
      const group = score.find((candidate) => candidate instanceof TrackLayerGroup)!;
      const track = group.find((candidate) => candidate.getUniqueId() === fixture.stemTrackId)!;
      const clip = track.find((item) => item instanceof AudioClip)!;
      clip.editTiming(score.getTimeContext(), {
        kind: 'fitBpm',
        startSeconds: 0.375,
        endSeconds: 15.625,
        mode: media,
        bpm: 135,
      });
      clip.setReverse(true);
      if (media === 'sync') {
        clip.setTransposeSemitones(2);
        clip.setDetuneCents(-13);
        clip.setGainDb(-3);
        clip.setInvertPolarity(true);
        clip.setChannelMode('swap');
      }
    }
    if (fixture.stemTrackId && !checkImmediate && !compareTimeline) {
      fixture.data.getClips().setCell(fixture.sceneId, {
        kind: 'stop',
        groupId: fixture.groupId,
        trackId: fixture.stemTrackId,
      });
    }
    const late = new Map<string, string>();
    if (delayLaunchMedia || checkImmediate) {
      for (const [name, file] of [
        ['Delayed stem', stemPath!],
        ['Missing stem', 'missing.wav'],
      ]) {
        const item = new AudioClip();
        item.setName(name);
        item.setAudioFile(file);
        item.setAudioDuration(16);
        item.setNumChannels(2);
        item.editTiming(fixture.data.getScore().getTimeContext(), {
          kind: 'fitBpm',
          startSeconds: 0.25,
          endSeconds: 2.25,
          mode: 'repitch',
          bpm: 120,
        });
        const scene = fixture.data.getClips().addScene();
        late.set(name, scene.id);
        fixture.data.getClips().setCell(scene.id, {
          kind: 'clip',
          id: scene.id,
          trackId: fixture.bassTrackId,
          groupId: fixture.groupId,
          item,
          mode: 'oneShot',
        });
      }
    }
    const project = BlueData.loadFromString(fixture.data.saveToString());
    if (checkHistory) {
      project.getScore().trackLayerMuteSoloMode = 'event';
      reconcileMixerWithArrangement(project);
    }
    project.setRenderStartTime(14);
    fixture.data.setRenderStartTime(14);
    if (compareMaster || checkTransport || compareTimeline) {
      project.setRenderEndTime(32);
      fixture.data.setRenderEndTime(32);
    }
    if (checkTransport || compareTimeline) project.setLoopRendering(true);
    const filename = join(directory, 'test.blue');
    session.replace(project, filename);
    expect(updateProjectAudioLifetime(lifetime).ok).toBe(true);
    const waitingForBoundary = createDeferred<void>();
    const startedMedia = createDeferred<void>();
    class FixtureMedia extends ClipStretchPreparation {
      override async prepare(...args: Parameters<ClipStretchPreparation['prepare']>) {
        const lease = await super.prepare(...args);
        if (args[0].clipName === 'Delayed stem') {
          startedMedia.resolve();
          await waitingForBoundary.promise;
        }
        return lease;
      }
    }
    const mediaPreparation = new FixtureMedia({
      executeCsound: (request, hooks) => service.executeCsound(request, hooks),
    });
    const shared = new SharedProjectPlayback({
      enabled: () => true,
      readProject: () => session.read(),
      bridge: () => bridge,
      projectDirectory: () => directory,
      engineOptions: () => ['-+rtaudio=null', '-odac', '-m0', '-d'],
      prepareMedia: mediaPreparation,
      notify: () => {},
    });
    const history =
      (checkHistory || compareTimeline) && !compareMaster
        ? new ProjectHistory({
            session,
            publishUpdated: () => shared.onProjectEdit(),
            reconciliation: checkHistory
              ? new ProjectRuntimeReconciliation({
                  onLiveMixerCommit: (commit) =>
                    reconcileLiveMixerCommit(bridge, () => session.read(), commit),
                })
              : undefined,
          })
        : undefined;
    const historyContext = new MockHistoryContext('shared-playback');
    const documentId = session.read().documentId!;
    const trackRef = () => ({
      rootGroupId: fixture.groupId,
      trackId: fixture.bassTrackId,
      projectSessionId: session.read().sessionId,
      projectRevision: session.read().revision,
    });
    const historyXml = () => session.read().data!.saveToString();
    const apply = (label: string, patch: ProjectDocumentPatch) =>
      history!.commit(
        historyContext.nextCommitRequest(documentId, session.read().revision, label, [patch]),
      );
    const undo = () =>
      history!.undo(historyContext.nextUndoRequest(documentId, session.read().revision));
    const redo = () =>
      history!.redo(historyContext.nextRedoRequest(documentId, session.read().revision));
    const waitForRevision = async (before: string) =>
      vi.waitFor(() => {
        expect(
          BigInt(shared.status().fence!.appliedRevision),
          shared.status().reason,
        ).toBeGreaterThan(BigInt(before));
      });
    history?.checkpointSave();
    const readerLeases: ClipStretchLease[] = [];
    try {
      if (readerScene) {
        // The one-shot reader must enter at beat 16. Prepare its real excerpt
        // before the one-second lead-in so worker startup cannot race that beat.
        // The separate late-media case exercises a missed reservation.
        const prepared = await prepareProjectClips(
          project,
          [{ sceneId: readerScene.id, clipId: 'reader-fill' }],
          directory,
          {
            preparation: mediaPreparation,
            outputPrecision: 'float64',
            sharedOrchestra: true,
            scope: {
              signal: new AbortController().signal,
              retain: (lease) => readerLeases.push(lease),
            },
          },
        );
        if (!prepared.eligible) throw new Error(prepared.reason);
        expect(readerLeases).toHaveLength(1);
      }
      shared.syncProject();
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(
          () => expect(shared.status().readiness, shared.status().reason).toBe('ready'),
          { timeout: 4000 },
        );
        await vi.waitFor(async () =>
          expect((await shared.observe())?.frame).toBeGreaterThan(12_000n),
        );
      }
      if (checkImmediate) {
        expect(
          await shared.command(
            {
              ...shared.status().fence!,
              type: 'launch',
              sceneId: late.get('Missing stem')!,
            },
            true,
          ),
        ).toMatchObject({ ok: false, reason: /missing|resolve|relink/i });
        expect(shared.status().transport).toBe('stopped');
        expect(shared.status().readiness).toBe(lifetime === 'alwaysOn' ? 'ready' : 'off');
      }
      if (checkTransport) {
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: fixture.sceneId,
              clipId: fixture.bassFillClipId,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(shared.status().transport).toBe('playing'));
        const launched = await shared.observe();
        expect(launched?.scoreParticipating).toBe(false);
        expect(launched?.beat).toBeLessThan(4);
        expect(await shared.joinRunningScore()).toBe(true);
        await vi.waitFor(() => expect(shared.status().scoreParticipating).toBe(true));
        expect((await shared.observe())?.runToken).toBe(launched?.runToken);
        expect(await shared.stop()).toBe(true);
      }
      expect(await shared.play(), shared.status().reason).toBe(true);
      await vi.waitFor(() => expect(shared.status().scoreParticipating).toBe(true));
      const initial = shared.status().fence!;
      if (compareTimeline) {
        expect(
          await shared.command({ ...initial, type: 'launch', sceneId: fixture.sceneId }),
        ).toEqual({ ok: true });
        const bass = () =>
          shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId);
        await vi.waitFor(() => expect(bass()?.source).toBe('clip'), { timeout: 4000 });
        const seekBeat = 31.9375;
        const beforeSeek = (await shared.observe())!;
        expect(
          await shared.command({ ...shared.status().fence!, type: 'seek', positionBeat: seekBeat }),
        ).toEqual({ ok: true });
        await vi.waitFor(async () =>
          expect((await shared.observe())!.pass).toBeGreaterThanOrEqual(beforeSeek.pass + 2n),
        );
        expect(bass()?.source).toBe('clip');
        const oldRevision = shared.status().fence!.appliedRevision;
        const track = trackRef();
        expect(
          (
            await apply('Move written Bass and finish the last loop', {
              transport: { loopRendering: false },
              score: {
                type: 'moveTrackItems',
                moves: [
                  {
                    source: { track, objectIndex: 0 },
                    destination: track,
                    targetStartBeats: 0.125,
                  },
                ],
              },
            })
          ).status,
        ).toBe('committed');
        const revised = ReferenceBlueData.loadFromString(historyXml());
        await waitForRevision(oldRevision);
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'return-track',
            trackId: fixture.bassTrackId,
          }),
        ).toEqual({ ok: true });
        await vi.waitFor(() => expect(bass()?.source).toBe('score'), { timeout: 6500 });
        const observation = (await shared.observe())!;
        const applied = observation.records
          .map(({ result }) => result)
          .filter(({ code }) => code === 'applied');
        const play = applied.find(({ kind }) => kind === 'play')!;
        const seek = applied.find(({ kind }) => kind === 'seek')!;
        const publication = applied.find(
          ({ kind, revision }) => kind === 'publish' && revision === observation.appliedRevision,
        )!;
        const relative = (frame: bigint) => Number(frame - play.effective!.frame);
        const musicalFrames = (beats: number) => Math.round((beats * sampleRate) / 128) * 64;
        const wrap = relative(seek.effective!.frame) + musicalFrames(32 - seekBeat);
        const nominalWrap = relative(seek.effective!.frame) + ((32 - seekBeat) * sampleRate) / 2;
        const actions: PerformedTimelineAction[] = [
          {
            kind: 'seek',
            frame: relative(seek.effective!.frame),
            order: seek.effective!.order,
            beat: seekBeat,
          },
          { kind: 'wrap', frame: wrap, nominalFrame: nominalWrap, order: 0, beat: 14 },
          {
            kind: 'revision',
            frame: relative(publication.effective!.frame),
            order: publication.effective!.order,
            revision: publication.revision,
          },
        ];
        for (const transition of applied.filter(({ kind }) => kind === 'reserve')) {
          const member = transition.members[0]!;
          actions.push({
            kind: 'source',
            frame: relative(transition.effective!.frame),
            order: transition.effective!.order,
            beat: transition.crossing!.beat,
            changes: [
              {
                trackId: fixture.bassTrackId,
                source:
                  member.source.kind === 'clip'
                    ? {
                        kind: 'clip',
                        sceneId: fixture.sceneId,
                        clipId: fixture.bassFillClipId,
                        entryBeat: member.entryBeat,
                      }
                    : { kind: 'score', entryBeat: member.entryBeat },
              },
            ],
          });
        }
        actions.sort((left, right) => left.frame - right.frame || left.order - right.order);
        const layout = stemPath
          ? createAudioLayoutManifest({
              [stemPath]: {
                filePath: stemPath,
                channels: 2,
                status: 'verified',
                sampleRate: stemRate,
                frameCount: stemRate * 16,
              },
            })
          : undefined;
        const reference = buildSharedPlaybackReference(
          fixture.data,
          {
            initialBeat: 14,
            scoreParticipating: true,
            endFrame: Math.round((nominalWrap + ((32 - 14) * sampleRate) / 2) / 64) * 64,
            actions,
            revisions: new Map([[publication.revision, revised]]),
          },
          layout,
          Number(play.effective!.frame),
          priorInput,
        );
        await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
          timeout: 12_000,
        });
        if (lifetime === 'alwaysOn')
          expect((await shared.command({ ...shared.status().fence!, type: 'audio-off' })).ok).toBe(
            true,
          );
        await vi.waitFor(() => expect(existsSync(masterPath)).toBe(true), { timeout: 2000 });
        await mediaPreparation.dispose();
        const originalOnly = join(directory, 'stock-timeline');
        await mkdir(originalOnly);
        if (stemPath && stem) await writeFile(join(originalOnly, stemPath), stem);
        await writeFile(join(originalOnly, 'performed.csd'), reference.csdText);
        await run(
          'csound',
          ['-d', '-m0', '--format=wav:double', '-o', 'performed.wav', 'performed.csd'],
          { cwd: originalOnly },
        );
        const master = await readFile(masterPath);
        expect(master.subarray(0, 8).toString()).toBe('BLUEMAST');
        assertExactRenderAudio(decodeWavFile(join(originalOnly, 'performed.wav')), {
          sampleRate: master.readUInt32LE(8),
          channels: master.readUInt32LE(12),
          samples: Float64Array.from({ length: (master.length - 16) / 8 }, (_, index) =>
            master.readDoubleLE(16 + index * 8),
          ),
        });
        return;
      }
      if (checkImmediate) {
        const before = (await shared.observe())!.frame;
        expect(
          await shared.command({ ...initial, type: 'launch', sceneId: fixture.sceneId }, true),
        ).toEqual({ ok: true });
        await vi.waitFor(() =>
          expect(
            shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.source,
          ).toBe('clip'),
        );
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.drumsTrackId)?.source,
        ).toBe('stopped');
        const launch = (await shared.observe())!.records.find(
          ({ result }) => result.kind === 'reserve' && result.code === 'applied',
        )!.result;
        expect(launch.effective!.frame).toBeGreaterThanOrEqual(before);
        expect(launch.crossing!.beat).toBeLessThan(fixture.launchBeat);
        expect(launch.members).toHaveLength(2);
        const stale = shared.status().fence!;
        const bass = shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)!;
        expect(
          await shared.command(
            { ...stale, type: 'return-now', trackId: fixture.bassTrackId },
            true,
          ),
        ).toEqual({ ok: true });
        await vi.waitFor(() =>
          expect(
            shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.source,
          ).toBe('score'),
        );
        for (const action of [
          { type: 'launch' as const, sceneId: fixture.sceneId, clipId: fixture.bassFillClipId },
          {
            type: 'stop-clip' as const,
            trackId: fixture.bassTrackId,
            clipId: bass.clipId!,
            instanceId: bass.instanceId!,
          },
          { type: 'return-track' as const, trackId: fixture.bassTrackId },
          { type: 'cancel-track' as const, trackId: fixture.bassTrackId, commandId: '1' },
        ]) {
          expect(await shared.command({ ...stale, ...action }, true)).toMatchObject({
            ok: false,
            reason: /newer playback request/i,
          });
        }
        expect(
          await shared.command(
            { ...stale, type: 'return-now', trackId: fixture.drumsTrackId },
            true,
          ),
        ).toEqual({ ok: true });
        await vi.waitFor(() =>
          expect(shared.status().tracks.every(({ source }) => source === 'score')).toBe(true),
        );
        const preparing = shared.command(
          {
            ...shared.status().fence!,
            type: 'launch',
            sceneId: late.get('Delayed stem')!,
          },
          true,
        );
        await startedMedia.promise;
        expect(
          await shared.command(
            {
              ...shared.status().fence!,
              type: 'launch',
              sceneId: fixture.sceneId,
              clipId: fixture.bassFillClipId,
            },
            true,
          ),
        ).toEqual({ ok: true });
        waitingForBoundary.resolve();
        expect(await preparing).toMatchObject({ ok: false, reason: /newer playback request/i });
        await vi.waitFor(() => {
          const current = shared
            .status()
            .tracks.find(({ trackId }) => trackId === fixture.bassTrackId);
          expect(current?.clipId).toBe(fixture.bassFillClipId);
          expect(current?.issue).toBeUndefined();
        });
        expect(
          await shared.command(
            {
              ...shared.status().fence!,
              type: 'launch',
              sceneId: late.get('Missing stem')!,
            },
            true,
          ),
        ).toMatchObject({ ok: false, reason: /missing|resolve|relink/i });
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.clipId,
        ).toBe(fixture.bassFillClipId);
        if (process.env.BLUE_CHECK_SHARED_PLAYBACK_RETIREMENT === '1') {
          const limit = (await shared.observe())!.limits.clips;
          for (let repetition = 0; repetition <= limit; repetition++) {
            const result = await shared.command(
              {
                ...shared.status().fence!,
                type: 'launch',
                sceneId: fixture.sceneId,
                clipId: fixture.bassFillClipId,
              },
              true,
            );
            expect(result, `Launch ${repetition + 1} / ${limit + 1}`).toEqual({ ok: true });
          }
          expect(await shared.stop()).toBe(true);
          await vi.waitFor(() => {
            const graph = Reflect.get(shared, 'graph') as { clips: Map<bigint, unknown> } | null;
            expect(graph?.clips.size ?? 0).toBe(0);
          });
          expect(shared.status().readiness).toBe(lifetime === 'alwaysOn' ? 'ready' : 'off');
        }
        return;
      }
      if (readerScene) {
        expect(
          await shared.command({ ...initial, type: 'launch', sceneId: readerScene.id }),
        ).toEqual({ ok: true });
        // Playback now owns the excerpt through the end of the one-shot.
        readerLeases.pop()!.release();
        await vi.waitFor(
          () =>
            expect(
              shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.clipId,
            ).toBe('reader-fill'),
          { timeout: 4000 },
        );
        const clips = bridge.lastPublished!.clips!;
        const clip = clips.find(({ audioReader }) => audioReader)!;
        expect(bridge.lastPublished!.readerEntries).toContainEqual({
          clipInstanceId: clip.instanceId,
          mediaId: clip.instanceId,
          mediaRevision: 1n,
          eventKey: clip.events[0]!.key,
          renderedStart: 0n,
          renderedEnd: BigInt(Math.round(sampleRate * 2.125)),
          entryFrame: 0n,
        });
        const clipReceipt = (await shared.observe())!.records.find(
          ({ result }) => result.kind === 'reserve' && result.code === 'applied',
        )?.result;
        expect(clipReceipt?.crossing?.beat).toBe(16);
        expect(clipReceipt?.members[0]?.entryBeat).toBe(3.25);
        await vi.waitFor(() =>
          expect(
            shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.source,
          ).toBe('stopped'),
        );
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.stemTrackId)?.source,
        ).toBe('score');
        return;
      }
      const originalHost = bridge.getActiveSession();
      const launch = await shared.command({
        ...initial,
        type: 'launch',
        sceneId: fixture.sceneId,
        clipId: fixture.stemTrackId ? undefined : fixture.bassFillClipId,
      });
      expect(launch, launch.ok ? undefined : launch.reason).toEqual({ ok: true });
      await vi.waitFor(
        () =>
          expect(
            shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.source,
            shared.status().reason,
          ).toBe('clip'),
        { timeout: 3000 },
      );
      expect(
        shared.status().tracks.find(({ trackId }) => trackId === fixture.drumsTrackId)?.source,
      ).toBe('score');
      if (fixture.stemTrackId)
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.stemTrackId)?.source,
        ).toBe('stopped');
      if (parallelStemId)
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === parallelStemId)?.source,
        ).toBe('score');
      await vi.waitFor(() => expect(shared.status().positionBeat).toBeGreaterThan(20), {
        timeout: 4000,
      });
      const returnFence = shared.status().fence!;
      const rejected = await shared.command({
        ...returnFence,
        type: 'return-track',
        trackId: fixture.bassTrackId,
        appliedRevision: (BigInt(returnFence.appliedRevision) + 1n).toString(),
      });
      expect(rejected.ok).toBe(false);
      expect(
        await shared.command({
          ...returnFence,
          type: 'return-track',
          trackId: fixture.bassTrackId,
        }),
      ).toEqual({ ok: true });
      const bass = () =>
        shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId);
      await vi.waitFor(() => expect(bass()?.pending?.source).toBe('score'));
      expect(
        await shared.command({
          ...shared.status().fence!,
          type: 'cancel-track',
          trackId: fixture.bassTrackId,
          commandId: bass()!.pending!.commandId,
        }),
      ).toEqual({ ok: true });
      expect(bass()?.pending).toBeUndefined();
      expect(bass()?.source).toBe('clip');
      if (history) {
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'return-track',
              trackId: fixture.bassTrackId,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(bass()?.pending?.source).toBe('score'));
        const revisionBeforeRejectedEdit = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Add an unsupported Global Score line', {
              globalSco: 'i 32 0 1 381 0.1',
            })
          ).status,
        ).toBe('committed');
        await vi.waitFor(() => expect(bass()?.pending).toBeUndefined());
        expect(bass()?.source).toBe('clip');
        expect(shared.status().fence!.appliedRevision).toBe(revisionBeforeRejectedEdit);
        const preservedClip = bass()!.instanceId;
        const preservedHost = bridge.getActiveSession();
        for (const action of [
          { type: 'return-now', trackId: fixture.bassTrackId } as const,
          { type: 'return-all' } as const,
        ]) {
          expect(
            await shared.command({ ...shared.status().fence!, ...action }, true),
          ).toMatchObject({
            ok: false,
            reason: expect.stringMatching(/score.*revision|global score|global tempo/i),
          });
          expect(bass()).toMatchObject({ source: 'clip', instanceId: preservedClip });
          expect(shared.status().fence!.appliedRevision).toBe(revisionBeforeRejectedEdit);
          expect(bridge.getActiveSession()).toBe(preservedHost);
        }
        expect((await undo()).status).toBe('committed');
        await waitForRevision(revisionBeforeRejectedEdit);
      }
      const returned = await shared.command({
        ...shared.status().fence!,
        ...(fixture.stemTrackId
          ? { type: 'return-all' as const }
          : { type: 'return-track' as const, trackId: fixture.bassTrackId }),
      });
      expect(returned, returned.ok ? undefined : returned.reason).toEqual({ ok: true });
      let expectedReturnFrame: string | undefined;
      if (history) {
        await vi.waitFor(() => expect(bass()?.pending?.frame).toBeDefined());
        expectedReturnFrame = bass()!.pending!.frame;
        const cleanXml = historyXml();
        let previous = shared.status().fence!.appliedRevision;
        const track = trackRef();
        expect(
          (
            await apply('Move masked Bass phrase', {
              score: {
                type: 'moveTrackItems',
                moves: [
                  {
                    source: { track, objectIndex: 0 },
                    destination: track,
                    targetStartBeats: 0.125,
                  },
                ],
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(previous);
        expect(historyXml()).not.toBe(cleanXml);
        expect(history.isDirty()).toBe(true);
        expect(bass()?.source).toBe('clip');
        previous = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(previous);
        expect(historyXml()).toBe(cleanXml);
        expect(history.isDirty()).toBe(false);
      }
      await vi.waitFor(
        () =>
          expect(
            shared.status().tracks.find(({ trackId }) => trackId === fixture.bassTrackId)?.source,
          ).toBe('score'),
        { timeout: 3000 },
      );
      expect(shared.status().positionBeat).toBeGreaterThanOrEqual(24);
      if (expectedReturnFrame) {
        const observed = (await shared.observe())!;
        const effectiveReturn = observed.records.find(
          ({ result }) =>
            result.kind === 'reserve' &&
            result.code === 'applied' &&
            result.members.some(({ source }) => source.kind === 'score'),
        );
        expect(effectiveReturn?.result.effective?.frame).toBe(BigInt(expectedReturnFrame));
        expect(effectiveReturn?.result.revision).toBe(observed.appliedRevision);
      }
      if (fixture.stemTrackId)
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.stemTrackId)?.source,
        ).toBe('score');
      expect(bridge.getActiveSession()).toBe(originalHost);
      expect(shared.status().fence?.runToken).toBe(initial.runToken);
      expect(await shared.yieldForExclusive('audition')).toBe(false);
      expect(bridge.getActiveSession()).toBe(originalHost);
      if (compareMaster) {
        const observed = await shared.observe();
        expect(observed?.overflow).toBe(false);
        const applied = observed!.records
          .map(({ result }) => result)
          .filter(({ code }) => code === 'applied');
        const origin = applied.find(({ kind }) => kind === 'play')?.effective?.frame;
        expect(origin).toBeDefined();
        if (lifetime === 'alwaysOn') expect(origin).toBeGreaterThan(12_000n);
        const authoredTracks = [
          fixture.bassTrackId,
          fixture.drumsTrackId,
          fixture.stemTrackId,
          parallelStemId,
        ].filter((trackId): trackId is string => Boolean(trackId));
        const authoredByKey = new Map(
          observed!.tracks.map(({ trackKey }, index) => [trackKey, authoredTracks[index]!]),
        );
        const actions: PerformedScoreAction[] = applied
          .filter(({ kind }) => kind === 'reserve')
          .map((action) => ({
            frame: Number(action.effective!.frame - origin!),
            beat: action.crossing?.beat,
            changes: action.members.map(({ source, trackKey }) => ({
              trackId: authoredByKey.get(trackKey)!,
              source:
                source.kind === 'clip'
                  ? { kind: 'clip', sceneId: fixture.sceneId, clipId: fixture.bassFillClipId }
                  : { kind: source.kind },
            })),
          }));
        // Playback starts at beat 14 with 120 BPM and 64-frame control blocks.
        // Anchor the stock comparison to the authored quantization crossings.
        const musicalFrame = (beat: number) => Math.round(((beat - 14) * sampleRate) / 128) * 64;
        expect(actions).toMatchObject([
          { beat: fixture.launchBeat, frame: musicalFrame(fixture.launchBeat) },
          { beat: fixture.returnBeat, frame: musicalFrame(fixture.returnBeat) },
        ]);
        const launch = observed!.records.find(
          ({ result }) => result.kind === 'reserve' && result.code === 'applied',
        );
        const bassKey = observed!.tracks[0]!.trackKey;
        expect(launch?.releases).toContainEqual(expect.objectContaining({ trackKey: bassKey }));
        const originalOnly = join(directory, 'stock');
        await mkdir(originalOnly);
        if (stemPath && stem) await writeFile(join(originalOnly, stemPath), stem);
        const layout = stemPath
          ? createAudioLayoutManifest({
              [stemPath]: {
                filePath: stemPath,
                channels: 2,
                status: 'verified',
                sampleRate: stemRate,
                frameCount: stemRate * 16,
              },
            })
          : undefined;
        const reference = buildSharedPlaybackReference(
          fixture.data,
          actions,
          layout,
          Number(origin),
          priorInput,
        );
        async function renderReference(name: string, csd: string) {
          const csdPath = join(originalOnly, `${name}.csd`);
          const wavPath = join(originalOnly, `${name}.wav`);
          await writeFile(csdPath, csd);
          await run('csound', ['-d', '-m0', '--format=wav:double', '-o', wavPath, csdPath], {
            cwd: originalOnly,
          });
          return decodeWavFile(wavPath);
        }
        await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'), {
          timeout: 10_000,
        });
        if (lifetime === 'alwaysOn') {
          expect((await shared.command({ ...shared.status().fence!, type: 'audio-off' })).ok).toBe(
            true,
          );
        }
        await vi.waitFor(() => expect(existsSync(masterPath)).toBe(true), { timeout: 2000 });
        const actionsPath = `${masterPath}.actions.json`;
        await vi.waitFor(() => expect(existsSync(actionsPath)).toBe(true), { timeout: 2000 });
        expect(JSON.parse(await readFile(actionsPath, 'utf8'))).toMatchObject({
          version: 1,
          complete: true,
          overflow: false,
          trackKeys: { [fixture.bassTrackId]: expect.any(Number) },
        });
        await mediaPreparation.dispose();
        const expected = await renderReference('performed', reference.csdText);
        const master = await readFile(masterPath);
        expect(master.subarray(0, 8).toString()).toBe('BLUEMAST');
        expect((master.length - 16) % 16).toBe(0);
        const actual = {
          sampleRate: master.readUInt32LE(8),
          channels: master.readUInt32LE(12),
          samples: Float64Array.from({ length: (master.length - 16) / 8 }, (_, index) =>
            master.readDoubleLE(16 + index * 8),
          ),
        };
        if (lifetime === 'alwaysOn') {
          const beforeScore = Number(origin) * 2;
          // The authored note has ended. Only the prior reverb reaches this block.
          expect(
            actual.samples
              .slice(beforeScore - 128, beforeScore)
              .some((value) => Math.abs(value) > 1e-12),
          ).toBe(true);
        }
        assertExactRenderAudio(expected, actual);
        const duplicated = reference.csdText.replace(/^i[\t ]*1\.125[\t ].+$/m, '$&\n$&');
        expect(duplicated).not.toBe(reference.csdText);
        const doubleOnset = await renderReference('duplicate-onset', duplicated);
        expect(() => assertExactRenderAudio(expected, doubleOnset)).toThrow(/samples differ/i);
        const withoutRelease = reference.csdText.replace(/^iBlueReferenceRelease = \d+\n/m, '');
        expect(withoutRelease).not.toBe(reference.csdText);
        const lostRelease = await renderReference('lost-release', withoutRelease);
        expect(() => assertExactRenderAudio(expected, lostRelease)).toThrow(/samples differ/i);
        return;
      }
      if (history) {
        const cleanXml = historyXml();
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: fixture.sceneId,
              clipId: fixture.bassFillClipId,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(bass()?.source).toBe('clip'), { timeout: 4000 });
        let before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Move a linked fill note', {
              score: {
                type: 'updateTypeSpecificEditor',
                target: {
                  selectionId: fixture.bassFillClipId,
                  selectedObjectType: 'Instance',
                  editorObjectType: 'PianoRoll',
                  ownerKind: 'library',
                  displayContext: 'instance',
                  clips: {
                    sceneId: fixture.sceneId,
                    groupId: fixture.groupId,
                    trackId: fixture.bassTrackId,
                    clipId: fixture.bassFillClipId,
                  },
                  library: {
                    libraryId: fixture.bassFillDefinitionId,
                    libraryIndex: 0,
                    objectType: 'PianoRoll',
                  },
                  supportsTimeBehavior: true,
                  supportsRepeatPoint: true,
                  supportsNoteProcessorChain: true,
                },
                patch: {
                  pianoRollNoteBatch: {
                    operations: [{ kind: 'move', noteIndex: 0, deltaStart: 0.125 }],
                  },
                },
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        expect(
          bridge.lastPublished?.clips?.[0]?.events.some(({ pfields }) => pfields[1] === 0.125),
        ).toBe(true);
        expect(bass()?.source).toBe('clip');
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);
        expect(historyXml()).toBe(cleanXml);
        expect(
          bridge.lastPublished?.clips?.[0]?.events.some(({ pfields }) => pfields[1] === 0.125),
        ).toBe(false);

        before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Mute Bass note events', {
              score: {
                type: 'updateLayerState',
                groupId: fixture.groupId,
                layerIndex: 0,
                patch: { muted: true },
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        const bassKey = (await shared.observe())!.tracks[0]!.trackKey;
        expect(bridge.lastPublished?.scoreTrackKeys).not.toContain(bassKey);
        expect(bass()?.source).toBe('clip');
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);

        const mixer = session.read().data!.getMixer();
        const master = mixer.getMaster();
        const pairedSynth = mixer
          .getAllSourceChannels()
          .find((item) => item.getAssociation() === '1')!;
        const independentSynth = mixer
          .getAllSourceChannels()
          .find((item) => item.getAssociation() === '32')!;
        const pairedSynthId = getMixerChannelSnapshotId(pairedSynth);
        const gateSlots = [master, pairedSynth, independentSynth].map((channel) => {
          const slot = bridge.startupStripSlots.get(channel.getRuntimeIdentity());
          expect(slot, channel.getName()).toBeDefined();
          return slot!;
        });
        const waitForGates = (expected: [number, number, number]) =>
          vi.waitFor(
            async () => {
              const result = await bridge.getClient()!.getMixerRoutingStatus();
              if (!result.ok) throw new Error(result.message);
              expect(
                gateSlots.map(
                  (slot) => result.status.strips.find((strip) => strip.slot === slot)?.gate,
                ),
              ).toEqual(expected);
            },
            { timeout: 3000 },
          );
        await waitForGates([1, 1, 1]);
        before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Solo Drums note events', {
              score: {
                type: 'updateLayerState',
                groupId: fixture.groupId,
                layerIndex: 1,
                patch: { solo: true },
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        expect(bridge.lastPublished?.scoreTrackKeys).not.toContain(bassKey);
        expect(bass()?.source).toBe('clip');
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);

        before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Mute the audio output', {
              score: { type: 'updateTrackLayerMuteSoloMode', mode: 'audio' },
              mixer: {
                type: 'updateChannel',
                channelId: 'master',
                patch: { muted: true },
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        expect(bridge.lastPublished?.scoreTrackKeys).toContain(bassKey);
        await waitForGates([0, 1, 1]);
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);
        await waitForGates([1, 1, 1]);
        expect(historyXml()).toBe(cleanXml);

        before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Solo the paired synth output', {
              score: { type: 'updateTrackLayerMuteSoloMode', mode: 'audio' },
              mixer: {
                type: 'updateChannel',
                channelId: pairedSynthId,
                patch: { solo: true },
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        expect(bridge.lastPublished?.scoreTrackKeys).toContain(bassKey);
        await waitForGates([1, 1, 0]);
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);
        await waitForGates([1, 1, 1]);
        expect(historyXml()).toBe(cleanXml);

        before = shared.status().fence!.appliedRevision;
        expect(
          (
            await apply('Remove Drums Track', {
              score: {
                type: 'removeLayer',
                groupId: fixture.groupId,
                layerIndex: 1,
              },
            })
          ).status,
        ).toBe('committed');
        await waitForRevision(before);
        expect(shared.status().tracks.some(({ trackId }) => trackId === fixture.drumsTrackId)).toBe(
          false,
        );
        expect(bass()?.source).toBe('clip');
        before = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(before);
        expect(historyXml()).toBe(cleanXml);
        expect(
          shared.status().tracks.find(({ trackId }) => trackId === fixture.drumsTrackId)?.source,
        ).toBe('score');

        expect(
          (
            await apply('Clear active Bass Clip', {
              clips: {
                type: 'clearCell',
                sceneId: fixture.sceneId,
                track: trackRef(),
                expected: { kind: 'clip', clipId: fixture.bassFillClipId },
              },
            })
          ).status,
        ).toBe('committed');
        await vi.waitFor(() => expect(bass()?.source).toBe('stopped'));
        expect(history.isDirty()).toBe(true);
        const removedXml = historyXml();
        const prior = shared.status().fence!.appliedRevision;
        expect((await undo()).status).toBe('committed');
        await waitForRevision(prior);
        expect(historyXml()).toBe(cleanXml);
        expect(history.isDirty()).toBe(false);
        expect(bass()?.source).toBe('stopped');
        const beforeRedo = shared.status().fence!.appliedRevision;
        expect((await redo()).status).toBe('committed');
        await waitForRevision(beforeRedo);
        expect(historyXml()).toBe(removedXml);
        expect(history.isDirty()).toBe(true);
      }
      if (delayLaunchMedia) {
        const oldRevision = shared.status().fence!.appliedRevision;
        const lateLaunch = shared.command({
          ...shared.status().fence!,
          type: 'launch',
          sceneId: late.get('Delayed stem')!,
        });
        await vi.waitFor(() => expect(bass()?.pending?.source).toBe('clip'));
        const reserved = bass()!.pending!.frame;
        expect(reserved).toBeDefined();
        await vi.waitFor(
          async () => {
            expect((await shared.observe())?.frame).toBeGreaterThan(BigInt(reserved!));
          },
          { timeout: 4000 },
        );
        waitingForBoundary.resolve();
        expect(await lateLaunch).toMatchObject({
          ok: false,
          reason: expect.stringMatching(/boundary passed/i),
        });
        expect(bass()?.source).toBe('score');
        expect(shared.status().fence!.appliedRevision).toBe(oldRevision);
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'launch',
            sceneId: late.get('Missing stem')!,
          }),
        ).toMatchObject({ ok: false, reason: expect.stringMatching(/missing|resolve|relink/i) });
        expect(bass()?.source).toBe('score');
      }
      if (checkTransport) {
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: fixture.sceneId,
              clipId: fixture.bassFillClipId,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(bass()?.source).toBe('clip'), { timeout: 4000 });
        const before = (await shared.observe())!;
        expect(
          (await shared.command({ ...shared.status().fence!, type: 'seek', positionBeat: 31.875 }))
            .ok,
        ).toBe(true);
        await vi.waitFor(async () => {
          const observed = (await shared.observe())!;
          expect(observed.pass).toBeGreaterThanOrEqual(before.pass + 2n);
          expect(observed.beat).toBeLessThan(16);
        });
        expect(bass()?.source).toBe('clip');
        const seek = (await shared.observe())!.records.find(({ result }) => result.kind === 'seek');
        expect(seek?.result.code).toBe('applied');
        expect(seek?.releases.some(({ trackKey }) => trackKey === before.tracks[0]!.trackKey)).toBe(
          false,
        );
        const oldClip = bass()!;
        const beforeStop = (await shared.observe())!;
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'stop-clip',
            trackId: fixture.bassTrackId,
            clipId: oldClip.clipId!,
            instanceId: oldClip.instanceId!,
          }),
        ).toEqual({ ok: true });
        const directStop = (await shared.observe())!.records.find(
          ({ result }) => result.kind === 'stop-clip' && result.code === 'applied',
        );
        expect(directStop?.result.effective?.frame).toBeLessThan(
          beforeStop.frame + BigInt(sampleRate),
        );
        await vi.waitFor(() => expect(bass()?.source).toBe('stopped'));
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'return-now',
              trackId: fixture.bassTrackId,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(bass()?.source).toBe('score'));
        expect(
          (
            await shared.command({
              ...shared.status().fence!,
              type: 'launch',
              sceneId: oneShotScene!.id,
            })
          ).ok,
        ).toBe(true);
        await vi.waitFor(() => expect(bass()?.clipId).toBe('short-fill'), { timeout: 3000 });
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'stop-clip',
            trackId: fixture.bassTrackId,
            clipId: oldClip!.clipId!,
            instanceId: oldClip!.instanceId!,
          }),
        ).toMatchObject({ ok: false, reason: expect.stringMatching(/no longer playing/i) });
        await vi.waitFor(() => expect(bass()?.source).toBe('stopped'));
        expect(shared.status().scoreParticipating).toBe(true);
        expect(shared.status().transport).toBe('playing');
        const drums = () =>
          shared.status().tracks.find(({ trackId }) => trackId === fixture.drumsTrackId);
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'launch',
            sceneId: fixture.sceneId,
          }),
        ).toEqual({ ok: true });
        await vi.waitFor(() => expect(bass()?.source).toBe('clip'), { timeout: 4000 });
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'launch',
            sceneId: pendingDrums!.id,
          }),
        ).toEqual({ ok: true });
        await vi.waitFor(() => expect(drums()?.pending?.clipId).toBe('drums-override'));
        expect(drums()?.source).toBe('score');
        expect(await shared.command({ ...shared.status().fence!, type: 'stop-all-clips' })).toEqual(
          { ok: true },
        );
        await vi.waitFor(
          () => {
            expect(drums()?.pending).toBeUndefined();
            expect(drums()?.source).toBe('score');
            expect(bass()?.source).toBe('stopped');
          },
          { timeout: 4000 },
        );
        expect(shared.status().transport).toBe('playing');
        expect(
          await shared.command({
            ...shared.status().fence!,
            type: 'stop-track',
            trackId: fixture.drumsTrackId,
          }),
        ).toEqual({ ok: true });
        await vi.waitFor(() => expect(drums()?.pending?.source).toBe('stopped'));
        await vi.waitFor(() => expect(drums()?.source).toBe('stopped'), { timeout: 4000 });
        expect(drums()?.pending).toBeUndefined();
        expect(shared.status().transport).toBe('playing');
      }
      const beforeStop = checkHistory ? await shared.observe() : undefined;
      if (beforeStop) {
        await vi.waitFor(() =>
          expect(shared.status().fence?.appliedRevision).toBe(
            beforeStop.appliedRevision.toString(),
          ),
        );
        bridge.reviseBeforeStop = true;
      }
      expect(await shared.stop()).toBe(true);
      await vi.waitFor(() => expect(shared.status().transport).toBe('stopped'));
      if (beforeStop) {
        expect(bridge.stopFences).toEqual([
          { revision: beforeStop.appliedRevision, runToken: beforeStop.runToken },
          { revision: beforeStop.appliedRevision + 1n, runToken: beforeStop.runToken },
        ]);
      }
      expect(shared.status().readiness).toBe(lifetime === 'alwaysOn' ? 'ready' : 'off');
      expect(await shared.yieldForExclusive('audition')).toBe(true);
      expect(shared.status().readiness).toBe('off');
      expect(await shared.yieldForExclusive('audition')).toBe(false);
      expect(await shared.play()).toBe(false);
      shared.exclusiveEnded('audition');
      if (lifetime === 'alwaysOn') {
        await vi.waitFor(() => expect(shared.status().readiness).toBe('ready'), { timeout: 4000 });
        expect(bridge.getActiveSession()).not.toBe(originalHost);
      }
    } catch (error) {
      if (evidenceRoot) {
        const snapshot = await shared.observe()?.catch(() => null);
        await writeFile(join(directory, 'failed-project.blue'), historyXml());
        await writeFile(
          join(directory, 'failed-observation.json'),
          JSON.stringify({ status: shared.status(), snapshot }, (_key, value: unknown) =>
            typeof value === 'bigint' ? value.toString() : value,
          ),
        );
      }
      throw error;
    } finally {
      waitingForBoundary.resolve();
      await shared.dispose();
      await bridge.stopEngine(false);
      for (const lease of readerLeases) lease.release();
      await mediaPreparation.dispose();
      if (!evidenceRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  30_000,
);
