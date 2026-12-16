import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  AudioClip,
  BlueData,
  Channel,
  BSBFileSelector,
  BSBHSlider,
  Effect,
  GenericInstrument,
  Instance,
  OpcodeDefinition,
  Parameter,
  PianoRoll,
  TimeDuration,
  TrackLayerGroup,
  prepareRuntimeScore,
  visitScoreGraph,
  type AudioLayoutManifest,
} from '@blue/data';
import {
  buildLiveMixerReference,
  buildSharedPlaybackReference,
  decodeWavFile,
  type PerformedTimelineAction,
} from '@blue/data/test-support';
import { expect, it, vi } from 'vite-plus/test';
import { buildWavBytes } from '../../../blue-data/src/test-support/audio-fixtures';
import {
  createSharedPlaybackProject,
  createSharedPlaybackStemWav,
} from '../../../blue-data/src/test-support/shared-playback-project';
import {
  getBsbWidgetSnapshotId,
  getMixerChannelSnapshotId,
  getMixerEntrySnapshotId,
  getRuntimeScoreSourceIdentity,
} from '../shared/project-editor/identity';
import { preflightAudioLayout } from './audio-layout-preflight';
import { ClipPlaybackController, prepareProjectClips } from './clip-playback';
import { ClipStretchPreparation } from './clip-stretch-preparation';
import { generateRealtimePlaybackCsd } from './csd-generation';
import { masterFile } from '../test-support/device-performance-evidence';
import type { LiveMixerDeviceEdit } from '../test-support/live-mixer-device-edits';
import { EngineBridge } from './engine-bridge';
import { EngineRuntimeService } from './engine-runtime';
import { useFixedMixerPeer } from './fixed-mixer-test-support';
import { reconcileLiveMixerCommit } from './live-mixer-commit';
import {
  ensureMixerEditorIdentities,
  findMixerEffect,
  liveMixerStartup,
} from './live-mixer-project';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import {
  createMixerSnapshot,
  reconcileMixerWithArrangement,
} from '../shared/project-editor/snapshot-mixer-orchestra';
import type { MixerPatch } from '../shared/project-editor/contract';
import { clearSettingsCache, setSettingsFilePathForTesting } from './program-settings-store';
import { ProjectHistory } from './project-history';
import { createDeferred, MockHistoryContext } from './project-history-test-support';
import { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { makeRuntimeScoreCandidate } from './runtime-score-candidate';
import { runtimeScoreProfileReason } from './runtime-score-publication';
import { createSecondaryEditorCoordinator } from './secondary-editor-coordinator';
import { SharedProjectPlayback } from './shared-project-playback';
import {
  buildAutomationRuntimeTimingContext,
  syncScoreAutomationParametersToEngine,
} from './score-automation-runtime-sync';
import { createHistoryLibraryAdapter } from './unified-library/project-history-test-support';

vi.mock('electron', () => ({
  app: { getPath: () => tmpdir() },
  BrowserWindow: class {},
  dialog: { showSaveDialog: vi.fn() },
  shell: { showItemInFolder: vi.fn() },
}));
vi.mock('./workbench-window-host', () => ({ broadcastToWorkbenchWindows: () => {} }));

const enginePath = process.env.BLUE_ENGINE_PATH;
const requireLiveMixer = process.env.BLUE_REQUIRE_LIVE_MIXER_TESTS === '1';
const requireColdMixer = process.env.BLUE_REQUIRE_LIVE_MIXER_COLD_TESTS === '1';
const root = fileURLToPath(new URL('../../../../', import.meta.url));
const options = ['-+rtaudio=null', '-odac', '-d', '-m0'];
// A synchronous stock compile can wait for the performing thread's API lock.
// Allow the engine client's reply window. The PCM oracle checks the applied frame.
const coldReplyTimeout = 5000;
const window = {
  isDestroyed: () => false,
  webContents: { isDestroyed: () => false, send: vi.fn() },
} as never;

const profiles = [
  'whole-CSD Score',
  'shared Csound Score',
  'four-channel whole-CSD Score',
  'mono-track whole-CSD Score',
  'Runtime Score',
  'Runtime Score with native fallback',
  'standalone Clips',
  'shared Score/Clips',
  'Always On parked',
] as const;
type MixerProfile = (typeof profiles)[number];
type AutomationTrial = 'normal' | 'lost' | 'refused' | 'unchanged' | 'legacy' | 'removed';
const automationTrials: readonly [MixerProfile, AutomationTrial][] = [
  ['Runtime Score', 'normal'],
  ['Runtime Score', 'lost'],
  ['Runtime Score', 'removed'],
  ['shared Score/Clips', 'refused'],
  ['standalone Clips', 'unchanged'],
  ['standalone Clips', 'normal'],
  ['whole-CSD Score', 'legacy'],
];
const playbackTrials: [string, MixerProfile, AutomationTrial | undefined][] = profiles
  .filter((profile) =>
    requireColdMixer
      ? profile !== 'Runtime Score with native fallback'
      : profile !== 'four-channel whole-CSD Score' &&
        profile !== 'mono-track whole-CSD Score' &&
        profile !== 'shared Csound Score',
  )
  .map((profile) => [profile, profile, undefined]);
if (requireColdMixer)
  for (const [profile, trial] of automationTrials)
    playbackTrials.push([`${profile} (${trial} automation delivery)`, profile, trial]);

it.runIf(Boolean(requireLiveMixer || requireColdMixer || enginePath)).each(playbackTrials)(
  requireColdMixer
    ? 'publishes first-time Add and Library Paste in %s without replacing the engine'
    : 'publishes a live move and restores a stateless insert in %s without replacing the engine',
  async (_label, profile, automationTrial) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const captureRoot = process.env.BLUE_LIVE_MIXER_TEST_CAPTURE_ROOT;
    if (captureRoot) await mkdir(captureRoot, { recursive: true });
    const directory = await mkdtemp(join(captureRoot ?? tmpdir(), 'blue-live-mixer-'));
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const coldCapture = join(directory, 'cold.bluemast');
    if (requireColdMixer) {
      vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', coldCapture);
      if (captureRoot) {
        vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', join(directory, 'edits.jsonl'));
        vi.stubEnv('BLUE_LIVE_MIXER_PREP_TIMING', '1');
      }
    }
    vi.stubEnv('BLUE_SHARED_PLAYBACK_TEST_PROFILE', '1');
    const runtimeFallback = profile === 'Runtime Score with native fallback';
    if (profile === 'Runtime Score' || runtimeFallback)
      vi.stubEnv('BLUE_RUNTIME_SCORE_TEST_PROFILE', runtimeFallback ? '0' : '1');
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    // The compatibility and fault injection cases intercept fixed mixer commands.
    if (
      !requireColdMixer ||
      profile === 'whole-CSD Score' ||
      (automationTrial && automationTrial !== 'normal')
    )
      useFixedMixerPeer(runtime);
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    if (!requireColdMixer) {
      // Exercise a fixed mixer without changing the capabilities of the native process.
      const optionsForSession = bridge.getLiveMixerCompileOptions.bind(bridge);
      vi.spyOn(bridge, 'getLiveMixerCompileOptions').mockImplementation(() => ({
        ...optionsForSession(),
        coldBank: false,
        coldInstrumentBank: false,
      }));
    }
    const standaloneClockTrial = profile === 'standalone Clips' && !automationTrial;
    const standaloneScoreAudio = requireColdMixer && standaloneClockTrial;
    const launchWhileMixing = requireColdMixer && profile === 'shared Score/Clips';
    // Exercise a local control period both at startup and on the first live Add.
    const localControlPeriod = (standaloneScoreAudio || launchWhileMixing) && !automationTrial;
    const stemPath = standaloneScoreAudio ? 'score-audio-stem.wav' : undefined;
    if (stemPath) await writeFile(join(directory, stemPath), createSharedPlaybackStemWav());
    const fixture = createSharedPlaybackProject({ stemPath });
    bridge.setOutputCallback((message, stream) => {
      if (stream === 'stderr') process.stderr.write(message);
    });
    const { sceneId, bassTrackId } = fixture;
    const stockScore = profile === 'shared Csound Score';
    const fourChannel = profile === 'four-channel whole-CSD Score';
    const monoTrack = profile === 'mono-track whole-CSD Score';
    let audioLayout: AudioLayoutManifest | undefined;
    const channels = fourChannel ? 4 : 2;
    const widerPassthrough = fourChannel ? '\naout3 = ain3\naout4 = ain4' : '';
    const exactColdReference =
      requireColdMixer && (profile === 'whole-CSD Score' || stockScore || fourChannel || monoTrack);
    const verifyFinalRetirement =
      requireColdMixer && profile === 'whole-CSD Score' && !automationTrial;
    const data = exactColdReference
      ? new BlueData()
      : BlueData.loadFromString(fixture.data.saveToString());
    const libraryOpcode = 'BlueLibraryFixtureFilter';
    // The project macro shares its name with the filter's private UDO.
    const macroGain = verifyFinalRetirement || standaloneScoreAudio ? ` * $${libraryOpcode}` : '';
    const libraryDependency = (gain = macroGain) => {
      const opcode = new OpcodeDefinition();
      opcode.setName(libraryOpcode);
      opcode.setOutTypes('a');
      opcode.setInTypes('ak');
      const filter = localControlPeriod
        ? `setksmps 1
aInput, kCutoff xin
kInput downsamp aInput
kPrevious init 0
kPrevious += (kInput - kPrevious) * (kCutoff / 4000)
aWet = kPrevious`
        : 'aInput, kCutoff xin\naWet butterlp aInput, kCutoff';
      opcode.setCode(`${filter}\nxout aWet${gain}`);
      return opcode;
    };
    if (macroGain) data.getGlobalOrcSco().setGlobalOrc(`#define ${libraryOpcode} #0.5#`);
    if (exactColdReference) {
      const properties = data.getProjectProperties();
      properties.diskKsmps = properties.ksmps;
      properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
      properties.channels = properties.diskChannels = String(channels);
      data.getMixer().setEnabled(true);
      if (fourChannel) data.getMixer().setPanningEnabled(false);
      if (monoTrack) {
        // Add, Paste, and the failed initializer each get a full preparation
        // window. Keep the source sounding through those windows and the PCM check.
        const duration = Math.ceil((3 * coldReplyTimeout) / 1000) + 1;
        const frames = 44_100 * duration;
        const bytes = buildWavBytes(1, 44_100, 16, frames);
        const wav = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        for (let frame = 0; frame < frames; frame++) {
          wav.setInt16(44 + frame * 2, 3000 * Math.sin((2 * Math.PI * 350 * frame) / 44_100), true);
        }
        const source = join(directory, 'mono.wav');
        await writeFile(source, bytes);
        const group = new TrackLayerGroup();
        const track = group.newLayerAt(0);
        track.setUniqueId('cold-mono-track');
        const clip = new AudioClip();
        clip.setAudioFile(source);
        clip.setSubjectiveDuration(TimeDuration.seconds(duration));
        track.push(clip);
        data.getScore().push(group);
        const strip = new Channel();
        strip.setAssociation(track.getUniqueId());
        strip.setName('Mono fixture');
        strip.setPan(0.25);
        data.getMixer().setPanLawDb(-3);
        data.getMixer().getChannels().push(strip);
        const preflight = preflightAudioLayout(data, { projectDirectory: directory });
        if (!preflight.success || !preflight.manifest)
          throw new Error('Could not preflight the mono fixture.');
        audioLayout = preflight.manifest;
      } else {
        for (const instrumentId of ['1', '2']) {
          const instrument = new GenericInstrument();
          instrument.setText(
            'aVoice poscil 0.1, p4\n' +
              (instrumentId === '1' ? 'blueMixerOut aVoice, 0' : 'blueMixerOut 0, aVoice') +
              (fourChannel ? ', 0, 0' : ''),
          );
          data.getArrangement().addInstrumentWithId(instrument, instrumentId);
        }
        data.getGlobalOrcSco().setGlobalSco('i 1 0 14 350\ni 2 0 14 2100');
      }
    }
    reconcileMixerWithArrangement(data);
    data.getClips().launchQuantization = launchWhileMixing ? '1/4' : 'None';
    if (
      profile === 'Runtime Score' ||
      runtimeFallback ||
      (requireColdMixer && !exactColdReference)
    ) {
      if (requireColdMixer) {
        const properties = data.getProjectProperties();
        properties.diskKsmps = properties.ksmps;
        const fill = data
          .getClips()
          .getScene(sceneId)
          ?.cells.find((cell) => cell.kind === 'clip');
        if (fill?.kind !== 'clip') throw new Error('Missing cold test clip.');
        fill.item.setSubjectiveDuration(TimeDuration.beats(24));
        const returnEffect = data.getMixer().getSubChannels()[0]!.getPreEffects()[0] as Effect;
        returnEffect.setParameters([]);
        returnEffect.setCode('aout1 delay ain1 * 0.125, 0.003\naout2 delay ain2 * -0.125, 0.004');
      }
      visitScoreGraph(data, (node) => {
        if (requireColdMixer && node instanceof Instance)
          node.setSubjectiveDuration(TimeDuration.beats(24));
        if (node instanceof PianoRoll) {
          if (requireColdMixer && node.getInstrumentId() === '32') {
            node.setNotes([]);
            return;
          }
          node.setInstrumentId(node.getInstrumentId().split('.')[0]!);
          node.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> 0.1');
          if (requireColdMixer) {
            const notes = node.getNotes();
            for (let index = notes.length - 1; index > 0; index--) node.removeNote(index);
            if (notes[0]) {
              notes[0].start = 0;
              notes[0].duration = 24;
            }
            node.setSubjectiveDuration(TimeDuration.beats(24));
          }
        }
      });
      for (const assignment of data.getArrangement().getArrangement()) {
        if (assignment.instr instanceof GenericInstrument) {
          assignment.instr.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
        }
      }
    }
    const master = data.getMixer().getMaster();
    const masterId = getMixerChannelSnapshotId(master);
    const monoStrip = monoTrack
      ? data
          .getMixer()
          .getAllSourceChannels()
          .find((channel) => channel.getAssociation() === 'cold-mono-track')
      : undefined;
    if (monoTrack && !monoStrip) throw new Error('Missing the editable mono Track strip.');
    monoStrip?.setPan(0.25);
    const coldTargetId = monoStrip ? getMixerChannelSnapshotId(monoStrip) : masterId;
    const effect = new Effect();
    effect.setName('Attenuator');
    if (localControlPeriod) {
      effect.setName('Sample-by-sample filter');
      effect.getOpcodeList().addOpcode(libraryDependency(''));
      effect.setCode(`aout1 ${libraryOpcode} ain1, 1000\naout2 ${libraryOpcode} ain2, 1500`);
    } else if (verifyFinalRetirement) {
      effect.getOpcodeList().addOpcode(libraryDependency());
      effect.setCode(`aout1 ${libraryOpcode} ain1, 1500\naout2 = ain2${macroGain}`);
    } else {
      effect.setCode('aout1 = ain1 * 0.5\naout2 = ain2 * 0.5' + widerPassthrough);
    }
    effect.setNumIns(channels);
    effect.setNumOuts(channels);
    (exactColdReference && !automationTrial
      ? master.getPostEffects()
      : master.getPreEffects()
    ).push(effect);
    const effectId = getMixerEntrySnapshotId(effect);
    ensureMixerEditorIdentities(data);
    const original = requireColdMixer ? data.historyCopy() : null;
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const issues: LiveMixerIssue[] = [];
    const onIssue = (issue: LiveMixerIssue) => issues.push(issue);
    const media = new ClipStretchPreparation({
      executeCsound: (request, hooks) => runtime.executeCsound(request, hooks),
    });
    const shared = new SharedProjectPlayback({
      enabled: () =>
        stockScore || profile === 'shared Score/Clips' || profile === 'Always On parked',
      requireLiveMixer: stockScore,
      prepareStockScore: stockScore
        ? async (data, options) => generateRealtimePlaybackCsd(data, options)
        : undefined,
      automationTiming: stockScore ? buildAutomationRuntimeTimingContext : undefined,
      readProject: () => project.read(),
      bridge: () => bridge,
      projectDirectory: () => directory,
      engineOptions: () => [...options],
      prepareMedia: media,
      notify: () => {},
      onMixerIssue: onIssue,
    });
    const standalone = new ClipPlaybackController({
      read: () => project.read(),
      prepare: (candidate, selection, compiled, scope) =>
        prepareProjectClips(candidate, selection, directory, {
          compiled,
          scope,
          liveMixer: bridge.getLiveMixerCompileOptions(),
        }),
      async start(prepared, candidate, owner, isCurrent, onClipsStatus, onClipsReadersClosed) {
        if (standaloneScoreAudio)
          expect(prepared.startup.csdText).toContain('#define INVERSE_POWER(');
        const result = await bridge.playCSD(
          prepared.startup.csdText,
          prepared.startup.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          {
            candidate,
            startBeat: 0,
            loop: null,
            documentId: owner,
            isCurrent,
            onClipsStatus,
            onClipsReadersClosed,
          },
          undefined,
          liveMixerStartup(prepared.startup.liveMixer, owner, initial.revision, onIssue, data),
        );
        if (!result.ok) throw new Error(result.runtimeFallbackReason ?? result.errorMessage);
      },
      async publish(revision, isCurrent) {
        const result = await bridge.publishClipRevision(revision, isCurrent);
        if (!result.ok) throw new Error(result.message);
      },
      async stop() {
        await bridge.stopEngine(false);
      },
      notify: () => {},
    });
    const reconciliation = new ProjectRuntimeReconciliation({
      onLiveMixerCommit: (commit) => reconcileLiveMixerCommit(bridge, () => project.read(), commit),
    });
    const history = new ProjectHistory({
      session: project,
      reconciliation,
      publishUpdated: ({ revision }) => {
        shared.onProjectEdit();
        standalone.onProjectEdit(['mixer'], bridge.handledLiveMixerRevision(revision));
      },
    });
    const context = new MockHistoryContext('live-mixer-profile');
    const moveToPost = () =>
      history.commit(
        context.nextCommitRequest(documentId, project.read().revision, 'Move Mixer Effect', [
          {
            mixer: {
              type: 'moveChainEntryAcrossChains',
              fromChannelId: masterId,
              fromChain: 'pre',
              entryId: effectId,
              toChannelId: masterId,
              toChain: 'post',
            },
          },
        ]),
      );
    let earlyMoveCommitted = false;
    let scoreEntry: PerformedTimelineAction | undefined;
    let clipEntry: PerformedTimelineAction | undefined;
    let queuedClipFrame: number | undefined;
    const readSharedEntry = async (kind: 'play' | 'reserve') => {
      const observed = await shared.observe();
      const entry = observed?.records
        .map(({ result }) => result)
        .find((row) => row.kind === kind && row.code === 'applied')?.effective;
      if (!entry) throw new Error('Missing applied shared source entry: ' + kind);
      return { frame: Number(entry.frame), order: entry.order };
    };
    const launchedClip = {
      trackId: bassTrackId,
      source: {
        kind: 'clip' as const,
        sceneId,
        clipId: fixture.bassFillClipId,
        entryBeat: 0,
      },
    };
    let finishPreparation: (() => void) | undefined;

    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      if (stockScore) {
        const started = await shared.play();
        expect(started, shared.status().reason).toBe(true);
        await vi.waitFor(() => expect(bridge.hasLiveMixerRevision()).toBe(true));
      } else if (profile === 'shared Score/Clips' || profile === 'Always On parked') {
        shared.syncProject();
        if (profile === 'Always On parked') {
          expect(
            await shared.command({
              ...shared.status().fence!,
              type: 'set-lifetime',
              lifetime: 'alwaysOn',
            }),
          ).toEqual({ ok: true });
          await vi.waitFor(() => expect(bridge.hasLiveMixerRevision()).toBe(true));
        } else {
          if (requireColdMixer) {
            const started = await shared.play();
            expect(started, shared.status().reason).toBe(true);
            await vi.waitFor(() => expect(shared.status().scoreParticipating).toBe(true));
            await vi.waitFor(async () => {
              scoreEntry = { ...(await readSharedEntry('play')), kind: 'join-score', beat: 0 };
            });
          }
          expect(
            await shared.command({ ...shared.status().fence!, type: 'launch', sceneId }),
          ).toEqual({ ok: true });
          if (launchWhileMixing) {
            await vi.waitFor(() => {
              const track = shared.status().tracks.find(({ trackId }) => trackId === bassTrackId);
              expect(track?.source).toBe('score');
              if (!track?.pending?.frame)
                throw new Error('Missing the quantized Clip reservation.');
              queuedClipFrame = Number(track.pending.frame);
            });
          } else {
            await vi.waitFor(() =>
              expect(
                shared.status().tracks.find(({ trackId }) => trackId === bassTrackId)?.source,
              ).toBe('clip'),
            );
          }
        }
      } else if (profile === 'standalone Clips') {
        expect(
          await standalone.command({
            documentId,
            sessionId: initial.sessionId,
            revision: initial.revision,
            type: 'launch-scene',
            sceneId,
          }),
        ).toEqual({ ok: true });
        if (requireColdMixer) {
          await vi.waitFor(async () => {
            const feedback = await bridge.getClient()!.getRuntimeScoreClipsFeedback();
            if (!feedback.ok) throw new Error(feedback.message);
            const active = feedback.feedback.rows.find((row) => row.state === 'active');
            if (!active) throw new Error('Missing active cold test Clip.');
            clipEntry = {
              frame: Number(feedback.feedback.frame - active.phaseFrames),
              order: 0,
              kind: 'source',
              changes: [launchedClip],
            };
          });
        }
      } else {
        const runtimeScore =
          profile === 'Runtime Score' || runtimeFallback
            ? prepareRuntimeScore(data, {
                getSourceIdentity: getRuntimeScoreSourceIdentity,
                liveMixer: bridge.getLiveMixerCompileOptions(),
              })
            : undefined;
        if (runtimeScore && !runtimeScore.eligible) throw new Error(runtimeScore.reason);
        if (profile === 'whole-CSD Score' && !requireColdMixer)
          finishPreparation = bridge.beginMixerPreparation(documentId);
        const render =
          runtimeScore?.startup ??
          data.toRealtimePlaybackCSD(
            undefined,
            false,
            audioLayout,
            bridge.getLiveMixerCompileOptions(),
          );
        if (profile === 'whole-CSD Score' && !requireColdMixer) {
          expect(bridge.hasLiveMixerRevision()).toBe(false);
          expect(await moveToPost()).toMatchObject({ status: 'committed' });
          earlyMoveCommitted = true;
        }
        const launch = (candidate: typeof render, useRuntimeScore: boolean) =>
          bridge.playCSD(
            candidate.csdText,
            candidate.parameters,
            undefined,
            directory,
            [...options],
            undefined,
            undefined,
            useRuntimeScore && runtimeScore
              ? {
                  candidate: makeRuntimeScoreCandidate(runtimeScore, 1n, new Map()),
                  startBeat: runtimeScore.startBeat,
                  loop: null,
                  documentId,
                  isCurrent: () => project.read().documentId === documentId,
                }
              : undefined,
            undefined,
            liveMixerStartup(candidate.liveMixer, documentId, initial.revision, onIssue, data),
          );
        let started = await launch(render, Boolean(runtimeScore));
        if (runtimeFallback) {
          expect(
            runtimeScoreProfileReason({
              platform: process.platform,
              arch: process.arch,
              isPackaged: false,
              testProfileEnv: '0',
              sampleRate: Number(data.getProjectProperties().sampleRate),
              ksmps: Number(data.getProjectProperties().ksmps),
              options,
            }),
          ).toMatch(/disabled/i);
          expect(started).toMatchObject({
            ok: false,
            runtimeFallbackReason: expect.stringContaining('unavailable'),
          });
          expect(bridge.getActiveSession()).toBeNull();
          started = await launch(
            data.toRealtimePlaybackCSD(
              undefined,
              false,
              undefined,
              bridge.getLiveMixerCompileOptions(),
            ),
            false,
          );
        }
        expect(started, started.errorMessage ?? started.runtimeFallbackReason).toMatchObject({
          ok: true,
        });
      }

      const session = bridge.getActiveSession();
      expect(bridge.hasLiveMixerRevision()).toBe(true);
      const client = bridge.getClient()!;
      const expectRevision = (audibleRevision: bigint) =>
        vi.waitFor(
          async () => {
            expect(issues).toEqual([]);
            const observed = await client.getMixerRevisionStatus();
            if (!observed.ok) throw new Error(observed.message);
            expect(observed.status).toMatchObject({ ready: true, audibleRevision });
            expect(bridge.getActiveSession()).toBe(session);
            return observed.status;
          },
          requireColdMixer
            ? {
                timeout: coldReplyTimeout,
                message: `Awaiting audible Mixer revision ${audibleRevision}`,
              }
            : undefined,
        );

      if (requireColdMixer) {
        const makeEffect = (name: string, code: string) => {
          const added = new Effect();
          added.setName(name);
          added.setCode(code + widerPassthrough);
          added.setNumIns(channels);
          added.setNumOuts(channels);
          return added;
        };
        const addFromDialog = async (id: string, added: Effect) => {
          expect(
            await history.commit(
              context.nextCommitRequest(documentId, project.read().revision, 'Add Mixer Effect', [
                {
                  mixer: {
                    type: 'addEffectFromLibrary',
                    channelId: coldTargetId,
                    chain: 'pre',
                    entryId: id,
                    libraryEffectId: '__new__',
                    effectXml: added.saveAsXML().toXml(),
                  },
                },
              ]),
            ),
          ).toMatchObject({ status: 'committed' });
        };
        const startingOwners = exactColdReference ? 1 : 2;
        const initialStatus = await client.getMixerRevisionStatus();
        expect(initialStatus).toMatchObject({
          ok: true,
          status: {
            cold: true,
            coldControls: true,
            audibleRevision: 0n,
            snapshot: { activeOwners: startingOwners },
          },
        });
        if (!initialStatus.ok) throw new Error(initialStatus.message);
        const { engineGeneration } = initialStatus.status;
        const performedGraph = async (revision: bigint, insertedOwners = Number(revision)) => {
          const current = await expectRevision(revision);
          const { snapshot } = current;
          expect(current.engineGeneration).toBe(engineGeneration);
          expect(current.coldReserved).toBe(0);
          expect(snapshot?.activeOwners).toBe(insertedOwners + startingOwners);
          const receipt = snapshot?.lastApplied;
          if (!receipt) throw new Error('Mixer status omitted the adopted receipt.');
          await vi.waitFor(async () => {
            const clock = await client.getMixerRevisionStatus();
            if (!clock.ok) throw new Error(clock.message);
            expect(clock.status.frame).toBeGreaterThanOrEqual(receipt.sampleFrame + 1024n);
          });
          return {
            frame: Number(receipt.sampleFrame),
            order: receipt.order,
            mixer: project.read().data!.historyCopy().getMixer(),
          };
        };
        const filter = (
          name: string,
          cutoff: number,
          fileName: string,
          automate = false,
          normalized = false,
        ) => {
          const gain = standaloneScoreAudio && automate ? ' * ($M_PI / 4)' : macroGain;
          const authored = makeEffect(
            name,
            `aFiltered ${libraryOpcode} ain1, <cutoff>${normalized ? ' * 4000' : ''}\n` +
              (normalized
                ? 'kFile strcmpk <filePath>, "new.wav"\n' +
                  'aout1 = aFiltered * (0.25 + abs(kFile) * 0.25)\n'
                : 'kFileLength strlenk <filePath>\naout1 = aFiltered * (kFileLength / 64)\n') +
              `aout2 = ain2${gain}`,
          );
          if (automationTrial)
            authored.setCode(
              automate
                ? [
                    'kGroup strcmpk <filePath>, "grouped.wav"',
                    'kScale = (kGroup == 0 ? 1 : 0.5)',
                    'aout1 = ain2 * (<cutoff> / 2000) * kScale',
                    'aout2 = ain2',
                  ].join('\n')
                : 'aout1 = ain1\naout2 = ain2',
            );
          authored.getOpcodeList().addOpcode(libraryDependency(gain));
          const slider = new BSBHSlider();
          slider.id = 'cutoff-widget';
          slider.objectName = 'cutoff';
          slider.minimum = normalized ? 0 : 20;
          slider.maximum = normalized ? 1 : 20_000;
          slider.setValue(cutoff);
          const file = new BSBFileSelector();
          file.id = 'file-widget';
          file.objectName = 'filePath';
          file.fileName = fileName;
          authored.getGraphicInterface().getRootGroup().addChild(slider);
          authored.getGraphicInterface().getRootGroup().addChild(file);
          const frequency = new Parameter();
          frequency.setName('cutoff');
          frequency.setUniqueId('filter-cutoff');
          frequency.setMaximum(slider.maximum);
          frequency.setMinimum(slider.minimum);
          frequency.setFixedValue(automate ? cutoff / 3 : cutoff);
          if (automate) {
            frequency.setAutomationEnabled(true);
            frequency.setPoints([
              { time: 0, value: cutoff / 3 },
              { time: standaloneClockTrial ? 24 : 0.01, value: cutoff },
            ]);
          }
          authored.setParameters([frequency]);
          return authored;
        };
        const staleControls: Array<{ label: string; mixer: ReturnType<BlueData['getMixer']> }> = [];
        if (verifyFinalRetirement) {
          const ready = createDeferred<void>();
          const finish = createDeferred<void>();
          const prepare = client.prepareMixerRevision.bind(client);
          vi.spyOn(client, 'prepareMixerRevision').mockImplementationOnce(async (candidate) => {
            const result = await prepare(candidate);
            ready.resolve(undefined);
            await finish.promise;
            return result;
          });
          const cancel = vi.spyOn(client, 'cancelMixerRevision');
          try {
            await addFromDialog(
              'cold-filter',
              filter('New filter from the dialog', 0.2, 'old.wav', false, true),
            );
            await ready.promise;
            const update = async (
              widget: BSBHSlider | BSBFileSelector,
              properties: Record<string, unknown>,
            ) => {
              const widgetId = getBsbWidgetSnapshotId(widget);
              if (!widgetId) throw new Error('The pending effect has no widget identity.');
              expect(
                await history.commit(
                  context.nextCommitRequest(documentId, project.read().revision, 'Update Effect', [
                    {
                      mixer: {
                        type: 'updateEffect',
                        channelId: coldTargetId,
                        chain: 'pre',
                        entryId: 'cold-filter',
                        patch: {
                          bsbInterface: {
                            type: 'updateWidgetProperties',
                            widgetId,
                            properties,
                          },
                        },
                      },
                    },
                  ]),
                ),
              ).toMatchObject({ status: 'committed' });
            };
            const controls = (snapshot: BlueData) =>
              findMixerEffect(snapshot, 'cold-filter')!
                .entry.getGraphicInterface()
                .getRootGroup()
                .getChildren();
            await update(controls(project.read().data!)[1] as BSBFileSelector, {
              fileName: 'new.wav',
            });
            staleControls.push({
              label: 'stale-number',
              mixer: project.read().data!.historyCopy().getMixer(),
            });
            await update(controls(project.read().data!)[0] as BSBHSlider, { value: 0.8 });
            const oldFile = project.read().data!.historyCopy();
            const copiedEffect = oldFile
              .getMixer()
              .getMaster()
              .getPreEffects()
              .find(
                (entry): entry is Effect =>
                  entry instanceof Effect && entry.getName() === 'New filter from the dialog',
              )!;
            (
              copiedEffect.getGraphicInterface().getRootGroup().getChildren()[1] as BSBFileSelector
            ).fileName = 'old.wav';
            staleControls.push({ label: 'stale-file', mixer: oldFile.getMixer() });
            expect(await client.getMixerRevisionStatus()).toMatchObject({
              status: { audibleRevision: 0n },
            });
          } finally {
            finish.resolve(undefined);
          }
          await vi.waitFor(() => expect(cancel).toHaveBeenCalledOnce());
        } else {
          await addFromDialog(
            'cold-filter',
            filter('New filter from the dialog', 800, 'first.wav'),
          );
        }
        const added = await performedGraph(1n);
        if (launchWhileMixing) {
          expect(added.frame).toBeLessThan(queuedClipFrame!);
          await vi.waitFor(
            async () => {
              clipEntry = {
                ...(await readSharedEntry('reserve')),
                kind: 'source',
                changes: [launchedClip],
              };
            },
            { timeout: 3000 },
          );
          expect(clipEntry?.frame).toBe(queuedClipFrame);
        }
        if (profile === 'Always On parked') {
          expect(await shared.play()).toBe(true);
          expect(bridge.getActiveSession()).toBe(session);
          await vi.waitFor(async () => {
            scoreEntry = { ...(await readSharedEntry('play')), kind: 'join-score', beat: 0 };
          });
          await vi.waitFor(async () => {
            const clock = await client.getMixerRevisionStatus();
            if (!clock.ok) throw new Error(clock.message);
            expect(clock.status.frame).toBeGreaterThanOrEqual(BigInt(scoreEntry!.frame + 1024));
          });
        }
        const adapter = createHistoryLibraryAdapter({ session: project, history });
        const paste = await adapter.applyInsertion({
          key: { scope: 'user', libraryType: 'effect', nodeId: 'rack-filter' },
          mode: 'independent',
          payloadXml: filter('Library copy with its own bindings', 1200, 'second preset.wav', true)
            .saveAsXML()
            .toXml(),
          fromClipboard: true,
          target: {
            libraryType: 'effect',
            label: 'Pre effect chain',
            valid: true,
            projectSessionId: project.read().sessionId,
            targetRevision: String(project.read().revision),
            channelId: coldTargetId,
            chain: 'pre',
            insertIndex: 1,
          },
        });
        expect(paste.insertedIdentity).not.toBe('cold-filter');
        expect(history.read().undoLabel).toBe('Paste Mixer Effect');
        const pasted = await performedGraph(2n);
        if (automationTrial) {
          const nativeStatus = client.getMixerRevisionStatus.bind(client);
          const publish = client.publishMixerRevision.bind(client);
          const createAutomation = client.createAutomations.bind(client);
          const installed: Array<readonly { time: number; value: number }[]> = [];
          let refuseUpdate = automationTrial === 'refused';
          const installs = vi
            .spyOn(client, 'createAutomations')
            .mockImplementation(async (...args) => {
              if (refuseUpdate)
                return { ok: false, message: 'Test transport refused the automation update' };
              const reply = await createAutomation(...args);
              if (reply.ok) installed.push(...args[0].map(({ points }) => points));
              return reply;
            });
          const lost = automationTrial !== 'normal';
          const unchanged = automationTrial === 'unchanged';
          let fenced = false;
          const readStatus = async () => {
            const reply = await nativeStatus();
            if (!reply.ok) throw new Error(reply.message);
            return reply.status;
          };
          const waitRevision = (revision: bigint) =>
            vi.waitFor(
              async () => {
                expect((await readStatus()).audibleRevision).toBe(revision);
              },
              { timeout: coldReplyTimeout },
            );
          if (lost) {
            vi.spyOn(client, 'getMixerRevisionStatus').mockImplementation(() =>
              fenced
                ? Promise.resolve({ ok: false, message: 'Test transport omitted the status reply' })
                : nativeStatus(),
            );
            vi.spyOn(client, 'publishMixerRevision').mockImplementationOnce(async (...args) => {
              if (unchanged) {
                expect(await client.cancelMixerRevision(args[0])).toMatchObject({
                  receipt: { outcome: 'cancelled' },
                });
              } else {
                expect(await publish(...args)).toMatchObject({ ok: true });
              }
              await waitRevision(unchanged ? 2n : 3n);
              fenced = true;
              return {
                ok: true,
                receipt: { outcome: 'unknown', audibleRevision: unchanged ? 2n : 3n },
              };
            });
          }
          expect(await moveToPost()).toMatchObject({ status: 'committed' });
          await waitRevision(unchanged ? 2n : 3n);
          if (lost)
            await vi.waitFor(() => expect(issues.at(-1)?.detail).toContain('could not confirm'));

          const entryId = paste.insertedIdentity;
          const pastedEffect = findMixerEffect(project.read().data!, entryId)!.entry;
          const parameterId = pastedEffect.getParameters()[0]!.getUniqueId();
          const widgetId = getBsbWidgetSnapshotId(
            pastedEffect.getGraphicInterface().getRootGroup().getChildren()[1]!,
          )!;
          if (automationTrial === 'lost') {
            expect(
              await history.commit(
                context.nextCommitRequest(
                  documentId,
                  project.read().revision,
                  'Draft Mixer Automation',
                  [
                    {
                      score: {
                        type: 'setAutomationPoints',
                        parameterId,
                        points: [
                          { time: 0, value: 200 },
                          { time: 1, value: 350 },
                        ],
                      },
                    },
                  ],
                ),
              ),
            ).toMatchObject({ status: 'committed' });
          }
          const points = [1900, 800, 1200, 1900].map((value, i) => ({ time: i * 0.05, value }));
          expect(
            await history.commit(
              context.nextCommitRequest(
                documentId,
                project.read().revision,
                'Edit Mixer Automation and File',
                [
                  { score: { type: 'setAutomationPoints', parameterId, points } },
                  {
                    mixer: {
                      type: 'updateEffect',
                      channelId: masterId,
                      chain: 'pre',
                      entryId,
                      patch: {
                        bsbInterface: {
                          type: 'updateWidgetProperties',
                          widgetId,
                          properties: { fileName: 'grouped.wav' },
                        },
                      },
                    },
                  },
                ],
              ),
            ),
          ).toMatchObject({ status: 'committed' });
          if (automationTrial === 'legacy') {
            const canonical = project.read().data!;
            await syncScoreAutomationParametersToEngine(
              canonical,
              [parameterId],
              bridge,
              buildAutomationRuntimeTimingContext(canonical),
            );
          }
          if (automationTrial === 'removed') {
            expect(
              await history.commit(
                context.nextCommitRequest(
                  documentId,
                  project.read().revision,
                  'Remove Mixer Effect',
                  [
                    {
                      mixer: {
                        type: 'removeChainEntry',
                        channelId: masterId,
                        chain: 'pre',
                        entryId,
                      },
                    },
                  ],
                ),
              ),
            ).toMatchObject({ status: 'committed' });
          }
          if (lost) expect(installs).not.toHaveBeenCalled();
          fenced = false;
          if (automationTrial === 'refused') {
            // This edit confirms ownership without changing the audible graph.
            expect(
              await history.commit(
                context.nextCommitRequest(
                  documentId,
                  project.read().revision,
                  'Comment on Mixer Effect',
                  [
                    {
                      mixer: {
                        type: 'updateEffect',
                        channelId: masterId,
                        chain: 'pre',
                        entryId,
                        patch: { comments: 'Retry the current lane' },
                      },
                    },
                  ],
                ),
              ),
            ).toMatchObject({ status: 'committed' });
            await vi.waitFor(
              () =>
                expect(issues.at(-1)).toMatchObject({
                  owners: [entryId],
                  detail: expect.stringContaining('could not update'),
                }),
              { timeout: coldReplyTimeout },
            );
            expect(installed).toEqual([]);
            expect((await readStatus()).audibleRevision).toBe(3n);
            refuseUpdate = false;
          }
          expect(
            await history.commit(
              context.nextCommitRequest(
                documentId,
                project.read().revision,
                'Move Mixer Effect Back',
                [
                  {
                    mixer: {
                      type: 'moveChainEntryAcrossChains',
                      fromChannelId: masterId,
                      fromChain: 'post',
                      entryId: effectId,
                      toChannelId: masterId,
                      toChain: 'pre',
                      index: 0,
                    },
                  },
                ],
              ),
            ),
          ).toMatchObject({ status: 'committed' });
          await waitRevision(unchanged ? 2n : automationTrial === 'removed' ? 5n : 4n);
          if (automationTrial === 'removed') {
            await vi.waitFor(() => expect(issues.at(-1)?.detail).toBeNull());
            expect(installed).toEqual([]);
            await vi.waitFor(async () => expect((await readStatus()).draining).toBe(0));
            expect(bridge.getActiveSession()).toBe(session);
            return;
          }

          const waitForLane = (nPoints: number) =>
            vi.waitFor(
              async () => {
                const listed = await client.listAutomations();
                if (!listed.ok)
                  throw new Error('Blue Engine could not list the active automation lanes.');
                const channel = findMixerEffect(project.read().data!, entryId)!
                  .entry.getParameters()[0]!
                  .getCompilationVarName();
                expect(
                  listed.entries.find(({ channel: name }) => name === channel)?.nPoints ?? 0,
                ).toBe(nPoints);
              },
              { timeout: coldReplyTimeout },
            );
          const ranges: { end: number; gain: number }[] = [];
          const observePhase = async (nPoints: number, gain: number) => {
            await waitForLane(nPoints);
            const start = (await readStatus()).frame!;
            const end = await vi.waitFor(async () => {
              const current = (await readStatus()).frame!;
              expect(current).toBeGreaterThanOrEqual(start + 8192n);
              return Number(current);
            });
            ranges.push({ end, gain });
          };
          await observePhase(4, 0.95);
          if (automationTrial === 'lost') {
            const score = project.read().data!.getScore();
            const rootGroupIndex = score.findIndex((group) => group instanceof TrackLayerGroup);
            const group = score[rootGroupIndex] as TrackLayerGroup;
            const layer = {
              rootGroupIndex,
              groupId: group.getUniqueId(),
              layerIndex: 0,
              layerId: group[0]!.getUniqueId(),
              layerKind: 'track' as const,
            };
            expect(
              await history.commit(
                context.nextCommitRequest(
                  documentId,
                  project.read().revision,
                  'Disable Mixer Automation',
                  [{ score: { type: 'removeAutomationFromLayer', parameterId, layer } }],
                ),
              ),
            ).toMatchObject({ status: 'committed' });
            const fixedGain = () =>
              findMixerEffect(project.read().data!, entryId)!
                .entry.getParameters()[0]!
                .getFixedValue() / 2000;
            await observePhase(0, fixedGain());
            expect(
              await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
            ).toMatchObject({ status: 'committed' });
            await observePhase(4, 0.95);
            expect(
              await history.redo(context.nextRedoRequest(documentId, project.read().revision)),
            ).toMatchObject({ status: 'committed' });
            await observePhase(0, fixedGain());
          }
          expect(installed).toEqual(
            automationTrial === 'legacy'
              ? []
              : automationTrial === 'lost'
                ? [points, points]
                : [points],
          );
          if (automationTrial === 'refused')
            expect(installs.mock.calls.length).toBeGreaterThanOrEqual(2);
          expect(issues.at(-1)?.detail ?? null).toBeNull();
          expect(bridge.getActiveSession()).toBe(session);
          await bridge.stopEngine(false);
          const { samples } = masterFile(coldCapture, initialStatus.status.sampleRate!);
          for (const { end, gain } of ranges) {
            let nonzero = 0;
            for (let frame = end - 1024; frame < end; frame += 1) {
              const right = samples[frame * 2 + 1]!;
              if (Math.abs(right) > 1e-5) nonzero += 1;
              expect(samples[frame * 2]).toBeCloseTo(right * gain, 13);
            }
            expect(nonzero).toBeGreaterThan(128);
          }
          return;
        }
        let updatedLane = pasted;
        let automationCrossing: number | undefined;
        if (profile === 'Runtime Score' || profile === 'shared Score/Clips') {
          const pastedEffect = findMixerEffect(project.read().data!, paste.insertedIdentity)!.entry;
          const parameterId = pastedEffect.getParameters()[0]!.getUniqueId();
          const sampleRate = initialStatus.status.sampleRate!;
          // The reference includes this lane from Paste. Keep its first change in the
          // future even if compiling and acknowledging the inserts took a full second.
          const clock = await client.getMixerRevisionStatus();
          if (!clock.ok) throw new Error(clock.message);
          const origin = scoreEntry?.frame ?? 0;
          const elapsed = (Number(clock.status.frame) - origin) / sampleRate;
          const changeSeconds = Math.ceil(elapsed + 0.5);
          const changeBeat = data
            .getScore()
            .getTimeContext()
            .getTempoMap()
            .secondsToBeats(changeSeconds);
          const crossing = origin + changeSeconds * sampleRate;
          automationCrossing = crossing;
          expect(pasted.frame).toBeLessThan(crossing - 1024);
          expect(
            await history.commit(
              context.nextCommitRequest(
                documentId,
                project.read().revision,
                'Change Filter Automation',
                [
                  {
                    score: {
                      type: 'setAutomationPoints',
                      parameterId,
                      points: [
                        { time: 0, value: 400 },
                        { time: 0.01, value: 1200 },
                        { time: changeBeat, value: 1200 },
                        { time: changeBeat + 0.000001, value: 1900 },
                      ],
                    },
                  },
                ],
              ),
            ),
          ).toMatchObject({ status: 'committed' });
          updatedLane = { ...pasted, mixer: project.read().data!.historyCopy().getMixer() };
          await vi.waitFor(
            async () => {
              const clock = await client.getMixerRevisionStatus();
              if (!clock.ok) throw new Error(clock.message);
              expect(clock.status.frame).toBeGreaterThanOrEqual(BigInt(crossing + 1024));
            },
            { interval: 10, timeout: 3000 },
          );
          await expectRevision(2n);
        }
        const changes = [added, updatedLane];
        let expectedAudibleRevision = 2n;
        let insertedOwners = 2;
        if (profile === 'standalone Clips') {
          const mixerGesture = async (label: string, patch: MixerPatch) =>
            expect(
              await history.commit(
                context.nextCommitRequest(documentId, project.read().revision, label, [
                  { mixer: patch },
                ]),
              ),
            ).toMatchObject({ status: 'committed' });
          await adapter.applyInsertion({
            key: { scope: 'user', libraryType: 'effect', nodeId: 'dragged-filter' },
            mode: 'independent',
            fromClipboard: false,
            payloadXml: filter('Dragged Library filter', 2300, 'dragged.wav').saveAsXML().toXml(),
            target: {
              libraryType: 'effect',
              label: 'Pre effect chain',
              valid: true,
              projectSessionId: project.read().sessionId,
              targetRevision: String(project.read().revision),
              channelId: masterId,
              chain: 'pre',
              insertIndex: 0,
            },
          });
          expect(history.read().undoLabel).toBe('Add Mixer Effect');
          changes.push(await performedGraph(++expectedAudibleRevision, ++insertedOwners));
          await mixerGesture('Duplicate Mixer Effect', {
            type: 'duplicateChainEntry',
            channelId: masterId,
            chain: 'pre',
            entryId: 'cold-filter',
            newEntryId: 'duplicate-during-clip',
          });
          changes.push(await performedGraph(++expectedAudibleRevision, ++insertedOwners));
          const authored = createMixerSnapshot(project.read().data!.getMixer());
          await mixerGesture('Paste Mixer Effect', {
            type: 'pasteChainEntries',
            channelId: masterId,
            chain: 'pre',
            payload: {
              sourceKind: 'project',
              entries: authored.master.preChain.filter(
                ({ entryId }) => entryId === 'cold-filter' || entryId === paste.insertedIdentity,
              ),
            },
            newEntryIds: ['clip-multi-paste-first', 'clip-multi-paste-second'],
          });
          insertedOwners += 2;
          changes.push(await performedGraph(++expectedAudibleRevision, insertedOwners));
          const disabled = makeEffect('Disabled draft', 'aout1 invalidOpcode ain1\naout2 = ain2');
          disabled.setEnabled(false);
          await addFromDialog('disabled-during-clip', disabled);
          await expectRevision(expectedAudibleRevision);

          const mono = makeEffect('Incompatible mono insert', 'aout1 = ain1');
          mono.setNumIns(1);
          mono.setNumOuts(1);
          await addFromDialog('incompatible-width', mono);
          await vi.waitFor(() => expect(issues.at(-1)?.owners).toContain('incompatible-width'));
          expect(await client.getMixerRevisionStatus()).toMatchObject({
            ok: true,
            status: { audibleRevision: expectedAudibleRevision },
          });
          expect(
            await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
          ).toMatchObject({ status: 'committed' });
          await vi.waitFor(() => expect(issues.at(-1)?.detail).toBeNull());
          issues.length = 0;
        }
        await addFromDialog(
          'initializer-failure',
          makeEffect('Filter that fails initialization', 'aout1 delay ain1, -1\naout2 = ain2'),
        );
        await vi.waitFor(
          () =>
            expect(issues.at(-1)).toMatchObject({
              owners: expect.arrayContaining(['initializer-failure']),
              detail: monoTrack ? expect.stringMatching(/illegal delay time/i) : expect.any(String),
            }),
          {
            timeout: coldReplyTimeout,
            message: 'Awaiting refusal of the invalid Csound initializer',
          },
        );
        const status = await client.getMixerRevisionStatus();
        expect(status).toMatchObject({
          ok: true,
          status: {
            engineGeneration,
            audibleRevision: expectedAudibleRevision,
            coldOwned: insertedOwners,
            coldReserved: 0,
            snapshot: { activeOwners: startingOwners + insertedOwners },
          },
        });
        expect(bridge.getActiveSession()).toBe(session);
        const refusedFrame = monoTrack && status.ok ? status.status.frame : undefined;
        const postRefusalFrames = 1024n;
        if (monoTrack) {
          if (refusedFrame === undefined)
            throw new Error('No native frame after the refused edit.');
          await vi.waitFor(async () => {
            const afterRefusal = await client.getMixerRevisionStatus();
            if (!afterRefusal.ok) throw new Error(afterRefusal.message);
            expect(afterRefusal.status).toMatchObject({
              ready: true,
              engineGeneration,
              audibleRevision: expectedAudibleRevision,
              coldOwned: insertedOwners,
              coldReserved: 0,
            });
            expect(afterRefusal.status.frame).toBeGreaterThanOrEqual(
              refusedFrame + postRefusalFrames,
            );
          });
        }
        if (verifyFinalRetirement && status.ok && status.status.sampleRate) {
          const undo = () =>
            history.undo(context.nextUndoRequest(documentId, project.read().revision));
          expect(await undo()).toMatchObject({ status: 'committed' });
          await vi.waitFor(() => expect(issues.at(-1)?.detail).toBeNull());
          issues.length = 0;
          const authoredIds = () =>
            project
              .read()
              .data!.getMixer()
              .getMaster()
              .getPreEffects()
              .map((entry) => getMixerEntrySnapshotId(entry));
          const beforeRemoval = authoredIds();
          expect(beforeRemoval).toContain('cold-filter');
          const cutSource = {
            scope: 'projectOwned' as const,
            libraryType: 'effect' as const,
            projectSessionId: project.read().sessionId,
            locator: {
              kind: 'effect' as const,
              entryId: 'cold-filter',
              channelId: masterId,
              chain: 'pre' as const,
            },
          };
          const confirmation = adapter.previewDelete(cutSource);
          await adapter.deleteProjectItem(cutSource, confirmation.confirmationToken, 'cut');
          expect(history.read().undoLabel).toBe('Cut Mixer Effect');
          const removed = await performedGraph(3n, 1);
          await vi.waitFor(
            async () => {
              const clock = await client.getMixerRevisionStatus();
              if (!clock.ok) throw new Error(clock.message);
              expect(clock.status.snapshot?.released).toBe(1n);
              expect(clock.status.draining).toBe(0);
            },
            { interval: 10, timeout: 2000 },
          );
          expect(await undo()).toMatchObject({ status: 'committed' });
          const restored = await performedGraph(4n, 2);
          expect(authoredIds()).toEqual(beforeRemoval);
          expect(restored.frame).toBeGreaterThanOrEqual(
            removed.frame + Math.round(status.status.sampleRate * 0.01),
          );
          changes.push(removed, restored);
        }
        if (original) {
          await bridge.stopEngine(false);
          const bytes = await readFile(coldCapture);
          expect(bytes.subarray(0, 8).toString()).toBe('BLUEMAST');
          expect(bytes.readUInt32LE(12)).toBe(channels);
          const actual = Float64Array.from({ length: (bytes.length - 16) / 8 }, (_, index) =>
            bytes.readDoubleLE(16 + index * 8),
          );
          const reference = async (
            label: string,
            actions: (typeof added)[],
            includeClip = true,
          ) => {
            const csdPath = join(directory, label + '.csd');
            const audioPath = join(directory, label + '.wav');
            const timeline: PerformedTimelineAction[] = actions.map((action) => ({
              ...action,
              kind: 'mixer',
            }));
            if (scoreEntry) timeline.push(scoreEntry);
            if (clipEntry && includeClip) timeline.push(clipEntry);
            timeline.sort((left, right) => left.frame - right.frame || left.order - right.order);
            const csd =
              exactColdReference || profile === 'Runtime Score'
                ? buildLiveMixerReference(original, actions, audioLayout)
                : buildSharedPlaybackReference(original, {
                    initialBeat: 0,
                    scoreParticipating: false,
                    endFrame: actual.length / channels,
                    actions: timeline,
                    ...(profile === 'standalone Clips'
                      ? { clipTiming: 'standalone' as const }
                      : {}),
                  }).csdText;
            await writeFile(csdPath, csd);
            expect(
              await runtime.executeCsound({
                kind: 'performance',
                operationId: 'live-mixer-cold-' + label,
                args: ['-d', '-m0', '--format=wav:double', '-o', audioPath, csdPath],
                cwd: directory,
              }),
            ).toMatchObject({ state: 'completed', exitCode: 0 });
            return decodeWavFile(audioPath).samples;
          };
          if (refusedFrame !== undefined) {
            const first = Number(refusedFrame) * channels;
            const end = Number(refusedFrame + postRefusalFrames) * channels;
            expect(actual.length).toBeGreaterThanOrEqual(end);
            expect(actual.subarray(first, end).some((sample) => sample !== 0)).toBe(true);
          }
          const correct = await reference('performed-edits', changes);
          const oneCopy = await reference('one-copy', [added]);
          const none = await reference('no-copies', []);
          expect(correct.length).toBeGreaterThanOrEqual(actual.length);
          const mismatch = actual.findIndex((sample, index) => sample !== correct[index]);
          expect(
            mismatch,
            `first differing sample ${mismatch}: native ${actual[mismatch]}, reference ${correct[mismatch]}; first effect at ${added.frame}, second at ${pasted.frame}`,
          ).toBe(-1);
          const firstDifferentFrame = (pcm: Float64Array, lane?: number) =>
            Math.floor(
              actual.findIndex(
                (sample, index) =>
                  (lane === undefined || index % channels === lane) && sample !== pcm[index],
              ) / channels,
            );
          const expectDifferenceNear = (firstDifference: number, frame: number) => {
            expect(firstDifference).toBeGreaterThanOrEqual(frame);
            expect(firstDifference).toBeLessThan(frame + Number(data.getProjectProperties().ksmps));
          };
          if (profile === 'Always On parked') {
            expect(firstDifferentFrame(none)).toBeGreaterThanOrEqual(scoreEntry!.frame);
          } else {
            expectDifferenceNear(firstDifferentFrame(none), added.frame);
          }
          expectDifferenceNear(firstDifferentFrame(oneCopy), pasted.frame);
          if (localControlPeriod && launchWhileMixing) {
            const scoreOnly = await reference('without-clip-switch', changes, false);
            const switchFrame = clipEntry!.frame;
            const firstChanged = firstDifferentFrame(scoreOnly);
            expect(firstChanged).toBeGreaterThanOrEqual(switchFrame);
            expect(firstChanged).toBeLessThan(
              switchFrame + Number(data.getProjectProperties().ksmps),
            );
          }
          if (standaloneClockTrial) {
            for (const lane of [0, 1]) {
              expectDifferenceNear(firstDifferentFrame(none, lane), added.frame);
              expectDifferenceNear(firstDifferentFrame(oneCopy, lane), pasted.frame);
            }
            const pastedEffect = findMixerEffect(
              project.read().data!,
              paste.insertedIdentity,
            )!.entry;
            const parkedMixer = pasted.mixer.deepCopy('history') as typeof pasted.mixer;
            const parkedCopy = parkedMixer
              .getMaster()
              .getPreEffects()
              .find(
                (entry): entry is Effect =>
                  entry instanceof Effect &&
                  entry.getRuntimeIdentity() === pastedEffect.getRuntimeIdentity(),
              );
            if (!parkedCopy) throw new Error('Missing the pasted filter in the rendered graph.');
            const cutoff = parkedCopy.getParameters()[0]!;
            cutoff.setFixedValue(cutoff.getValue(0));
            cutoff.setAutomationEnabled(false);
            const parked = await reference('parked-clip-clock', [
              added,
              { ...pasted, mixer: parkedMixer },
              ...changes.slice(2),
            ]);
            expectDifferenceNear(firstDifferentFrame(parked), pasted.frame);
            const late = await reference('one-block-late-paste', [
              added,
              { ...pasted, frame: pasted.frame + Number(data.getProjectProperties().ksmps) },
              ...changes.slice(2),
            ]);
            expectDifferenceNear(firstDifferentFrame(late), pasted.frame);
          }
          for (const { label, mixer } of staleControls) {
            const wrong = await reference(label, [{ ...added, mixer }, ...changes.slice(1)]);
            expectDifferenceNear(firstDifferentFrame(wrong), added.frame);
          }
          if (automationCrossing !== undefined) {
            const unchangedLane = await reference('prior-automation', [added, pasted]);
            const firstChanged = firstDifferentFrame(unchangedLane);
            expect(firstChanged).toBeGreaterThanOrEqual(automationCrossing);
            expect(firstChanged).toBeLessThanOrEqual(automationCrossing + 64);
          }
          if (profile === 'standalone Clips') {
            const omittedPaste = await reference('omit-multi-paste', changes.slice(0, -1));
            expectDifferenceNear(firstDifferentFrame(omittedPaste), changes.at(-1)!.frame);
          }
          if (verifyFinalRetirement && changes.length > 2) {
            const withoutUndo = await reference('expired-no-undo', changes.slice(0, -1));
            expectDifferenceNear(firstDifferentFrame(withoutUndo), changes.at(-1)!.frame);
          }
          if (!standaloneScoreAudio) {
            for (let lane = 1; lane < channels; lane++) {
              const firstDifference = firstDifferentFrame(none, lane);
              if (monoTrack || macroGain) expectDifferenceNear(firstDifference, added.frame);
              else expect(firstDifference).toBe(-1);
            }
          }
          expect(actual.some((sample, index) => index % channels === 1 && sample !== 0)).toBe(true);
        }
        return;
      }

      if (!earlyMoveCommitted) expect(await moveToPost()).toMatchObject({ status: 'committed' });
      await expectRevision(1n);
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Remove Mixer Effect', [
            {
              mixer: {
                type: 'removeChainEntry',
                channelId: masterId,
                chain: 'post',
                entryId: effectId,
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await expectRevision(2n);
      if (profile === 'Always On parked') {
        expect(await shared.play()).toBe(true);
        expect(bridge.getActiveSession()).toBe(session);
      }
      expect(
        await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      await expectRevision(3n);

      const add = async (entryId: string, code: string, enabled = true) => {
        const effect = new Effect();
        effect.setName(entryId);
        effect.setCode(code);
        effect.setEnabled(enabled);
        expect(
          await history.commit(
            context.nextCommitRequest(documentId, project.read().revision, 'Add Mixer Effect', [
              {
                mixer: {
                  type: 'addEffectFromLibrary',
                  channelId: masterId,
                  chain: 'pre',
                  entryId,
                  libraryEffectId: 'test-effect',
                  effectXml: effect.saveAsXML().toXml(),
                },
              },
            ]),
          ),
        ).toMatchObject({ status: 'committed' });
      };

      await add('disabled-effect', 'aout1 opcodeThatIsUnavailable ain1\naout2 = ain2', false);
      await expectRevision(3n);

      const filterCode = 'aout1 butterlp ain1, 800\naout2 butterlp ain2, 800';
      if (profile === 'whole-CSD Score') {
        // The stock Csound check distinguishes a prohibited live install from
        // genuinely invalid authored code.
        const stock = project.read().data!.historyCopy();
        const filter = new Effect();
        filter.setCode(filterCode);
        stock.getMixer().getMaster().getPreEffects().push(filter);
        const csdPath = join(directory, 'valid-stock-filter.csd');
        await writeFile(csdPath, stock.toDiskCSD());
        expect(
          await runtime.executeCsound({
            kind: 'performance',
            operationId: 'live-mixer-valid-stock-filter',
            args: ['-n', '-d', '-m0', csdPath],
            cwd: directory,
          }),
        ).toMatchObject({ state: 'completed', exitCode: 0 });
      }
      expect(await client.getMixerRevisionStatus()).toMatchObject({
        ok: true,
        status: { cold: false },
      });
      await add('cold-filter', filterCode);
      await vi.waitFor(() => expect(issues.at(-1)?.owners).toContain('cold-filter'));
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Duplicate Mixer Effect', [
            {
              mixer: {
                type: 'duplicateChainEntry',
                channelId: masterId,
                chain: 'pre',
                entryId: 'cold-filter',
                newEntryId: 'cold-filter-copy',
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await add('rejected-effect', 'aout1 opcodeThatIsUnavailable ain1\naout2 = ain2');
      expect(
        project
          .read()
          .data!.getMixer()
          .getMaster()
          .getPreEffects()
          .map((entry) => getMixerEntrySnapshotId(entry)),
      ).toEqual(['disabled-effect', 'cold-filter', 'cold-filter-copy', 'rejected-effect']);
      expect(await client.getMixerRevisionStatus()).toMatchObject({
        ok: true,
        status: { audibleRevision: 3n },
      });

      // The valid warm owner can still move independently of the deferred chain.
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, 'Move Mixer Effect', [
            {
              mixer: {
                type: 'moveChainEntryAcrossChains',
                fromChannelId: masterId,
                fromChain: 'post',
                entryId: effectId,
                toChannelId: masterId,
                toChain: 'pre',
              },
            },
          ]),
        ),
      ).toMatchObject({ status: 'committed' });
      await vi.waitFor(async () => {
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          ok: true,
          status: { audibleRevision: 4n },
        });
      });
      expect(issues.at(-1)?.owners).toContain('cold-filter');
      expect(bridge.getActiveSession()).toBe(session);
      if (profile === 'Always On parked') {
        expect(await shared.stop()).toBe(true);
        expect(bridge.getActiveSession()).toBe(session);
        expect(await shared.command({ ...shared.status().fence!, type: 'audio-off' })).toEqual({
          ok: true,
        });
        expect(bridge.getActiveSession()).toBeNull();
        expect(issues.at(-1)?.detail).toBeNull();
      }
    } finally {
      finishPreparation?.();
      standalone.reset();
      await shared.dispose();
      await bridge.stopEngine(false);
      await media.dispose();
      vi.unstubAllEnvs();
      clearSettingsCache();
      if (!captureRoot) await rm(directory, { force: true, recursive: true });
    }
  },
  30_000,
);

