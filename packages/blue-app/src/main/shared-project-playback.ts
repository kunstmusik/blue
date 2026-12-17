import { MachineSampleTables, validateMachineTableMedia } from './machine-table-media';
import { createExternalMachineExecutor } from './external-executor';
import { SharedAudition } from './shared-audition';
import {
  bindPrivateMachines,
  prepareMachineApplication,
  SharedMachineReconciliation,
  type MachineEventSource,
} from './shared-machine-reconciliation';
import { resolveMachineApplyTarget, resolveTimelineScoreObjects } from '../shared/project-editor';
import type {
  ProjectAudioAuditionRequest,
  ProjectAudioRequestResult,
} from '../shared/project-performance';
import {
  type SharedMachinePlan,
  prepareSharedAudition,
  collectSharedAuditionAudioReaders,
  createSharedAuditionBase,
  type ScoreObject,
} from '@blue/data';
import type { EvaluateCodeRequest, EvaluateCodeResult } from '../shared/project-performance';
import { ProjectPerformance } from './project-performance';
import { createHash } from 'node:crypto';
import { appendFile, stat, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import {
  AudioClip,
  BlueSynthBuilder,
  BlueX7,
  GenericInstrument,
  type LiveOrchestraCompileOptions,
  JavaScriptInstrument,
  PythonInstrument,
  collectSharedScoreAudioReaders,
  TrackLayerGroup,
  getClipPlaybackProfile,
  getMixerOwnerParameters,
  isSyncedAudioClipMode,
  needsPreparedClipAudio,
  prepareSharedScoreAsync,
  prepareSharedLiveOnly,
  type CompiledMidiInstrumentTarget,
  prepareSharedStockScore,
  resolveMixerGateIntent,
  type AudioLayoutManifest,
  type ClipPlaybackSelection,
  type BlueData,
  type LiveMixerCompileOptions,
  type Mixer,
  type RenderCsdResult,
} from '@blue/data';
import type {
  RuntimeScoreClip,
  RuntimeScoreSharedChange,
  RuntimeScoreSharedCandidate,
  RuntimeScoreSharedControl,
  RuntimeScoreSharedCrossing,
  RuntimeScoreSharedGrid,
  RuntimeScoreSharedReaderEntry,
  RuntimeScoreSharedResult,
  RuntimeScoreSharedSnapshot,
  SharedMachineControlValue,
} from '@blue/engine-client';
import type {
  ClipPlaybackResult,
  ClipPlaybackRequest,
  SharedPlaybackIntent,
  SharedPlaybackStatus,
  SharedPlaybackTrackStatus,
} from '../shared/clip-playback';
import { preflightBlueEngineScoreAudioLayout } from './audio-layout-preflight';
import { fingerprintAudioFileExcerpt } from './audio-file-metadata';
import { launchGrid, prepareProjectClips } from './clip-playback';
import { blueEngineReaderFilename } from './csound-windows-filename';
import { clipMediaBasePath } from './clip-media-paths';
import type { ClipStretchPreparation } from './clip-stretch-preparation';
import type {
  AutomationTimingContext,
  EngineBridge,
  SharedPlaybackEngineHandle,
} from './engine-bridge';
import {
  ProjectAudioCoordinator,
  ProjectAudioRollbackError,
  type ProjectAudioFence,
} from './project-audio-coordinator';
import type { ProjectSessionSnapshot } from './project-session';
import { loadProgramSettings, updateProjectAudioLifetime } from './program-settings-store';
import {
  describeSharedReaderRejection,
  makeSharedPlaybackCandidate,
  wireTrackTarget,
  qualifySharedPlaybackOrchestra,
  type PreparedSharedScore,
  type SharedPlaybackKeys,
  type SharedScoreMedia,
} from './runtime-score-candidate';
import { preflightSharedPlayback } from './runtime-score-publication';
import { buildMeterBindingMapPayload } from './meter-binding';
import { MixerGatePublisher } from './mixer-mute-solo-runtime';
import {
  ensureMixerEditorIdentities,
  liveMixerStartup,
  projectInstalledMixer,
  snapshotInstalledMixer,
} from './live-mixer-project';
import type { LiveMixerIssue } from './live-mixer-reconciliation';
import { findClipAudioFile } from './missing-audio-assets';
import {
  getLiveOrchestraAssignmentKey,
  getLiveOrchestraTrackKey,
  transferProjectEditorIdentities,
  getRuntimeScoreSourceIdentity,
} from '../shared/project-editor/identity';
import {
  LiveOrchestraReconciliation,
  type AppliedOrchestraAction,
} from './live-orchestra-reconciliation';
import {
  areIndependentChannelWrites,
  extractPatchRuntimeWork,
  type CommittedRuntimeRevision,
} from './project-runtime-reconciliation';
import type {
  LiveOrchestraApplyRequest,
  LiveOrchestraApplyResult,
  LiveOrchestraOwnerStatus,
  LiveOrchestraStatusSnapshot,
} from '../shared/live-orchestra';

type Eligible = PreparedSharedScore;
type Lease = Awaited<ReturnType<ClipStretchPreparation['prepare']>>;
interface SharedClip {
  machine?: Pick<MachineEventSource, 'plan' | 'targets'>;
  id: string;
  sceneId: string;
  wire: RuntimeScoreClip;
  publication?: bigint;
  lease?: Lease;
  reader?: {
    signature: string;
    entry: Omit<RuntimeScoreSharedReaderEntry, 'clipInstanceId' | 'mediaId'>;
  };
}

interface Graph {
  machines: SharedMachineReconciliation;
  sampleTables: MachineSampleTables;
  auditionPlan?: SharedMachinePlan;
  performance?: ProjectPerformance;
  /** Last confirmed publication. The UI poll can still describe an earlier score. */
  confirmedRevision?: bigint;
  /** Play installs a range end on the running clock independently of Score edits. */
  boundedPlayRun?: bigint;
  /** Audio readers and mixer buses belong to the original engine generation. */
  readonly startupTrackIds: readonly string[];
  orchestraActions?: AppliedOrchestraAction[];
  orchestra?: LiveOrchestraReconciliation;
  orchestraDirectory?: string | null;
  routingPending?: boolean;
  readonly installedMixer?: Mixer;
  readonly liveMixerControlChannels?: ReadonlySet<string>;
  fixedSources?: Map<string, string>;
  handle: SharedPlaybackEngineHandle;
  prepared: Eligible;
  keys: SharedPlaybackKeys;
  clips: Map<bigint, SharedClip>;
  preparingClips: Map<bigint, { id: string; sceneId: string }>;
  clipLeases: Map<Lease, Map<string, { instanceId: bigint; publication: bigint }>>;
  capturedClips: Map<bigint, { id: string; sceneId: string }>;
  captureOverflow: boolean;
  scoreLeases: Map<string, Lease>;
  scoreSubmissions: Map<bigint, Eligible>;
  revision: bigint;
  documentRevision: number;
  scoreDocumentRevision: number;
  scoreReaderStartBeat: number;
  scoreReaderUnbounded: boolean;
  scoreIssue?:
    | { kind: 'restart-required'; revision: number; reason?: string }
    | { kind: 'failed'; revision: number; reason: string };
  nextCommand: bigint;
  nextInstance: bigint;
  commandIntents: Map<bigint, TrackIntent>;
  emitMetering: boolean;
  liveMixer?: LiveMixerCompileOptions;
  loopEnabled: boolean;
  gates?: { publisher: MixerGatePublisher; values: readonly number[] };
  signal: AbortSignal;
}

function bodyDigest(instrument: unknown): string | undefined {
  const body =
    instrument instanceof GenericInstrument
      ? instrument.getText()
      : instrument instanceof BlueSynthBuilder
        ? instrument.getInstrumentText()
        : undefined;
  return body === undefined
    ? undefined
    : createHash('sha256').update(body.replace(/\r\n?/g, '\n')).digest('hex');
}

function orchestraOptions(graph: Graph): LiveOrchestraCompileOptions | undefined {
  if (!graph.orchestra) return;
  return {
    startupTrackIds: graph.startupTrackIds,
    coldSources: graph.prepared.startup.liveOrchestra?.definitions
      .filter((d) => d.dormant && d.owner.kind === 'arrangement')
      .map((d) => d.publicId),
    coldTrackSources: new Map(
      graph.prepared.startup.liveOrchestra?.definitions.flatMap((d) =>
        d.dormant && d.owner.kind === 'track' ? [[d.owner.trackId, d.publicId] as const] : [],
      ),
    ),
    acceptedColdPublicIds: graph.orchestra.acceptedColdPublicIds,
    acceptedTrackTargets: graph.orchestra.acceptedTrackTargets,
  };
}

function machineResources(
  prepared: Eligible,
  candidate: RuntimeScoreSharedCandidate,
  keys: SharedPlaybackKeys,
  clips: readonly SharedClip[] = [],
) {
  return bindPrivateMachines(
    [
      {
        instance: 0n,
        plan: prepared.privateMachinePlan,
        events: candidate.events,
        targets: prepared.events.map((e) => e.target),
      },
      ...clips.flatMap((c) =>
        c.machine ? [{ instance: c.wire.instanceId, events: c.wire.events, ...c.machine }] : [],
      ),
    ],
    keys.trackTargets,
  );
}
function scoreLoop(prepared: Eligible, enabled: boolean) {
  return enabled && prepared.endBeat > prepared.startBeat
    ? { enabled: true, startBeat: prepared.startBeat, endBeat: prepared.endBeat }
    : { enabled: false, startBeat: 0, endBeat: 0 };
}

function projectForGraph(graph: Graph, data: BlueData): BlueData {
  const projected = graph.orchestra?.projectForPlayback(data) ?? data;
  if (!graph.routingPending && !graph.installedMixer) return projected;
  // Only the fixed layout participates in compilation. Live controls and effect
  // publication still go through their existing writers, never this snapshot.
  const startup = graph.installedMixer ?? graph.orchestra?.startupSnapshot.getMixer();
  if (!startup || projected.getMixer().isEnabled() !== startup.isEnabled()) return projected;
  const detached = projected === data ? data.deepCopy('history') : projected;
  if (projected === data) transferProjectEditorIdentities(data, detached);
  detached.setMixer(projectInstalledMixer(startup, projected.getMixer()));
  return detached;
}

/** Ordinary mixer controls have their own writer. A newly disabled lane is
 * the exception, restoring its fixed value at the same block as removal. */
function fenceMixerFixedValues(
  graph: Graph,
  candidate: RuntimeScoreSharedCandidate,
  allowAutomationRemoval = false,
): void {
  const controls = graph.liveMixerControlChannels;
  if (!controls) return;
  const priorAutomations = new Set(
    allowAutomationRemoval
      ? (graph.prepared.startup.parameters ?? []).flatMap((parameter) =>
          parameter.isAutomationEnabled() && parameter.getPointCount() > 1
            ? [parameter.getCompilationVarName()]
            : [],
        )
      : [],
  );
  candidate.fixedChannels = candidate.fixedChannels?.filter(
    ({ name }) => !controls.has(name) || priorAutomations.has(name),
  );
}

type ControlBody<T = RuntimeScoreSharedControl> = T extends RuntimeScoreSharedControl
  ? Omit<T, 'owner' | 'commandId' | 'requiredAppliedRevision' | 'runToken'>
  : never;

interface SharedProjectPlaybackDeps {
  notifyOrchestra?(status: LiveOrchestraStatusSnapshot): void;
  enabled(): boolean;
  requireLiveMixer?: boolean;
  readProject(): Readonly<ProjectSessionSnapshot>;
  bridge(): EngineBridge | null;
  projectDirectory(): string | null;
  sampleDirectory?(data: BlueData, directory: string | null): string | null;
  ensureJava?(data: BlueData): Promise<import('@blue/data').JavaRuntimeClientContract | null>;
  prepareLiveOnly?: typeof prepareSharedLiveOnly;
  inputDiagnostic?(message: string): void;
  repeatArmed?(): boolean;
  prepareStockScore?(
    data: BlueData,
    options: {
      emitMetering: boolean;
      layoutManifest: AudioLayoutManifest | null;
      liveMixer?: LiveMixerCompileOptions;
    },
  ): Promise<RenderCsdResult>;
  automationTiming?(data: BlueData): AutomationTimingContext;
  engineOptions(data: BlueData, dir: string | null): string[];
  prepareMedia: ClipStretchPreparation;
  notify(status: SharedPlaybackStatus): void;
  onMixerIssue?: (issue: LiveMixerIssue) => void;
  registerRuntimePerformance?(
    data: BlueData,
    render: RenderCsdResult,
    bridge: EngineBridge,
    isCurrent: () => boolean,
  ): () => void;
  restartStockLoop?: () => void;
}

class ClipPreparationError extends Error {
  constructor(
    message: string,
    readonly missingInstrument?: number,
  ) {
    super(message);
  }
}

const failed = (reason: string): ClipPlaybackResult => ({ ok: false, reason });
const succeeded = { ok: true } as const;
const admitted = (result: RuntimeScoreSharedResult) =>
  ['reserved', 'ready', 'applied', 'cancelled'].includes(result.code);
const resultReason = (result: RuntimeScoreSharedResult) =>
  result.code === 'missed'
    ? 'The reserved playback boundary passed before the source was ready.'
    : `Shared playback ${result.code}${result.reason === 'none' ? '' : ` (${result.reason})`}.`;
const grids = {
  None: 'immediate',
  '1 bar': 'bar',
  '1/2': 'half',
  '1/4': 'beat',
  '1/8': 'eighth',
  '1/16': 'sixteenth',
} as const;

interface TrackIntent {
  readonly id: string;
  readonly targets: readonly string[];
  readonly clipId?: string;
  current(trackId?: string): boolean;
}

function neededClips(graph: Graph, snapshot: RuntimeScoreSharedSnapshot): SharedClip[] {
  const active = new Set<bigint>();
  for (const { source, pending } of snapshot.tracks) {
    if (source.kind === 'clip') active.add(source.instanceId);
    if (pending?.source.kind === 'clip') active.add(pending.source.instanceId);
  }
  return [...active].flatMap((id) => {
    const clip = graph.clips.get(id);
    return clip ? [clip] : [];
  });
}

function clipReaderEntries(clips: readonly SharedClip[]): RuntimeScoreSharedReaderEntry[] {
  return clips.flatMap(({ wire, reader }) =>
    reader ? [{ ...reader.entry, clipInstanceId: wire.instanceId, mediaId: wire.instanceId }] : [],
  );
}

function clipLeaseKey(instanceId: bigint, mediaRevision: bigint): string {
  return `${instanceId}:${mediaRevision}`;
}

function scoreMediaKey(media: Pick<SharedScoreMedia, 'mediaId' | 'mediaRevision'>): string {
  return `${media.mediaId}:${media.mediaRevision}`;
}

function publicationRejection(
  result: RuntimeScoreSharedResult,
  candidate: RuntimeScoreSharedCandidate,
  prepared: Eligible,
  keys: SharedPlaybackKeys,
  data: BlueData,
  clips: readonly SharedClip[] = [],
): string | undefined {
  const diagnostic = result.readerDiagnostic;
  if (!diagnostic) return undefined;
  const [trackId] = [...keys.tracks].find(([, key]) => key === diagnostic.trackKey) ?? [];
  const track = Array.from(data.getScore())
    .flatMap((group) => (group instanceof TrackLayerGroup ? [...group] : []))
    .find((track) => track.getUniqueId() === trackId)
    ?.getName();
  if (diagnostic.clipInstanceId) {
    const binding = clips.find(({ wire }) => wire.instanceId === diagnostic.clipInstanceId);
    const slot =
      binding &&
      data
        .getClips()
        .getScene(binding.sceneId)
        ?.cells.find((cell) => cell.kind === 'clip' && cell.id === binding.id);
    const title = slot?.kind === 'clip' ? slot.item?.getName() : undefined;
    return describeSharedReaderRejection(result, { clip: title || binding?.id, track });
  }
  const index = candidate.events.findIndex(({ key }) => key === diagnostic.eventKey);
  const row = prepared.events[index];
  const score = row ? prepared.scoreMedia.get(row.key)?.name : undefined;
  return describeSharedReaderRejection(result, { score, track });
}

class ColdAuditionSuperseded extends Error {}

/** Binds accepted document revisions and authored Clip IDs to one native host. */
export class SharedProjectPlayback {
  private readonly coordinator: ProjectAudioCoordinator;
  private readonly auditions = new SharedAudition(() => this.publishStatus());
  private auditionStartup?: {
    fence: ProjectAudioFence;
    current: () => boolean;
    prepare: (
      signal: AbortSignal,
      metering: boolean,
      mixer?: LiveMixerCompileOptions,
      orchestra?: LiveOrchestraCompileOptions,
    ) => Promise<Eligible>;
  };
  private graph: Graph | null = null;
  private get soundingAudition() {
    const graph = this.graph;
    if (
      graph &&
      !graph.signal.aborted &&
      this.coordinator.snapshot().documentId === this.deps.readProject().documentId
    )
      return this.auditions.soundingOn(graph.handle.audition);
  }
  private observation: NodeJS.Timeout | undefined;
  private reason: string | undefined;
  private sequence = 0n;
  private orchestraSequence = 0n;
  private projected: string | undefined;
  private editQueue = Promise.resolve();
  private readonly scoreLeasePaths = new WeakMap<Lease, string>();
  private readonly playbackStarts = new Set<ProjectAudioFence>();
  // Stop can arrive after a single-run host detaches and before its successor starts.
  private stockLoopArmed = false;
  private replacingStockHost: Promise<boolean> | undefined;
  private nextTrackIntent = 0n;
  private latestSeekIntent = 0n;
  private readonly trackIntents = new Map<string, string>();
  private readonly trackIssues = new Map<string, NonNullable<SharedPlaybackTrackStatus['issue']>>();
  private exclusive:
    | { owner: 'audition'; parked: ProjectAudioFence | null; rearm: boolean; held: boolean }
    | undefined;

  constructor(private readonly deps: SharedProjectPlaybackDeps) {
    this.coordinator = new ProjectAudioCoordinator({
      start: (activation) => this.start(activation),
    });
    this.coordinator.subscribe((state) => {
      const graph = this.graph;
      if (graph && state.native) {
        this.retireClips(graph, state.native);
        this.retireScoreReaders(graph, state.native);
        for (const result of state.native.results) {
          const intent = graph.commandIntents.get(result.identity);
          if (intent && ['missed', 'rejected', 'stale'].includes(result.code)) {
            for (const trackId of intent.targets.filter((target) => intent.current(target))) {
              this.trackIssues.set(trackId, {
                commandId: intent.id,
                reason: resultReason(result),
                clipId: intent.clipId,
              });
            }
            graph.commandIntents.delete(result.identity);
          }
        }
        if (
          graph.prepared.scoreSource === 'csound' &&
          state.native.transport === 'completed' &&
          this.playbackStarts.size === 0
        )
          this.replaceStockHost(true);
      }
      this.publishStatus();
      if (!state.native && this.observation) {
        clearInterval(this.observation);
        this.observation = undefined;
      } else if (state.native && !this.observation) {
        this.observation = setInterval(() => {
          const fence = this.audioFence();
          if (fence && this.coordinator.snapshot().native) {
            void this.coordinator.refresh(fence);
            const host = this.graph?.handle.audition;
            const native = this.coordinator.snapshot().native;
            if (host && native)
              void this.auditions.poll(host, native.owner).catch((error: unknown) => {
                if (this.graph?.handle.audition === host) {
                  this.reason = String(error);
                  this.publishStatus();
                }
              });
            void this.graph?.performance?.poll();
            void this.graph?.orchestra?.pollInitializationFailures();
          }
        }, 80);
        this.observation.unref();
      }
    });
  }

  syncProject(): void {
    const project = this.deps.readProject();
    const graph = this.graph;
    if (graph?.orchestra && graph.orchestraDirectory !== this.deps.projectDirectory()) {
      graph.orchestra.dispose();
      graph.orchestra = undefined;
      this.publishOrchestra();
    }
    const { projectAudioLifetime } = loadProgramSettings().realtimeRender;
    if (this.deps.enabled()) {
      const changed = this.coordinator.snapshot().documentId !== project.documentId;
      if (changed) {
        this.auditions.invalidate();
        this.reason = undefined;
        this.trackIntents.clear();
        this.trackIssues.clear();
      }
      this.coordinator.setProject(project.documentId, projectAudioLifetime, !this.exclusive);
      if (changed && this.exclusive) {
        this.exclusive.held = false;
        this.exclusive.parked = this.audioFence();
        this.exclusive.rearm = this.exclusive.parked !== null;
      }
    }
    this.publishStatus();
  }

  async outputChanged(): Promise<void> {
    this.auditions.invalidate();
    this.syncProject();
    const fence = this.audioFence();
    if (!fence || !this.deps.enabled()) return;
    this.trackIssues.clear();
    this.reason = undefined;
    const released = this.coordinator.replaceOutput(fence);
    if (this.exclusive?.parked) this.exclusive.parked = this.audioFence();
    await released;
  }

  onProjectSavedAs(): void {
    const graph = this.graph;
    const runtime = graph?.orchestra;
    runtime?.cancelForSaveAs();
    if (graph && runtime && graph.orchestraDirectory !== this.deps.projectDirectory()) {
      // Detach authorization immediately. A block already claimed by the engine
      // can still require a compensating publication on the old transport.
      // The graph abort listener owns cancellation if playback ends first.
      graph.orchestra = undefined;
      this.publishOrchestra();
      void runtime.settled().finally(() => runtime.dispose());
    }
    this.syncProject();
  }

  getOrchestraHistoryBytes(ids: readonly string[]): number {
    return this.graph?.orchestra?.getHistoryBytes(ids) ?? 0;
  }

  playbackProject(data: BlueData): BlueData {
    return this.graph ? projectForGraph(this.graph, data) : data;
  }

  private publishOrchestra(): void {
    this.orchestraSequence++;
    if (!this.deps.notifyOrchestra) return;
    const status = this.readLiveOrchestra();
    if (status) this.deps.notifyOrchestra(status);
  }

  readLiveOrchestra(): LiveOrchestraStatusSnapshot | null {
    const { documentId, data } = this.deps.readProject();
    if (!documentId || !data) return null;
    const audio = this.coordinator.snapshot();
    const graph =
      audio.documentId === documentId && !this.graph?.signal.aborted ? this.graph : null;
    const snapshot = graph?.orchestra?.snapshot();
    const current = new Map(snapshot?.owners.map((row) => [row.owner.key, row]));
    const bridge = this.deps.bridge();
    const reason =
      graph?.prepared.startup.liveOrchestraUnavailable ??
      (!bridge?.supportsLiveOrchestra?.()
        ? 'Use a Blue Engine with live Orchestra support and reopen audio.'
        : 'This instrument was not prepared for live edits. Reopen audio to load the project.');
    const withScoreIssue = (row: LiveOrchestraOwnerStatus): LiveOrchestraOwnerStatus =>
      !graph?.scoreIssue || row.state === 'inactive'
        ? row
        : {
            ...row,
            state: 'reopen-audio',
            reason: {
              code: 'changed',
              message: 'Score or routing changes need attention. Reopen audio to load the project.',
            },
          };
    return {
      documentId,
      generation: String(audio.generation),
      sequence: String(this.orchestraSequence),
      owners: [
        ...data
          .getArrangement()
          .getArrangement()
          .map<LiveOrchestraOwnerStatus>((a) => {
            const key = getLiveOrchestraAssignmentKey(a);
            const digest = bodyDigest(a.instr);
            const status = current.get(key);
            if (status && status.publicId === a.arrangementId) {
              return withScoreIssue(digest ? { ...status, authoredDigest: digest } : status);
            }
            const unavailable =
              a.instr instanceof JavaScriptInstrument || a.instr instanceof PythonInstrument
                ? 'Script-generated instruments are compiled at audio startup.'
                : a.instr instanceof BlueX7
                  ? 'BlueX7 uses its own parameter controls for live changes.'
                  : a.instr instanceof BlueSynthBuilder
                    ? 'This BlueSynthBuilder uses a fixed audio definition.'
                    : reason;
            const fixed = graph?.fixedSources?.get(key);
            const startup = { version: '1', label: 'startup' };
            return {
              owner: { kind: 'arrangement', key },
              publicId: a.arrangementId,
              authored:
                fixed && fixed === digest
                  ? startup
                  : { version: '0', label: fixed ? 'edited' : 'draft' },
              accepted: fixed ? startup : null,
              pendingCorrelation: null,
              activity: false,
              state: !a.enabled ? 'inactive' : graph ? 'reopen-audio' : 'audio-off',
              ...(a.enabled && graph
                ? {
                    reason: {
                      code: 'unsupported',
                      message:
                        graph.prepared.startup.liveOrchestra?.fixedSourceReasons?.[
                          Number(a.arrangementId)
                        ] ?? unavailable,
                    },
                  }
                : {}),
            };
          }),
        ...Array.from(data.getScore()).flatMap((group) =>
          group instanceof TrackLayerGroup
            ? group.flatMap((track) => {
                const key = getLiveOrchestraTrackKey(group, track);
                const status = current.get(key);
                const instrument = track.getInstrument();
                if (!instrument || status?.owner.kind !== 'track') return [];
                const digest = bodyDigest(instrument);
                return [withScoreIssue(digest ? { ...status, authoredDigest: digest } : status)];
              })
            : [],
        ),
      ],
    };
  }

  applyLiveOrchestra(request: LiveOrchestraApplyRequest): LiveOrchestraApplyResult {
    const graph = this.graph;
    if (
      !graph?.orchestra ||
      graph.signal.aborted ||
      graph.scoreIssue ||
      request.documentId !== this.deps.readProject().documentId
    )
      return {
        status: 'refused',
        correlation: request.correlation,
        reason: {
          code: 'unavailable',
          message: 'The audio session or its dependencies changed. Reopen audio.',
        },
      };
    if (graph.documentRevision !== this.deps.readProject().revision)
      return {
        status: 'refused',
        correlation: request.correlation,
        reason: {
          code: 'pending-score',
          message: 'Wait for the current Score edit to finish, then try Apply to Audio again.',
        },
      };
    return graph.orchestra.apply(request);
  }

  onOrchestraCommit(commit: CommittedRuntimeRevision): boolean {
    const graph = this.graph;
    // Without an audio graph there is no reconciler to publish the new
    // assignment identities or their inactive/audio-off states. Undo and
    // redo may retain only the classified runtime work for structural edits.
    if (
      (!graph || graph.signal.aborted) &&
      commit.documentId === this.deps.readProject().documentId &&
      commit.patches.some(
        (patch) =>
          (patch.orchestra || 'historyRuntimeWork' in patch) &&
          extractPatchRuntimeWork(patch).restartRequiredOwnerIds.includes('orchestra'),
      )
    )
      this.publishOrchestra();
    if (!graph?.orchestra || graph.signal.aborted) return false;
    const handled = graph.orchestra.reconcile(commit);
    // Live channel writes (including Send levels and BSB knobs) still go to
    // the normal runtime writer. Rebuilding the Score for one would pick up
    // any pending mixer routes and incorrectly disable unrelated Apply actions.
    const controlsOnly =
      !handled &&
      commit.documentId === this.coordinator.snapshot().documentId &&
      commit.revision === this.deps.readProject().revision &&
      commit.patches.every(
        (patch) =>
          Object.keys(patch).length === 1 &&
          (patch.orchestra ||
            patch.mixer ||
            patch.score?.type === 'updateTrackInstrument' ||
            'historyRuntimeWork' in patch),
      ) &&
      areIndependentChannelWrites(
        commit.patches.map((patch) => extractPatchRuntimeWork(patch)),
        true,
      );
    if ((handled || controlsOnly) && graph.documentRevision === commit.revision - 1) {
      graph.documentRevision = commit.revision;
      if (!graph.scoreIssue) graph.scoreDocumentRevision = commit.revision;
    }
    return handled;
  }

  onProjectEdit(): void {
    void this.queueScoreUpdate().catch((error: unknown) =>
      console.error('Could not reconcile the shared Score:', error),
    );
  }

  private async queueScoreUpdate(extension?: {
    startBeat: number;
    unbounded: boolean;
    current: () => boolean;
  }): Promise<void> {
    this.syncProject();
    const graph = this.graph;
    const before = this.deps.readProject();
    const currentTracks = new Set(
      Array.from(before.data?.getScore() ?? []).flatMap((group) =>
        group instanceof TrackLayerGroup ? group.map((track) => track.getUniqueId()) : [],
      ),
    );
    for (const trackId of this.trackIntents.keys()) {
      if (!currentTracks.has(trackId)) {
        this.trackIntents.delete(trackId);
        this.trackIssues.delete(trackId);
      }
    }
    const fence = this.audioFence();
    if (!graph || !before.data || !fence) return;
    graph.machines.sync(before.data, before.revision, before.stateId);
    if (!extension && graph.documentRevision === before.revision) return;
    const { documentId, revision } = before;
    const data = projectForGraph(graph, before.data);
    if (
      !extension &&
      graph.documentRevision === revision - 1 &&
      this.deps.bridge()?.handledLiveMixerRevision?.(revision)
    ) {
      graph.documentRevision = revision;
      if (!graph.scoreIssue) graph.scoreDocumentRevision = revision;
      this.publishStatus();
      return;
    }
    if (graph.prepared.liveOnly) {
      graph.documentRevision = graph.scoreDocumentRevision = revision;
      this.publishStatus();
      return;
    }
    if (graph.prepared.scoreSource === 'csound') {
      graph.documentRevision = revision;
      graph.scoreIssue = { kind: 'restart-required', revision };
      this.publishOrchestra();
      this.publishStatus();
      return;
    }
    const current = () => {
      const project = this.deps.readProject();
      return (
        this.graph === graph &&
        !graph.signal.aborted &&
        project.documentId === documentId &&
        project.revision === revision
      );
    };
    // Keep the originating edit and optional reader request authoritative
    // across native reads, media preparation, and compilation.
    const preparingCurrent = () => current() && (!extension || extension.current());
    const update = async () => {
      if (!preparingCurrent()) return;
      let reconcileMachines: ReturnType<SharedMachineReconciliation['publication']> | undefined;
      const leases: Lease[] = [];
      const clipLeases: Lease[] = [];
      const heldReturns: bigint[] = [];
      let scoreIssue: Graph['scoreIssue'];
      try {
        const observed = await graph.handle.read();
        if (!preparingCurrent()) return;
        if (
          extension &&
          graph.scoreDocumentRevision === revision &&
          extension.startBeat >= graph.scoreReaderStartBeat &&
          (!extension.unbounded || graph.scoreReaderUnbounded)
        )
          return;
        const rolling = observed.transport === 'playing' || observed.transport === 'paused';
        const readerStart = Math.min(
          data.getRenderStartTime(),
          extension?.startBeat ?? Infinity,
          rolling ? graph.scoreReaderStartBeat : Infinity,
        );
        const readerUnbounded = Boolean(
          extension?.unbounded || (rolling && graph.scoreReaderUnbounded),
        );
        const returns = new Map<
          bigint,
          { crossing: RuntimeScoreSharedCrossing; changes: RuntimeScoreSharedChange[] }
        >();
        for (const { pending, trackKey } of extension ? [] : observed.tracks) {
          if (pending?.source.kind !== 'score' || !pending.crossing) continue;
          const group = returns.get(pending.commandId) ?? {
            crossing: pending.crossing,
            changes: [],
          };
          group.changes.push({ trackKey, source: pending.source, entry: 'triggerFromStart' });
          returns.set(pending.commandId, group);
        }
        for (const { crossing, changes } of returns.values()) {
          if (!current()) return;
          const held = await this.musical(fence, observed, {
            kind: 'reserve',
            grid: 'immediate',
            crossing,
            changes,
          });
          if (!admitted(held)) throw new Error(resultReason(held));
          const confirmed = await this.awaitControl(graph, held.identity);
          if (confirmed.code !== 'reserved') throw new Error(resultReason(confirmed));
          if (confirmed.crossing?.frame !== crossing.frame)
            throw new Error('The original Return boundary changed while preparing the edit.');
          heldReturns.push(held.identity);
        }
        if (!preparingCurrent()) return;
        const directory = this.deps.projectDirectory();
        const installedMachineTables = await this.prepareMachineSamples(
          graph,
          data,
          directory,
          preparingCurrent,
        );
        if (!preparingCurrent()) return;
        reconcileMachines = graph.machines.publication();
        const requested = await this.prepareScore(
          data,
          directory,
          graph.signal,
          preparingCurrent,
          leases,
          graph.emitMetering,
          graph.liveMixer,
          {
            installedMachineTables,
            readerStartBeat: readerStart,
            readerEndBeat: readerUnbounded ? -1 : data.getRenderEndTime(),
            orchestra: orchestraOptions(graph),
            startupTrackIds: graph.startupTrackIds,
            readerExtensionOf:
              extension && graph.scoreDocumentRevision === revision
                ? graph.prepared.startup
                : undefined,
          },
        );
        if (!preparingCurrent()) return;

        const panningChanged =
          graph.installedMixer &&
          graph.installedMixer.isPanningEnabled() !== before.data!.getMixer().isPanningEnabled();
        const reopenIssue: Graph['scoreIssue'] = {
          kind: 'restart-required',
          revision,
          ...(panningChanged && {
            reason: 'Reopen project audio to hear the new mixer panning setting.',
          }),
        };
        const needsReopen =
          panningChanged ||
          requested.startupDependencySignature !== graph.prepared.startupDependencySignature ||
          (Boolean(graph.orchestra) &&
            requested.startup.liveOrchestra?.fixedProgram !==
              graph.prepared.startup.liveOrchestra?.fixedProgram);
        const keptTracks = new Set(requested.trackIds);
        const removedTracks = graph.prepared.trackIds.filter((id) => !keptTracks.has(id));
        // A removed source must stop even when the new mixer or instrument
        // layout cannot be installed in this graph. Keep the existing
        // orchestra and bindings for the surviving sources.
        let prepared = needsReopen
          ? {
              ...graph.prepared,
              trackIds: graph.prepared.trackIds.filter((id) => keptTracks.has(id)),
              events: graph.prepared.events.filter(
                ({ trackId }) => trackId === null || keptTracks.has(trackId),
              ),
            }
          : requested;
        const snapshot = await graph.handle.read();
        if (!preparingCurrent()) return;
        const keptTrackKeys = new Set(prepared.trackIds.map((id) => graph.keys.tracks.get(id)));
        const needed = neededClips(graph, snapshot);
        const retained = needed.filter(
          ({ id, sceneId, wire }) =>
            keptTrackKeys.has(wire.trackKey) &&
            data
              .getClips()
              .getScene(sceneId)
              ?.cells.some((cell) => cell.kind === 'clip' && cell.id === id),
        );
        if (needsReopen && removedTracks.length === 0 && retained.length === needed.length) {
          graph.documentRevision = revision;
          scoreIssue = reopenIssue;
          return;
        }
        if (needsReopen) for (const lease of leases.splice(0)) lease.release();
        // The mode belongs to the launch. Only looping instances adopt edits at a wrap.
        const loops = new Map(
          retained.filter(({ wire }) => wire.loop).map((clip) => [clip.id, clip]),
        );
        // A reader-only extension keeps the accepted Clip evaluation for this project revision.
        const readerOnly = extension && graph.scoreDocumentRevision === revision;
        const refreshed =
          !needsReopen && !readerOnly && loops.size
            ? await this.prepareClipBindings(
                data,
                prepared,
                graph,
                [...loops.values()].map(({ sceneId, id }) => ({
                  sceneId,
                  clipId: id,
                  allowEmptyCycle: true,
                })),
                new Map([...loops.values()].map(({ id, wire }) => [id, wire.instanceId])),
                clipLeases,
                preparingCurrent,
              )
            : [];
        const bindings = new Map(refreshed.map((clip) => [clip.id, clip]));
        const clips = retained.map((clip) => {
          const { id, wire } = clip;
          const binding = wire.loop ? bindings.get(id) : undefined;
          return binding
            ? {
                ...binding,
                wire: { ...binding.wire, instanceId: wire.instanceId, loop: wire.loop },
              }
            : clip;
        });
        if (!preparingCurrent()) return;
        const latest = await graph.handle.read();
        if (!preparingCurrent()) return;
        const candidate = makeSharedPlaybackCandidate(
          prepared,
          {
            owner: latest.owner,
            revision: ++graph.revision,
            expectedAppliedRevision: latest.appliedRevision,
          },
          graph.keys,
          snapshot.limits,
          clips.map(({ wire }) => wire),
          launchGrid(data),
          clipReaderEntries(clips),
          (entry) => this.deps.bridge()?.isMixerEffectAudible?.(entry) ?? true,
        );
        const loopEnabled = data.isLoopRendering();
        if (
          !needsReopen &&
          (graph.scoreDocumentRevision === -1 ||
            graph.loopEnabled !== loopEnabled ||
            (loopEnabled &&
              (graph.prepared.startBeat !== prepared.startBeat ||
                graph.prepared.endBeat !== prepared.endBeat)))
        ) {
          // The engine applies this range to the parked Score during audition.
          candidate.loop = scoreLoop(prepared, loopEnabled);
        }
        fenceMixerFixedValues(graph, candidate, true);
        const machineControls = graph.handle.audition?.privateMachines
          ? graph.machines.changedControls(!!graph.handle.audition.machineAutomation)
          : [];
        let admittedRevision = false;
        const submit = async (next: RuntimeScoreSharedCandidate) => {
          if (!preparingCurrent())
            throw new Error('The request was superseded before audio publication.');
          const result = await this.publishScoreCandidate(
            graph,
            prepared,
            next,
            latest.runToken,
            preparingCurrent,
            leases,
            clips,
            machineControls,
          );
          if (!admitted(result))
            throw new Error(
              publicationRejection(result, next, prepared, graph.keys, data, clips) ??
                resultReason(result),
            );
          admittedRevision = true;
          this.retainClips(graph, clips, next.revision, snapshot.limits.appliedRecords, clipLeases);
          await this.awaitRevision(graph, next.revision, needsReopen ? latest.runToken : undefined);
          if (!needsReopen && this.graph === graph && !graph.signal.aborted) {
            const published = reconcileMachines?.(undefined, () => {
              const owners = new Set<string>();
              for (const plan of [
                prepared.privateMachinePlan,
                ...refreshed.map(({ machine }) => machine?.plan),
              ])
                for (const occurrence of plan?.occurrences ?? []) owners.add(occurrence.ownerId);
              return owners;
            });
            // A filtered Machine did not publish a definition. Keep its accepted
            // model and table binding together for independent Live and Clip triggers.
            const previous = graph.prepared.startup.machineTables;
            const banks = prepared.startup.machineTables;
            if (
              published &&
              previous &&
              banks?.some((bank, i) => bank !== previous[i] && !published.has(bank.ownerId))
            ) {
              const machineTables = banks.map((bank, i) =>
                published.has(bank.ownerId) ? bank : (previous[i] ?? bank),
              );
              prepared = { ...prepared, startup: { ...prepared.startup, machineTables } };
            }
          }
        };
        const gateIntent = needsReopen
          ? null
          : (prepared.startupGateIntent ??
            resolveMixerGateIntent(data.getMixer(), Boolean(graph.liveMixer)));
        if (
          gateIntent &&
          graph.gates &&
          gateIntent.values.some((value, index) => value !== graph.gates!.values[index])
        ) {
          const selection = await graph.gates.publisher.publish(
            'timeline',
            gateIntent.signature,
            gateIntent.values,
            undefined,
            {
              adoptWithScore: async (entries) => {
                try {
                  await submit({
                    ...candidate,
                    fixedChannels: [...(candidate.fixedChannels ?? []), ...entries],
                  });
                  return { ok: true };
                } catch (error) {
                  return {
                    ok: false,
                    message: error instanceof Error ? error.message : String(error),
                    ...(admittedRevision ? { ambiguous: true as const } : {}),
                  };
                }
              },
              recoverScore: async () => {
                if (!current()) return 'unknown';
                const state = await graph.handle.read();
                if (state.appliedRevision === candidate.revision) return 'applied';
                if (state.acceptedRevision < candidate.revision) return 'not-applied';
                return 'unknown';
              },
            },
          );
          if (!selection.ok) throw new Error(selection.message ?? 'The mixer gate update failed.');
          graph.gates.values = gateIntent.values;
        } else {
          await submit(candidate);
        }
        if (this.graph !== graph || graph.signal.aborted) return;
        graph.prepared = prepared;
        graph.documentRevision = revision;
        if (needsReopen) {
          scoreIssue = reopenIssue;
          return;
        }
        graph.scoreDocumentRevision = revision;
        graph.scoreReaderStartBeat = readerStart;
        graph.scoreReaderUnbounded = readerUnbounded;
        graph.scoreIssue = undefined;
        graph.loopEnabled = loopEnabled;
        if (!current()) return;
        if (heldReturns.length) {
          const updated = await graph.handle.read();
          for (const targetCommandId of heldReturns) {
            if (!current()) return;
            const ready = await this.musical(fence, updated, { kind: 'ready', targetCommandId });
            if (!admitted(ready)) throw new Error(resultReason(ready));
            const confirmed = await this.awaitControl(graph, ready.identity);
            if (!admitted(confirmed)) throw new Error(resultReason(confirmed));
          }
        }
        this.reason = undefined;
      } catch (error) {
        if (extension) throw error;
        scoreIssue = {
          kind: 'failed',
          revision,
          reason: error instanceof Error ? error.message : String(error),
        };
        // Machine controls use the installed definitions. A rejected
        // Score edit must not delay them or replace the accepted timeline.
        try {
          await this.publishMachineControlsAfterScoreFailure(graph, current);
        } catch (controlError) {
          const message =
            controlError instanceof Error ? controlError.message : String(controlError);
          scoreIssue.reason += ' Machine controls could not be confirmed. ' + message;
        }
      } finally {
        if (scoreIssue && current()) {
          graph.scoreIssue = scoreIssue;
          (reconcileMachines ?? graph.machines.publication())(
            scoreIssue.reason ?? 'Reopen Project Audio to update the Machine.',
          );
          const snapshot = await graph.handle.read().catch(() => null);
          const groups = new Set(
            snapshot?.tracks.flatMap(({ pending }) =>
              pending?.source.kind === 'score' ? [pending.commandId] : [],
            ),
          );
          for (const targetCommandId of groups) {
            if (!current() || !snapshot) break;
            await this.musical(fence, snapshot, { kind: 'cancel', targetCommandId }).catch(
              () => {},
            );
          }
        }
        for (const lease of leases) lease.release();
        for (const lease of clipLeases) lease.release();
        if (current()) {
          this.publishOrchestra();
          this.publishStatus();
        }
      }
    };
    const updated = this.editQueue.then(update);
    this.editQueue = updated.then(
      () => {},
      () => {},
    );
    return updated;
  }

  private async prepareMachineSamples(
    graph: Graph,
    data: BlueData,
    directory: string | null,
    preparingCurrent: () => boolean,
  ) {
    const installedMachineTables = [...(graph.prepared.startup.machineTables ?? [])];
    for (const [index, bank] of installedMachineTables.entries()) {
      const edit = graph.machines.sampleEdit(bank);
      if (!edit) continue;
      try {
        const next = await graph.sampleTables.prepare(
          bank,
          edit.model,
          directory,
          this.deps.sampleDirectory?.(data, directory) ?? process.env.SFDIR ?? null,
          graph.handle.evaluate,
          preparingCurrent,
        );
        if (!preparingCurrent()) return undefined;
        if (next) {
          installedMachineTables[index] = next;
          edit.stage();
        }
      } catch (error) {
        if (!preparingCurrent()) return undefined;
        edit.fail(error instanceof Error ? error.message : String(error));
      }
    }
    return installedMachineTables;
  }

  private async publishMachineControlsAfterScoreFailure(graph: Graph, current: () => boolean) {
    const host = graph.handle.audition;
    if (!host?.privateMachines || !current()) return;
    const controls = graph.machines.changedControls(!!host.machineAutomation);
    if (!controls.length) return;
    const { owner } = await graph.handle.read();
    if (!current()) return;
    await this.auditions.publishControls(host, owner, controls, current);
    graph.machines.confirmControls(controls);
  }

  async dispose(): Promise<void> {
    this.auditions.invalidate();
    const fence = this.audioFence();
    const stopped = fence ? this.coordinator.audioOff(fence) : undefined;
    this.exclusive = undefined;
    this.coordinator.setProject(null, 'renderOnPlay');
    await stopped;
  }

  standaloneClipsConflict(): string | undefined {
    const { readiness, diagnostic } = this.coordinator.snapshot();
    if (this.coordinator.hasFailedRelease)
      return diagnostic || 'Project audio could not be closed.';
    if (this.graph || readiness === 'ready' || readiness === 'preparing') {
      return 'Shared project audio is active. Use its Clip launch and stop controls, or turn project audio off first.';
    }
  }

  async applyMachine(
    request: import('../shared/project-performance').ProjectAudioMachineApplyRequest,
  ): Promise<ProjectAudioRequestResult> {
    const result = { attemptId: request.attemptId, requestId: null };
    const project = this.deps.readProject(),
      graph = this.graph;
    if (!graph?.handle.audition?.privateMachines || graph.prepared.liveOnly)
      return {
        ...result,
        disposition: 'unavailable',
        reason: 'A private Machine capable Project Audio session is required.',
      };
    if (
      !project.data ||
      project.documentId !== request.documentId ||
      project.sessionId !== request.sessionId ||
      project.revision !== request.expectedSourceRevision
    )
      return { ...result, disposition: 'superseded' };
    const machine = resolveMachineApplyTarget(project.data, request.target);
    if (!machine || machine.getOutputMode() === 'SCORE')
      return {
        ...result,
        disposition: 'rejected',
        reason: 'Select a current Audio or Both Machine.',
      };
    graph.machines.sync(project.data, project.revision, project.stateId);
    const application = graph.machines.begin(machine);
    if (!application) return { ...result, disposition: 'superseded' };
    const intent = this.auditions.currentTransportIntent;
    const current = () =>
      graph === this.graph &&
      application.current() &&
      !graph.signal.aborted &&
      !this.auditions.pending &&
      this.auditions.isTransportCurrent(intent) &&
      this.deps.readProject().revision === application.revision;
    this.publishStatus();
    try {
      const publish = async () => {
        if (!current()) return false;
        const plans = [
          graph.prepared.privateMachinePlan,
          this.soundingAudition ? graph.auditionPlan : undefined,
          ...Array.from(graph.clips.values(), (c) => c.machine?.plan),
        ];
        const { resources, replacements } = prepareMachineApplication(
          application.owner,
          machine.getBlueSynthBuilder(),
          {
            csdText: graph.prepared.startup.csdText,
            machineTables: graph.prepared.startup.machineTables,
            dependencySignature: graph.prepared.startupDependencySignature,
          },
          plans,
          graph.keys.trackTargets,
          request.target.clips?.trackId ??
            request.target.location?.trackId ??
            request.target.sourceInstanceLocation?.trackId ??
            null,
          request.target.ownerKind === 'library',
          machine.getName(),
        );
        const native = await graph.handle.read();
        if (!current()) return false;
        await this.auditions.applyInstrument(
          graph.handle.audition!,
          native.owner,
          resources,
          current,
        );
        if (graph !== this.graph || graph.signal.aborted) return false;
        // Record what the engine adopted before another edit can reuse its cached bindings.
        const replace = (plan?: SharedMachinePlan) => plan && (replacements.get(plan) ?? plan);
        const plan = replace(graph.prepared.privateMachinePlan);
        if (plan) graph.prepared = { ...graph.prepared, privateMachinePlan: plan };
        graph.auditionPlan = replace(graph.auditionPlan);
        for (const clip of graph.clips.values())
          if (clip.machine?.plan) clip.machine.plan = replace(clip.machine.plan);
        application.finish();
        return true;
      };
      const applied = this.editQueue.then(publish);
      this.editQueue = applied.then(
        () => {},
        () => {},
      );
      if (await applied) return { ...result, disposition: 'accepted' };
      application.cancel();
      return { ...result, disposition: 'superseded' };
    } catch (error) {
      if (!current()) {
        application.cancel();
        return { ...result, disposition: 'superseded' };
      }
      const reason = error instanceof Error ? error.message : String(error);
      application.finish(reason);
      return { ...result, disposition: 'rejected', reason };
    } finally {
      this.publishStatus();
    }
  }

  /** Library previews are detached by main. Resolve timeline IDs against the installed projection. */
  async audition(
    sender: number,
    request: ProjectAudioAuditionRequest,
    library?: { data: BlueData; target: { selectionId: string } },
  ): Promise<ProjectAudioRequestResult> {
    const { attemptId, callerId } = request;
    const requestResult = { attemptId, requestId: null };
    const before = this.deps.readProject();
    if (
      request.documentId !== before.documentId ||
      before.sessionId !== request.sessionId ||
      !before.data
    )
      return { ...requestResult, disposition: 'superseded' };
    if (request.operation === 'cancel') {
      const cancelled = this.auditions.cancel(sender, callerId, request);
      const disposition = cancelled ? 'cancelled' : 'superseded';
      let intent = this.auditions.currentTransportIntent;
      await this.auditions.settle();
      if (this.auditions.pending || !this.auditions.isTransportCurrent(intent))
        return { ...requestResult, disposition };

      const graph = this.graph;
      const host = graph?.handle.audition;
      const fence = this.audioFence();
      if (!graph || graph.signal.aborted || !host || fence?.documentId !== before.documentId)
        return { ...requestResult, disposition };
      const run = this.auditions.matchSounding(host, sender, callerId, request);
      if (!run) return { ...requestResult, disposition };
      if (!cancelled) intent = this.auditions.invalidate();
      try {
        const { owner } = await graph.handle.read();
        if (graph !== this.graph || graph.signal.aborted) return { ...requestResult, disposition };
        if (await this.auditions.leave(host, owner, undefined, intent, run.requestId)) {
          await this.coordinator.refresh(fence);
          return { ...requestResult, disposition: 'cancelled' };
        }
      } catch (error) {
        return {
          ...requestResult,
          disposition: 'rejected',
          reason: error instanceof Error ? error.message : String(error),
        };
      }
      return { ...requestResult, disposition };
    }
    this.syncProject();
    const fence = this.audioFence();
    if (!fence || this.exclusive || !this.deps.enabled() || request.operation !== 'start')
      return {
        ...requestResult,
        disposition: 'unavailable',
        reason: 'Project audio is unavailable.',
      };
    const attempt = this.auditions.begin(sender, { attemptId, callerId, target: request.target });
    const result = { attemptId, requestId: attempt.requestId };
    const leases: Lease[] = [];
    let release: (() => void) | null = null;
    const current = () =>
      !attempt.controller.signal.aborted &&
      this.audioFence()?.generation === fence.generation &&
      this.deps.readProject().documentId === before.documentId &&
      this.deps.readProject().revision === before.revision;
    try {
      const ids =
        'timelineIds' in request.target
          ? request.target.timelineIds
          : library
            ? [library.target.selectionId]
            : [];
      const source = library?.data ?? before.data;
      const selection = resolveTimelineScoreObjects(source, ids);
      if (!selection) throw new Error('Select current Score objects to audition.');
      // The first audition can need fixed tables before Csound opens. Prepare
      // just this selection once. Its leases stay with this attempt until publish.
      let coldSelection: Eligible | undefined;
      if (
        !this.graph &&
        (this.auditionStartup?.fence.generation === fence.generation ||
          this.coordinator.snapshot().readiness !== 'preparing')
      )
        this.auditionStartup = {
          fence,
          current,
          prepare: async (signal, metering, mixer, orchestra) => {
            coldSelection = await this.prepareScore(
              source,
              this.deps.projectDirectory(),
              AbortSignal.any([signal, attempt.controller.signal]),
              current,
              leases,
              metering,
              mixer,
              { readerStartBeat: 0, readerEndBeat: -1, orchestra, selected: selection },
            );
            return coldSelection;
          },
        };
      const acquired = await this.coordinator.acquire(fence, 'audition');
      if (!current()) return { ...result, disposition: 'superseded' };
      const graph = this.graph;
      const host = graph?.handle.audition;
      if (!graph || !host || !acquired?.native || graph.prepared.liveOnly)
        throw new Error(acquired?.diagnostic ?? 'This session does not support shared audition.');
      release = this.coordinator.retainInput(fence);
      if (!release) throw new Error('The project audio session changed.');
      const data = projectForGraph(graph, library?.data ?? before.data);
      const selected = resolveTimelineScoreObjects(data, ids);
      if (!selected) throw new Error('The selection changed during preparation.');
      const valid = () => current() && graph === this.graph && !graph.signal.aborted;
      const prepared =
        coldSelection ??
        (await this.prepareScore(
          data,
          this.deps.projectDirectory(),
          AbortSignal.any([graph.signal, attempt.controller.signal]),
          valid,
          leases,
          graph.emitMetering,
          graph.liveMixer,
          {
            readerStartBeat: 0,
            readerEndBeat: -1,
            orchestra: orchestraOptions(graph),
            startupTrackIds: graph.startupTrackIds,
            selected,
          },
        ));
      if (!valid()) return { ...result, disposition: 'superseded' };
      if (
        prepared.startupDependencySignature !== graph.prepared.startupDependencySignature ||
        (graph.orchestra &&
          prepared.startup.liveOrchestra?.fixedProgram !==
            graph.prepared.startup.liveOrchestra?.fixedProgram)
      )
        throw new Error(
          'The selection requires different startup resources. Reopen project audio.',
        );
      const use = release;
      release = null;
      const media = leases.splice(0);
      await this.auditions.publish(
        attempt,
        host,
        acquired.native.owner,
        (id) => {
          const score = makeSharedPlaybackCandidate(
            prepared,
            { owner: acquired.native!.owner, revision: id, expectedAppliedRevision: 0n },
            { ...graph.keys, events: new Map() },
            acquired.native!.limits,
          );
          return {
            machines: machineResources(prepared, score, graph.keys),
            startBeat: prepared.startBeat,
            endBeat: prepared.endBeat,
            score: { ...score, loop: undefined, fixedChannels: undefined, reanchorBeat: undefined },
          };
        },
        () => {
          for (const lease of media) lease.release();
          use();
        },
        valid,
      );
      if (graph !== this.graph || graph.signal.aborted)
        return { ...result, disposition: 'superseded' };
      graph.auditionPlan = prepared.privateMachinePlan;
      this.trackIntents.clear();
      this.trackIssues.clear();
      await this.coordinator.refresh(fence);
      return { ...result, disposition: 'accepted' };
    } catch (error) {
      if (!current()) return { ...result, disposition: 'superseded' };
      release?.();
      release = null;
      this.auditions.finish(attempt);
      return {
        ...result,
        disposition: 'rejected',
        reason: error instanceof Error ? error.message : String(error),
        exclusiveAvailable: this.canYieldAudition(),
      };
    } finally {
      if (this.auditionStartup?.current === current) this.auditionStartup = undefined;
      this.auditions.finish(attempt);
      for (const lease of leases) lease.release();
      release?.();
      if (!this.auditions.pending && !this.soundingAudition)
        await this.releaseFailedColdStart(fence);
    }
  }

  canYieldAudition() {
    const { native, inputUses, readiness } = this.coordinator.snapshot();
    return (
      !this.exclusive &&
      !this.playbackStarts.size &&
      !this.auditions.pending &&
      !this.soundingAudition &&
      !this.deps.repeatArmed?.() &&
      !inputUses &&
      readiness !== 'preparing' &&
      (!native ||
        ((native.transport === 'stopped' || native.transport === 'completed') &&
          !native.tracks.some((t) => t.pending)))
    );
  }

  async yieldForExclusive(owner: 'audition'): Promise<boolean> {
    if (!this.deps.enabled()) return true;
    if (this.exclusive) return false;
    const fence = this.audioFence();
    const exclusive = {
      owner,
      parked: null as ProjectAudioFence | null,
      rearm: this.coordinator.snapshot().enabled,
      held: this.coordinator.snapshot().powerHeld,
    };
    this.exclusive = exclusive;
    const native = fence && (await this.coordinator.refresh(fence))?.native;
    if (this.exclusive !== exclusive) return false;
    if (this.coordinator.snapshot().inputUses || this.playbackStarts.size) {
      this.exclusive = undefined;
      return false;
    }
    if (
      native &&
      ((native.transport !== 'stopped' && native.transport !== 'completed') ||
        native.tracks.some(({ pending }) => pending !== undefined))
    ) {
      this.exclusive = undefined;
      return false;
    }
    if (fence && !(await this.coordinator.audioOff(fence))) {
      if (this.exclusive === exclusive) this.exclusiveEnded(owner);
      return false;
    }
    if (this.exclusive !== exclusive) return false;
    exclusive.parked = this.audioFence();
    return true;
  }

  exclusiveEnded(owner: 'audition'): void {
    const exclusive = this.exclusive;
    if (exclusive?.owner !== owner) return;
    this.exclusive = undefined;
    if (exclusive.rearm && exclusive.parked) {
      if (exclusive.held) void this.coordinator.powerOn(exclusive.parked);
      else void this.coordinator.audioOn(exclusive.parked);
    }
  }

  /** Wait for the host to finish reconciling edits queued so far, including native acknowledgements. */
  whenEditsSettled(): Promise<void> {
    return this.editQueue;
  }

  /** Returns the native applied record for the active verification scope. */
  observe(): Promise<RuntimeScoreSharedSnapshot> | undefined {
    return this.graph?.handle.read();
  }

  joinRunningScore(): Promise<boolean> | null {
    const status = this.status();
    if (status.audition?.sounding) return this.play().then(Boolean);
    if (status.transport !== 'playing' || status.scoreParticipating || !status.fence) return null;
    return this.command({ ...status.fence, type: 'join-score' }).then(({ ok }) => ok);
  }

  async evaluate(
    request: EvaluateCodeRequest,
    isEditorCurrent: () => boolean = () => true,
  ): Promise<EvaluateCodeResult> {
    const graph = this.graph;
    const status = this.status();
    const current = status.fence;
    const requested = request.fence;
    const decline = (message: string): EvaluateCodeResult => ({
      ok: false,
      routedTo: 'none',
      disposition: 'rejected',
      message,
    });
    if (
      !graph ||
      status.readiness !== 'ready' ||
      !current ||
      !requested ||
      requested.documentId !== current.documentId ||
      requested.sessionId !== current.sessionId ||
      requested.generation !== current.generation
    )
      return decline('Project Audio changed. Turn Power on and evaluate again.');
    if (!isEditorCurrent()) return decline('The editor changed before evaluation could be sent.');
    if (!graph.handle.evaluate)
      return decline('This engine cannot evaluate code. Select the bundled Blue Engine.');
    const fence = this.audioFence();
    const release = fence && this.coordinator.retainInput(fence);
    if (!release) return decline('Project Audio is no longer ready.');
    try {
      return await graph.handle.evaluate(request, isEditorCurrent);
    } finally {
      release();
    }
  }

  get performance(): ProjectPerformance | null {
    const input = this.graph?.performance;
    return input?.isRunning() ? input : null;
  }

  status(): SharedPlaybackStatus {
    const project = this.deps.readProject();
    const audio = this.coordinator.snapshot();
    const native = audio.native;
    const scoreIssue = this.graph?.scoreIssue;
    const { projectAudioLifetime } = loadProgramSettings().realtimeRender;
    const ids = new Map([...(this.graph?.keys.tracks ?? [])].map(([id, key]) => [key, id]));
    const clip = (id?: bigint) =>
      id === undefined
        ? undefined
        : (this.graph?.clips.get(id) ?? this.graph?.preparingClips.get(id));
    return {
      sequence: this.sequence.toString(),
      available: this.deps.enabled(),
      fence: project.documentId
        ? {
            documentId: project.documentId,
            sessionId: project.sessionId,
            documentRevision: project.revision,
            generation: audio.generation.toString(),
            runToken: (native?.runToken ?? 0n).toString(),
            appliedRevision: (native?.appliedRevision ?? 0n).toString(),
            trackIntents: Object.fromEntries(this.trackIntents),
          }
        : null,
      machineApplications:
        this.graph?.handle.audition?.privateMachines && !this.graph.prepared.liveOnly
          ? this.graph.machines.status()
          : undefined,
      audition: {
        available:
          this.deps.enabled() &&
          !this.exclusive &&
          (!this.graph || (!!this.graph.handle.audition && !this.graph.prepared.liveOnly)),
        pending: audio.documentId === project.documentId ? this.auditions.pending : undefined,
        sounding: this.soundingAudition,
      },
      powerHeld: audio.powerHeld,
      liveOnly: !!this.graph?.prepared.liveOnly && !!native,
      evaluationReady: !!native && !!this.graph?.handle.evaluate,
      inputReady: !!this.performance,
      inputReason:
        audio.readiness !== 'ready' || this.performance
          ? undefined
          : this.graph?.prepared.scoreSource === 'csound'
            ? 'This Score uses standard Csound playback. Stop it, turn Project Audio off, then use Power for Live input.'
            : 'This Blue Engine does not support Project Audio input.',
      repeatArmed: this.deps.repeatArmed?.() ?? false,
      inputEpoch: this.performance?.cancellationEpoch.toString(),
      appliedTargets: this.performance?.targets ?? [],
      desired: projectAudioLifetime,
      effective:
        this.deps.enabled() && project.documentId ? audio.effectiveLifetime : projectAudioLifetime,
      readiness: audio.readiness === 'idle' ? 'off' : audio.readiness,
      transport: native?.transport ?? 'stopped',
      scoreParticipating: native?.scoreParticipating ?? false,
      positionBeat: native?.beat,
      bpm: this.graph?.prepared.tempo[0]?.bpm,
      sampleRate: native?.sampleRate,
      reason:
        audio.diagnostic ??
        (scoreIssue?.reason && scoreIssue.revision === project.revision
          ? scoreIssue.reason
          : this.reason),
      tracks:
        native?.tracks.flatMap((track) => {
          const trackId = ids.get(track.trackKey);
          if (!trackId) return [];
          return [
            {
              trackId,
              source: track.source.kind,
              clipId: clip(track.source.instanceId)?.id,
              instanceId: track.source.instanceId?.toString(),
              sceneId: clip(track.source.instanceId)?.sceneId,
              clipPhase: track.clipPhase,
              pending: track.pending && {
                commandId: track.pending.commandId.toString(),
                source: track.pending.source.kind,
                clipId: clip(track.pending.source.instanceId)?.id,
                sceneId: clip(track.pending.source.instanceId)?.sceneId,
                beat: track.pending.crossing?.beat,
                pass: track.pending.crossing?.pass.toString(),
                frame: track.pending.crossing?.frame.toString(),
              },
              issue: this.trackIssues.get(trackId),
            },
          ];
        }) ?? [],
    };
  }

  publishPerformanceStatus(): void {
    this.publishStatus();
  }

  private publishStatus(): void {
    const status = this.status();
    const projected = JSON.stringify({ ...status, sequence: '' });
    if (projected === this.projected) return;
    this.projected = projected;
    this.deps.notify({ ...status, sequence: (++this.sequence).toString() });
  }

  private audioFence(): ProjectAudioFence | null {
    const { documentId, generation } = this.coordinator.snapshot();
    return documentId ? { documentId, generation } : null;
  }

  async play(canStart: () => boolean = () => true): Promise<boolean | null> {
    this.syncProject();
    const intent = this.auditions.invalidate();
    const requested = canStart;
    canStart = () => this.auditions.isTransportCurrent(intent) && requested();
    await this.auditions.settle();
    if (this.replacingStockHost) await this.replacingStockHost;
    if (!canStart()) return false;
    let fence = this.audioFence();
    if (!fence || !this.deps.enabled()) return null;
    if (this.exclusive) return false;
    const before = this.coordinator.snapshot();
    if (
      this.graph?.prepared.scoreSource === 'csound' &&
      this.graph.scoreIssue &&
      (before.native?.transport === 'stopped' || before.native?.transport === 'completed')
    ) {
      if (!(await this.coordinator.replaceCompletedHost(fence, false)) || !canStart()) return false;
      const replacement = this.audioFence();
      if (
        replacement?.documentId !== fence.documentId ||
        replacement.generation !== fence.generation + 1n
      )
        return false;
      fence = replacement;
    }
    this.playbackStarts.add(fence);
    let playing = false;
    let finishPublication: (() => void) | undefined;
    try {
      const state = await this.coordinator.acquire(fence);
      if (!state || !canStart()) return false;
      await this.whenEditsSettled();
      const graph = this.graph;
      if (state.readiness !== 'ready' || !state.native || !graph) return null;
      if (graph.scoreDocumentRevision === -1) {
        await this.queueScoreUpdate();
        if (this.graph === graph && graph.scoreDocumentRevision === -1 && graph.scoreIssue) {
          const host = graph.handle.audition;
          const audio = this.coordinator.snapshot();
          // Play may win after the empty audition host has already opened.
          // A parked device with no preview or other use can be reopened for the full Score.
          if (
            canStart() &&
            graph.scoreIssue.kind === 'restart-required' &&
            host &&
            !this.auditions.owns(host) &&
            audio.native?.transport === 'stopped' &&
            !audio.native.tracks.some((track) => track.pending) &&
            !audio.inputUses
          ) {
            if (!(await this.coordinator.replaceOutput(fence)) || !canStart()) return false;
            const replacement = this.audioFence();
            if (
              replacement?.documentId !== fence.documentId ||
              replacement.generation !== fence.generation + 1n
            )
              return false;
            return this.play(requested);
          }
          this.reason = graph.scoreIssue.reason ?? 'Reopen Project Audio to play the Score.';
          this.publishStatus();
        }
      }
      if (graph.prepared.liveOnly) {
        this.reason =
          'Live-only audio is active. Turn Project Audio off before starting the Score.';
        this.publishStatus();
        return false;
      }
      let native = await graph.handle.read();
      const current = () =>
        canStart() &&
        this.graph === graph &&
        !graph.signal.aborted &&
        this.deps.readProject().revision === graph.scoreDocumentRevision;
      if (!current()) return false;
      if (graph.handle.audition && this.auditions.owns(graph.handle.audition)) {
        finishPublication = this.auditions.trackPublication();
        playing = await this.auditions.leave(
          graph.handle.audition,
          native.owner,
          graph.prepared.startBeat,
          intent,
        );
        if (playing) {
          await this.coordinator.refresh(fence);
          return canStart();
        }
      }
      if (!current()) return false;
      playing = native.transport === 'playing' && native.scoreParticipating;
      if (playing) return true;
      if (native.transport === 'playing') {
        native = await this.ensureScoreReaderWindow(graph, native, native.beat, current, true);
      }
      const { prepared } = graph;
      const stockScore = prepared.scoreSource === 'csound';
      if (
        !stockScore &&
        native.transport === 'stopped' &&
        this.deps.readProject().data?.isLoopRendering()
      ) {
        const loop = await this.musical(fence, native, {
          kind: 'set-loop',
          loop: { startBeat: prepared.startBeat, endBeat: prepared.endBeat },
        });
        if (!admitted(loop)) return false;
      }
      if (!current()) return false;
      // Play advances the run on the engine before the coordinator can see
      // it. Keep Stop behind the receipt and refresh, never behind preparation.
      finishPublication ??= this.auditions.trackPublication();
      if (stockScore) this.stockLoopArmed = true;
      const result = await this.musical(
        fence,
        native,
        native.transport === 'playing'
          ? { kind: 'join-score' }
          : {
              kind: 'play',
              positionBeat: prepared.startBeat,
              boundedEndBeat: !stockScore && prepared.bounded ? prepared.endBeat : undefined,
            },
      );
      if (!admitted(result)) return false;
      const confirmed =
        result.code === 'applied' ? result : await this.awaitControl(graph, result.identity);
      playing = confirmed.code === 'applied';
      if (playing) {
        if (confirmed.kind === 'play' && prepared.bounded && !stockScore)
          graph.boundedPlayRun = confirmed.runToken;
        await this.coordinator.refresh(fence);
      }
      return playing && canStart();
    } finally {
      finishPublication?.();
      this.playbackStarts.delete(fence);
      if (!playing) await this.releaseFailedColdStart(fence);
      else if (this.coordinator.snapshot().native?.transport === 'completed')
        this.replaceStockHost(true);
    }
  }

  async stop(): Promise<boolean> {
    this.stockLoopArmed = false;
    const intent = this.auditions.invalidate();
    this.graph?.orchestra?.cancel();
    const fence = this.audioFence();
    await this.auditions.settle();
    if (
      !this.auditions.isTransportCurrent(intent) ||
      fence?.generation !== this.audioFence()?.generation
    )
      // This Stop lost ownership. Do not fall through to a replacement engine.
      return true;
    const state = this.coordinator.snapshot();
    if (!fence || (state.readiness !== 'preparing' && state.readiness !== 'ready')) return false;
    const graph = this.graph;
    const requested = state.native;
    if (!graph || !requested) {
      await this.coordinator.stop(fence);
      return true;
    }

    if (graph.handle.audition && this.auditions.owns(graph.handle.audition)) {
      if (await this.auditions.leave(graph.handle.audition, requested.owner, undefined, intent)) {
        await this.coordinator.refresh(fence);
        return true;
      }
    }
    // A Score edit may supersede the revision checked for Stop. The host and
    // musical run observed at invocation still own the request.
    const sameRun = (native: RuntimeScoreSharedSnapshot | null | undefined) =>
      this.auditions.isTransportCurrent(intent) &&
      this.graph === graph &&
      !graph.signal.aborted &&
      native?.owner.sessionId === requested.owner.sessionId &&
      native.owner.generation === requested.owner.generation &&
      native.runToken === requested.runToken;
    const deadline = Date.now() + 1500;
    let commandId: bigint | undefined;
    let failure = 'Blue Engine did not confirm Stop.';
    do {
      const native = (await this.coordinator.refresh(fence))?.native;
      if (!native || !sameRun(native)) return true;
      let result = native.results.find((item) => item.identity === commandId);
      if (commandId === undefined) {
        const command = this.intent(native, { kind: 'stop' });
        const outcome = await this.coordinator.stop(
          fence,
          command as RuntimeScoreSharedControl & { kind: 'stop' },
        );
        if (!outcome) return true;
        if (outcome.status !== 'processed') {
          const latest = this.coordinator.snapshot().native;
          if (!latest || !sameRun(latest)) return true;
          if (outcome.status === 'stale' && latest.appliedRevision > native.appliedRevision)
            continue;
          failure = outcome.reason;
          break;
        }
        commandId = command.commandId;
        result = outcome.result;
      }
      if (result?.code === 'applied') {
        if (graph.prepared.scoreSource === 'csound') await this.replaceStockHost(false);
        return true;
      }
      if (result?.code === 'stale' && result.reason === 'stale-revision') {
        commandId = undefined;
        continue;
      }
      if (result && !admitted(result)) {
        failure = resultReason(result);
        break;
      }
      await new Promise((resolve) => setTimeout(resolve, 15));
    } while (Date.now() < deadline);
    if (sameRun(this.coordinator.snapshot().native)) {
      this.reason = failure;
      this.publishStatus();
    }
    // Shared transport owned this request even if it was superseded or refused.
    return true;
  }

  private replaceStockHost(completed: boolean): Promise<boolean> | undefined {
    if (this.replacingStockHost) return this.replacingStockHost;
    const graph = this.graph;
    const fence = this.audioFence();
    if (!fence || graph?.prepared.scoreSource !== 'csound') return;
    const loop =
      completed &&
      this.stockLoopArmed &&
      !this.exclusive &&
      Boolean(this.deps.readProject().data?.isLoopRendering());
    const replace = this.coordinator.replaceCompletedHost(fence, !loop && !this.exclusive);
    this.replacingStockHost = replace;
    void replace.then((replaced) => {
      if (this.replacingStockHost === replace) this.replacingStockHost = undefined;
      const owner = this.audioFence();
      if (
        replaced &&
        loop &&
        owner?.documentId === fence.documentId &&
        owner.generation === fence.generation + 1n &&
        !this.exclusive
      ) {
        if (this.stockLoopArmed && this.deps.readProject().data?.isLoopRendering())
          this.deps.restartStockLoop?.();
        else if (this.coordinator.snapshot().enabled)
          // Replacement skipped warm preparation in anticipation of another Play.
          void this.coordinator.audioOn(owner);
      }
    });
    return replace;
  }

  async command(
    request: SharedPlaybackIntent,
    requireObservedIntent = false,
  ): Promise<ClipPlaybackResult> {
    const status = this.status();
    // The receipt names the canonical edit. Its audio revision can already have
    // advanced before the renderer receives the matching status notification.
    if (request.type === 'seek' && request.fromRenderStart && status.fence) {
      if (this.deps.readProject().data?.getRenderStartTime() !== request.positionBeat)
        return failed('The render start changed before playback could seek.');
      if (BigInt(request.appliedRevision) < BigInt(status.fence.appliedRevision))
        request = { ...request, appliedRevision: status.fence.appliedRevision };
    }
    if (
      status.fence === null ||
      Object.entries(status.fence).some(
        ([key, value]) =>
          key !== 'trackIntents' && request[key as keyof typeof status.fence] !== value,
      )
    ) {
      return failed(
        'The document, musical run, or shared revision changed. Use the current playback controls.',
      );
    }
    const targets = this.intentTargets(request, status);
    if ('trackId' in request && !targets.length)
      return failed('That Track is no longer part of the project.');
    const observed = request.trackIntents;
    if (
      targets.length &&
      ((requireObservedIntent && !observed) ||
        (observed &&
          targets.some(
            (id) =>
              (Object.hasOwn(observed, id) ? observed[id] : '0') !==
              (this.trackIntents.get(id) ?? '0'),
          )))
    ) {
      return failed(
        'A newer playback request already changed this Track. Use its current controls.',
      );
    }
    const id = (++this.nextTrackIntent).toString();
    for (const target of targets) {
      this.trackIntents.set(target, id);
      this.trackIssues.delete(target);
    }
    if (targets.length) this.publishStatus();
    const seekIntent = request.type === 'seek' ? ++this.latestSeekIntent : undefined;
    const intent: TrackIntent = {
      id,
      targets,
      clipId: 'clipId' in request ? request.clipId : undefined,
      current: (trackId) => {
        const project = this.deps.readProject();
        const audio = this.coordinator.snapshot();
        if (
          project.documentId !== request.documentId ||
          project.revision !== request.documentRevision ||
          (seekIntent !== undefined && seekIntent !== this.latestSeekIntent) ||
          audio.generation.toString() !== request.generation ||
          (audio.native?.runToken ?? 0n).toString() !== request.runToken
        )
          return false;
        return trackId
          ? this.trackIntents.get(trackId) === id
          : targets.every((target) => this.trackIntents.get(target) === id);
      },
    };
    const startupFence = request.type === 'launch' ? this.audioFence() : null;
    if (startupFence) this.playbackStarts.add(startupFence);
    const result = await this.performCommand(request, intent).finally(() => {
      if (startupFence) this.playbackStarts.delete(startupFence);
    });
    if (!result.ok) {
      for (const trackId of targets.filter((target) => intent.current(target))) {
        this.trackIssues.set(trackId, {
          commandId: id,
          reason: result.reason,
          clipId: intent.clipId,
        });
      }
      this.publishStatus();
      if (startupFence) {
        await this.releaseFailedColdStart(startupFence, () => {
          if (intent.current()) this.reason = result.reason;
        });
        const latest = this.status();
        if (
          !this.deps.requireLiveMixer &&
          !this.coordinator.hasFailedRelease &&
          targets.length > 0 &&
          intent.current() &&
          !this.exclusive &&
          latest.readiness === 'failed' &&
          latest.transport === 'stopped' &&
          !latest.scoreParticipating &&
          !latest.tracks.some((track) => track.source === 'clip' || track.pending)
        ) {
          return { ...result, standaloneRetry: { status: latest, trackIds: targets } };
        }
      }
      if (request.type === 'launch' && targets.length) return { ...result, launchIntentId: id };
    }
    return result;
  }

  /** A launcher can be used before the renderer has received the audio snapshot. */
  commandFromClipControls({
    documentId,
    sessionId,
    revision,
    ...request
  }: ClipPlaybackRequest): Promise<ClipPlaybackResult> {
    this.syncProject();
    const { fence, tracks } = this.status();
    if (
      !fence ||
      fence.documentId !== documentId ||
      fence.sessionId !== sessionId ||
      fence.documentRevision !== revision
    )
      return Promise.resolve(failed('The project changed. Use the current playback controls.'));
    if (request.type === 'launch-scene' || request.type === 'launch-clip') {
      return this.command({
        ...fence,
        type: 'launch',
        sceneId: request.sceneId,
        clipId: 'clipId' in request ? request.clipId : undefined,
      });
    }
    if (request.type === 'stop-all') return this.command({ ...fence, type: 'stop-all-clips' });
    if (request.type === 'stop-track')
      return this.command({ ...fence, type: 'stop-track', trackId: request.trackId });
    const track =
      'trackId' in request
        ? tracks.find(({ trackId }) => trackId === request.trackId)
        : tracks.find((track) =>
            request.type === 'stop-clip'
              ? track.sceneId === request.sceneId && track.clipId === request.clipId
              : track.pending?.sceneId === request.sceneId &&
                track.pending?.clipId === request.clipId,
          );
    if (!track) return Promise.resolve(failed('That Clip instance is no longer active.'));
    if (request.type === 'stop-clip' && track.instanceId)
      return this.command({
        ...fence,
        type: 'stop-clip',
        trackId: track.trackId,
        clipId: request.clipId,
        instanceId: track.instanceId,
      });
    if (request.type !== 'stop-clip' && track.pending)
      return this.command({
        ...fence,
        type: 'cancel-track',
        trackId: track.trackId,
        commandId: track.pending.commandId,
      });
    return Promise.resolve(failed('That Clip request is no longer active.'));
  }

  private async releaseFailedColdStart(
    fence: ProjectAudioFence,
    onRelease?: () => void,
  ): Promise<void> {
    const audio = this.coordinator.snapshot();
    if (
      audio.generation !== fence.generation ||
      audio.effectiveLifetime !== 'renderOnPlay' ||
      audio.native?.transport !== 'stopped'
    )
      return;
    await this.coordinator.refresh(fence);
    await this.coordinator.releaseIfIdle(fence, () => {
      if (
        [...this.playbackStarts].some((start) => start.generation === fence.generation) ||
        this.graph?.preparingClips.size
      )
        return false;
      onRelease?.();
      return true;
    });
  }

  private intentTargets(request: SharedPlaybackIntent, status: SharedPlaybackStatus): string[] {
    const data = this.deps.readProject().data;
    const trackIds = () =>
      Array.from(data?.getScore() ?? []).flatMap((group) =>
        group instanceof TrackLayerGroup ? group.map((track) => track.getUniqueId()) : [],
      );
    if (
      request.type === 'return-track' ||
      request.type === 'return-now' ||
      request.type === 'cancel-track' ||
      request.type === 'stop-track' ||
      request.type === 'stop-clip'
    )
      return trackIds().includes(request.trackId) ? [request.trackId] : [];
    if (request.type === 'launch') {
      const scene = data?.getClips().getScene(request.sceneId);
      return (scene?.cells ?? [])
        .filter((cell) => !request.clipId || (cell.kind === 'clip' && cell.id === request.clipId))
        .map(({ trackId }) => trackId);
    }
    if (request.type === 'return-all') {
      return status.tracks
        .filter(({ source, pending }) => source !== 'score' || pending)
        .map(({ trackId }) => trackId);
    }
    if (request.type === 'stop-all-clips') {
      return trackIds();
    }
    return [];
  }

  private async performCommand(
    request: SharedPlaybackIntent,
    intent: TrackIntent,
  ): Promise<ClipPlaybackResult> {
    const status = this.status();
    if (request.type === 'set-lifetime') {
      if (!status.available) return failed('Shared project audio is unavailable in this session.');
      const saved = updateProjectAudioLifetime(request.lifetime);
      if (!saved.ok)
        return failed(
          saved.validationIssues?.[0]?.message ??
            'The project audio preference could not be saved.',
        );
      this.syncProject();
      return succeeded;
    }
    if (
      request.type === 'stop-track' &&
      (status.transport === 'stopped' || status.transport === 'completed') &&
      !status.tracks.some(({ trackId, pending }) => trackId === request.trackId && pending)
    ) {
      return succeeded;
    }
    const fence = this.audioFence();
    if (!fence || !status.available)
      return failed('Shared playback requires a qualified project audio profile.');
    try {
      this.reason = undefined;
      if (request.type === 'audio-off') {
        this.auditions.invalidate();
        if (this.exclusive) this.exclusive.rearm = false;
        return (await this.coordinator.audioOff(fence))
          ? succeeded
          : failed('Project audio could not be closed.');
      }
      if (this.exclusive)
        return failed('Stop the exclusive audio performance before enabling project audio.');
      if (request.type === 'audio-on') {
        const selected = await this.coordinator.powerOn(fence);
        return selected && selected.readiness !== 'failed'
          ? succeeded
          : failed(selected?.diagnostic ?? 'Project audio was replaced.');
      }
      if (this.soundingAudition) {
        if (request.type === 'join-score')
          return (await this.play()) ? succeeded : failed('Unable to return to the Score.');
        return failed('Stop the audition or press Play to return to the Score.');
      }
      const state =
        request.type === 'launch'
          ? await this.coordinator.acquire(fence)
          : this.coordinator.snapshot();
      const graph = this.graph;
      const data = this.deps.readProject().data;
      if (!state?.native || !graph || !data)
        return failed(state?.diagnostic ?? 'Project audio is unavailable.');
      if (graph.prepared.liveOnly)
        return failed('Turn Live-only Project Audio off before starting Score or Clips.');
      const renderStartSeek = request.type === 'seek' && request.fromRenderStart;
      if (renderStartSeek) {
        if (graph.prepared.scoreSource === 'csound')
          return failed(
            'Render start saved. This project plays the full Score in Csound. Press Stop, then Play to start there.',
          );
        await this.whenEditsSettled();
        if (!intent.current() || this.graph !== graph)
          return failed('A newer playback request replaced this action.');
      }
      const native = await graph.handle.read();
      if (this.graph !== graph || native.runToken.toString() !== request.runToken)
        return failed('The musical run changed. Use the current playback controls.');
      if (intent.targets.length && !intent.targets.some((trackId) => intent.current(trackId)))
        return failed('A newer playback request replaced this action.');
      if (
        (renderStartSeek ||
          ['return-track', 'return-now', 'return-all', 'join-score'].includes(request.type)) &&
        graph.scoreDocumentRevision !== request.documentRevision
      ) {
        const issue = graph.scoreIssue;
        if (issue?.revision === request.documentRevision) {
          if (issue.kind === 'restart-required') {
            throw new Error('To use the edited Score, click Audio Off, then press Play.');
          }
          return failed(`The current Score revision could not be installed. ${issue.reason}`);
        }
        return failed(
          'The current Score revision is still preparing. Try again when project audio is ready.',
        );
      }
      if (request.type === 'join-score') {
        const ready =
          native.transport === 'playing' && !native.scoreParticipating
            ? await this.ensureScoreReaderWindow(
                graph,
                native,
                native.beat,
                () => intent.current(),
                true,
              )
            : native;
        const result = await this.musical(fence, ready, { kind: 'join-score' });
        return admitted(result) ? succeeded : failed(resultReason(result));
      }
      if (request.type === 'pause' || request.type === 'resume' || request.type === 'seek') {
        const clearEnd =
          renderStartSeek && !graph.prepared.bounded && graph.boundedPlayRun === native.runToken;
        if (clearEnd && !this.deps.bridge()?.getClient()?.supportsRuntimeScoreSharedClearEnd())
          return failed(
            'This Blue Engine cannot clear the playing range. Press Stop, then Play to use the new render start.',
          );
        let commandState = native;
        if (request.type === 'seek' && !intent.current())
          return failed('A newer Seek replaced this request.');
        if (
          request.type === 'seek' &&
          (native.transport === 'playing' || native.transport === 'paused')
        )
          commandState = await this.ensureScoreReaderWindow(
            graph,
            native,
            request.positionBeat,
            () => intent.current(),
          );
        const result = await this.musical(
          fence,
          commandState,
          request.type === 'seek'
            ? {
                kind: 'seek',
                positionBeat: request.positionBeat,
                ...(clearEnd && { clearBoundedEnd: true as const }),
              }
            : { kind: request.type },
        );
        return admitted(result) ? succeeded : failed(resultReason(result));
      }
      if (request.type === 'launch')
        return await this.launch(fence, native, graph, data, request, intent);
      const parkedTrackStop =
        request.type === 'stop-track' &&
        (native.transport === 'stopped' || native.transport === 'completed');
      if (request.type === 'cancel-track' || parkedTrackStop) {
        const key = graph.keys.tracks.get(request.trackId);
        const pending = native.tracks.find((track) => track.trackKey === key)?.pending;
        if (!pending || key === undefined) {
          return parkedTrackStop
            ? succeeded
            : failed('The queued change was already applied, cancelled or replaced.');
        }
        if (request.type === 'cancel-track' && pending.commandId.toString() !== request.commandId)
          return failed('The queued change was already applied, cancelled or replaced.');
        const result = await this.musical(
          fence,
          native,
          {
            kind: 'cancel',
            targetCommandId: pending.commandId,
            trackKeys: [key],
          },
          intent,
        );
        if (!admitted(result)) return failed(resultReason(result));
        const deadline = Date.now() + 1000;
        do {
          const observed = await this.coordinator.refresh(fence);
          if (!observed?.native || observed.native.runToken !== native.runToken)
            return failed('The musical run changed before cancellation completed.');
          const settled = observed.native.results.find(
            ({ identity }) => identity === result.identity,
          );
          if (settled)
            return settled.code === 'cancelled' ? succeeded : failed(resultReason(settled));
          await new Promise((resolve) => setTimeout(resolve, 15));
        } while (Date.now() < deadline);
        return failed('The engine has not confirmed cancellation.');
      }
      if (request.type === 'stop-clip') {
        const track = native.tracks.find(
          ({ trackKey }) => trackKey === graph.keys.tracks.get(request.trackId),
        );
        if (
          track?.source.kind !== 'clip' ||
          track.source.instanceId.toString() !== request.instanceId ||
          graph.clips.get(track.source.instanceId)?.id !== request.clipId
        )
          return failed('That Clip instance is no longer playing.');
        const result = await this.musical(
          fence,
          native,
          {
            kind: 'stop-clip',
            trackKey: track.trackKey,
            instanceId: track.source.instanceId,
          },
          intent,
        );
        if (!admitted(result)) return failed(resultReason(result));
        const confirmed = await this.awaitControl(graph, result.identity);
        return confirmed.code === 'applied' ? succeeded : failed(resultReason(confirmed));
      }
      if (request.type === 'stop-all-clips') {
        const result = await this.musical(
          fence,
          native,
          {
            kind: 'stop-all-clips',
            grid: grids[data.getClips().launchQuantization],
          },
          intent,
        );
        return admitted(result) ? succeeded : failed(resultReason(result));
      }
      const stop = request.type === 'stop-track';
      const selected =
        'trackId' in request
          ? [graph.keys.tracks.get(request.trackId)]
          : native.tracks
              .filter((track) => track.source.kind !== 'score' || track.pending !== undefined)
              .map((track) => track.trackKey);
      const changes: RuntimeScoreSharedChange[] = selected.flatMap((trackKey) =>
        trackKey === undefined
          ? []
          : [
              {
                trackKey,
                source: { kind: stop ? 'stopped' : 'score' },
                entry: 'triggerFromStart',
              },
            ],
      );
      if (!changes.length) return succeeded;
      const grid =
        request.type === 'return-now' ? 'immediate' : grids[data.getClips().launchQuantization];
      const reserved = await this.musical(
        fence,
        native,
        {
          kind: 'reserve',
          grid,
          changes,
          prepared: true,
        },
        intent,
      );
      return admitted(reserved) ? succeeded : failed(resultReason(reserved));
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      if (!intent.targets.length && intent.current()) this.reason = reason;
      this.publishStatus();
      if (error instanceof ClipPreparationError && error.missingInstrument !== undefined)
        return { ok: false, reason, missingInstrument: error.missingInstrument };
      return failed(reason);
    }
  }

  private intent(native: RuntimeScoreSharedSnapshot, body: ControlBody): RuntimeScoreSharedControl {
    const graph = this.graph;
    if (!graph) throw new Error('Project audio has stopped.');
    if (graph.nextCommand <= native.lastCommandId) graph.nextCommand = native.lastCommandId + 1n;
    return {
      ...body,
      owner: native.owner,
      commandId: graph.nextCommand++,
      requiredAppliedRevision: native.appliedRevision,
      runToken: native.runToken,
    };
  }

  private async ensureScoreReaderWindow(
    graph: Graph,
    native: RuntimeScoreSharedSnapshot,
    positionBeat: number,
    isCurrent: () => boolean,
    join = false,
  ): Promise<RuntimeScoreSharedSnapshot> {
    // A Clips-first join follows the rolling transport instead of applying the
    // authored render selection used for Play from rest.
    const needsOpenEnd = join && graph.prepared.bounded && !graph.scoreReaderUnbounded;
    if (
      graph.prepared.scoreSource === 'csound' ||
      (!needsOpenEnd && positionBeat >= graph.scoreReaderStartBeat)
    )
      return native;

    const projectRevision = this.deps.readProject().revision;
    await this.queueScoreUpdate({
      startBeat: positionBeat,
      unbounded: needsOpenEnd,
      current: isCurrent,
    });
    const updated = await graph.handle.read();
    if (
      this.graph !== graph ||
      !isCurrent() ||
      updated.runToken !== native.runToken ||
      graph.scoreDocumentRevision !== projectRevision ||
      (needsOpenEnd && !graph.scoreReaderUnbounded) ||
      positionBeat < graph.scoreReaderStartBeat
    )
      throw new Error('Playback changed while preparing additional Score audio.');
    return updated;
  }

  private async musical(
    fence: ProjectAudioFence,
    native: RuntimeScoreSharedSnapshot,
    body: ControlBody,
    intent?: TrackIntent,
  ) {
    const command = this.intent(native, body);
    const graph = this.graph;
    if (intent && graph) {
      graph.commandIntents.set(command.commandId, intent);
      if (graph.commandIntents.size > native.limits.appliedRecords)
        graph.commandIntents.delete(graph.commandIntents.keys().next().value!);
    }
    const outcome = await this.coordinator.control(fence, command);
    if (outcome.status !== 'processed') throw new Error(outcome.reason);
    return outcome.result;
  }

  private async start(
    activation: ProjectAudioFence & { signal: AbortSignal },
  ): Promise<SharedPlaybackEngineHandle | null> {
    // The active project can be edited or undone while probing, preparing media,
    // or opening the parked host. Only the current authored revision can adopt.
    for (;;) {
      activation.signal.throwIfAborted();
      const project = this.deps.readProject();
      try {
        return await this.startRevision(activation, project);
      } catch (error) {
        // Even a newer authored revision must wait for confirmed device release.
        if (error instanceof ProjectAudioRollbackError) throw error;
        if (error instanceof ColdAuditionSuperseded) continue;
        const current = this.deps.readProject();
        if (
          activation.signal.aborted ||
          current.documentId !== activation.documentId ||
          current.revision === project.revision
        )
          throw error;
      }
    }
  }

  private async startRevision(
    activation: ProjectAudioFence & { signal: AbortSignal },
    project: Readonly<ProjectSessionSnapshot>,
  ): Promise<SharedPlaybackEngineHandle | null> {
    const { documentId, generation, signal } = activation;
    const { data } = project;
    const bridge = this.deps.bridge();
    if (!data || !bridge || project.documentId !== documentId)
      throw new Error('The project audio owner changed.');
    let startupAdmitted = false;
    const auditionForGeneration = () => {
      const audition = this.auditionStartup;
      return audition?.fence.generation === generation ? audition : undefined;
    };
    let coldAudition: typeof this.auditionStartup;
    const isCurrent = () =>
      !signal.aborted &&
      this.deps.readProject().documentId === documentId &&
      (startupAdmitted ||
        (this.deps.readProject().revision === project.revision &&
          (!coldAudition || coldAudition.current()))) &&
      this.deps.bridge() === bridge;
    const dir = this.deps.projectDirectory();
    const leases: Lease[] = [];
    // Until the coordinator receives its handle this call owns the native
    // session, including a graph that has only partly completed registration.
    let rollback: (() => Promise<void>) | undefined;
    try {
      const requiresMixer = this.deps.requireLiveMixer === true && data.getMixer().isEnabled();
      const [emitMetering, mixerSupported] = await Promise.all([
        bridge.probeMixerMeteringSupport(),
        bridge.probeLiveMixerRevisionSupport(requiresMixer),
      ]);
      const liveMixer =
        mixerSupported && data.getMixer().isEnabled()
          ? bridge.getLiveMixerCompileOptions()
          : undefined;
      if (!isCurrent()) throw new Error('Project audio preparation was cancelled.');
      const orchestra: LiveOrchestraCompileOptions | undefined = bridge.supportsLiveOrchestra?.()
        ? bridge.supportsLiveOrchestraStructural?.()
          ? { coldSources: true, coldTrackSources: true }
          : {}
        : undefined;
      // An audition can be replaced while its generator or media awaits I/O.
      // Keep the one pending device acquisition and use only the latest attempt.
      let selection: Eligible | undefined;
      let candidate = auditionForGeneration();
      const auditionRequested = !!candidate;
      while (candidate && isCurrent()) {
        if (candidate.current()) {
          try {
            selection = await candidate.prepare(signal, emitMetering, liveMixer, orchestra);
          } catch (error) {
            if (candidate.current() || !isCurrent()) throw error;
          }
          if (candidate.current()) {
            coldAudition = candidate;
            break;
          }
        }
        selection = undefined;
        const next = auditionForGeneration();
        candidate = next === candidate ? undefined : next;
      }
      if (!isCurrent()) throw new Error('Project audio preparation was cancelled.');
      if (auditionRequested && !selection && !this.coordinator.wantsProjectHost(activation))
        return null;
      const startupData = coldAudition ? createSharedAuditionBase(data) : data;
      if (coldAudition) transferProjectEditorIdentities(data, startupData);
      const prepared = await this.prepareScore(
        startupData,
        dir,
        signal,
        isCurrent,
        leases,
        emitMetering,
        liveMixer,
        { orchestra, selectionTables: selection?.startup.machineTables },
      );
      if (!isCurrent()) throw new Error('Project audio preparation was cancelled.');
      if (requiresMixer && !prepared.startup.liveMixer)
        throw new Error(
          'The project mixer exceeds the supported live mixer layout or effect limits.',
        );
      const stockScore = prepared.scoreSource === 'csound';
      const properties = data.getProjectProperties();
      const realtime = {
        sampleRate: Number(properties.sampleRate),
        channels: Number(properties.channels),
        ksmps: Number(properties.ksmps),
        zeroDbFS: properties.useZeroDbFS ? Number(properties.zeroDbFS) : 32768,
      };
      const keys: SharedPlaybackKeys = {
        tracks: new Map(),
        events: new Map(),
        trackTargets: bridge.supportsLiveOrchestraStructural?.()
          ? new Map(
              prepared.startup.liveOrchestra?.definitions.flatMap((d) =>
                d.owner.kind === 'track' ? [[d.owner.trackId, d.publicId] as const] : [],
              ),
            )
          : undefined,
      };
      let revision = BigInt(project.revision) + 1n;
      const handle = await bridge.startSharedPlayback({
        startup: {
          sessionId: generation,
          stockScore,
          isCurrent,
          onUnexpectedExit: (reason) => {
            if (isCurrent()) this.coordinator.fault({ documentId, generation }, reason);
          },
          describePublicationRejection: (candidate, result) =>
            publicationRejection(result, candidate, prepared, keys, data),
          prepare: (initial, owner) => {
            if (initial.readiness === 'host-fault') {
              throw new Error(
                `Shared project audio failed at frame ${initial.frame}. Correct the playback error, then choose Audio On or Play to retry.`,
              );
            }
            const qualified = preflightSharedPlayback({
              handshake: true,
              realtime,
              engine: {
                readiness: initial.readiness,
                format: initial,
              },
            });
            if (!qualified.eligible) throw new Error(qualified.reason);
            if (!initial.retainedClips || initial.retirementThroughCommandId === undefined)
              throw new Error('Shared playback needs a Blue Engine that reports Clip retirement.');
            const candidate = makeSharedPlaybackCandidate(
              prepared.privateMachinePlan ? { ...prepared, events: [] } : prepared,
              { owner, revision, expectedAppliedRevision: 0n },
              keys,
              initial.limits,
              [],
              launchGrid(data),
            );
            if (!stockScore && !coldAudition && data.isLoopRendering())
              candidate.loop = scoreLoop(prepared, true);
            return candidate;
          },
        },
        csd: prepared.startup.csdText,
        parameters: prepared.startup.parameters,
        automationTiming: stockScore ? this.deps.automationTiming?.(data) : undefined,
        liveMixer: liveMixerStartup(
          prepared.startup.liveMixer,
          documentId,
          project.revision,
          (issue) => {
            if (this.graph?.signal === signal)
              this.graph.routingPending = Boolean(issue.restartRequired && issue.detail);
            this.deps.onMixerIssue?.(issue);
          },
          data,
        ),
        workingDirectory: dir,
        engineOptions: [
          ...this.deps.engineOptions(data, dir),
          ...(prepared.liveOnly ? ['--omacro:BLUE_LIVE=1', '--smacro:BLUE_LIVE=1'] : []),
        ],
        meterBindingMap:
          prepared.startup.meterBindingMap &&
          buildMeterBindingMapPayload(data, prepared.startup.meterBindingMap),
      });
      const close = async () => {
        await handle.dispose();
        for (const lease of leases.splice(0)) lease.release();
      };
      rollback = close;
      if (!isCurrent()) throw new Error('Project audio preparation was cancelled.');
      if (prepared.liveOnly && !handle.input) {
        throw new Error(
          'This engine cannot play Blue Live input. Select the bundled Blue Engine or press Play for ordinary Score playback.',
        );
      }
      if (prepared.privateMachinePlan) {
        const initial = await handle.read();
        const candidate = makeSharedPlaybackCandidate(
          prepared,
          {
            owner: initial.owner,
            revision: ++revision,
            expectedAppliedRevision: initial.appliedRevision,
          },
          keys,
          initial.limits,
          [],
          launchGrid(data),
        );
        const machines = machineResources(prepared, candidate, keys);
        if (!machines) throw new Error('Missing startup Machine bindings.');
        await this.auditions.publishProject(handle.audition, candidate, machines, isCurrent);
        if (!isCurrent()) throw new Error('Project audio preparation was cancelled.');
      }
      startupAdmitted = true;
      const mixerParameterIds = this.deps.registerRuntimePerformance
        ? new Set(
            getMixerOwnerParameters(data.getMixer()).map((parameter) => parameter.getUniqueId()),
          )
        : undefined;
      const liveMixerControlChannels =
        mixerParameterIds &&
        new Set(
          (prepared.startup.parameters ?? []).flatMap((parameter) => {
            const name = parameter.getCompilationVarName();
            return name && mixerParameterIds.has(parameter.getUniqueId()) ? [name] : [];
          }),
        );
      const graph: Graph = {
        sampleTables: new MachineSampleTables(),
        machines: new SharedMachineReconciliation(data, project.revision, project.stateId),
        liveMixerControlChannels,
        startupTrackIds: prepared.trackIds,
        installedMixer: prepared.startup.liveMixer?.routing
          ? snapshotInstalledMixer(data.getMixer())
          : undefined,
        handle,
        keys,
        prepared,
        clips: new Map(),
        preparingClips: new Map(),
        clipLeases: new Map(),
        capturedClips: new Map(),
        captureOverflow: false,
        scoreLeases: new Map(),
        scoreSubmissions: new Map(),
        revision,
        documentRevision: coldAudition ? -1 : project.revision,
        scoreDocumentRevision: coldAudition ? -1 : project.revision,
        scoreReaderStartBeat: data.getRenderStartTime(),
        scoreReaderUnbounded: false,
        nextCommand: 1n,
        nextInstance: 1n,
        commandIntents: new Map(),
        emitMetering,
        liveMixer: liveMixer && {
          ...liveMixer,
          sharedEffectAutomation: prepared.startup.sharedEffectAutomation ?? [],
        },
        loopEnabled: data.isLoopRendering(),
        signal,
      };
      let releaseRuntimePerformance: (() => void) | undefined;
      const capturePath = process.env.BLUE_SHARED_PLAYBACK_CAPTURE_PATH;
      let captured: RuntimeScoreSharedSnapshot | undefined;
      let detached = false;
      let closed = false;
      const dispose = async () => {
        if (closed) return;
        try {
          if (!detached) {
            detached = true;
            await this.detachGraph(
              graph,
              releaseRuntimePerformance,
              Boolean(capturePath && captured),
            );
          }
        } finally {
          // Detach once, but keep the engine's media pinned across close retries.
          await close();
          closed = true;
          if (handle.audition) this.auditions.closed(handle.audition);
          for (const lease of graph.scoreLeases.values()) lease.release();
          graph.scoreLeases.clear();
          for (const lease of graph.clipLeases.keys()) lease.release();
          graph.clipLeases.clear();
          if (capturePath && captured)
            await this.writeCaptureActions(capturePath, captured, graph, documentId);
        }
      };
      rollback = dispose;
      this.retainScoreReaders(graph, prepared, leases);
      for (const lease of leases.splice(0)) lease.release();
      const client = bridge.getClient();
      const gateIntent = resolveMixerGateIntent(data.getMixer(), Boolean(liveMixer));
      if (client && gateIntent && prepared.startup.mixerGateBindings) {
        const publisher = new MixerGatePublisher({
          setChannels: (entries) => client.setChannels(entries, { orderedGateWrite: true }),
          getChannels: (names) => client.getChannels(names),
        });
        publisher.setBindings('timeline', prepared.startup.mixerGateBindings);
        graph.gates = { publisher, values: gateIntent.values };
      }
      this.graph = graph;
      if (handle.input) {
        const fence = { documentId, generation };
        graph.performance = new ProjectPerformance({
          generation: Number(generation),
          transport: handle.input,
          machineContext: handle.audition?.privateMachines
            ? () => ({
                privateMachineStartup: {
                  csdText: graph.prepared.startup.csdText,
                  machineTables: graph.prepared.startup.machineTables,
                  dependencySignature: graph.prepared.startupDependencySignature,
                },
                acceptedPrivateMachineInstruments: graph.machines.instruments(),
                getMachineIdentity: getRuntimeScoreSourceIdentity,
              })
            : undefined,
          publishPrivate: handle.audition?.privateMachines
            ? (input, machines, current) =>
                this.auditions.publishLive(
                  handle.audition!,
                  handle.input!.owner,
                  input,
                  machines,
                  current,
                )
            : undefined,
          snapshot: () => {
            if (this.graph !== graph || signal.aborted) return null;
            const native = this.coordinator.snapshot().native;
            if (!native) return null;
            const confirmed = graph.confirmedRevision;
            return confirmed !== undefined && confirmed > native.appliedRevision
              ? { sampleRate: native.sampleRate, appliedRevision: confirmed }
              : native;
          },
          targets: () => this.appliedTargets(graph),
          retain: () => this.coordinator.retainInput(fence),
          fault: (reason) => this.coordinator.fault(fence, reason),
          diagnostic: (message) => this.deps.inputDiagnostic?.(message),
        });
      }
      if (handle.orchestra && prepared.startup.liveOrchestra) {
        graph.orchestraDirectory = dir;
        graph.fixedSources = new Map(
          data
            .getArrangement()
            .getArrangement()
            .flatMap((a) => {
              const digest = bodyDigest(a.instr);
              return a.enabled && digest
                ? [[getLiveOrchestraAssignmentKey(a), digest] as const]
                : [];
            }),
        );
        const runtime = new LiveOrchestraReconciliation({
          plan: prepared.startup.liveOrchestra,
          documentId,
          generation,
          transport: handle.orchestra,
          startupProject: data,
          trackKeys: keys.tracks,
          structuralSupported: Boolean(
            bridge.supportsLiveOrchestraStructural?.() &&
            client?.supportsLiveOrchestraStructural?.(),
          ),
          // A rollback protects subsequent notes, but cannot recreate the missed attack.
          onInitializationFailure: () => {
            graph.captureOverflow = true;
          },
          onStructuralApplied: () => {
            if (this.graph !== graph || signal.aborted) return;
            if (
              graph.scoreIssue ||
              graph.scoreDocumentRevision !== this.deps.readProject().revision
            ) {
              graph.documentRevision = -1;
              this.onProjectEdit();
            }
          },
          capture: capturePath
            ? (action) => {
                const events = (graph.orchestraActions ??= []);
                if (events.length >= 1024) graph.captureOverflow = true;
                else events.push(action);
              }
            : undefined,
          read: () => this.deps.readProject().data!,
          notify: () => {
            if (this.graph === graph) this.publishOrchestra();
          },
        });
        graph.orchestra = runtime;
        signal.addEventListener('abort', () => runtime.dispose(), { once: true });
      }
      releaseRuntimePerformance = this.deps.registerRuntimePerformance?.(
        data,
        prepared.startup,
        bridge,
        () => isCurrent() && this.graph === graph,
      );
      this.publishOrchestra();
      return {
        ...handle,
        singleRun: stockScore,
        read: async () => {
          const snapshot = await handle.read();
          if (capturePath) captured = snapshot;
          return snapshot;
        },
        dispose,
      };
    } catch (error) {
      if (rollback) {
        try {
          await rollback();
        } catch (cause) {
          throw new ProjectAudioRollbackError({ dispose: rollback }, cause);
        }
      } else {
        for (const lease of leases) lease.release();
      }
      if (coldAudition && !coldAudition.current() && !signal.aborted)
        throw new ColdAuditionSuperseded();
      throw error;
    }
  }

  private async detachGraph(
    graph: Graph,
    releaseRuntimePerformance: (() => void) | undefined,
    capture: boolean,
  ): Promise<void> {
    try {
      releaseRuntimePerformance?.();
      if (capture) await graph.orchestra?.pollInitializationFailures();
    } finally {
      const installed = this.graph === graph;
      if (installed) this.graph = null;
      graph.performance?.dispose();
      graph.orchestra?.dispose();
      graph.gates?.publisher.reset('timeline');
      if (installed) this.publishOrchestra();
    }
  }

  private appliedTargets(graph: Graph): readonly CompiledMidiInstrumentTarget[] {
    const targets = graph.prepared.startup.midiInstrumentTargets ?? [];
    const orchestra = graph.orchestra;
    if (!orchestra) return targets;
    const withdrawn = orchestra.withdrawnPublicIds;
    const result = targets.filter((t) => !withdrawn.has(Number(t.runtimeInstrumentId)));
    for (const [trackId, runtimeInstrumentId] of orchestra.acceptedTrackTargets) {
      const previous = result.findIndex((t) => t.kind === 'track' && t.trackId === trackId);
      if (previous >= 0) result.splice(previous, 1);
      result.push({ kind: 'track', trackId, runtimeInstrumentId });
    }
    const cold = orchestra.acceptedColdPublicIds;
    for (const assignment of this.deps.readProject().data?.getArrangement().getArrangement() ??
      []) {
      const runtimeInstrumentId = Number(assignment.arrangementId);
      if (cold.has(runtimeInstrumentId))
        result.push({
          kind: 'orchestra',
          assignmentId: assignment.arrangementId,
          runtimeInstrumentId,
        });
    }
    return result;
  }

  private async writeCaptureActions(
    path: string,
    observed: RuntimeScoreSharedSnapshot,
    graph: Graph,
    documentId: string,
  ): Promise<void> {
    const applied = observed.records
      .map(({ result }) => result)
      .filter(({ code }) => code === 'applied');
    const plays = applied.filter(({ kind }) => kind === 'play');
    const master = await stat(path).catch(() => null);
    const complete = Boolean(
      master?.isFile() &&
      master.size > 16 &&
      this.deps.readProject().documentId === documentId &&
      graph.prepared.bounded &&
      observed.transport === 'stopped' &&
      plays.length === 1 &&
      plays[0]!.runToken !== observed.runToken &&
      !applied.some(({ kind }) => kind === 'stop') &&
      !observed.overflow &&
      !graph.captureOverflow,
    );
    await writeFile(
      `${path}.actions.json`,
      JSON.stringify(
        {
          version: 1,
          complete,
          overflow: observed.overflow || graph.captureOverflow,
          trackKeys: Object.fromEntries(graph.keys.tracks),
          orchestra: graph.orchestraActions ?? [],
          clips: [...graph.capturedClips].map(([instanceId, { id: clipId, sceneId }]) => ({
            instanceId,
            clipId,
            sceneId,
          })),
          records: observed.records,
        },
        (_key, value: unknown) => (typeof value === 'bigint' ? value.toString() : value),
      ),
    );
  }

  private retainScoreReaders(graph: Graph, prepared: Eligible, leases: Lease[]): void {
    for (const media of prepared.scoreMedia.values()) {
      const key = scoreMediaKey(media);
      if (graph.scoreLeases.has(key)) continue;
      const index = leases.findIndex((lease) => this.scoreLeasePaths.get(lease) === media.path);
      if (index >= 0) graph.scoreLeases.set(key, leases.splice(index, 1)[0]!);
    }
  }

  private retireScoreReaders(graph: Graph, native: RuntimeScoreSharedSnapshot): void {
    if (!native.retainedScoreReaders || !graph.scoreLeases.size) return;
    const retained = new Set(native.retainedScoreReaders.map(scoreMediaKey));
    // Active app bindings can seed a Clip publication. Queued submissions keep
    // their paths until admission, after which native tracks PCM ownership.
    for (const prepared of [graph.prepared, ...graph.scoreSubmissions.values()]) {
      for (const event of prepared.events) {
        const media = prepared.scoreMedia.get(event.key);
        if (media) retained.add(scoreMediaKey(media));
      }
    }
    for (const [key, lease] of graph.scoreLeases) {
      if (!retained.has(key)) {
        graph.scoreLeases.delete(key);
        lease.release();
      }
    }
  }

  private async publishScoreCandidate(
    graph: Graph,
    prepared: Eligible,
    candidate: RuntimeScoreSharedCandidate,
    runToken: bigint,
    current: () => boolean,
    leases: Lease[] = [],
    clips: readonly SharedClip[] = [],
    controls: readonly SharedMachineControlValue[] = [],
  ): Promise<RuntimeScoreSharedResult> {
    graph.scoreSubmissions.set(candidate.revision, prepared);
    let mayOwnReaders = false;
    const canRetry = () =>
      this.graph === graph &&
      !graph.signal.aborted &&
      graph.revision === candidate.revision &&
      current();
    try {
      for (let attempt = 0; ; attempt++) {
        mayOwnReaders = true;
        const machines = machineResources(prepared, candidate, graph.keys, clips);
        if (machines || controls.length) {
          const result = await this.auditions.publishProject(
            graph.handle.audition,
            candidate,
            machines,
            canRetry,
            controls.length ? controls : undefined,
          );
          graph.machines.confirmControls(controls);
          return {
            code: 'applied',
            kind: 'publish',
            identity: candidate.revision,
            targetCommandId: 0n,
            runToken: result.run,
            revision: candidate.revision,
            reason: 'none',
            members: [],
          };
        }
        const result = await graph.handle.publish(candidate);
        mayOwnReaders = admitted(result);
        // The native Orchestra epoch can change during Score preparation.
        // Retry only a confirmed refusal whose original fences still hold.
        if (
          result.code !== 'stale' ||
          result.reason !== 'stale-revision' ||
          attempt >= 3 ||
          !canRetry()
        )
          return result;
        await delay(5);
        if (!canRetry()) return result;
        const observed = await graph.handle.read();
        if (
          !canRetry() ||
          observed.owner.sessionId !== candidate.owner.sessionId ||
          observed.owner.generation !== candidate.owner.generation ||
          observed.runToken !== runToken ||
          observed.appliedRevision !== candidate.expectedAppliedRevision
        )
          return result;
      }
    } finally {
      // A lost response can follow admission. Let the authoritative snapshot
      // retire those leases and let the attempt release explicit rejections.
      if (mayOwnReaders && this.graph === graph && !graph.signal.aborted)
        this.retainScoreReaders(graph, prepared, leases);
      graph.scoreSubmissions.delete(candidate.revision);
    }
  }

  private retainClips(
    graph: Graph,
    clips: readonly SharedClip[],
    publication: bigint,
    evidenceLimit: number,
    leases: Lease[],
  ): void {
    for (const clip of clips) {
      const { instanceId } = clip.wire;
      graph.clips.set(instanceId, { ...clip, publication });
      if (process.env.BLUE_SHARED_PLAYBACK_CAPTURE_PATH && !graph.capturedClips.has(instanceId)) {
        if (graph.capturedClips.size < evidenceLimit)
          graph.capturedClips.set(instanceId, { id: clip.id, sceneId: clip.sceneId });
        else graph.captureOverflow = true;
      }
      if (!clip.lease || !clip.reader) continue;
      const key = clipLeaseKey(instanceId, clip.reader.entry.mediaRevision);
      if ([...graph.clipLeases.values()].some((held) => held.has(key))) continue;
      let held = graph.clipLeases.get(clip.lease);
      if (!held) {
        held = new Map();
        graph.clipLeases.set(clip.lease, held);
        const staged = leases.indexOf(clip.lease);
        if (staged >= 0) leases.splice(staged, 1);
      }
      held.set(key, { instanceId, publication });
    }
  }

  private retireClips(graph: Graph, native: RuntimeScoreSharedSnapshot): void {
    if (
      !native.retainedClips ||
      native.retirementThroughCommandId === undefined ||
      native.retirementThroughCommandId < native.lastCommandId
    )
      return;
    const retainedInstances = new Set(native.retainedClips.map(({ instanceId }) => instanceId));
    const canRetire = (instanceId: bigint, publication: bigint) =>
      publication <= native.appliedRevision && !graph.preparingClips.has(instanceId);
    for (const [instanceId, clip] of graph.clips) {
      if (!retainedInstances.has(instanceId) && canRetire(instanceId, clip.publication ?? 0n))
        graph.clips.delete(instanceId);
    }
    const retainedMedia = new Set(
      native.retainedClips.map(({ instanceId, mediaRevision }) =>
        clipLeaseKey(instanceId, mediaRevision),
      ),
    );
    for (const [lease, held] of graph.clipLeases) {
      for (const [key, { instanceId, publication }] of held) {
        if (!retainedMedia.has(key) && canRetire(instanceId, publication)) held.delete(key);
      }
      if (!held.size) {
        graph.clipLeases.delete(lease);
        lease.release();
      }
    }
  }

  private async prepareScore(
    data: BlueData,
    dir: string | null,
    signal: AbortSignal,
    current: () => boolean,
    leases: Lease[],
    emitMetering: boolean,
    liveMixer?: LiveMixerCompileOptions,
    {
      readerStartBeat = data.getRenderStartTime(),
      readerEndBeat = data.getRenderEndTime(),
      orchestra,
      startupTrackIds,
      readerExtensionOf,
      selected,
      selectionTables,
      installedMachineTables,
    }: {
      readerStartBeat?: number;
      readerEndBeat?: number;
      orchestra?: LiveOrchestraCompileOptions;
      startupTrackIds?: readonly string[];
      readerExtensionOf?: Eligible['startup'];
      selected?: readonly ScoreObject[];
      selectionTables?: Eligible['startup']['machineTables'];
      installedMachineTables?: Eligible['startup']['machineTables'];
    } = {},
  ): Promise<Eligible> {
    const assertCurrent = () => {
      signal.throwIfAborted();
      if (!current()) throw new Error('The project changed during Score preparation.');
    };
    assertCurrent();
    const sfDir = this.deps.sampleDirectory?.(data, dir) ?? process.env.SFDIR ?? null;
    const prepareStockScore = data.getScore().some((group) => group instanceof TrackLayerGroup)
      ? undefined
      : this.deps.prepareStockScore;
    let readers: AudioClip[] = [];
    let readerFailure: Error | undefined;
    if (selected) readers = collectSharedAuditionAudioReaders(data, selected);
    else if (!prepareStockScore) {
      try {
        readers = collectSharedScoreAudioReaders(data, readerStartBeat, readerEndBeat);
      } catch (error) {
        // Reader selection interprets the shared tempo map before qualification.
        // Let prepareSharedScoreAsync below confirm ineligibility (e.g. a global i event).
        if (startupTrackIds !== undefined || !this.coordinator.snapshot().powerHeld) throw error;
        if (!(error instanceof Error)) throw error;
        readerFailure = error;
      }
    }
    const bounded = new Set(
      readers
        .filter((clip) => clip.getExcerpt() || needsPreparedClipAudio(clip))
        .map((clip) => clip.getAudioFile()),
    );
    const layout = preflightBlueEngineScoreAudioLayout(data, {
      projectDirectory: dir,
      sfDir,
      clipAudioFiles: new Set(readers.map((clip) => clip.getAudioFile())),
      boundedClipAudioFiles: bounded,
      windowsReaderFiles: new Set(
        readers.filter((clip) => !needsPreparedClipAudio(clip)).map((clip) => clip.getAudioFile()),
      ),
    });
    if (!layout.success)
      throw new Error(
        layout.diagnostics[0]?.message ?? 'The original Score audio media is unavailable.',
      );
    if (liveMixer) ensureMixerEditorIdentities(data);
    const paths = new Map<string, string>();
    const bySource = new Map<string, AudioClip>();
    for (const clip of readers) {
      const key = getRuntimeScoreSourceIdentity(clip);
      bySource.set(key, clip);
      if (!needsPreparedClipAudio(clip)) continue;
      assertCurrent();
      const lease = await this.prepareScoreReader(
        clip,
        getClipPlaybackProfile(data),
        dir,
        sfDir,
        layout.manifest,
        signal,
      );
      leases.push(lease);
      assertCurrent();
      const playablePath = blueEngineReaderFilename(lease.path);
      this.scoreLeasePaths.set(lease, playablePath);
      paths.set(key, playablePath);
    }
    assertCurrent();
    let preparingMachine = false;
    const options = {
      onMachinePreparation: () => {
        preparingMachine = true;
      },
      executeExternalMachine: createExternalMachineExecutor(dir, signal, current),
      ensureJavaRuntime: async () => {
        assertCurrent();
        const client = await this.deps.ensureJava?.(data);
        assertCurrent();
        return client ?? undefined;
      },
      installedMachineTables: this.graph
        ? (installedMachineTables ?? this.graph.prepared.startup.machineTables ?? [])
        : selectionTables,
      acceptedPrivateMachineInstruments: this.graph?.machines.instruments(!selected),
      startupTrackIds,
      readerExtensionOf,
      liveOrchestra: orchestra
        ? {
            ...orchestra,
            ownerByAssignmentId: new Map(
              data
                .getArrangement()
                .getArrangement()
                .map((a) => [a.arrangementId, getLiveOrchestraAssignmentKey(a)]),
            ),
          }
        : undefined,
      liveMixer,
      layoutManifest: layout.manifest,
      emitMetering,
      getSourceIdentity: getRuntimeScoreSourceIdentity,
      preparedAudioBySourceKey: paths,
      audioWindowStartBeat: readerStartBeat,
      audioWindowEndBeat: readerEndBeat,
    };
    const prepared = selected
      ? await prepareSharedAudition(data, selected, options, current)
      : await prepareSharedScoreAsync(data, options, current);
    assertCurrent();
    if (readerFailure && prepared.eligible) throw readerFailure;
    if (!this.graph && !selectionTables && prepared.eligible && prepared.startup.machineTables) {
      const files = prepared.startup.machineTables.flatMap(({ name, files }) =>
        files.map((file) => ({ ...file, name })),
      );
      await validateMachineTableMedia(files, dir, sfDir);
      assertCurrent();
    }
    // A Sound Object layer can use the same transport as a Track. Only fall
    // back at startup. An edit cannot change the host of an active session.
    let unavailable: string | undefined;
    if (prepared.eligible) {
      try {
        qualifySharedPlaybackOrchestra(prepared.startup);
      } catch (error) {
        unavailable = error instanceof Error ? error.message : String(error);
      }
    } else {
      unavailable = prepared.reason;
    }
    if (!prepared.eligible || unavailable) {
      if (selected || startupTrackIds !== undefined) throw new Error(unavailable);
      assertCurrent();
      if (this.coordinator.snapshot().powerHeld) {
        // Only an incompatible Score can select Live-only preparation. Media,
        // layout, and other startup errors must reach the caller unchanged.
        const live = await (this.deps.prepareLiveOnly ?? prepareSharedLiveOnly)(data, {
          layoutManifest: layout.manifest,
          emitMetering,
          liveMixer,
        });
        assertCurrent();
        if (!live.eligible) throw new Error(live.reason);
        return { ...live, scoreMedia: new Map() };
      }
      // Generation may already have run external code. A second render needs explicit consent.
      if (preparingMachine || !prepareStockScore) throw new Error(unavailable);
      const stock = await prepareStockScore(data, {
        layoutManifest: layout.manifest,
        emitMetering,
        liveMixer,
      });
      assertCurrent();
      const fallback = prepareSharedStockScore(data, stock);
      if (!fallback.eligible) throw new Error(fallback.reason);
      // A rejected source can leave fixed helpers without a shared clock.
      // Show the original source failure in the instrument editor.
      const orchestraReason = prepared.eligible
        ? (prepared.startup.liveOrchestraUnavailable ?? unavailable)
        : unavailable;
      return {
        ...fallback,
        startup: {
          ...fallback.startup,
          liveOrchestraUnavailable:
            'This project uses standard Csound playback. ' + orchestraReason,
        },
        scoreMedia: new Map(),
      };
    }
    const scoreMedia = new Map<string, SharedScoreMedia>();
    const byPath = new Map<string, Omit<SharedScoreMedia, 'name'>>();
    for (const event of prepared.events) {
      if (!event.readerEntry) continue;
      const clip = bySource.get(event.key)!;
      const file = clip.getAudioFile();
      const name = clip.getName() || file;
      const workerPath = paths.get(event.key);
      const originalPath = layout.manifest?.playbackPaths?.get(file);
      const windowsBytes = layout.manifest?.windowsPlaybackPathBytes?.get(file);
      const path =
        workerPath ?? (windowsBytes ? Buffer.from(windowsBytes).toString('utf8') : originalPath);
      if (!path) throw new Error(`Relink the original Score recording “${name}”.`);
      let binding = byPath.get(path);
      if (!binding) {
        // Prepared worker files have private paths and are immutable while
        // leased. Raw media can be replaced at the same path and must be read
        // on project preparation, never on an unrelated launch publication.
        let mediaRevision = 1n;
        if (!workerPath) {
          const frames = layout.manifest?.observations.get(file)?.frameCount;
          const verified =
            frames &&
            originalPath &&
            (await fingerprintAudioFileExcerpt(originalPath, 0, frames, signal));
          assertCurrent();
          if (!verified) throw new Error(`Verify the original Score recording “${name}”.`);
          mediaRevision = BigInt(`0x${verified.digest.slice(0, 16)}`) || 1n;
        }
        binding = {
          path,
          mediaId: createHash('sha256').update(path).digest().readBigUInt64LE() | (1n << 63n),
          mediaRevision,
        };
        byPath.set(path, binding);
      }
      scoreMedia.set(event.key, { ...binding, name });
    }
    return { ...prepared, scoreMedia };
  }

  private async prepareScoreReader(
    clip: AudioClip,
    settings: ReturnType<typeof getClipPlaybackProfile>,
    dir: string | null,
    sfDir: string | null,
    manifest: AudioLayoutManifest | null,
    signal: AbortSignal,
  ): Promise<Lease> {
    const name = clip.getAudioFile();
    const source = manifest?.observations.get(name);
    const sourcePath = findClipAudioFile(name, {
      projectDirectory: dir,
      sfDir,
    });
    if (
      !sourcePath ||
      source?.status !== 'verified' ||
      !source.sampleRate ||
      !source.frameCount ||
      source.channels === 'unsupported'
    ) {
      throw new Error(`Verify the original Score recording ${clip.getName() || name}.`);
    }
    const excerpt = clip.getExcerpt();
    const mode = excerpt?.mode ?? 'original';
    return this.deps.prepareMedia.prepare(
      {
        sourcePath,
        sourceInSeconds: excerpt ? clip.getFileStartTime() : 0,
        sourceOutSeconds: excerpt?.endSeconds ?? source.frameCount / source.sampleRate,
        sourceSampleRate: source.sampleRate,
        sourceFrames: source.frameCount,
        channels: source.channels,
        mode,
        fullFile: !excerpt,
        sourceBpm: isSyncedAudioClipMode(mode) ? excerpt?.sourceBpm : undefined,
        targetBpm: settings.bpm,
        outputSampleRate: settings.sampleRate,
        outputKsmps: settings.ksmps,
        outputPrecision: 'float64',
        clipName: clip.getName() || name,
        gainDb: clip.getGainDb(),
        transposeSemitones: clip.getTransposeSemitones(),
        detuneCents: clip.getDetuneCents(),
        reverse: clip.isReverse(),
        invertPolarity: clip.isInvertPolarity(),
        channelMode: clip.getChannelMode(),
      },
      signal,
    );
  }

  private async launch(
    fence: ProjectAudioFence,
    native: RuntimeScoreSharedSnapshot,
    graph: Graph,
    data: BlueData,
    request: Extract<SharedPlaybackIntent, { type: 'launch' }>,
    intent: TrackIntent,
  ): Promise<ClipPlaybackResult> {
    const scene = data.getClips().getScene(request.sceneId);
    const changes: RuntimeScoreSharedChange[] = [];
    const selection: { sceneId: string; clipId: string }[] = [];
    const instances = new Map<string, bigint>();
    const trackIds = new Map<number, string>();
    for (const cell of scene?.cells ?? []) {
      if (request.clipId && (cell.kind !== 'clip' || cell.id !== request.clipId)) continue;
      if (!intent.current(cell.trackId)) continue;
      const trackKey = graph.keys.tracks.get(cell.trackId);
      if (trackKey === undefined) throw new Error('The selected Track changed before launch.');
      trackIds.set(trackKey, cell.trackId);
      if (cell.kind === 'stop') {
        changes.push({ trackKey, source: { kind: 'stopped' }, entry: 'triggerFromStart' });
      } else {
        const instanceId = graph.nextInstance++;
        instances.set(cell.id, instanceId);
        selection.push({ sceneId: request.sceneId, clipId: cell.id });
        changes.push({
          trackKey,
          source: { kind: 'clip', instanceId },
          entry: data.getClips().launchMode,
        });
      }
    }
    if (!changes.length) return failed('This launch has no Track changes.');
    const unpublished = [...graph.preparingClips.keys()].filter(
      (instanceId) => !graph.clips.has(instanceId),
    );
    if (unpublished.length + graph.clips.size + selection.length > native.limits.clips) {
      return failed('Too many Clips are being prepared. Cancel a pending launch or try again.');
    }
    const grid: RuntimeScoreSharedGrid = grids[data.getClips().launchQuantization];
    const reserve = (snapshot: RuntimeScoreSharedSnapshot, prepared: boolean, members = changes) =>
      this.musical(fence, snapshot, { kind: 'reserve', grid, changes: members, prepared }, intent);
    if (!selection.length) {
      const result = await reserve(native, true);
      return admitted(result) ? succeeded : failed(resultReason(result));
    }
    // Capture milestones without extra engine reads or I/O on the path to READY.
    const tracePath =
      grid === 'immediate' ? undefined : process.env.BLUE_SHARED_PLAYBACK_LAUNCH_TRACE_PATH;
    const milestones: object[] | undefined = tracePath ? [] : undefined;
    const mark = milestones
      ? (
          stage: string,
          snapshot?: RuntimeScoreSharedSnapshot,
          result?: RuntimeScoreSharedResult,
        ) => {
          milestones.push({
            stage,
            monotonicNs: process.hrtime.bigint().toString(),
            observedFrame: snapshot?.frame.toString(),
            appliedRevision: snapshot?.appliedRevision.toString(),
            commandId: result?.identity.toString(),
            targetCommandId: result?.targetCommandId.toString(),
            crossingFrame: result?.crossing?.frame.toString(),
            crossingBeat: result?.crossing?.beat,
            crossingPass: result?.crossing?.pass.toString(),
            resultRevision: result?.revision.toString(),
            result: result?.code,
            reason: result?.reason,
          });
        }
      : undefined;
    mark?.('start', native);
    let accepted = false;
    // None admits an already prepared binding to the first unprocessed block.
    // A timed request instead owns its original crossing throughout preparation.
    let reservation: RuntimeScoreSharedResult | undefined;
    const leases: Lease[] = [];
    for (const { sceneId, clipId } of selection)
      graph.preparingClips.set(instances.get(clipId)!, { id: clipId, sceneId });
    try {
      if (grid !== 'immediate') {
        reservation = await reserve(native, false);
        mark?.('reserve-response', undefined, reservation);
        if (!admitted(reservation)) return failed(resultReason(reservation));
        const retained = await this.awaitControl(
          graph,
          reservation.identity,
          mark && ((snapshot, result) => mark('reserve-confirmed', snapshot, result)),
        );
        if (!admitted(retained)) return failed(resultReason(retained));
        reservation = retained;
      }
      mark?.('prepare-start');
      const clips = await this.prepareClipBindings(
        data,
        graph.prepared,
        graph,
        selection,
        instances,
        leases,
        () => this.graph === graph && this.deps.readProject().revision === request.documentRevision,
      );
      mark?.('prepare-end');
      // Keep preparation concurrent, but publish and admit against one native revision
      // at a time so an immediate launch becomes visible before the next inventory.
      const publish = async () => {
        mark?.('dequeued');
        if (this.deps.readProject().revision !== request.documentRevision || this.graph !== graph) {
          throw new Error('The project changed before the Clip was ready.');
        }
        const latest = await graph.handle.read();
        const reservationId = reservation?.identity;
        const reserved =
          reservationId === undefined
            ? undefined
            : latest.results.find(({ identity }) => identity === reservationId);
        mark?.('pre-publish', latest, reserved);
        if (latest.runToken !== native.runToken)
          throw new Error('The musical run changed before the Clip was ready.');
        const survives = (trackKey: number) => intent.current(trackIds.get(trackKey)!);
        const surviving = changes.filter(({ trackKey }) => survives(trackKey));
        if (!surviving.length) throw new Error('A newer playback request replaced this launch.');
        if (reservation) {
          if (
            (reserved && !['reserved', 'ready'].includes(reserved.code)) ||
            (reservation.crossing && latest.frame > reservation.crossing.frame)
          ) {
            throw new Error(
              reserved && !admitted(reserved)
                ? resultReason(reserved)
                : 'The reserved playback boundary passed before the source was ready.',
            );
          }
          const replaced = changes
            .filter(({ trackKey }) => !survives(trackKey))
            .map(({ trackKey }) => trackKey);
          if (replaced.length)
            await this.musical(fence, latest, {
              kind: 'cancel',
              targetCommandId: reservation.identity,
              trackKeys: replaced,
            });
        }
        const preparedClips = clips.filter(({ wire }) => survives(wire.trackKey!));
        const publishedClips = [...neededClips(graph, latest), ...preparedClips];
        const prepared = graph.prepared;
        const candidate = makeSharedPlaybackCandidate(
          prepared,
          {
            owner: latest.owner,
            revision: ++graph.revision,
            expectedAppliedRevision: latest.appliedRevision,
          },
          graph.keys,
          latest.limits,
          publishedClips.map(({ wire }) => wire),
          launchGrid(data),
          clipReaderEntries(publishedClips),
          (entry) => this.deps.bridge()?.isMixerEffectAudible?.(entry) ?? true,
        );
        fenceMixerFixedValues(graph, candidate);
        mark?.('publish-start');
        const publication = await this.publishScoreCandidate(
          graph,
          prepared,
          candidate,
          latest.runToken,
          () =>
            this.deps.readProject().revision === request.documentRevision &&
            surviving.every(({ trackKey }) => survives(trackKey)),
          [],
          publishedClips,
        );
        mark?.('publish-response', undefined, publication);
        if (!admitted(publication)) {
          throw new Error(
            publicationRejection(
              publication,
              candidate,
              prepared,
              graph.keys,
              data,
              publishedClips,
            ) ?? resultReason(publication),
          );
        }
        this.retainClips(
          graph,
          preparedClips,
          candidate.revision,
          latest.limits.appliedRecords,
          leases,
        );
        const readySnapshot = await this.awaitRevision(graph, candidate.revision, native.runToken);
        mark?.('publication-applied', readySnapshot);
        const readyChanges = surviving.filter(({ trackKey }) => survives(trackKey));
        if (!readyChanges.length) throw new Error('A newer playback request replaced this launch.');
        if (reservation) {
          const replaced = surviving
            .filter(({ trackKey }) => !survives(trackKey))
            .map(({ trackKey }) => trackKey);
          if (replaced.length)
            await this.musical(fence, readySnapshot, {
              kind: 'cancel',
              targetCommandId: reservation.identity,
              trackKeys: replaced,
            });
        }
        mark?.('ready-start', readySnapshot);
        const ready = reservation
          ? await this.musical(fence, readySnapshot, {
              kind: 'ready',
              targetCommandId: reservation.identity,
            })
          : await reserve(readySnapshot, true, readyChanges);
        mark?.('ready-response', undefined, ready);
        if (!admitted(ready)) return failed(resultReason(ready));
        const confirmed = await this.awaitControl(
          graph,
          ready.identity,
          mark && ((snapshot, result) => mark('ready-confirmed', snapshot, result)),
        );
        accepted = admitted(confirmed);
        return accepted ? succeeded : failed(resultReason(confirmed));
      };
      const published = this.editQueue.then(publish);
      this.editQueue = published.then(
        () => {},
        () => {},
      );
      return await published;
    } catch (error) {
      const current = reservation && (await graph.handle.read().catch(() => null));
      if (reservation && current?.runToken === native.runToken) {
        await this.musical(fence, current, {
          kind: 'cancel',
          targetCommandId: reservation.identity,
        }).catch(() => {});
      }
      throw error;
    } finally {
      for (const instanceId of instances.values()) graph.preparingClips.delete(instanceId);
      await Promise.all(leases.map((lease) => lease.release()));
      if (tracePath) {
        const record = JSON.stringify({
          schemaVersion: 1,
          intentId: intent.id,
          sessionId: native.owner.sessionId.toString(),
          generation: native.owner.generation.toString(),
          runToken: native.runToken.toString(),
          sampleRate: native.sampleRate,
          ksmps: native.ksmps,
          grid,
          clipCount: selection.length,
          accepted,
          milestones,
        });
        await appendFile(tracePath, `${record}\n`).catch((error: unknown) =>
          console.warn('Unable to write shared playback launch trace.', error),
        );
      }
    }
  }

  private async awaitControl(
    graph: Graph,
    commandId: bigint,
    onConfirmed?: (snapshot: RuntimeScoreSharedSnapshot, result: RuntimeScoreSharedResult) => void,
  ): Promise<RuntimeScoreSharedResult> {
    const deadline = Date.now() + 1000;
    do {
      graph.signal.throwIfAborted();
      const snapshot = await graph.handle.read();
      const result = snapshot.results.find(({ identity }) => identity === commandId);
      if (result) {
        onConfirmed?.(snapshot, result);
        return result;
      }
      await new Promise((resolve) => setTimeout(resolve, 10));
    } while (Date.now() < deadline);
    throw new Error('Blue Engine did not confirm the playback request.');
  }

  private async prepareClipBindings(
    data: BlueData,
    score: Eligible,
    graph: Graph,
    selection: readonly ClipPlaybackSelection[],
    instances: ReadonlyMap<string, bigint>,
    leases: Lease[],
    isCurrent: () => boolean,
  ): Promise<SharedClip[]> {
    const base = clipMediaBasePath(this.deps.readProject());
    const directory = base ? dirname(base) : this.deps.projectDirectory();
    const byClip = new Map<string, Lease>();
    const prepared = await prepareProjectClips(projectForGraph(graph, data), selection, directory, {
      sfDir: this.deps.sampleDirectory?.(data, directory) ?? process.env.SFDIR,
      compiled: { ...score, tempo: [score.tempo[0]!], clips: [] },
      preparation: this.deps.prepareMedia,
      outputPrecision: 'float64',
      sharedOrchestra: true,
      privateMachines: !!graph.handle.audition?.privateMachines,
      isCurrent,
      ensureJavaRuntime: async () => (await this.deps.ensureJava?.(data)) ?? undefined,
      // Only a refresh in a pending Score revision may see its staged sources.
      acceptedPrivateMachineInstruments: graph.machines.instruments(score !== graph.prepared),
      getSourceIdentity: getRuntimeScoreSourceIdentity,
      liveOrchestra: orchestraOptions(graph),
      startupTrackIds: graph.startupTrackIds,
      scope: {
        signal: graph.signal,
        retain: (lease, clipId) => {
          if (clipId) byClip.set(clipId, lease);
          leases.push(lease);
        },
      },
    });
    if (!prepared.eligible)
      throw new ClipPreparationError(prepared.reason, prepared.missingInstrument);
    const scenes = new Map(selection.map(({ clipId, sceneId }) => [clipId, sceneId]));
    return prepared.clips.map((clip) => {
      const instanceId = instances.get(clip.clipId)!;
      const events = clip.events.map(({ trackTarget, ...event }, index) => {
        const target = wireTrackTarget(
          trackTarget,
          Boolean(graph.keys.trackTargets?.has(clip.trackId)),
        );
        return { ...event, key: BigInt(index + 1), ...(target && { trackTarget: target }) };
      });
      const binding: SharedClip = {
        id: clip.clipId,
        machine: clip.privateMachinePlan
          ? { plan: clip.privateMachinePlan, targets: clip.events.map((e) => e.target) }
          : undefined,
        sceneId: scenes.get(clip.clipId)!,
        lease: byClip.get(clip.clipId),
        wire: {
          instanceId,
          trackKey: graph.keys.tracks.get(clip.trackId),
          durationBeats: clip.durationBeats,
          loop: clip.loop,
          audioReader: clip.audioReader,
          events,
        },
      };
      if (clip.readerEntry) {
        const { renderedStart, renderedEnd, entryFrame } = clip.readerEntry;
        const source =
          'audioSourcesByClipId' in prepared
            ? prepared.audioSourcesByClipId?.get(clip.clipId)
            : undefined;
        const event = events[0]!;
        const signature = JSON.stringify([
          source,
          event.pfields,
          renderedStart,
          renderedEnd,
          entryFrame,
        ]);
        const previous = graph.clips.get(instanceId)?.reader;
        binding.reader =
          previous?.signature === signature
            ? previous
            : {
                signature,
                entry: {
                  eventKey: event.key,
                  mediaRevision: (previous?.entry.mediaRevision ?? 0n) + 1n,
                  renderedStart: BigInt(renderedStart),
                  renderedEnd: BigInt(renderedEnd),
                  entryFrame: BigInt(entryFrame),
                },
              };
      }
      return binding;
    });
  }

  private async awaitRevision(graph: Graph, revision: bigint, runToken?: bigint) {
    const deadline = Date.now() + 500;
    do {
      const snapshot = await graph.handle.read();
      if (runToken !== undefined && snapshot.runToken !== runToken)
        throw new Error('The musical run changed before the Clip was ready.');
      if (snapshot.appliedRevision >= revision) {
        graph.confirmedRevision = snapshot.appliedRevision;
        return snapshot;
      }
      await new Promise((resolve) => setTimeout(resolve, 5));
    } while (Date.now() < deadline);
    throw new Error('Blue Engine did not confirm the prepared source revision.');
  }
}