it
  .runIf(requireColdMixer)
  .each([
    'correcting its definition',
    'cutting the anchor',
    'choosing a valid sample',
    'queueing three rapid moves',
  ] as const)(
  'sounds the authored order after %s',
  async (resolution) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const captureRoot = process.env.BLUE_LIVE_MIXER_TEST_CAPTURE_ROOT;
    if (captureRoot) await mkdir(captureRoot, { recursive: true });
    const directory = await mkdtemp(join(captureRoot ?? tmpdir(), 'blue-mixer-dependent-move-'));
    const pcmPath = join(directory, 'native.bluemast');
    const editsPath = join(directory, 'edits.jsonl');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', editsPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    if (resolution === 'queueing three rapid moves') useFixedMixerPeer(runtime);
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const data = new BlueData();
    const properties = data.getProjectProperties();
    properties.sampleRate = properties.diskSampleRate = '48000';
    properties.ksmps = properties.diskKsmps = '64';
    properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
    const voice = new GenericInstrument();
    voice.setText('aVoice poscil 0.12, 350\nblueMixerOut aVoice, aVoice');
    data.getArrangement().addInstrumentWithId(voice, '1');
    data.getGlobalOrcSco().setGlobalSco('i 1 0 4');
    const mixer = data.getMixer();
    mixer.setEnabled(true);
    reconcileMixerWithArrangement(data);
    const master = mixer.getMaster();
    const masterId = getMixerChannelSnapshotId(master);
    const effect = (name: string, code: string) => {
      const effect = new Effect();
      effect.setName(name);
      effect.setCode(`${code}\naout2 = ain2`);
      return effect;
    };
    const a = effect('A', 'aout1 = ain1 * 0.5');
    const b = effect('B', 'aout1 = ain1 * ain1');
    const c = effect('C', 'aout1 = ain1 - 0.01');
    const removeAnchor = resolution === 'cutting the anchor';
    const recoverFile = resolution === 'choosing a valid sample';
    const rapidMoves = resolution === 'queueing three rapid moves';
    const sampleEffect = (fileName: string) => {
      const x = effect(
        'X',
        'aSample diskin2 <samplePath>, 1, 0, 1\naout1 = ain1 * 0.8 + aSample * 0.1',
      );
      const selector = new BSBFileSelector();
      selector.objectName = 'samplePath';
      selector.fileName = fileName;
      x.getGraphicInterface().getRootGroup().addChild(selector);
      return x;
    };
    const x = recoverFile ? sampleEffect('present.wav') : effect('X', 'aout1 = ain1 * 0.8');
    master.getPreEffects().push(a, b, c);
    const ids = [a, b, c].map((entry) => getMixerEntrySnapshotId(entry));
    ensureMixerEditorIdentities(data);
    const base = data.historyCopy();

    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const reconciliation = new ProjectRuntimeReconciliation({
      onLiveMixerCommit: (commit) => reconcileLiveMixerCommit(bridge, () => project.read(), commit),
    });
    const history = new ProjectHistory({ session: project, reconciliation });
    const context = new MockHistoryContext('dependent-mixer-move');
    const commit = async (label: string, patch: MixerPatch) => {
      const result = await history.commit(
        context.nextCommitRequest(documentId, project.read().revision, label, [{ mixer: patch }]),
      );
      if (result.status !== 'committed' || !result.receipt)
        throw new Error(`Could not commit ${label}`);
      return result.receipt;
    };
    const move = (id: string, from: number, to: number) =>
      commit('Reorder Mixer Effect', {
        type: 'reorderChainEntry',
        channelId: masterId,
        chain: 'pre',
        entryId: id,
        from,
        to,
      });
    const issues: LiveMixerIssue[] = [];
    try {
      if (recoverFile) {
        const sample = buildWavBytes(1, 48000, 16, 64);
        const pcm = new DataView(sample.buffer, sample.byteOffset, sample.byteLength);
        for (let i = 0; i < 64; i++) pcm.setInt16(44 + i * 2, 1000 + 32 * i, true);
        await writeFile(join(directory, 'present.wav'), sample);
      }
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      const startup = liveMixerStartup(
        render.liveMixer,
        documentId,
        initial.revision,
        (issue) => issues.push(issue),
        data,
      );
      expect(
        await bridge.playCSD(
          render.csdText,
          render.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          undefined,
          undefined,
          startup,
        ),
      ).toMatchObject({ ok: true });
      const session = bridge.getActiveSession();
      const client = bridge.getClient()!;
      const invalid = recoverFile
        ? sampleEffect('missing.wav')
        : effect('X', 'aout1 delay ain1, -1');
      await commit('Add Mixer Effect', {
        type: 'addEffectFromLibrary',
        channelId: masterId,
        chain: 'pre',
        entryId: 'X',
        libraryEffectId: '__new__',
        effectXml: invalid.saveAsXML().toXml(),
      });
      await vi.waitFor(
        () => expect(issues.at(-1)).toMatchObject({ owners: ['X'], detail: expect.any(String) }),
        { timeout: coldReplyTimeout },
      );
      if (rapidMoves) {
        const ready = createDeferred<void>();
        const release = createDeferred<void>();
        const prepare = client.prepareMixerRevision.bind(client);
        vi.spyOn(client, 'prepareMixerRevision').mockImplementationOnce(async (candidate) => {
          const prepared = await prepare(candidate);
          ready.resolve(undefined);
          await release.promise;
          return prepared;
        });
        const cancel = vi.spyOn(client, 'cancelMixerRevision');
        try {
          await move(ids[0]!, 0, 1);
          await ready.promise;
          await move(ids[2]!, 2, 1);
          await move(ids[0]!, 2, 1);
        } finally {
          release.resolve(undefined);
        }
        await vi.waitFor(() => expect(cancel).toHaveBeenCalledOnce(), {
          timeout: coldReplyTimeout,
        });
        expect(
          project
            .read()
            .data!.getMixer()
            .getMaster()
            .getPreEffects()
            .map((entry) => getMixerEntrySnapshotId(entry)),
        ).toEqual([ids[1], ids[0], ids[2], 'X']);
      } else {
        await move(ids[1]!, 1, 2);
        expect(await client.getMixerRevisionStatus()).toMatchObject({
          status: { audibleRevision: 0n },
        });
      }
      if (removeAnchor) {
        const library = createHistoryLibraryAdapter({ session: project, history });
        const source = {
          scope: 'projectOwned' as const,
          libraryType: 'effect' as const,
          projectSessionId: project.read().sessionId,
          locator: {
            kind: 'effect' as const,
            entryId: 'X',
            channelId: masterId,
            chain: 'pre' as const,
          },
        };
        await library.deleteProjectItem(
          source,
          library.previewDelete(source).confirmationToken,
          'cut',
        );
        expect(history.read().undoLabel).toBe('Cut Mixer Effect');
      } else if (recoverFile) {
        const selector = findMixerEffect(project.read().data!, 'X')!
          .entry.getGraphicInterface()
          .getRootGroup()
          .getChildren()[0]!;
        const widgetId = getBsbWidgetSnapshotId(selector);
        if (!widgetId) throw new Error('The refused sample selector has no widget identity.');
        const editor = createSecondaryEditorCoordinator({
          getCurrentData: () => project.read().data,
          getCurrentProjectRevision: () => project.read().revision,
          getCurrentProjectSessionId: () => project.read().sessionId,
          getEngineBridge: () => bridge,
          isBlueLiveRunning: () => false,
          syncEngineWithProjectPatch: async () => {},
          commitProjectDocumentPatchBatch: (patches, metadata) =>
            commit(metadata?.label ?? 'Update Effect', patches[0]!.mixer!),
        });
        const projectRef = { channelId: masterId, chain: 'pre' as const, entryId: 'X' };
        expect(
          await editor.applyProjectEffectEditorPatch({
            ownerType: 'project',
            effectId: 'X',
            projectRef,
            patch: {
              bsbInterface: {
                type: 'updateWidgetProperties',
                widgetId,
                properties: { fileName: 'present.wav' },
              },
            },
          }),
        ).toMatchObject({ projectRef });
      } else if (!rapidMoves) {
        await commit('Correct Mixer Effect', {
          type: 'updateEffect',
          channelId: masterId,
          chain: 'pre',
          entryId: 'X',
          patch: { code: x.getCode() },
        });
      }
      await vi.waitFor(
        async () => {
          const status = await client.getMixerRevisionStatus();
          expect(status).toMatchObject({
            status: {
              audibleRevision: rapidMoves ? 3n : removeAnchor ? 1n : 2n,
              snapshot: { activeOwners: removeAnchor || rapidMoves ? 3 : 4 },
            },
          });
          if (!status.ok) throw new Error(status.message);
          expect(status.status.frame).toBeGreaterThan(
            status.status.snapshot!.lastApplied!.sampleFrame + 1024n,
          );
          if (rapidMoves) {
            expect(status.status.snapshot!.lastApplied!.desiredRevision).toBe(
              BigInt(project.read().revision),
            );
            expect(issues.at(-1)).toMatchObject({ owners: ['X'], detail: expect.any(String) });
          } else {
            expect(issues.at(-1)?.detail).toBeNull();
          }
        },
        { timeout: coldReplyTimeout },
      );
      expect(bridge.getActiveSession()).toBe(session);
      await bridge.stopEngine(false);

      const edits = (await readFile(editsPath, 'utf8'))
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line) as LiveMixerDeviceEdit);
      const applied = edits.filter(({ outcome }) => outcome === 'applied');
      const expected = rapidMoves
        ? [
            [1, 0, 2],
            [1, 2, 0],
            [1, 0, 2],
          ]
        : removeAnchor
          ? [[0, 2, 1]]
          : [
              [0, 1, 2, 3],
              [0, 2, 1, 3],
            ];
      const ownerIds = [...ids, 'X'];
      expect(
        applied.map(({ chains, owners }) =>
          chains
            .find((row) => row.length === expected[0]!.length)
            ?.map((token) => owners.find((owner) => owner.token === token)?.id),
        ),
      ).toEqual(expected.map((row) => row.map((index) => ownerIds[index])));
      const snapshots = expected.map((row) => {
        const snapshot = base.historyCopy().getMixer();
        const chain = snapshot.getMaster().getPreEffects();
        const effects = [...chain, x];
        chain.splice(0, chain.length, ...row.map((index) => effects[index]!));
        return snapshot;
      });
      const timeline = applied.map((edit, i) => ({
        frame: Number(edit.sampleFrame),
        order: edit.order,
        mixer: snapshots[i]!,
      }));
      const capture = masterFile(pcmPath, 48000);
      for (const omitMove of [false, true]) {
        const csdPath = join(directory, `anchor-${omitMove}.csd`);
        const wavPath = join(directory, `anchor-${omitMove}.wav`);
        await writeFile(
          csdPath,
          buildLiveMixerReference(base, omitMove ? timeline.slice(0, -1) : timeline),
        );
        expect(
          await runtime.executeCsound({
            kind: 'performance',
            operationId: `waiting-move-${omitMove}`,
            args: ['-d', '-m0', '--format=wav:double', '-o', wavPath, csdPath],
            cwd: directory,
          }),
        ).toMatchObject({ state: 'completed', exitCode: 0 });
        const { samples } = decodeWavFile(wavPath);
        const mismatch = capture.samples.findIndex((sample, index) => sample !== samples[index]);
        if (omitMove) {
          const frame = timeline.at(-1)!.frame;
          expect(mismatch).toBeGreaterThanOrEqual(frame * 2);
          expect(mismatch).toBeLessThan((frame + 64) * 2);
        } else expect(mismatch).toBe(-1);
      }
    } finally {
      await bridge.stopEngine(false);
      vi.unstubAllEnvs();
      clearSettingsCache();
      if (!captureRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  15_000,
);

const ringingMixerTimeout = 15_000;

function makeRingingMixerProject(withPost: boolean) {
  const data = new BlueData();
  const properties = data.getProjectProperties();
  properties.sampleRate = properties.diskSampleRate = '48000';
  properties.ksmps = properties.diskKsmps = '64';
  properties.useZeroDbFS = properties.diskUseZeroDbFS = true;
  const voice = new GenericInstrument();
  voice.setText('aVoice poscil 0.12, 350\nblueMixerOut aVoice, aVoice');
  data.getArrangement().addInstrumentWithId(voice, '1');
  // A four-second score can close the engine before even one cold reply
  // expires. Keep the voice sounding until the test explicitly stops playback.
  data.getGlobalOrcSco().setGlobalSco(`i 1 0 ${Math.ceil(ringingMixerTimeout / 1000) + 1}`);
  const mixer = data.getMixer();
  mixer.setEnabled(true);
  reconcileMixerWithArrangement(data);
  const master = mixer.getMaster();
  const names = withPost ? ['A', 'B', 'C', 'D', 'E'] : ['A', 'B', 'C'];
  for (const [i, id] of names.entries()) {
    const effect = new Effect();
    effect.setName(id);
    effect.setCode(
      [
        'aMemory init 0',
        'aFeed = ain1 + 0.75 * aMemory',
        `aMemory delay aFeed, ${0.034 + i * 0.011}`,
        `aout1 = ${i === 1 ? 'ain1 * ain1' : 'ain1 * 0.8'} + aMemory * 0.25`,
        'aout2 = ain2',
      ].join('\n'),
    );
    (i < 3 ? master.getPreEffects() : master.getPostEffects()).push(effect);
    getMixerEntrySnapshotId(effect, id);
  }
  ensureMixerEditorIdentities(data);
  return { data, master };
}

it.runIf(requireColdMixer).each([
  ['first removal', 0, 'after', 'remove', null],
  ['middle removal', 1, 'after', 'remove', null],
  ['last removal', 2, 'after', 'remove', null],
  ['removal after the refused effect', 1, 'before', 'remove', null],
  ['removal on a separate chain', 1, 'other', 'remove', null],
  ['move to Post', 1, 'after', 'move', null],
  ['reorder in Pre', 1, 'after', 'reorder', null],
  ['removal while a reorder waits in Pre', 0, 'after', 'remove', 'same'],
  ['removal while a move into Pre waits', 0, 'after', 'remove', 'incoming'],
  ['removal while a move out of Pre waits', 0, 'after', 'remove', 'outgoing'],
  ['removal while a reorder waits in Post', 0, 'after', 'remove', 'independent'],
  ['removal of the owner waiting to reorder', 0, 'after', 'remove', 'own-reorder'],
  ['removal of the owner waiting to cross chains', 0, 'after', 'remove', 'own-cross'],
  ['accepted move of the owner waiting to reorder', 0, 'after', 'move', 'own-reorder'],
] as const)(
  'restores the heard placement on Undo and Redo of %s',
  async (_label, position, relation, action, waiting) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const captureRoot = process.env.BLUE_LIVE_MIXER_TEST_CAPTURE_ROOT;
    if (captureRoot) await mkdir(captureRoot, { recursive: true });
    const directory = await mkdtemp(join(captureRoot ?? tmpdir(), 'blue-mixer-heard-undo-'));
    const pcmPath = join(directory, 'native.bluemast');
    const editsPath = join(directory, 'edits.jsonl');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', editsPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const { data, master } = makeRingingMixerProject(Boolean(waiting));
    const channelId = getMixerChannelSnapshotId(master);
    const initialPost = waiting ? [3, 4] : [];
    const baseline = data.historyCopy();
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const runtimeCommit = vi.fn((request: Parameters<typeof reconcileLiveMixerCommit>[2]) =>
      reconcileLiveMixerCommit(bridge, () => project.read(), request),
    );
    const history = new ProjectHistory({
      session: project,
      reconciliation: new ProjectRuntimeReconciliation({ onLiveMixerCommit: runtimeCommit }),
    });
    const context = new MockHistoryContext('heard-mixer-undo');
    const commit = async (label: string, patch: MixerPatch) => {
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, label, [{ mixer: patch }]),
        ),
      ).toMatchObject({ status: 'committed' });
    };
    const issues: LiveMixerIssue[] = [];
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      const startup = liveMixerStartup(
        render.liveMixer,
        documentId,
        initial.revision,
        (issue) => issues.push(issue),
        data,
      );
      expect(
        await bridge.playCSD(
          render.csdText,
          render.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          undefined,
          undefined,
          startup,
        ),
      ).toMatchObject({ ok: true });
      const session = bridge.getActiveSession();
      const client = bridge.getClient()!;
      const pre = startup!.endpoint.findIndex(
        ({ key }) => key === `${master.getRuntimeIdentity()}:pre`,
      );
      const post = startup!.endpoint.findIndex(
        ({ key }) => key === `${master.getRuntimeIdentity()}:post`,
      );
      expect([pre, post].every((i) => i >= 0)).toBe(true);
      const reject = async (id: string, chain: 'pre' | 'post', insertIndex: number) => {
        const invalid = new Effect();
        invalid.setName(id);
        invalid.setCode('aout1 delay ain1, -1\naout2 = ain2');
        await commit('Add Mixer Effect', {
          type: 'addEffectFromLibrary',
          channelId,
          chain,
          insertIndex,
          entryId: id,
          libraryEffectId: '__new__',
          effectXml: invalid.saveAsXML().toXml(),
        });
      };
      const refusedChain = relation === 'other' || waiting === 'own-cross' ? 'post' : 'pre';
      const refusedIndex =
        relation === 'other'
          ? 0
          : waiting === 'own-reorder'
            ? 2
            : position + (relation === 'before' ? 0 : 1);
      await reject('X', refusedChain, refusedIndex);
      await vi.waitFor(() => expect(issues.at(-1)).toMatchObject({ owners: ['X'] }), {
        timeout: coldReplyTimeout,
      });
      const hasY = waiting === 'outgoing' || waiting === 'independent';
      if (hasY) await reject('Y', 'post', 2);
      if (waiting === 'incoming' || waiting === 'outgoing' || waiting === 'own-cross') {
        const incoming = waiting === 'incoming';
        await commit('Move Mixer Effect', {
          type: 'moveChainEntryAcrossChains',
          fromChannelId: channelId,
          fromChain: incoming ? 'post' : 'pre',
          toChannelId: channelId,
          toChain: incoming ? 'pre' : 'post',
          entryId: incoming ? 'D' : waiting === 'own-cross' ? 'A' : 'C',
          index: waiting === 'outgoing' ? 2 : 1,
        });
      } else if (waiting) {
        const inPost = waiting === 'independent';
        await commit('Reorder Mixer Effect', {
          type: 'reorderChainEntry',
          channelId,
          chain: inPost ? 'post' : 'pre',
          entryId: inPost ? 'D' : waiting === 'same' ? 'C' : 'A',
          from: waiting === 'same' ? 3 : 0,
          to: 1,
        });
      }
      const refusedState = project.read().stateId;
      const slots = [0, 1, 2];
      const entryId = ['A', 'B', 'C'][position]!;
      const changedPre = slots.filter((i) => i !== position);
      const changedPost = action === 'move' ? [position, ...initialPost] : initialPost;
      if (action === 'reorder') changedPre.push(position);
      const waitUntilAudible = (
        audibleRevision: bigint,
        preRow: number[],
        postRow: number[],
        elapsed = 1024n,
        affected: string[] = ['X'],
        coldOwned = 0,
      ) =>
        vi.waitFor(
          async () => {
            const observed = await client.getMixerRevisionStatus();
            if (!observed.ok) throw new Error(observed.message);
            const { snapshot, frame } = observed.status;
            expect(observed.status).toMatchObject({
              ready: true,
              audibleRevision,
              draining: 0,
              coldOwned,
            });
            expect([snapshot!.chains[pre], snapshot!.chains[post]]).toEqual([preRow, postRow]);
            expect(frame).toBeGreaterThan(snapshot!.lastApplied!.sampleFrame + elapsed);
            expect(issues.at(-1)).toMatchObject({
              owners: affected,
              detail: affected.length ? expect.any(String) : null,
            });
            expect(bridge.getActiveSession()).toBe(session);
          },
          { timeout: coldReplyTimeout },
        );
      if (action === 'move')
        await commit('Move Mixer Effect', {
          type: 'moveChainEntryAcrossChains',
          fromChannelId: channelId,
          fromChain: 'pre',
          toChannelId: channelId,
          toChain: 'post',
          entryId,
          index: 0,
        });
      else if (action === 'reorder')
        await commit('Reorder Mixer Effect', {
          type: 'reorderChainEntry',
          channelId,
          chain: 'pre',
          entryId,
          from: position,
          to: 3,
        });
      else
        await commit('Remove Mixer Effect', {
          type: 'removeChainEntry',
          channelId,
          chain: waiting === 'own-cross' ? 'post' : 'pre',
          entryId,
        });
      const changedState = project.read().stateId;
      await waitUntilAudible(1n, changedPre, changedPost);
      expect(
        await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed', stateId: refusedState });
      expect(runtimeCommit.mock.lastCall?.[0].mixerHistory).toMatchObject({
        beforeStateId: changedState,
        afterStateId: refusedState,
        replay: true,
        retainedStateIds: expect.arrayContaining([refusedState, changedState]),
      });
      // Let the restored feedback delay refill before Redo so the preserved
      // processor comparison can isolate Undo from the next edit.
      const restoredRack = Number(action === 'remove');
      await waitUntilAudible(2n, slots, initialPost, 4096n, ['X'], restoredRack);
      expect(
        await history.redo(context.nextRedoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed', stateId: changedState });
      await waitUntilAudible(3n, changedPre, changedPost);
      const expectedRows = [
        [changedPre, changedPost],
        [slots, initialPost],
        [changedPre, changedPost],
      ];
      const corrected = new Map<number, Effect>();
      if (waiting) {
        expect(
          await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
        ).toMatchObject({ status: 'committed', stateId: refusedState });
        await waitUntilAudible(4n, slots, initialPost, 1024n, ['X'], restoredRack);
        expectedRows.push([slots, initialPost]);

        const correct = async (id: string, chain: 'pre' | 'post', token: number) => {
          await commit('Correct Mixer Effect', {
            type: 'updateEffect',
            channelId,
            chain,
            entryId: id,
            patch: { code: `aout1 = ain1 * ${id === 'X' ? '0.875' : '0.625'}\naout2 = ain2` },
          });
          const current = project.read().data!.getMixer().getMaster();
          const row = chain === 'pre' ? current.getPreEffects() : current.getPostEffects();
          corrected.set(
            token,
            row.find(
              (entry): entry is Effect => entry instanceof Effect && entry.getName() === id,
            )!,
          );
        };
        const orders = {
          same: { admitted: [[0, 5, 1, 2], initialPost], final: [[0, 2, 5, 1], initialPost] },
          incoming: { admitted: [[0, 5, 1, 2], initialPost], final: [[0, 3, 5, 1, 2], [4]] },
          outgoing: {
            admitted: [[0, 5, 1, 2], initialPost],
            final: [
              [0, 5, 1],
              [3, 4, 2, 6],
            ],
          },
          independent: {
            admitted: [[0, 5, 1, 2], initialPost],
            final: [
              [0, 5, 1, 2],
              [4, 3, 6],
            ],
          },
          'own-cross': {
            admitted: [
              [0, 1, 2],
              [3, 5, 4],
            ],
            final: [
              [1, 2],
              [3, 0, 5, 4],
            ],
          },
          'own-reorder': {
            admitted: [[0, 1, 5, 2], initialPost],
            final: [[1, 0, 5, 2], initialPost],
          },
        };
        const { admitted, final } = orders[waiting];
        await correct('X', refusedChain, 5);
        expectedRows.push(admitted);
        if (hasY) {
          await waitUntilAudible(5n, [0, 5, 1, 2], initialPost, 1024n, ['Y'], restoredRack + 1);
          await correct('Y', 'post', 6);
          expectedRows.push([
            [0, 5, 1, 2],
            [3, 4, 6],
          ]);
        }
        expectedRows.push(final);
        await waitUntilAudible(
          BigInt(expectedRows.length),
          final[0]!,
          final[1]!,
          1024n,
          [],
          restoredRack + (hasY ? 2 : 1),
        );
      }
      await bridge.stopEngine(false);

      const edits = (await readFile(editsPath, 'utf8'))
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line) as LiveMixerDeviceEdit);
      const adopted = edits.filter(({ outcome }) => outcome === 'applied');
      expect(adopted.map(({ chains }) => [chains[pre], chains[post]])).toEqual(expectedRows);
      const referenceMixer = ([preRow, postRow]: number[][]) => {
        const mix = baseline.historyCopy().getMixer();
        const output = mix.getMaster();
        const pre = output.getPreEffects();
        const post = output.getPostEffects();
        const warm = [...pre, ...post];
        const effect = (id: number) => warm[id] ?? corrected.get(id)!;
        pre.splice(0, pre.length, ...preRow!.map(effect));
        post.splice(0, post.length, ...postRow!.map(effect));
        return mix;
      };
      const timeline = adopted.map(({ sampleFrame, order }, index) => ({
        frame: Number(sampleFrame),
        order,
        mixer: referenceMixer(expectedRows[index]!),
      }));
      const capture = masterFile(pcmPath, 48000);
      const renderReference = async (name: string, actions: typeof timeline) => {
        const csd = join(directory, `${name}.csd`);
        const wave = join(directory, `${name}.wav`);
        await writeFile(csd, buildLiveMixerReference(baseline, actions));
        expect(
          await runtime.executeCsound({
            kind: 'performance',
            operationId: `heard-undo-${name}`,
            args: ['-d', '-m0', '--format=wav:double', '-o', wave, csd],
            cwd: directory,
          }),
        ).toMatchObject({ state: 'completed', exitCode: 0 });
        return decodeWavFile(wave).samples;
      };
      const exact = await renderReference('exact', timeline);
      expect(capture.samples.findIndex((sample, i) => sample !== exact[i])).toBe(-1);
      if (action === 'remove' && relation === 'after') {
        const bypassed = baseline.historyCopy().getMixer();
        const row = bypassed.getMaster().getPreEffects();
        (row[position] as Effect).setEnabled(false);
        const wrong = await renderReference('preserved-on-undo', [
          { ...timeline[0]!, mixer: bypassed },
          ...timeline.slice(1),
        ]);
        const mismatch = Math.floor(
          capture.samples.findIndex((sample, i) => sample !== wrong[i]) / 2,
        );
        expect(mismatch).toBeGreaterThanOrEqual(timeline[1]!.frame);
        expect(mismatch).toBeLessThan(timeline[2]!.frame);
      }
    } finally {
      await bridge.stopEngine(false);
      vi.unstubAllEnvs();
      clearSettingsCache();
      if (!captureRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  ringingMixerTimeout,
);

it.runIf(requireColdMixer).each([
  ['Remove supersedes a waiting move through correction', 'remove', 'correct'],
  ['Cut supersedes a waiting move through anchor removal', 'cut', 'delete'],
  ['Add waits for the mover instead of its old position', 'add', 'correct'],
  ['Paste waits for the mover and publishes the full group', 'paste', 'delete'],
  ['cross-chain Move waits for the mover instead of its old position', 'cross', 'correct'],
  ['initializer repair follows an independently moved successor', 'add', 'initialize'],
] as const)(
  'preserves dependent Mixer order when %s',
  async (_label, operation, recovery) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const captureRoot = process.env.BLUE_LIVE_MIXER_TEST_CAPTURE_ROOT;
    if (captureRoot) await mkdir(captureRoot, { recursive: true });
    const directory = await mkdtemp(join(captureRoot ?? tmpdir(), 'blue-mixer-dependent-order-'));
    const pcmPath = join(directory, 'native.bluemast');
    const editsPath = join(directory, 'edits.jsonl');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    vi.stubEnv('BLUE_LIVE_MIXER_EDITS_PATH', editsPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const { data, master } = makeRingingMixerProject(true);
    const baseline = data.historyCopy();
    const channelId = getMixerChannelSnapshotId(master);
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const history = new ProjectHistory({
      session: project,
      reconciliation: new ProjectRuntimeReconciliation({
        onLiveMixerCommit: (request) =>
          reconcileLiveMixerCommit(bridge, () => project.read(), request),
      }),
    });
    const context = new MockHistoryContext('dependent-mixer-order');
    const issues: LiveMixerIssue[] = [];
    const commit = async (label: string, patch: MixerPatch) => {
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, label, [{ mixer: patch }]),
        ),
      ).toMatchObject({ status: 'committed' });
    };
    const add = async (
      id: string,
      chain: 'pre' | 'post',
      insertIndex: number,
      code: string,
      fileName?: string,
    ) => {
      const effect = new Effect();
      effect.setName(id);
      effect.setCode(code);
      if (fileName) {
        const selector = new BSBFileSelector();
        selector.objectName = 'samplePath';
        selector.fileName = fileName;
        effect.getGraphicInterface().getRootGroup().addChild(selector);
      }
      await commit('Add Mixer Effect', {
        type: 'addEffectFromLibrary',
        channelId,
        chain,
        insertIndex,
        entryId: id,
        libraryEffectId: '__new__',
        effectXml: effect.saveAsXML().toXml(),
      });
    };
    const move = (
      entryId: string,
      fromChain: 'pre' | 'post',
      toChain: 'pre' | 'post',
      index: number,
    ) =>
      commit('Move Mixer Effect', {
        type: 'moveChainEntryAcrossChains',
        fromChannelId: channelId,
        toChannelId: channelId,
        fromChain,
        toChain,
        entryId,
        index,
      });
    const remove = (entryId: string, chain: 'pre' | 'post') =>
      commit('Remove Mixer Effect', { type: 'removeChainEntry', channelId, chain, entryId });
    const detach = operation === 'remove' || operation === 'cut';
    const anchorChain = detach ? 'post' : 'pre';
    const initialPre = ['A', 'B', 'C'];
    const initialPost = ['D', 'E'];
    const expected: [string[], string[]][] = [];
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      const startup = liveMixerStartup(
        render.liveMixer,
        documentId,
        initial.revision,
        (issue) => issues.push(issue),
        data,
      )!;
      expect(
        await bridge.playCSD(
          render.csdText,
          render.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          undefined,
          undefined,
          startup,
        ),
      ).toMatchObject({ ok: true });
      const session = bridge.getActiveSession();
      const client = bridge.getClient()!;
      const site = (chain: string) =>
        startup.endpoint.findIndex(({ key }) => key === `${master.getRuntimeIdentity()}:${chain}`);
      const pre = site('pre');
      const post = site('post');
      const waitForReceipt = async (warning: boolean) =>
        vi.waitFor(
          async () => {
            const observed = await client.getMixerRevisionStatus();
            if (!observed.ok) throw new Error(observed.message);
            expect(observed.status).toMatchObject({
              audibleRevision: BigInt(expected.length),
              draining: 0,
            });
            expect(observed.status.frame).toBeGreaterThan(
              observed.status.snapshot!.lastApplied!.sampleFrame + 1024n,
            );
            expect(issues.at(-1)).toMatchObject(
              warning
                ? { owners: ['X'], detail: expect.any(String) }
                : { owners: [], detail: null },
            );
          },
          { timeout: coldReplyTimeout },
        );

      if (recovery === 'initialize') {
        const sample = buildWavBytes(1, 48000, 16, 64);
        const pcm = new DataView(sample.buffer, sample.byteOffset, sample.byteLength);
        for (let frame = 0; frame < 64; frame += 1)
          pcm.setInt16(44 + frame * 2, 1000 + 32 * frame, true);
        await writeFile(join(directory, 'ready.wav'), sample);
        await add(
          'X',
          'pre',
          1,
          'aSample diskin2 <samplePath>, 1, 0, 1\naout1 = ain1 * 0.8 + aSample * 0.1\naout2 = ain2',
          'missing.wav',
        );
      } else {
        await add('X', anchorChain, detach ? 2 : 1, 'aout1 delay ain1, -1\naout2 = ain2');
      }
      await vi.waitFor(() => expect(issues.at(-1)).toMatchObject({ owners: ['X'] }), {
        timeout: coldReplyTimeout,
      });
      if (detach) {
        await move('C', 'pre', 'post', 2);
        await move('B', 'pre', 'post', 3);
        if (operation === 'cut') {
          const library = createHistoryLibraryAdapter({ session: project, history });
          const source = {
            scope: 'projectOwned' as const,
            libraryType: 'effect' as const,
            projectSessionId: project.read().sessionId,
            locator: { kind: 'effect' as const, entryId: 'C', channelId, chain: 'post' as const },
          };
          await library.deleteProjectItem(
            source,
            library.previewDelete(source).confirmationToken,
            'cut',
          );
          expect(history.read().undoLabel).toBe('Cut Mixer Effect');
        } else {
          await remove('C', 'post');
        }
        expected.push([['A', 'B'], initialPost]);
        await waitForReceipt(true);
        if (operation === 'remove') {
          expect(
            await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
          ).toMatchObject({ status: 'committed' });
          expected.push([initialPre, initialPost]);
          await waitForReceipt(true);
          expect(
            await history.redo(context.nextRedoRequest(documentId, project.read().revision)),
          ).toMatchObject({ status: 'committed' });
          expected.push([['A', 'B'], initialPost]);
          await waitForReceipt(true);
        }
        if (recovery === 'correct') {
          await commit('Correct Mixer Effect', {
            type: 'updateEffect',
            channelId,
            chain: 'post',
            entryId: 'X',
            patch: { code: 'aout1 = ain1 * 0.875\naout2 = ain2' },
          });
          expected.push(
            [
              ['A', 'B'],
              ['D', 'E', 'X'],
            ],
            [['A'], ['D', 'E', 'B', 'X']],
          );
        } else {
          await remove('X', 'post');
          expected.push([['A'], ['D', 'E', 'B']]);
        }
      } else {
        await commit('Reorder Mixer Effect', {
          type: 'reorderChainEntry',
          channelId,
          chain: 'pre',
          entryId: 'C',
          from: 3,
          to: 1,
        });
        if (operation === 'cross') await move('D', 'post', 'pre', 1);
        else if (operation === 'paste')
          await commit('Paste Mixer Effects', {
            type: 'pasteChainEntries',
            channelId,
            chain: 'pre',
            index: 1,
            payload: {
              sourceKind: 'project',
              entries: createMixerSnapshot(baseline.getMixer()).master.postChain,
            },
            newEntryIds: ['R', 'S'],
          });
        else await add('R', 'pre', 1, 'aout1 = tanh(ain1 * 0.9)\naout2 = ain2');
        await add('I', 'post', 2, 'aout1 = ain1 * 0.625\naout2 = ain2');
        const withIndependent = ['D', 'E', 'I'];
        expected.push([initialPre, withIndependent]);
        await waitForReceipt(true);
        if (recovery === 'initialize') {
          await move('B', 'pre', 'post', 3);
          const withMovedSuccessor = [...withIndependent, 'B'];
          expected.push([['A', 'C'], withMovedSuccessor]);
          await waitForReceipt(true);
          const selector = findMixerEffect(project.read().data!, 'X')!
            .entry.getGraphicInterface()
            .getRootGroup()
            .getChildren()[0]!;
          const widgetId = getBsbWidgetSnapshotId(selector);
          if (!widgetId) throw new Error('The refused sample selector has no widget identity.');
          await commit('Choose Sample', {
            type: 'updateEffect',
            channelId,
            chain: 'pre',
            entryId: 'X',
            patch: {
              bsbInterface: {
                type: 'updateWidgetProperties',
                widgetId,
                properties: { fileName: 'ready.wav' },
              },
            },
          });
          expected.push(
            [['A', 'C', 'X'], withMovedSuccessor],
            [['A', 'R', 'C', 'X'], withMovedSuccessor],
          );
        } else if (recovery === 'correct') {
          await commit('Correct Mixer Effect', {
            type: 'updateEffect',
            channelId,
            chain: 'pre',
            entryId: 'X',
            patch: { code: 'aout1 = ain1 * 0.875\naout2 = ain2' },
          });
          expected.push(
            [['A', 'X', 'B', 'C'], withIndependent],
            [['A', 'C', 'X', 'B'], withIndependent],
          );
          expected.push(
            operation === 'cross'
              ? [
                  ['A', 'D', 'C', 'X', 'B'],
                  ['E', 'I'],
                ]
              : [['A', 'R', 'C', 'X', 'B'], withIndependent],
          );
        } else {
          await remove('X', 'pre');
          expected.push(
            [['A', 'C', 'B'], withIndependent],
            [['A', 'R', 'S', 'C', 'B'], withIndependent],
          );
        }
      }
      await waitForReceipt(false);
      expect(bridge.getActiveSession()).toBe(session);
      await bridge.stopEngine(false);

      const edits = (await readFile(editsPath, 'utf8'))
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line) as LiveMixerDeviceEdit)
        .filter(({ outcome }) => outcome === 'applied');
      expect(
        edits.map(({ chains, owners }) =>
          [chains[pre], chains[post]].map((row) =>
            row!.map((token) => owners.find((owner) => owner.token === token)?.id),
          ),
        ),
      ).toEqual(expected);
      const timeline = edits.map(({ sampleFrame, order }, i) => {
        const mix = baseline.historyCopy().getMixer();
        const output = mix.getMaster();
        const warm = [...output.getPreEffects(), ...output.getPostEffects()];
        const effect = (id: string) =>
          warm.find((entry) => entry instanceof Effect && entry.getName() === id) ??
          findMixerEffect(project.read().data!, id)!.entry;
        const [pre, post] = expected[i]!;
        output.getPreEffects().splice(0, output.getPreEffects().length, ...pre.map(effect));
        output.getPostEffects().splice(0, output.getPostEffects().length, ...post.map(effect));
        return { frame: Number(sampleFrame), order, mixer: mix };
      });
      const csd = join(directory, 'reference.csd');
      const wave = join(directory, 'reference.wav');
      await writeFile(csd, buildLiveMixerReference(baseline, timeline));
      expect(
        await runtime.executeCsound({
          kind: 'performance',
          operationId: 'dependent-mixer-reference',
          cwd: directory,
          args: ['-d', '-m0', '--format=wav:double', '-o', wave, csd],
        }),
      ).toMatchObject({ state: 'completed', exitCode: 0 });
      const capture = masterFile(pcmPath, 48000);
      const reference = decodeWavFile(wave);
      expect(capture.samples.findIndex((sample, i) => sample !== reference.samples[i])).toBe(-1);
    } finally {
      await bridge.stopEngine(false);
      vi.unstubAllEnvs();
      clearSettingsCache();
      if (!captureRoot) await rm(directory, { recursive: true, force: true });
    }
  },
  ringingMixerTimeout,
);

it.runIf(requireColdMixer).each([
  ['normal delivery', 'survivor', null],
  ['a lost receipt', 'survivor', null],
  ['a lost receipt and refused control write', 'survivor', 'transport'],
  ['a cold Add with a full control queue', 'cold', 'capacity'],
  ['a warm Undo with a refused control write', 'warm', 'transport'],
] as const)(
  'keeps a live processor’s numeric and file controls through %s',
  async (delivery, owner, refusal) => {
    if (!enginePath || !existsSync(enginePath))
      throw new Error('Set BLUE_ENGINE_PATH to a live-mixer sidecar.');
    const directory = await mkdtemp(join(tmpdir(), 'blue-mixer-control-recovery-'));
    const pcmPath = join(directory, 'native.bluemast');
    vi.stubEnv('BLUE_LIVE_MIXER_CAPTURE_PATH', pcmPath);
    setSettingsFilePathForTesting(join(directory, 'settings.json'));
    clearSettingsCache();
    const runtime = new EngineRuntimeService({
      isPackaged: false,
      repoRoot: root,
      resourcesPath: root,
      getSettingsEnginePath: () => enginePath,
      getCsoundLibraryPath: () => process.env.CSOUND_LIBRARY_PATH ?? '',
    });
    useFixedMixerPeer(runtime);
    const bridge = new EngineBridge(window, enginePath, undefined, undefined, 'realtime', runtime);
    const { data, master } = makeRingingMixerProject(true);
    const channelId = getMixerChannelSnapshotId(master);
    const controlId = owner === 'cold' ? 'X' : 'A';
    const controlSlot = owner === 'cold' ? 5 : 0;
    const firstRevision = owner === 'warm' ? 2n : 1n;
    const effectA = master.getPreEffects()[0] as Effect;
    for (const effect of [...master.getPreEffects(), ...master.getPostEffects()]) {
      if (effect instanceof Effect && effect !== effectA)
        effect.setCode('aout1 = ain1\naout2 = ain2');
    }
    effectA.setCode(
      [
        ...(owner !== 'cold'
          ? ['aMemory init 0', 'aFeed = ain2 + 0.95 * aMemory', 'aMemory delay aFeed, 0.031']
          : []),
        'kDiff strcmpk <filePath>, "new.wav"',
        'kFile = (kDiff == 0 ? 0.5 : 1)',
        `aout1 = ${owner === 'cold' ? 'ain2' : 'aMemory'} * <gain> * kFile`,
        'aout2 = ain2',
      ].join('\n'),
    );
    const slider = new BSBHSlider();
    slider.id = 'slider';
    slider.objectName = 'gain';
    slider.minimum = 0;
    slider.maximum = 1;
    slider.setValue(0.2);
    const selector = new BSBFileSelector();
    selector.id = 'selector';
    selector.objectName = 'filePath';
    selector.fileName = 'old.wav';
    effectA.getGraphicInterface().getRootGroup().addChild(slider);
    effectA.getGraphicInterface().getRootGroup().addChild(selector);
    const gain = new Parameter();
    gain.setName('gain');
    gain.setUniqueId('gain-param');
    gain.setFixedValue(0.2);
    effectA.setParameters([gain]);
    ensureMixerEditorIdentities(data);
    const baseline = data.historyCopy();
    const project = new ProjectSession();
    const initial = project.replace(data, join(directory, 'project.blue'));
    const documentId = initial.documentId!;
    const issues: LiveMixerIssue[] = [];
    const history = new ProjectHistory({
      session: project,
      reconciliation: new ProjectRuntimeReconciliation({
        onLiveMixerCommit: (request) =>
          reconcileLiveMixerCommit(bridge, () => project.read(), request),
      }),
    });
    const context = new MockHistoryContext('mixer-control-recovery');
    const commit = async (label: string, patch: MixerPatch) => {
      expect(
        await history.commit(
          context.nextCommitRequest(documentId, project.read().revision, label, [{ mixer: patch }]),
        ),
      ).toMatchObject({ status: 'committed' });
    };
    const move = (entryId: string, fromChain: 'pre' | 'post', toChain: 'pre' | 'post') =>
      commit('Move Mixer Effect', {
        type: 'moveChainEntryAcrossChains',
        fromChannelId: channelId,
        toChannelId: channelId,
        fromChain,
        toChain,
        entryId,
        index: 0,
      });
    const update = (index: number, properties: { value: number } | { fileName: string }) => {
      const effect = findMixerEffect(project.read().data!, controlId)!.entry;
      const widget = effect.getGraphicInterface().getRootGroup().getChildren()[index]!;
      return commit('Update Effect', {
        type: 'updateEffect',
        channelId,
        chain: 'pre',
        entryId: controlId,
        patch: {
          bsbInterface: {
            type: 'updateWidgetProperties',
            widgetId: getBsbWidgetSnapshotId(widget)!,
            properties,
          },
        },
      });
    };
    try {
      expect(await bridge.probeLiveMixerRevisionSupport()).toBe(true);
      const render = data.toRealtimePlaybackCSD(
        undefined,
        false,
        undefined,
        bridge.getLiveMixerCompileOptions(),
      );
      const startup = liveMixerStartup(
        render.liveMixer,
        documentId,
        initial.revision,
        (issue) => issues.push(issue),
        data,
      );
      expect(
        await bridge.playCSD(
          render.csdText,
          render.parameters,
          undefined,
          directory,
          [...options],
          undefined,
          undefined,
          undefined,
          undefined,
          startup,
        ),
      ).toMatchObject({ ok: true });
      const session = bridge.getActiveSession();
      const client = bridge.getClient()!;
      const readNative = client.getMixerRevisionStatus.bind(client);
      const publish = client.publishMixerRevision.bind(client);
      const numeric = vi.spyOn(client, 'writeMixerNumber');
      const strings = vi.spyOn(client, 'writeMixerString');
      const recovering = delivery !== 'normal delivery';
      const stateAt = (revision: bigint) =>
        vi.waitFor(
          async () => {
            const result = await readNative();
            if (!result.ok) throw new Error(result.message);
            expect(result.status.audibleRevision).toBe(revision);
            return result.status.snapshot!.lastApplied!;
          },
          { timeout: coldReplyTimeout },
        );
      let removedAt = 0;
      let restoredAt = 0;
      if (owner === 'warm') {
        await commit('Remove Mixer Effect', {
          type: 'removeChainEntry',
          channelId,
          chain: 'pre',
          entryId: 'A',
        });
        removedAt = Number((await stateAt(1n)).sampleFrame);
      }
      let fenced = false;
      const status = vi
        .spyOn(client, 'getMixerRevisionStatus')
        .mockImplementation(() =>
          fenced
            ? Promise.resolve({ ok: false, message: 'Test transport omitted the status reply' })
            : readNative(),
        );
      if (recovering) {
        vi.spyOn(client, 'publishMixerRevision').mockImplementationOnce(async (...args) => {
          const actual = await publish(...args);
          expect(actual).toMatchObject({ ok: true });
          restoredAt = Number((await stateAt(firstRevision)).sampleFrame);
          fenced = true;
          return { ok: true, receipt: { outcome: 'unknown', audibleRevision: firstRevision } };
        });
      }
      if (owner === 'cold') {
        await commit('Add Mixer Effect', {
          type: 'addEffectFromLibrary',
          channelId,
          chain: 'pre',
          entryId: controlId,
          insertIndex: 3,
          libraryEffectId: '__new__',
          effectXml: effectA.saveAsXML().toXml(),
        });
      } else if (owner === 'warm') {
        expect(
          await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
        ).toMatchObject({ status: 'committed' });
      } else await move('C', 'pre', 'post');
      if (recovering) {
        await vi.waitFor(() => expect(issues.at(-1)?.detail).toContain('could not confirm'), {
          timeout: coldReplyTimeout,
        });
      } else {
        await stateAt(firstRevision);
      }
      numeric.mockClear();
      strings.mockClear();
      if (refusal === 'transport')
        numeric.mockResolvedValueOnce({
          ok: false,
          message: 'Test transport refused the first control write',
        });
      if (refusal === 'capacity')
        numeric.mockResolvedValueOnce({
          ok: true,
          receipt: { outcome: 'capacity', audibleRevision: firstRevision },
        });
      await update(0, { value: 0.8 });
      await update(1, { fileName: 'new.wav' });
      expect(
        await history.undo(context.nextUndoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      expect(
        await history.redo(context.nextRedoRequest(documentId, project.read().revision)),
      ).toMatchObject({ status: 'committed' });
      if (recovering) {
        await vi.waitFor(() => expect(status.mock.calls.length).toBeGreaterThan(1));
        expect(numeric).not.toHaveBeenCalled();
        expect(strings).not.toHaveBeenCalled();
      }
      fenced = false;
      await move('D', 'post', 'pre');
      await stateAt(firstRevision + 1n);
      await move('D', 'pre', 'post');
      const comparisonEnd = await vi.waitFor(
        async () => {
          const observed = await readNative();
          if (!observed.ok) throw new Error(observed.message);
          expect(observed.status.audibleRevision).toBe(firstRevision + 2n);
          const { frame, snapshot } = observed.status;
          expect(frame).toBeGreaterThan(snapshot!.lastApplied!.sampleFrame + 2048n);
          expect(numeric.mock.calls.at(-1)?.[0]).toMatchObject({ token: controlSlot, value: 0.8 });
          expect(strings.mock.calls.at(-1)?.[0]).toMatchObject({
            token: controlSlot,
            value: 'new.wav',
          });
          if (recovering) {
            expect(issues.at(-1)?.detail).toBeNull();
            expect(
              numeric.mock.calls.map(([write]) => [write.fence.baseRevision, write.value]),
            ).toEqual(
              refusal
                ? [
                    [firstRevision, 0.8],
                    [refusal === 'capacity' ? firstRevision : firstRevision + 1n, 0.8],
                  ]
                : [[firstRevision, 0.8]],
            );
            expect(
              strings.mock.calls.map(([write]) => [write.fence.baseRevision, write.value]),
            ).toEqual([[firstRevision, 'new.wav']]);
          }
          return Number(frame);
        },
        { timeout: coldReplyTimeout },
      );
      expect(bridge.getActiveSession()).toBe(session);
      await bridge.stopEngine(false);

      const confirmed = baseline.historyCopy();
      const referenceEffect = confirmed.getMixer().getMaster().getPreEffects()[0] as Effect;
      referenceEffect.getParameters()[0]!.setFixedValue(0.8);
      const widgets = referenceEffect.getGraphicInterface().getRootGroup().getChildren();
      (widgets[0] as BSBHSlider).setValue(0.8);
      (widgets[1] as BSBFileSelector).fileName = 'new.wav';
      const csd = join(directory, 'reference.csd');
      const wave = join(directory, 'reference.wav');
      if (owner === 'warm') {
        const removed = baseline.historyCopy().getMixer();
        removed.getMaster().getPreEffects().shift();
        await writeFile(
          csd,
          buildLiveMixerReference(baseline, [
            { frame: removedAt, order: 0, mixer: removed },
            { frame: restoredAt, order: 0, mixer: confirmed.getMixer() },
          ]),
        );
      } else await writeFile(csd, buildLiveMixerReference(confirmed, []));
      expect(
        await runtime.executeCsound({
          kind: 'performance',
          operationId: 'confirmed-effect-control-reference',
          cwd: directory,
          args: ['-d', '-m0', '--format=wav:double', '-o', wave, csd],
        }),
      ).toMatchObject({ state: 'completed', exitCode: 0 });
      const capture = masterFile(pcmPath, 48000);
      const comparisonStart = (comparisonEnd - 1024) * 2;
      const pcmWindow = capture.samples.slice(comparisonStart, comparisonEnd * 2);
      expect(pcmWindow.length).toBe(2048);
      expect(pcmWindow.some((sample) => sample !== 0)).toBe(true);
      const reference = decodeWavFile(wave);
      expect(
        pcmWindow.findIndex((sample, i) => sample !== reference.samples[comparisonStart + i]),
      ).toBe(-1);
    } finally {
      await bridge.stopEngine(false);
      vi.unstubAllEnvs();
      clearSettingsCache();
      await rm(directory, { recursive: true, force: true });
    }
  },
  ringingMixerTimeout,
);
