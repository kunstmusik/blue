import { projectEvaluator, type ProjectInputTransport } from './project-performance';
import { withRouteMeters } from './meter-binding';
import type { RouteMeterOwner, RoutedMixer } from './live-routing-reconciliation';
import {
  collectMixerRouteAutomationControls,
  type MixerRouteAutomationControl,
} from './score-automation-runtime-sync';
/**
 * EngineBridge — manages the blue-engine subprocess and ZMQ connection.
 * Bridges the Electron main process to the C++ blue-engine.
 *
 * Lifecycle: For each playback, a fresh engine session is spawned.
 * After stop (or natural completion), the engine session is shut down.
 * A playback lock prevents concurrent operations.
 */
import { OrchestraFailure, type OrchestraTransport } from './live-orchestra-publication';
import {
  EngineClient,
  AutomationCurveCode,
  MAX_BATCH_AUTOMATIONS,
  MAX_BATCH_CHANNELS,
  type AutomationPoint,
  type BatchAutomationEntry,
  type BatchChannelWriteResult,
  type EngineStateSnapshot,
  type RuntimeScoreCandidate,
  type RuntimeScoreClipsFeedback,
  type RuntimeScoreControl,
  type RuntimeScoreOwner,
  type RuntimeScoreReadiness,
  type RuntimeScoreResult,
  type RuntimeScoreSharedCandidate,
  type RuntimeScoreSharedControl,
  type RuntimeScoreSharedResult,
  type RuntimeScoreSharedSnapshot,
  type RuntimeScoreStatus,
} from '@blue/engine-client';
import { BrowserWindow } from 'electron';
import * as fs from 'fs';
import * as path from 'path';
import type { BlueData, Effect, LiveMixerCompileOptions, Parameter, TempoMap } from '@blue/data';
import { AutomationCurve, describeLiveMixerEffect, getEngineAutomationPoints } from '@blue/data';
import type { PlaybackClockSnapshot } from '../shared/project-editor';
import { formatRenderCommandLine, writeTempCsdSnapshot } from './render-command';
import { revisionLoop, type RuntimeScoreSeekRecovery } from './runtime-score-publication';
import type { EngineSessionKind } from './engine-process-registry';
import { broadcastToWorkbenchWindows } from './workbench-window-host';
import type { EngineRuntimeService } from './engine-runtime';
import type { CsoundCompatibility, EngineProbeErrorCode } from '../shared/engine-runtime';
import type { EngineRecoveryFailureCategory } from '../shared/engine-recovery';
import {
  RUNTIME_SCORE_STATUS_CHANNEL,
  type RuntimeScoreControlRequest,
  type RuntimeScoreControlResult,
  type RuntimeScorePlaybackStatus,
} from '../shared/runtime-score-playback';

import {
  compileLiveMixer,
  findMixerEffect,
  mixerEffectIdentity,
  mixerEndpoint,
  orderMixerEndpoint,
} from './live-mixer-project';
import {
  LiveMixerReconciliation,
  type LiveMixerEditCapture,
  type LiveMixerStartup,
  type MixerHistoryTransition,
} from './live-mixer-reconciliation';

export interface EngineControlTrafficObservation {
  readonly readCommands: number;
  readonly readEntries: number;
  readonly writeCommands: number;
  readonly writeEntries: number;
}
import {
  hasEngineFeature,
  OWNER_LIVENESS_FEATURE,
  MIXER_METERING_FEATURE,
  LIVE_MIXER_INSTRUMENT_FEATURE,
  LIVE_MIXER_REVISION_FEATURE,
  LIVE_MIXER_ROUTING_FEATURE,
  LIVE_ORCHESTRA_FEATURE,
  LIVE_ORCHESTRA_STRUCTURAL_FEATURE,
  RUNTIME_SCORE_SHARED_FEATURE,
} from '@blue/engine-client/capabilities';
import type { MeterBindingMapPayload } from '../shared/meter-types';
import {
  allocateTcpEndpointPair,
  type EndpointAllocationOptions,
  type TcpEndpointPair,
} from './engine-endpoints';
import {
  EngineSession,
  classifyProcessError,
  formatLifecycleDiagnosticReport,
  isSessionActive,
  validateSessionAuthority,
  type EngineSessionCreationRequest,
} from './engine-session';

// Keep the existing test/helper import surface while keeping endpoint and
// shared-memory construction in the session boundary.
export {
  buildSessionEndpoints as buildEngineEndpoints,
  createEngineSharedMemoryName,
} from './engine-session';

export interface AutomationTimingContext {
  renderStartTime: number;
  sampleRate?: number;
  ksmps?: number;
  tempoMap?: TempoMap | null;
}

interface AutomationSyncOptions {
  coalesce?: boolean;
}

interface PendingAutomationSync {
  parameter: Parameter;
  automationTiming?: AutomationTimingContext;
  timer: ReturnType<typeof setTimeout>;
  generation: number;
}

interface PendingTerminalStateCandidate {
  snapshot: EngineStateSnapshot;
  firstSeenAt: number;
}

const STOP_COMMAND_TIMEOUT_MS = 500;

type EngineStopResponse = { ok: boolean; message: string };

type EngineTransport = 'tcp' | 'ipc';

function resolveEngineTransport(): EngineTransport {
  const requestedTransport = process.env.BLUE_ENGINE_TRANSPORT?.toLowerCase();

  if (requestedTransport === 'ipc' || requestedTransport === 'tcp') {
    if (requestedTransport === 'ipc' && process.platform === 'win32') {
      console.warn(
        '[EngineBridge] BLUE_ENGINE_TRANSPORT=ipc is not supported on Windows; falling back to tcp.',
      );
      return 'tcp';
    }

    return requestedTransport;
  }

  if (requestedTransport && requestedTransport !== 'tcp') {
    console.warn(
      `[EngineBridge] Unknown BLUE_ENGINE_TRANSPORT=${requestedTransport}; falling back to tcp.`,
    );
  }

  return process.platform === 'win32' ? 'tcp' : 'ipc';
}

function isUnknownOwnerPidOptionError(stderr: string): boolean {
  return stderr.includes('Unknown option: --owner-pid');
}

function classifyEngineProbeFailure(
  errorCode: EngineProbeErrorCode | null,
): EngineRecoveryFailureCategory {
  switch (errorCode) {
    case 'CSOUND_UNAVAILABLE':
      return 'runtime-unavailable';
    case 'ENGINE_PROBE_TIMEOUT':
      return 'readiness-timeout';
    case 'ENGINE_NOT_FOUND':
    case 'ENGINE_NOT_EXECUTABLE':
    case 'ENGINE_ARCH_MISMATCH':
    case 'ENGINE_PROBE_FAILED':
    case 'ENGINE_PROBE_INVALID_JSON':
    case 'ENGINE_PROTOCOL_MISMATCH':
      return 'engine-unavailable';
    default:
      return 'unexpected';
  }
}

function projectAudioRuntimeRequirement(csound: CsoundCompatibility): string {
  const version = [csound.major, csound.minor, csound.patch]
    .filter((part) => part != null)
    .join('.');
  const detected = version ? `Blue found Csound ${version}. ` : '';
  return `${detected}Project audio requires a compatible Blue Engine and a double-precision Csound 7 library. Choose the library in Settings → Realtime Render → Csound Library Override.`;
}

function isExpectedCsoundSourceError(message: string): boolean {
  const normalized = message.toLowerCase();
  return [
    'orchestra compile failed',
    'failed to compile orchestra',
    'score read failed',
    'invalid orchestra',
    'syntax error',
    'parser failure',
  ].some((marker) => normalized.includes(marker));
}

async function stopClientWithTimeout(
  client: Pick<EngineClient, 'stop'>,
): Promise<EngineStopResponse> {
  let timeoutId: ReturnType<typeof setTimeout> | undefined;
  let stopRequest: Promise<EngineStopResponse>;
  try {
    stopRequest = Promise.resolve(client.stop()).catch((error: unknown): EngineStopResponse => ({
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    }));
  } catch (error: unknown) {
    return {
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    };
  }

  try {
    return await Promise.race([
      stopRequest,
      new Promise<EngineStopResponse>((resolve) => {
        timeoutId = setTimeout(
          () =>
            resolve({
              ok: false,
              message: `Engine stop command timed out after ${STOP_COMMAND_TIMEOUT_MS} ms`,
            }),
          STOP_COMMAND_TIMEOUT_MS,
        );
      }),
    ]);
  } finally {
    if (timeoutId !== undefined) {
      clearTimeout(timeoutId);
    }
  }
}

export type EngineOutputCallback = (text: string, type: 'stdout' | 'stderr') => void;
export type PlaybackCompleteCallback = (stopReason: string) => void;
export type PlaybackErrorWarningCallback = (message: string) => void;
export type PlaybackStateChangeCallback = (running: boolean) => void;

export interface EnginePlaybackFence {
  /** User cancellation can stop a preview while the engine's START reply is pending. */
  readonly cancelPendingStart?: boolean;
  check(): { readonly ok: boolean; readonly code?: string; readonly message?: string };
}

export interface EngineOperationResult {
  ok: boolean;
  /** True when the caller or owning session changed during startup. */
  fenced?: boolean;
  /** Distinguishes invalid project source from an engine/runtime failure. */
  failureKind?: 'engine' | 'project';
  failureCategory?: EngineRecoveryFailureCategory;
  errorMessage?: string;
  runtimeFallbackReason?: string;
}

export type RuntimeScoreRevision = Omit<
  RuntimeScoreCandidate,
  'owner' | 'expectedAppliedRevision'
> & {
  /** Main-process history label, retained locally for an uncertain publication. */
  editLabel?: string;
};

export type RuntimeScoreClipsFeedbackCapability = 'feedback-v1' | 'v5-fallback';

export interface RuntimeScoreClipObservationRow {
  instanceId: bigint;
  state: 'queued' | 'active';
  audibleRevision: bigint;
  phaseFrames: bigint;
  cycleFrames: bigint;
  stopRevision: bigint;
  stopFrame: bigint;
}

export interface RuntimeScoreClipsObservation {
  capability: RuntimeScoreClipsFeedbackCapability;
  owner: RuntimeScoreOwner;
  appliedRevision: bigint;
  frame: bigint;
  sampleRate: number;
  observedAtMs: number;
  activeInstanceIds: readonly bigint[];
  queuedInstanceIds?: readonly bigint[];
  rows?: readonly RuntimeScoreClipObservationRow[];
  stale?: boolean;
  unavailableReason?: string;
}

export interface RuntimeScoreStartup {
  candidate: RuntimeScoreRevision;
  startBeat: number;
  loop: { startBeat: number; endBeat: number } | null;
  documentId: string;
  sampleRate?: number;
  isCurrent: () => boolean;
  onClipsStatus?: (status: RuntimeScoreClipsObservation | null, error?: string) => void;
  /** Releases the starting performance's files after the engine process closes its readers. */
  onClipsReadersClosed?: () => void;
}

export interface SharedPlaybackStartup {
  readonly sessionId: bigint;
  readonly isCurrent: () => boolean;
  readonly stockScore?: boolean;
  onUnexpectedExit?(diagnostic: string): void;
  describePublicationRejection?(
    candidate: RuntimeScoreSharedCandidate,
    result: RuntimeScoreSharedResult,
  ): string | undefined;
  prepare(
    initial: RuntimeScoreSharedSnapshot,
    owner: RuntimeScoreOwner,
  ): RuntimeScoreSharedCandidate;
}

export interface SharedPlaybackEngineHandle {
  readonly audition?: Pick<EngineClient, 'readSharedTransaction' | 'sendSharedTransaction'> & {
    privateMachines?: boolean;
    machineAutomation?: boolean;
    dependencies?(): Promise<{ orchestraRevision: bigint; mixerRevision: bigint }>;
  };
  readonly evaluate?: ReturnType<typeof projectEvaluator>;
  readonly input?: ProjectInputTransport;
  readonly orchestra?: OrchestraTransport;
  readonly singleRun?: boolean;
  read(): Promise<RuntimeScoreSharedSnapshot>;
  control(command: RuntimeScoreSharedControl): Promise<RuntimeScoreSharedResult>;
  publish(candidate: RuntimeScoreSharedCandidate): Promise<RuntimeScoreSharedResult>;
  dispose(): Promise<void>;
}

const MAX_RUNTIME_SCORE_CLIP_FEEDBACK_ROWS = 128;

function monotonicNowMs(): number {
  return performance.now();
}

function parseSampleRateValue(raw: string | undefined): number {
  if (!raw) return 0;
  const parsed = Number(raw);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
}

function resolveInitialClipsSampleRate(
  options: readonly string[],
  orchestra: string | undefined,
  explicitSampleRate: number | undefined,
): number {
  if (explicitSampleRate && Number.isFinite(explicitSampleRate) && explicitSampleRate > 0) {
    return explicitSampleRate;
  }
  for (let i = 0; i < options.length; i += 1) {
    const opt = options[i]!;
    if (opt.startsWith('--sample-rate=')) {
      const value = parseSampleRateValue(opt.slice('--sample-rate='.length));
      if (value > 0) return value;
    } else if (opt === '--sample-rate' || opt === '-r') {
      const value = parseSampleRateValue(options[i + 1]);
      if (value > 0) return value;
    } else if (opt.startsWith('-r') && opt.length > 2) {
      const value = parseSampleRateValue(opt.slice(2));
      if (value > 0) return value;
    }
  }
  if (orchestra) {
    const match = /^\s*sr\s*=\s*([0-9]+(?:\.[0-9]+)?)/im.exec(orchestra);
    if (match) {
      const value = parseSampleRateValue(match[1]);
      if (value > 0) return value;
    }
  }
  return 0;
}

function validateClipsFeedbackPayload(
  feedback: RuntimeScoreClipsFeedback,
  lastObservation: RuntimeScoreClipsObservation | undefined,
): string | null {
  if (
    typeof feedback.appliedRevision !== 'bigint' ||
    feedback.appliedRevision < 0n ||
    typeof feedback.frame !== 'bigint' ||
    feedback.frame < 0n ||
    !Array.isArray(feedback.rows) ||
    feedback.rows.length > MAX_RUNTIME_SCORE_CLIP_FEEDBACK_ROWS
  ) {
    return 'Blue Engine returned malformed Clips feedback headers.';
  }
  if (lastObservation && feedback.frame < lastObservation.frame) {
    return 'Blue Engine reported a non-monotonic Clips feedback frame.';
  }
  const seen = new Set<bigint>();
  for (const row of feedback.rows) {
    if (
      !row ||
      typeof row.instanceId !== 'bigint' ||
      row.instanceId <= 0n ||
      seen.has(row.instanceId) ||
      (row.state !== 'queued' && row.state !== 'active') ||
      typeof row.audibleRevision !== 'bigint' ||
      row.audibleRevision < 0n ||
      typeof row.phaseFrames !== 'bigint' ||
      row.phaseFrames < 0n ||
      typeof row.cycleFrames !== 'bigint' ||
      row.cycleFrames < 0n ||
      typeof row.stopRevision !== 'bigint' ||
      row.stopRevision < 0n ||
      typeof row.stopFrame !== 'bigint' ||
      row.stopFrame < 0n
    ) {
      return 'Blue Engine returned malformed Clips feedback rows.';
    }
    seen.add(row.instanceId);
    if (row.state === 'queued') {
      if (
        row.audibleRevision !== 0n ||
        row.phaseFrames !== 0n ||
        row.cycleFrames !== 0n ||
        row.stopRevision !== 0n ||
        row.stopFrame !== 0n
      ) {
        return 'Blue Engine returned non-zero timing fields for a queued clip.';
      }
    } else if (
      row.cycleFrames === 0n ||
      row.phaseFrames >= row.cycleFrames ||
      (row.stopFrame > 0n && row.stopRevision === 0n)
    ) {
      return 'Blue Engine returned invalid phase or stop fields for an active clip.';
    }
  }
  return null;
}

interface MixerPreparation {
  readonly documentId: string;
  readonly edits: Array<{
    revision: number;
    endpoint: LiveMixerStartup['endpoint'];
    mixerOnly: boolean;
    moved: readonly string[];
    history?: MixerHistoryTransition;
  }>;
  data?: BlueData;
  readonly values: Map<string, () => void>;
}

interface MixerStartupWork {
  readonly lock: symbol;
  readonly startup: LiveMixerStartup;
  readonly preparation: MixerPreparation;
}

type RuntimeScoreDiagnostic = Extract<
  RuntimeScorePlaybackStatus,
  { path: 'runtime' }
>['diagnostic'];

interface RuntimeScoreSession {
  client: EngineClient;
  owner: RuntimeScoreOwner;
  documentId: string;
  sampleRate: number;
  requestedRevision: bigint;
  nextCommandId: bigint;
  onClipsStatus?: RuntimeScoreStartup['onClipsStatus'];
  lastClipObservation?: RuntimeScoreClipsObservation;
  lastClipPollAttemptMs?: number;
  status: RuntimeScoreStatus | null;
  diagnostic?: RuntimeScoreDiagnostic;
  controlFailure?: string;
  connectionError?: string;
  starting?: boolean;
  stopRequested?: boolean;
  publicationPending: boolean;
  unconfirmedPublication?: { revision: bigint; label?: string };
}

const RUNTIME_SCORE_READINESS_MESSAGES: Record<Exclude<RuntimeScoreReadiness, 'ready'>, string> = {
  'no-engine': 'Blue Engine has no active Csound performance.',
  'no-extension':
    'The selected Csound library lacks the APIs Blue needs for individual Score voices.',
  'incompatible-extension':
    'The selected Csound library uses an incompatible numeric format for Runtime Score.',
  'unsupported-session': 'This performance cannot use the Blue Score voice host.',
  unqualified: 'Runtime Score is unavailable for this Csound build or execution profile.',
};

function runtimeScoreRejectionMessage(result: RuntimeScoreResult, clips = false): string {
  const detail = result.rejection;
  switch (detail?.kind) {
    case 'missing-channel':
      return `The running orchestra has no control channel named "${detail.channel}". Correct the binding, then stop and play.`;
    case 'starts-per-block':
      return `The Score exceeds the limit of ${detail.limit} starts per control block. Spread the note starts or field changes across blocks and try again.`;
    case 'voice-records':
      return `The engine's ${detail.limit} tracked voice records cannot hold these starts and release tails. Reduce overlapping voices and try again.`;
    case 'invalid-transport':
      return 'The current transport cannot adopt this render range or loop. Adjust the range, then stop and play.';
    case 'stale-bindings':
      return 'The orchestra bindings changed before adoption. Stop and play to bind the new channels.';
    case 'invalid-score':
      if (clips)
        return 'Blue Engine could not apply the edited clip events. The last accepted cycle keeps playing.';
      return 'The engine rejected the Score timing, automation or event data. Correct the edit, then stop and play.';
    default:
      return 'The engine rejected this Runtime Score revision. Review the edit, then stop and play.';
  }
}

interface EngineTransportStartResult extends EngineOperationResult {
  retryWithoutOwnerPid: boolean;
}

export interface EngineBridgeDependencies {
  liveMixerEnabled?: boolean;
  /** Creates the captured session for each engine launch. Injectable for tests. */
  createSession?: (request: EngineSessionCreationRequest) => EngineSession;
  /** Selects isolated TCP endpoint pairs. Injectable for tests. */
  allocateEndpoints?: (options: EndpointAllocationOptions) => Promise<TcpEndpointPair>;
}

export class EngineBridge {
  private activeSession: EngineSession | null = null;
  private sharedPlayback: {
    session: EngineSession;
    onUnexpectedExit?: (diagnostic: string) => void;
  } | null = null;
  private mainWindow: BrowserWindow;
  private isPlaying = false;
  private enginePath: string;
  private port: number;
  private pubPort: number;
  private stderr = '';
  private playbackLock: symbol | null = null;
  private playbackSessionId = 0;
  private runtimeScoreSession: RuntimeScoreSession | null = null;
  private runtimeScoreSequence = 0;
  private statePollingTimer: ReturnType<typeof setInterval> | null = null;
  private statePollInFlight: symbol | null = null;
  private outputCallback: EngineOutputCallback | null = null;
  private playbackCompleteCallback: PlaybackCompleteCallback | null = null;
  private playbackErrorWarningCallback: PlaybackErrorWarningCallback | null = null;
  private playbackStateChangeCallback: PlaybackStateChangeCallback | null = null;
  private awaitingPlaybackTerminalState = false;
  private lastEngineStateSequence = 0;
  private pendingPolledTerminalState: PendingTerminalStateCandidate | null = null;
  private terminalCleanupPromise: Promise<void> | null = null;
  private workingDirectory: string | null = null;
  private lastDiagnosticReport: string | null = null;
  private ownerLivenessSupported = false;
  private mixerMeteringSupported = false;
  private unsubscribeMeters: (() => void) | null = null;
  private readonly engineSessionKind: EngineSessionKind;
  private liveMixer: LiveMixerReconciliation | null = null;
  private startingMixer: MixerStartupWork | null = null;
  private preparingMixer: MixerPreparation | null = null;
  private liveMixerData: BlueData | null = null;
  private reusableMixerInstruments = false;
  private routingSupported = false;
  private startupMeters?: MeterBindingMapPayload;
  private routeMeterKeys = new Set<string>();
  private nextMeterBindingRevision = 1;
  private confirmedMeterMap?: MeterBindingMapPayload;
  hasDynamicReturn(id: string) {
    return this.liveMixer?.hasDynamicReturn(id);
  }
  hasLiveMixerRouting() {
    return this.liveMixer?.routesEnabled === true;
  }
  canReconcileLiveMixerRoutes(): boolean {
    if (this.liveMixer) return this.liveMixer.routesEnabled;
    return Boolean(this.startingMixer?.startup.routing);
  }
  hasScopedSend(channelId: string, entryId: string): boolean {
    return this.liveMixer?.hasScopedSend(channelId, entryId) ?? false;
  }
  previewLiveRoute(key: string, value: number, current: () => boolean) {
    return this.liveMixer?.previewRoute(key, value, current);
  }
  private adoptRouteMeters(meters: ReadonlyMap<string, RouteMeterOwner>) {
    if (!this.startupMeters) return;
    const map = withRouteMeters(this.startupMeters, meters);
    const previous = this.confirmedMeterMap;
    if (
      previous &&
      map.nchnls === previous.nchnls &&
      map.entries.length === previous.entries.length &&
      map.entries.every((entry, index) => {
        const prior = previous.entries[index]!;
        return (
          entry.csdKey === prior.csdKey &&
          entry.stripId === prior.stripId &&
          entry.displayName === prior.displayName &&
          entry.incarnation === prior.incarnation
        );
      })
    )
      return;
    this.routeMeterKeys = new Set(map.entries.map(({ csdKey }) => csdKey));
    this.confirmedMeterMap = {
      ...map,
      retainExisting: Boolean(previous),
      bindingRevision: this.nextMeterBindingRevision++,
    };
    broadcastToWorkbenchWindows('meter-binding-map', this.confirmedMeterMap);
  }

  private orchestraSupported = false;
  private structuralOrchestra = false;

  supportsLiveOrchestraStructural(): boolean {
    return this.orchestraSupported && this.structuralOrchestra;
  }

  supportsLiveOrchestra(): boolean {
    return this.orchestraSupported;
  }

  private refreshColdAutomation:
    | ((data: BlueData, isCurrent: () => boolean) => Promise<void>)
    | null = null;
  private liveMixerClock: { frame: number; sampleRate: number } | null = null;
  private sharedPositionBeat: number | undefined;
  private mixerHandledRevision: number | null = null;
  private readonly engineRuntime: EngineRuntimeService | null;
  private readonly automationSyncIntervalMs = 33;
  private readonly pendingAutomationSyncs = new Map<string, PendingAutomationSync>();
  private readonly lastAutomationSyncAt = new Map<string, number>();
  private readonly automationSyncGenerations = new Map<string, number>();
  private nextAutomationSyncGeneration = 1;
  private readonly bridgeDependencies: EngineBridgeDependencies;
  private readonly controlTraffic = {
    readCommands: 0,
    readEntries: 0,
    writeCommands: 0,
    writeEntries: 0,
  };

  constructor(
    mainWindow: BrowserWindow,
    enginePath?: string,
    port?: number,
    pubPort?: number,
    engineSessionKind: EngineSessionKind = 'realtime',
    engineRuntime?: EngineRuntimeService,
    dependencies: EngineBridgeDependencies = {},
  ) {
    this.mainWindow = mainWindow;
    this.enginePath = enginePath || 'blue-engine';
    this.port = port || 5555;
    this.pubPort = pubPort || this.port + 1;
    this.engineSessionKind = engineSessionKind;
    this.engineRuntime = engineRuntime ?? null;
    this.bridgeDependencies = dependencies;
  }

  setOutputCallback(cb: EngineOutputCallback | null): void {
    this.outputCallback = cb;
  }

  /**
   * Last formatted lifecycle diagnostic report for the most recent failed or
   * abnormally terminated session, or null when every session ended cleanly.
   */
  getLastDiagnosticReport(): string | null {
    return this.lastDiagnosticReport;
  }

  /**
   * Formats a session's lifecycle diagnostics, retains them for the Show
   * Diagnostics action, and appends the bounded report to the engine output
   * tab so failures leave operational evidence next to Csound output.
   */
  private recordSessionDiagnostics(session: EngineSession, outcome: string): void {
    const text = formatLifecycleDiagnosticReport(session.getDiagnostics(outcome));
    this.lastDiagnosticReport = text;
    this.outputCallback?.(`${text}\n`, 'stdout');
  }

  setPlaybackCompleteCallback(cb: PlaybackCompleteCallback | null): void {
    this.playbackCompleteCallback = cb;
  }

  setPlaybackErrorWarningCallback(cb: PlaybackErrorWarningCallback | null): void {
    this.playbackErrorWarningCallback = cb;
  }

  setPlaybackStateChangeCallback(cb: PlaybackStateChangeCallback | null): void {
    this.playbackStateChangeCallback = cb;
  }

  private setPlayingState(running: boolean): void {
    if (this.isPlaying === running) return;
    this.isPlaying = running;
    this.playbackStateChangeCallback?.(running);
  }

  private subscribeToMeters(
    session: EngineSession,
    client: EngineClient,
    meterBindingMap?: MeterBindingMapPayload,
    isCurrent?: () => boolean,
  ): void {
    if (!this.mixerMeteringSupported) return;
    this.startupMeters = meterBindingMap;
    const routingMeters = this.liveMixer?.routeMeterOwners;
    if (routingMeters) this.adoptRouteMeters(routingMeters);
    else if (meterBindingMap) broadcastToWorkbenchWindows('meter-binding-map', meterBindingMap);
    this.unsubscribeMeters = client.onEngineMeters((frame) => {
      if (isSessionActive(session, this.activeSession) && (isCurrent?.() ?? true)) {
        broadcastToWorkbenchWindows(
          'meter-frame',
          this.confirmedMeterMap
            ? {
                ...frame,
                bindingRevision: this.confirmedMeterMap.bindingRevision,
                channels: frame.channels.filter((row) => this.routeMeterKeys.has(row.csdKey)),
              }
            : frame,
        );
      }
    });
  }

  private releaseActiveSession(): EngineSession | null {
    const session = this.activeSession;
    this.startupMeters = undefined;
    this.confirmedMeterMap = undefined;
    this.routeMeterKeys.clear();
    this.liveMixer?.close();
    this.liveMixer = null;
    this.liveMixerData = null;
    this.refreshColdAutomation = null;
    this.liveMixerClock = null;
    this.sharedPositionBeat = undefined;
    this.mixerHandledRevision = null;
    this.activeSession = null;
    this.sharedPlayback = null;
    // A parked shared graph still owns metering even when transport is stopped.
    const unsubscribeMeters = this.unsubscribeMeters;
    this.unsubscribeMeters = null;
    unsubscribeMeters?.();
    if (unsubscribeMeters || this.isPlaying) {
      broadcastToWorkbenchWindows('meter-reset', {});
    }
    return session;
  }

  async probeMixerMeteringSupport(): Promise<boolean> {
    if (this.engineRuntime) {
      const probeResult = await this.engineRuntime.probe(undefined, { useConfiguredLibrary: true });
      if (probeResult.ok && probeResult.report) {
        this.mixerMeteringSupported = hasEngineFeature(
          probeResult.report.engine,
          MIXER_METERING_FEATURE,
        );
      }
    }
    return this.mixerMeteringSupported;
  }

  async probeLiveMixerRevisionSupport(required = false): Promise<boolean> {
    this.orchestraSupported = false;
    this.routingSupported = false;
    // The paired device trial runs this same transport with ordinary stock mixer calls.
    if (this.bridgeDependencies.liveMixerEnabled === false || !this.engineRuntime) {
      if (required) throw new Error('Live mixer effects are unavailable in this Blue session.');
      return false;
    }
    const result = await this.engineRuntime.probe(undefined, { useConfiguredLibrary: true });
    const report = result.ok ? result.report : undefined;
    const available = Boolean(
      report &&
      report.csound.runtimeScoreHost === 'available' &&
      hasEngineFeature(report.engine, LIVE_MIXER_REVISION_FEATURE),
    );
    this.routingSupported = Boolean(
      report && available && hasEngineFeature(report.engine, LIVE_MIXER_ROUTING_FEATURE),
    );
    this.reusableMixerInstruments = Boolean(
      report && available && hasEngineFeature(report.engine, LIVE_MIXER_INSTRUMENT_FEATURE),
    );
    this.structuralOrchestra = Boolean(
      report && hasEngineFeature(report.engine, LIVE_ORCHESTRA_STRUCTURAL_FEATURE),
    );
    this.orchestraSupported = Boolean(
      report &&
      available &&
      hasEngineFeature(report.engine, RUNTIME_SCORE_SHARED_FEATURE) &&
      hasEngineFeature(report.engine, LIVE_ORCHESTRA_FEATURE),
    );
    if (required) {
      if (!result.ok) throw new Error(result.message);
      if (report && report.csound.runtimeScoreHost !== 'available')
        throw new Error(projectAudioRuntimeRequirement(report.csound));
      if (!this.reusableMixerInstruments)
        throw new Error(
          'This Blue Engine lacks live mixer effects support. Select Use Bundled Blue Engine in Realtime Render Settings or update Blue.',
        );
    }
    return available;
  }

  getLiveMixerCompileOptions(): LiveMixerCompileOptions {
    return {
      ...compileLiveMixer,
      coldInstrumentBank: this.reusableMixerInstruments,
      ...(this.routingSupported && { routing: true }),
    };
  }

  reconcileLiveMixer(
    data: BlueData,
    documentId: string,
    revision: number,
    mixerOnly: boolean,
    moved: readonly string[] = [],
    valuesOnly = false,
    history?: MixerHistoryTransition,
  ): boolean {
    const startup = this.startingMixer?.preparation ?? this.preparingMixer;
    if (startup?.documentId === documentId) {
      startup.data = data;
      if (!valuesOnly) {
        startup.edits.push({
          revision,
          endpoint: mixerEndpoint(data, [], data.getRenderStartTime(), this.routingSupported),
          mixerOnly,
          moved: [...moved],
          history,
        });
      }
      if (mixerOnly) this.mixerHandledRevision = revision;
      return mixerOnly;
    }
    const mixer = this.liveMixer;
    if (!mixer || mixer.documentId !== documentId) return false;
    this.liveMixerData = data;
    const handled =
      mixer.commit(
        revision,
        mixerEndpoint(data, mixer.siteOrder, this.currentMixerBeat(data), mixer.routesEnabled),
        !mixerOnly,
        moved,
        history,
      ) ||
      mixer.hasReconciledRevision(revision) ||
      valuesOnly;
    if (handled && mixerOnly) this.mixerHandledRevision = revision;
    return handled && mixerOnly;
  }

  private currentMixerBeat(data: BlueData): number {
    const tempo = data.getScore().getTimeContext().getTempoMap();
    const clip = this.runtimeScoreSession?.lastClipObservation;
    const clock = this.liveMixerClock;
    const start = data.getRenderStartTime();
    const frameBeat = clip
      ? tempo.secondsToBeats(Number(clip.frame) / clip.sampleRate)
      : clock
        ? tempo.secondsToBeats(tempo.beatsToSeconds(start) + clock.frame / clock.sampleRate)
        : start;
    return (
      this.sharedPositionBeat ??
      (clip ? frameBeat : (this.runtimeScoreSession?.status?.positionBeat ?? frameBeat))
    );
  }

  beginMixerPreparation(documentId: string): () => void {
    const preparation: MixerPreparation = { documentId, edits: [], values: new Map() };
    this.preparingMixer = preparation;
    return () => {
      if (this.preparingMixer === preparation) this.preparingMixer = null;
    };
  }

  acceptsLiveMixerEdits(documentId: string): boolean {
    return (
      this.startingMixer?.startup.documentId === documentId ||
      this.preparingMixer?.documentId === documentId ||
      this.liveMixer?.documentId === documentId
    );
  }

  async writeLiveMixerEffectValues(
    effect: Effect,
    values: readonly { parameterId: string; value: number }[],
    isCurrent?: () => boolean,
  ): Promise<void> {
    const staged = this.startingMixer?.preparation ?? this.preparingMixer;
    if (staged) {
      staged.values.set(`number:${mixerEffectIdentity(effect)}`, () => {
        void this.writeLiveMixerEffectValues(effect, values, isCurrent);
      });
      return;
    }
    const owner = this.liveMixer;
    const client = this.getClient();
    if (!owner || !client) return;
    const id = mixerEffectIdentity(effect);
    const definition = describeLiveMixerEffect(effect);
    if (
      await owner.writeEffectNumbers(
        id,
        definition,
        values,
        () => this.liveMixer === owner && (isCurrent?.() ?? true),
      )
    )
      return;
    const bindings = owner.getEffectBindings(id, definition);
    if (!bindings) return;
    const updates = values.flatMap(({ parameterId, value }) => {
      const name = bindings.get(parameterId);
      return name && Number.isFinite(value) ? [{ name, value }] : [];
    });
    const canSend = () =>
      this.liveMixer === owner &&
      owner.getEffectBindings(id, definition) === bindings &&
      (isCurrent?.() ?? true);
    for (let start = 0; start < updates.length && canSend(); start += MAX_BATCH_CHANNELS) {
      const applied = await client.setChannels(updates.slice(start, start + MAX_BATCH_CHANNELS), {
        canSend,
      });
      if (!applied.ok) return;
    }
  }

  acceptsMixerStringControls(documentId: string): boolean {
    return (
      this.startingMixer?.startup.documentId === documentId ||
      this.preparingMixer?.documentId === documentId ||
      (this.liveMixer?.documentId === documentId && this.liveMixer.supportsScopedControls())
    );
  }

  async writeLiveMixerEffectString(
    effect: Effect,
    widgetId: string,
    value: string,
    isCurrent: () => boolean,
  ): Promise<void> {
    const id = mixerEffectIdentity(effect);
    const staged = this.startingMixer?.preparation ?? this.preparingMixer;
    if (staged) {
      staged.values.set(JSON.stringify(['string', id, widgetId]), () => {
        void this.writeLiveMixerEffectString(effect, widgetId, value, isCurrent);
      });
      return;
    }
    const mixer = this.liveMixer;
    if (!mixer) return;
    await mixer.writeEffectString(
      id,
      describeLiveMixerEffect(effect),
      widgetId,
      value,
      () => this.liveMixer === mixer && isCurrent(),
    );
  }

  isMixerEffectAudible(entry: { id: string; definitionKey: string }): boolean {
    // Runtime Score publishes only the startup graph's bindings. Cold owners'
    // curves are staged by the mixer and read with its own active-owner lookup.
    return this.liveMixer?.hasStartupBindings(entry.id, entry.definitionKey) ?? false;
  }

  refreshLiveMixerAutomation(data: BlueData, isCurrent: () => boolean): Promise<void> | undefined {
    if (this.liveMixer) {
      this.liveMixerData = data;
      if (this.liveMixer.routesEnabled) {
        this.liveMixer.refreshRouteAutomation(collectMixerRouteAutomationControls(data), isCurrent);
      }
    }
    return this.refreshColdAutomation?.(data, isCurrent);
  }

  private bindAdoptedMixerParameters(ids: readonly string[]) {
    const data = this.liveMixerData;
    const mixer = this.liveMixer;
    if (!data || !mixer) return;
    for (const id of ids) {
      const effect = findMixerEffect(data, id)?.entry;
      if (!effect) continue;
      const bindings = mixer.getEffectBindings(id, describeLiveMixerEffect(effect));
      if (!bindings) continue;
      for (const parameter of effect.getParameters()) {
        const channel = bindings.get(parameter.getUniqueId());
        if (channel) parameter.setCompilationVarName(channel);
      }
    }
  }

  hasLiveMixerRevision(): boolean {
    return this.liveMixer !== null;
  }

  handledLiveMixerRevision(revision: number): boolean {
    return this.mixerHandledRevision === revision;
  }

  private async startLiveMixer(
    startup: LiveMixerStartup | undefined,
    client: EngineClient,
    session: EngineSession,
    usesProjectBeat = false,
  ) {
    if (!startup || !client.supportsLiveMixerRevision()) return;
    const capturePath = process.env.BLUE_LIVE_MIXER_EDITS_PATH;
    let writes = Promise.resolve();

    const isCurrent = () => isSessionActive(session, this.activeSession);
    const coldOwners = new Set<string>();
    const unconfirmedAutomation = Symbol('unconfirmed Mixer automation');
    // A null entry has released its lane and still needs its fixed value.
    const installedAutomations = new Map<
      string,
      Map<string, string | typeof unconfirmedAutomation | null>
    >();
    let retryLatestAutomation: (() => void) | undefined;
    const automationEntry = (
      data: BlueData,
      parameter: Parameter,
      name: string,
      minimumPoints = 2,
    ): BatchAutomationEntry | undefined => {
      if (!parameter.isAutomationEnabled() || parameter.getPointCount() < minimumPoints)
        return undefined;
      return {
        name,
        curve: mapAutomationCurve(parameter.getCurve()),
        enabled: true,
        resolutionDecimal: getAutomationResolutionText(parameter),
        points: usesProjectBeat
          ? parameter.getPoints()
          : getEngineAutomationPoints(
              parameter,
              data.getRenderStartTime(),
              data.getScore().getTimeContext().getTempoMap(),
            ),
      };
    };
    const installAutomations = async (
      lanes: readonly { id: string; entry: BatchAutomationEntry }[],
      canSend: () => boolean,
    ) => {
      for (let i = 0; i < lanes.length && canSend(); i += MAX_BATCH_AUTOMATIONS) {
        const batch = lanes.slice(i, i + MAX_BATCH_AUTOMATIONS);
        const result = await client.createAutomations(
          batch.map(({ entry }) => entry),
          canSend,
        );
        if (!result.ok && !result.uncertain) return false;
        // Keep possible native writes eligible for both rollback and later updates.
        for (const { id, entry } of batch) {
          const names = installedAutomations.get(id) ?? new Map();
          names.set(entry.name, result.ok ? JSON.stringify(entry) : unconfirmedAutomation);
          installedAutomations.set(id, names);
        }
        if (!result.ok) return false;
      }
      return true;
    };
    const startupAliases = new Set(
      usesProjectBeat
        ? []
        : [...startup.owners.values()].flatMap(({ bindings }) => [...(bindings?.values() ?? [])]),
    );
    const releaseAutomation = async (id: string) => {
      if (!isCurrent()) return;
      const names = installedAutomations.get(id);
      if (!names) return;
      for (const name of names.keys()) {
        if (!isCurrent()) return;
        const result =
          names.get(name) === null || startupAliases.has(name)
            ? undefined
            : await client.deleteAutomation(name, isCurrent);
        if (!result || result.ok || isAutomationNotFoundMessage(result.message)) names.delete(name);
      }
      if (names.size === 0) installedAutomations.delete(id);
    };
    const deadline = Date.now() + 1500;
    while (isCurrent()) {
      const result = await client.getMixerRevisionStatus();
      if (!isCurrent()) return;
      if (!result.ok) throw new Error(`Live Mixer readiness check failed: ${result.message}`);
      if (!result.status.configured) throw new Error('Blue Engine did not configure Live Mixer.');
      if (result.status.ready) {
        const { status } = result;
        const capture = capturePath
          ? (record: LiveMixerEditCapture) => {
              const { fence, receipt, ...timing } = record;
              writes = writes
                .then(async () => {
                  const observed = isCurrent() ? await client.getMixerRevisionStatus() : undefined;
                  const resources =
                    observed?.ok && observed.status.engineGeneration === fence.engineGeneration
                      ? {
                          audibleRevision: observed.status.audibleRevision,
                          frame: observed.status.frame,
                          sampleRate: observed.status.sampleRate,
                          coldOwned: observed.status.coldOwned,
                          coldReserved: observed.status.coldReserved,
                          draining: observed.status.draining,
                          snapshot: observed.status.snapshot,
                        }
                      : undefined;
                  const line = JSON.stringify(
                    {
                      schemaVersion: 1,
                      ...fence,
                      ...timing,
                      ...receipt,
                      maxSites: status.maxSites,
                      maxEntries: status.maxEntries,
                      maxReceipts: status.maxReceipts,
                      resources,
                    },
                    (_key, value: unknown) =>
                      typeof value === 'bigint' ? value.toString() : value,
                  );
                  await fs.promises.appendFile(capturePath, `${line}\n`);
                })
                .catch((error: unknown) =>
                  this.outputCallback?.(`Live mixer capture failed: ${String(error)}\n`, 'stderr'),
                );
            }
          : undefined;
        const routed = startup.routing ? await client.getMixerRoutingStatus() : undefined;
        if (!isCurrent()) return;
        if (
          routed &&
          (!routed.ok ||
            !routed.status.ready ||
            routed.status.engineGeneration !== status.engineGeneration ||
            routed.status.audibleRevision !== status.audibleRevision)
        )
          throw Error(
            routed.ok ? 'Live Mixer routing layout did not match this engine.' : routed.message,
          );
        const routeAutomation = routed?.ok && client.supportsLiveMixerRouteAutomation?.();
        // Stage only newly allocated identities. Existing curves remain owned
        // by the confirmed plan until the block receipt switches bindings.
        const routeOwners = new Map<string, MixerRouteAutomationControl>();
        const staging = new Set<string>();
        const routeControls = (data: BlueData, routes?: RoutedMixer) => {
          const controls = new Map<string, MixerRouteAutomationControl>();
          for (const control of collectMixerRouteAutomationControls(data)) {
            const name = mixer.routeAutomationName(control, routes);
            if (name) controls.set(name, control);
          }
          return controls;
        };
        const releaseRoute = async (name: string) => {
          await releaseAutomation(name);
          if (!installedAutomations.has(name)) routeOwners.delete(name);
        };
        const stageRoutes = async (routes: RoutedMixer, stillDesired: () => boolean) => {
          const data = this.liveMixerData;
          if (!data) return undefined;
          const lanes: {
            id: string;
            entry: BatchAutomationEntry;
            control: MixerRouteAutomationControl;
          }[] = [];
          for (const [name, control] of routeControls(data, routes)) {
            if (name === mixer.routeAutomationName(control) || !control.parameter) continue;
            const entry = automationEntry(data, control.parameter, name, 1);
            if (entry) lanes.push({ id: name, entry, control });
          }
          if (!lanes.length) return undefined;
          for (const { id, control } of lanes) {
            staging.add(id);
            routeOwners.set(id, control);
          }
          const rollback = async () => {
            for (const { id } of lanes) {
              staging.delete(id);
              await releaseRoute(id);
            }
          };
          try {
            if (await installAutomations(lanes, stillDesired)) return rollback;
          } catch (error: unknown) {
            console.warn('[mixer] Could not stage routing automation', error);
          }
          await rollback();
          return false;
        };
        const mixer: LiveMixerReconciliation = new LiveMixerReconciliation({
          stageRouteAutomation: routeAutomation ? stageRoutes : undefined,
          routeStatus: routed?.ok ? routed.status : undefined,
          onMeters: (meters) => {
            if (isCurrent()) this.adoptRouteMeters(meters);
          },
          ...startup,
          status,
          supportsColdInstruments:
            startup.coldInstrumentBank && client.supportsLiveMixerInstruments(),
          client,
          isCurrent,
          capture,
          onColdApplied: (ids) => {
            for (const id of ids) coldOwners.add(id);
            this.bindAdoptedMixerParameters(ids);
          },
          onOwnershipConfirmed: () => {
            staging.clear();
            retryLatestAutomation?.();
          },
          isAutomated: (id, parameterId) => {
            const data = this.liveMixerData;
            return (
              data !== null &&
              (findMixerEffect(data, id)
                ?.entry.getParameters()
                .find((parameter) => parameter.getUniqueId() === parameterId)
                ?.isAutomationEnabled() ??
                false)
            );
          },
          releaseColdAutomation: async (id) => {
            coldOwners.delete(id);
            await releaseAutomation(id);
          },
          stageColdAutomation: async (owners, stillDesired) => {
            const data = this.liveMixerData;
            if (!data) return undefined;
            const lanes = owners.flatMap(
              ({ id, bindings }) =>
                findMixerEffect(data, id)
                  ?.entry.getParameters()
                  .flatMap((parameter) => {
                    const name = bindings?.get(parameter.getUniqueId());
                    const entry = name && automationEntry(data, parameter, name);
                    return entry ? [{ id, entry }] : [];
                  }) ?? [],
            );
            if (!lanes.length) return undefined;
            const rollback = async () => {
              for (const { id } of owners) await releaseAutomation(id);
            };
            try {
              if (await installAutomations(lanes, stillDesired)) return rollback;
            } catch (error: unknown) {
              console.warn('[mixer] Could not stage effect automation', error);
            }
            await rollback();
            return false;
          },
        });
        this.liveMixer = mixer;
        if (mixer.routeMeterOwners) this.adoptRouteMeters(mixer.routeMeterOwners);
        if (usesProjectBeat || routeAutomation) {
          let automationUpdates = Promise.resolve();
          let latest: { data: BlueData; isCommitCurrent: () => boolean } | undefined;
          const scheduleRefresh = ({ data, isCommitCurrent }: NonNullable<typeof latest>) => {
            const canSend = () =>
              isCurrent() &&
              this.liveMixer === mixer &&
              mixer.hasConfirmedOwnership() &&
              isCommitCurrent();
            const refresh = async () => {
              if (!canSend()) return;
              const failed = new Set<string>();
              if (routeAutomation) {
                const controls = routeControls(data);
                for (const name of new Set([...routeOwners.keys(), ...controls.keys()])) {
                  if (!canSend()) return;
                  if (staging.has(name)) continue;
                  const control = controls.get(name);
                  const previous = routeOwners.get(name);
                  // A removed lane still drives the audible graph until the
                  // removal receipt arrives, even if preparation is blocked.
                  if (!control && previous && mixer.routeAutomationName(previous) === name)
                    continue;
                  const entry =
                    control?.parameter && automationEntry(data, control.parameter, name, 1);
                  const ownerCurrent = () =>
                    canSend() &&
                    !staging.has(name) &&
                    (!control || name === mixer.routeAutomationName(control));
                  try {
                    if (entry) {
                      if (installedAutomations.get(name)?.get(name) === JSON.stringify(entry))
                        continue;
                      routeOwners.set(name, control);
                      if (!(await installAutomations([{ id: name, entry }], ownerCurrent)))
                        failed.add(control.ownerId);
                    } else if (previous) {
                      if (!control) {
                        await releaseRoute(name);
                        continue;
                      }
                      // Keep a retry record until the fixed value is confirmed.
                      await releaseAutomation(name);
                      if (!ownerCurrent()) continue;
                      if (
                        !installedAutomations.has(name) &&
                        (await mixer.previewRoute(control.key, control.value, ownerCurrent))
                      ) {
                        routeOwners.delete(name);
                      } else failed.add(control.ownerId);
                    }
                  } catch {
                    if (control && ownerCurrent()) failed.add(control.ownerId);
                  }
                }
              }
              for (const id of usesProjectBeat ? coldOwners : []) {
                const effect = findMixerEffect(data, id)?.entry;
                if (!effect) continue;
                const definition = describeLiveMixerEffect(effect);
                const bindings = mixer.getEffectBindings(id, definition);
                if (!bindings) continue;
                const ownerCurrent = () =>
                  canSend() && mixer.getEffectBindings(id, definition) === bindings;
                const installed = installedAutomations.get(id);
                const changes: { id: string; entry: BatchAutomationEntry }[] = [];
                try {
                  for (const parameter of effect.getParameters()) {
                    const parameterId = parameter.getUniqueId();
                    const name = bindings.get(parameterId);
                    if (!name || !ownerCurrent()) continue;
                    const entry = automationEntry(data, parameter, name);
                    const previous = installed?.get(name);
                    if (entry) {
                      if (previous !== JSON.stringify(entry)) changes.push({ id, entry });
                      continue;
                    }
                    if (previous === undefined) continue;
                    if (previous !== null) {
                      const removed = await client.deleteAutomation(name, ownerCurrent);
                      if (!removed.ok && !isAutomationNotFoundMessage(removed.message)) {
                        if (ownerCurrent()) failed.add(id);
                        continue;
                      }
                      installed!.set(name, null);
                    }
                    if (!ownerCurrent()) continue;
                    const fixed = parameter.getValue(this.currentMixerBeat(data));
                    if (
                      await mixer.restoreAutomationFixedValue(
                        id,
                        definition,
                        parameterId,
                        fixed,
                        ownerCurrent,
                      )
                    ) {
                      installed!.delete(name);
                    } else if (ownerCurrent()) failed.add(id);
                  }
                  if (
                    ownerCurrent() &&
                    !(await installAutomations(changes, ownerCurrent)) &&
                    ownerCurrent()
                  )
                    failed.add(id);
                } catch {
                  if (ownerCurrent()) failed.add(id);
                }
              }
              if (canSend())
                mixer.reportAutomationIssue(
                  [...failed],
                  failed.size
                    ? 'Blue could not update the current Mixer automation. Blue will retry on the next edit.'
                    : null,
                );
            };
            const updated = automationUpdates.then(refresh);
            automationUpdates = updated.catch(() => undefined);
            return updated;
          };
          this.refreshColdAutomation = (data, isCommitCurrent) => {
            latest = { data, isCommitCurrent };
            mixer.retryOwnershipConfirmation();
            return scheduleRefresh(latest);
          };
          retryLatestAutomation = () => {
            if (latest) void scheduleRefresh(latest);
          };
        }
        const staged = this.startingMixer;
        if (staged?.startup === startup) {
          this.startingMixer = null;
          const { preparation } = staged;
          if (this.preparingMixer === preparation) this.preparingMixer = null;
          this.liveMixerData = preparation.data ?? null;
          for (const { revision, endpoint, mixerOnly, moved, history } of preparation.edits) {
            const compiledOrder = orderMixerEndpoint(endpoint, mixer.siteOrder);
            mixer.commit(revision, compiledOrder, !mixerOnly, moved, history);
          }
          for (const apply of preparation.values.values()) apply();
        }
        return;
      }
      if (Date.now() >= deadline)
        throw new Error('Blue Engine did not confirm Live Mixer readiness.');
      await new Promise((resolve) => setTimeout(resolve, 10));
    }
  }

  isMixerMeteringSupported(): boolean {
    return this.mixerMeteringSupported;
  }

  setWorkingDirectory(directory?: string | null): void {
    this.workingDirectory = directory && directory.trim().length > 0 ? directory : null;
  }

  private sendPlaybackStatus(
    status: 'starting' | 'playing' | 'stopping' | 'stopped' | 'error',
    message?: string,
  ): void {
    broadcastToWorkbenchWindows('playback-status', message ? { status, message } : { status });
  }

  private sendPlaybackError(message: string): void {
    this.sendPlaybackStatus('error', message);
    if (!isExpectedCsoundSourceError(message)) {
      this.playbackErrorWarningCallback?.(message);
    }
  }

  private sendPlaybackClock(snapshot: PlaybackClockSnapshot): void {
    if (this.runtimeScoreSession?.onClipsStatus) return;
    broadcastToWorkbenchWindows('playback-clock', snapshot);
  }

  private clearStatePolling(): void {
    this.statePollInFlight = null;
    if (this.statePollingTimer) {
      clearInterval(this.statePollingTimer);
      this.statePollingTimer = null;
    }
  }

  private resetPlaybackTracking(): void {
    this.runtimeScoreSession = null;
    this.clearStatePolling();
    this.awaitingPlaybackTerminalState = false;
    this.pendingPolledTerminalState = null;
    this.lastEngineStateSequence = 0;
  }

  private startStatePolling(sessionId: number): void {
    this.clearStatePolling();
    this.statePollingTimer = setInterval(() => {
      void this.pollEngineState(sessionId);
    }, 250);
  }

  private async pollEngineState(sessionId: number): Promise<void> {
    const session = this.activeSession;
    const client = session?.getClient();
    if (sessionId !== this.playbackSessionId || !client || !this.awaitingPlaybackTerminalState) {
      return;
    }
    if (this.statePollInFlight !== null) {
      const runtime = this.runtimeScoreSession;
      if (runtime?.onClipsStatus) {
        const nowMs = monotonicNowMs();
        const referenceMs =
          runtime.lastClipObservation?.observedAtMs ?? runtime.lastClipPollAttemptMs;
        if (
          referenceMs !== undefined &&
          nowMs - referenceMs >= 500 &&
          !runtime.lastClipObservation?.stale
        ) {
          this.emitStaleClipObservation(
            runtime,
            'Clips timing feedback missed two poll intervals while a previous poll remained in flight.',
          );
        }
      }
      return;
    }

    const token = Symbol();
    this.statePollInFlight = token;
    const isCurrent = () =>
      this.statePollInFlight === token &&
      sessionId === this.playbackSessionId &&
      session === this.activeSession &&
      client === session?.getClient() &&
      this.awaitingPlaybackTerminalState;
    try {
      const runtime = this.runtimeScoreSession;
      if (runtime) {
        await this.refreshRuntimeScoreStatus(runtime);
        if (isCurrent() && runtime.onClipsStatus) {
          runtime.lastClipPollAttemptMs = monotonicNowMs();
          await this.readClipStatus(runtime);
        }
      }
      if (!isCurrent()) return;
      const resp = await client.getEngineState();
      if (isCurrent() && resp.ok && resp.state) {
        await this.handleEngineState(resp.state, 'poll');
      }
    } catch (error: unknown) {
      if (isCurrent()) {
        console.warn(
          `[EngineBridge] getEngineState poll failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      }
    } finally {
      if (this.statePollInFlight === token) this.statePollInFlight = null;
    }
  }

  getRuntimeScoreSessionId(): number | null {
    return this.runtimeScoreSession ? Number(this.runtimeScoreSession.owner.sessionId) : null;
  }

  hasRuntimeScorePlayback(): boolean {
    return this.runtimeScoreSession !== null;
  }

  sendRuntimeScoreFallback(documentId: string, reason: string): void {
    this.outputCallback?.(`Using standard Score playback. ${reason}\n`, 'stdout');
    const status: RuntimeScorePlaybackStatus = {
      path: 'static',
      sequence: ++this.runtimeScoreSequence,
      sessionId: this.playbackSessionId,
      documentId,
      reason,
    };
    broadcastToWorkbenchWindows(RUNTIME_SCORE_STATUS_CHANNEL, status);
  }

  private sendRuntimeScoreStatus(
    runtime: RuntimeScoreSession,
    terminal?: 'completed' | 'stopped',
  ): void {
    if (runtime.onClipsStatus) {
      if (terminal) runtime.onClipsStatus(null, runtime.diagnostic?.reason);
      return;
    }
    const status = runtime.status;
    const toProjectRevision = (value?: bigint): number | null =>
      value && value <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(value) : null;
    const diagnostic =
      runtime.diagnostic ??
      (status && status.lastDispatchError !== 0
        ? {
            kind: 'failed' as const,
            reason: `Runtime Score could not dispatch ${status.failedDispatchCount} event(s). Last error ${status.lastDispatchError}.`,
          }
        : undefined);
    const resolvedStatusTransport =
      runtime.stopRequested && status?.transport === 'completed' ? 'stopped' : status?.transport;
    const projection: RuntimeScorePlaybackStatus = {
      path: 'runtime',
      sequence: ++this.runtimeScoreSequence,
      sessionId: Number(runtime.owner.sessionId),
      documentId: runtime.documentId,
      transport:
        terminal ?? (runtime.starting ? 'starting' : (resolvedStatusTransport ?? 'playing')),
      positionBeat: status?.positionBeat ?? 0,
      positionSeconds: status?.positionSeconds ?? 0,
      requestedRevision: toProjectRevision(runtime.requestedRevision),
      acceptedRevision: toProjectRevision(status?.acceptedRevision),
      appliedRevision: toProjectRevision(status?.appliedRevision),
      loopPass: status?.pass?.toString(),
      appliedFrame: status?.appliedFrame?.toString(),
      lastControlId: status?.lastCommandId?.toString(),
      ...(runtime.connectionError ? { connectionError: runtime.connectionError } : {}),
      ...(runtime.controlFailure ? { controlFailure: runtime.controlFailure } : {}),
      diagnostic,
    };
    broadcastToWorkbenchWindows(RUNTIME_SCORE_STATUS_CHANNEL, projection);
  }

  private async refreshRuntimeScoreStatus(
    runtime: RuntimeScoreSession,
    commandId = 0n,
  ): Promise<RuntimeScoreStatus | null> {
    const uncertain =
      commandId === 0n && runtime.unconfirmedPublication?.revision === runtime.requestedRevision
        ? runtime.unconfirmedPublication
        : undefined;
    const response = uncertain
      ? await runtime.client.resolveRuntimeScorePublication(runtime.owner, uncertain.revision)
      : await runtime.client.getRuntimeScoreStatus(runtime.owner, commandId);
    if (runtime !== this.runtimeScoreSession) return null;
    if (!response.ok) {
      runtime.connectionError = response.message;
      this.sendRuntimeScoreStatus(runtime);
      return null;
    }
    runtime.connectionError = undefined;
    const status = response.status;
    if (
      status.owner.sessionId !== runtime.owner.sessionId ||
      status.owner.generation !== runtime.owner.generation
    ) {
      runtime.diagnostic = {
        kind: 'unavailable',
        reason: 'The Runtime Score session was replaced.',
      };
      this.sendRuntimeScoreStatus(runtime, 'stopped');
      this.runtimeScoreSession = null;
      return null;
    }
    if (
      runtime.status &&
      (status.frame < runtime.status.frame ||
        status.appliedRevision < runtime.status.appliedRevision)
    ) {
      return commandId ? status : runtime.status;
    }
    runtime.status = status;
    if (
      uncertain &&
      uncertain === runtime.unconfirmedPublication &&
      uncertain.revision === runtime.requestedRevision &&
      status.result.identity === uncertain.revision
    ) {
      const result = status.result;
      if (result.code === 'rejected' || result.code === 'not-seen') {
        const reason =
          result.code === 'rejected'
            ? runtimeScoreRejectionMessage(result, !!runtime.onClipsStatus)
            : 'The engine did not receive this revision. Retry the edit or stop and play.';
        runtime.diagnostic = {
          kind: 'failed',
          reason: uncertain.label ? `${uncertain.label}: ${reason}` : reason,
        };
        runtime.unconfirmedPublication = undefined;
      } else if (result.code === 'applied') {
        runtime.unconfirmedPublication = undefined;
      }
    }
    if (runtime.diagnostic && status.appliedRevision >= runtime.requestedRevision) {
      runtime.diagnostic = undefined;
    }
    this.sendRuntimeScoreStatus(runtime);
    return status;
  }

  reportRuntimeScorePreparation(revision: bigint, diagnostic?: RuntimeScoreDiagnostic): void {
    const runtime = this.runtimeScoreSession;
    if (!runtime || revision < runtime.requestedRevision) return;
    if (runtime.unconfirmedPublication && revision > runtime.unconfirmedPublication.revision)
      runtime.unconfirmedPublication = undefined;
    runtime.requestedRevision = revision;
    runtime.diagnostic = diagnostic;
    this.sendRuntimeScoreStatus(runtime);
  }

  reportRuntimeScoreControlFailure(
    sessionId: number,
    reason: string | undefined,
    expected?: string,
  ): void {
    const runtime = this.runtimeScoreSession;
    if (!runtime || Number(runtime.owner.sessionId) !== sessionId) return;
    if (expected !== undefined && runtime.controlFailure !== expected) return;
    runtime.controlFailure = reason;
    this.sendRuntimeScoreStatus(runtime);
  }

  async getRuntimeScoreCommandOutcome(
    sessionId: number,
    commandId: bigint,
    intent: RuntimeScoreSeekRecovery,
  ): Promise<'applied' | 'not-applied' | 'unknown'> {
    const runtime = this.runtimeScoreSession;
    if (!runtime || Number(runtime.owner.sessionId) !== sessionId) return 'unknown';
    const lookup =
      intent === 'abandon'
        ? await runtime.client.resolveRuntimeScoreCommand(runtime.owner, commandId)
        : await runtime.client.getRuntimeScoreStatus(runtime.owner, commandId);
    if (!lookup.ok || runtime !== this.runtimeScoreSession) return 'unknown';
    const { owner, result } = lookup.status;
    if (
      result.identity !== commandId ||
      owner.sessionId !== runtime.owner.sessionId ||
      owner.generation !== runtime.owner.generation
    )
      return 'unknown';
    let code = result.code;
    if (code === 'not-seen') {
      // Only the atomic abandonment lookup excludes later delivery. A current seek retries its exact mutation.
      if (intent === 'abandon')
        return lookup.status.lastCommandId >= commandId ? 'not-applied' : 'unknown';
      if (!intent.isCurrent()) return 'unknown';
      const retry = await runtime.client.controlRuntimeScore({
        owner: runtime.owner,
        commandId,
        requiredAppliedRevision: 0n,
        kind: 'seek',
        positionBeat: intent.positionBeat,
      });
      if (!retry.ok || runtime !== this.runtimeScoreSession || retry.result.identity !== commandId)
        return 'unknown';
      code = retry.result.code;
    }
    if (code === 'admitted') {
      let uncertain = false;
      const outcome = await this.awaitRuntimeCommand(runtime, commandId, 'seek', () => {
        uncertain = true;
      });
      if (runtime !== this.runtimeScoreSession || uncertain || outcome.status === 'unavailable')
        return 'unknown';
      return outcome.status === 'applied' ? 'applied' : 'not-applied';
    }
    switch (code) {
      case 'applied':
        return 'applied';
      case 'rejected':
      case 'capacity':
      case 'dependency':
        return 'not-applied';
      default:
        return 'unknown';
    }
  }

  /** Read the original revision's admission state without resubmitting the mixed edit. */
  async getRuntimeScoreRevisionOutcome(
    sessionId: number,
    revision: bigint,
  ): Promise<'applied' | 'not-applied' | 'unknown'> {
    const runtime = this.runtimeScoreSession;
    if (!runtime || Number(runtime.owner.sessionId) !== sessionId) return 'unknown';
    const reply = await runtime.client.resolveRuntimeScorePublication(runtime.owner, revision);
    if (!reply.ok || runtime !== this.runtimeScoreSession) return 'unknown';
    const { owner, result } = reply.status;
    if (result.identity !== revision) return 'unknown';
    if (
      owner.sessionId !== runtime.owner.sessionId ||
      owner.generation !== runtime.owner.generation
    )
      return 'unknown';
    if (result.code === 'applied') return 'applied';
    if (result.code === 'not-seen' || result.code === 'rejected') return 'not-applied';
    return 'unknown';
  }

  private emitStaleClipObservation(runtime: RuntimeScoreSession, reason: string): void {
    if (runtime !== this.runtimeScoreSession || !runtime.onClipsStatus) return;
    const capability: RuntimeScoreClipsFeedbackCapability =
      runtime.client.supportsRuntimeScoreClipsFeedback?.() === true ? 'feedback-v1' : 'v5-fallback';
    const prior = runtime.lastClipObservation;
    const staleObservation: RuntimeScoreClipsObservation = prior
      ? {
          ...prior,
          stale: true,
          unavailableReason: reason,
        }
      : {
          capability,
          owner: runtime.owner,
          appliedRevision: 0n,
          frame: 0n,
          sampleRate: runtime.sampleRate,
          observedAtMs: monotonicNowMs(),
          activeInstanceIds: [],
          ...(capability === 'feedback-v1' ? { queuedInstanceIds: [], rows: [] } : {}),
          stale: true,
          unavailableReason: reason,
        };
    runtime.lastClipObservation = staleObservation;
    const failed = runtime.status?.lastDispatchError;
    runtime.onClipsStatus(
      staleObservation,
      failed ? `Blue Engine could not play a clip event (error ${failed}).` : undefined,
    );
  }

  private async readClipStatus(
    runtime: RuntimeScoreSession,
  ): Promise<Pick<RuntimeScoreClipsObservation, 'appliedRevision'> | null> {
    const supportsFeedback = runtime.client.supportsRuntimeScoreClipsFeedback?.() === true;
    if (supportsFeedback) {
      let reply: Awaited<ReturnType<EngineClient['getRuntimeScoreClipsFeedback']>>;
      try {
        reply = await runtime.client.getRuntimeScoreClipsFeedback(runtime.owner);
      } catch (error: unknown) {
        if (runtime !== this.runtimeScoreSession) return null;
        this.emitStaleClipObservation(
          runtime,
          error instanceof Error ? error.message : String(error),
        );
        return null;
      }
      if (runtime !== this.runtimeScoreSession) return null;
      if (!reply.ok) {
        this.emitStaleClipObservation(
          runtime,
          reply.message || 'Blue Engine Clips feedback query failed.',
        );
        return null;
      }
      const fb = reply.feedback;
      if (
        fb.owner.sessionId !== runtime.owner.sessionId ||
        fb.owner.generation !== runtime.owner.generation
      ) {
        return null;
      }
      if (fb.readiness !== 'ready') {
        this.emitStaleClipObservation(
          runtime,
          RUNTIME_SCORE_READINESS_MESSAGES[fb.readiness] ??
            'Blue Engine Clips feedback is unavailable.',
        );
        return null;
      }
      const validationError = validateClipsFeedbackPayload(fb, runtime.lastClipObservation);
      if (validationError) {
        this.emitStaleClipObservation(runtime, validationError);
        return null;
      }
      const activeInstanceIds: bigint[] = [];
      const queuedInstanceIds: bigint[] = [];
      for (const row of fb.rows) {
        if (row.state === 'active') activeInstanceIds.push(row.instanceId);
        else queuedInstanceIds.push(row.instanceId);
      }
      const prior = runtime.lastClipObservation;
      const repeatedFrame = prior?.frame === fb.frame && prior.appliedRevision > 0n;
      const observation: RuntimeScoreClipsObservation = {
        capability: 'feedback-v1',
        owner: fb.owner,
        appliedRevision: fb.appliedRevision,
        frame: fb.frame,
        sampleRate: runtime.sampleRate,
        observedAtMs: repeatedFrame ? prior.observedAtMs : monotonicNowMs(),
        activeInstanceIds,
        queuedInstanceIds,
        rows: fb.rows,
        ...(repeatedFrame && prior.stale
          ? { stale: true, unavailableReason: prior.unavailableReason }
          : {}),
      };
      runtime.lastClipObservation = observation;
      const failed = runtime.status?.lastDispatchError;
      runtime.onClipsStatus?.(
        observation,
        failed ? `Blue Engine could not play a clip event (error ${failed}).` : undefined,
      );
      return observation;
    }

    let reply: Awaited<ReturnType<EngineClient['getRuntimeScoreClipsStatus']>>;
    try {
      reply = await runtime.client.getRuntimeScoreClipsStatus(runtime.owner);
    } catch (error: unknown) {
      if (runtime !== this.runtimeScoreSession) return null;
      this.emitStaleClipObservation(
        runtime,
        error instanceof Error ? error.message : String(error),
      );
      return null;
    }
    if (runtime !== this.runtimeScoreSession) return null;
    if (!reply.ok) {
      this.emitStaleClipObservation(
        runtime,
        reply.message || 'Blue Engine Clips status query failed.',
      );
      return null;
    }
    if (
      reply.status.owner.sessionId !== runtime.owner.sessionId ||
      reply.status.owner.generation !== runtime.owner.generation
    ) {
      return null;
    }
    if (reply.status.readiness !== 'ready') {
      this.emitStaleClipObservation(
        runtime,
        RUNTIME_SCORE_READINESS_MESSAGES[reply.status.readiness] ??
          'Blue Engine Clips status is unavailable.',
      );
      return null;
    }
    const observation: RuntimeScoreClipsObservation = {
      capability: 'v5-fallback',
      owner: reply.status.owner,
      appliedRevision: reply.status.appliedRevision,
      frame: reply.status.frame,
      sampleRate: runtime.sampleRate,
      observedAtMs: monotonicNowMs(),
      activeInstanceIds: reply.status.activeInstanceIds,
      queuedInstanceIds: reply.status.queuedInstanceIds,
    };
    runtime.lastClipObservation = observation;
    const failed = runtime.status?.lastDispatchError;
    runtime.onClipsStatus?.(
      observation,
      failed ? `Blue Engine could not play a clip event (error ${failed}).` : undefined,
    );
    return observation;
  }

  private async confirmClipRevision(
    runtime: RuntimeScoreSession,
    revision: bigint,
  ): Promise<boolean> {
    const deadline = Date.now() + 2000;
    while (this.runtimeScoreSession === runtime && Date.now() < deadline) {
      const status = await this.readClipStatus(runtime);
      if (!status || status.appliedRevision > revision) return false;
      if (status.appliedRevision === revision) return true;
      await new Promise<void>((resolve) => setTimeout(resolve, 25));
    }
    return false;
  }

  /** The startup observer identifies the performance even when the transport has moved on. */
  discardClipsStartup(
    observe: NonNullable<RuntimeScoreStartup['onClipsStatus']>,
  ): Promise<boolean> | undefined {
    const session = this.activeSession;
    const runtime = this.runtimeScoreSession;
    if (!session || runtime?.onClipsStatus !== observe || session.getClient() !== runtime.client)
      return;
    return this.killEngine(undefined, session);
  }

  async publishClipRevision(candidate: RuntimeScoreRevision, isCurrent: () => boolean) {
    const runtime = this.runtimeScoreSession;
    if (!runtime?.onClipsStatus)
      return { ok: false as const, message: 'The Clips performance has stopped.' };
    this.reportRuntimeScorePreparation(candidate.revision);
    const result = await this.publishRuntimeScoreRevision(candidate, isCurrent);
    if (!result.ok) return result;
    if (await this.confirmClipRevision(runtime, candidate.revision)) return result;
    return {
      ok: false as const,
      ambiguous: true as const,
      message: 'Blue Engine could not confirm which clips are playing.',
    };
  }

  async publishRuntimeScoreRevision(
    candidate: RuntimeScoreRevision,
    isCurrent: () => boolean,
  ): Promise<
    { ok: true; appliedRevision: bigint } | { ok: false; message: string; ambiguous?: true }
  > {
    const runtime = this.runtimeScoreSession;
    if (!runtime || runtime.publicationPending || !isCurrent()) {
      return {
        ok: false,
        message: 'Runtime Score publication has no current session or is already in progress.',
      };
    }
    runtime.publicationPending = true;
    const ownsSession = () => runtime === this.runtimeScoreSession;
    const canSend = () => ownsSession() && isCurrent();
    const { editLabel, ...candidateBody } = candidate;
    const unconfirmed = (message: string) => {
      if (ownsSession() && runtime.requestedRevision <= candidate.revision) {
        runtime.unconfirmedPublication = { revision: candidate.revision, label: editLabel };
        runtime.diagnostic = {
          kind: 'failed',
          reason: editLabel ? `${editLabel}: ${message}` : message,
        };
        this.sendRuntimeScoreStatus(runtime);
      }
      return { ok: false as const, ambiguous: true as const, message };
    };
    const waitForSettledRevision = async (allowed: () => boolean) => {
      const deadline = Date.now() + 2000;
      while (allowed() && Date.now() < deadline) {
        const status = await this.refreshRuntimeScoreStatus(runtime);
        if (!status || !allowed()) return null;
        if (status.acceptedRevision === status.appliedRevision) return status;
        await new Promise<void>((resolve) => setTimeout(resolve, 25));
      }
      return null;
    };
    try {
      const prior = await waitForSettledRevision(canSend);
      if (!prior || !canSend())
        return { ok: false, message: 'Runtime Score predecessor could not be established.' };
      if (prior.appliedRevision === candidate.revision)
        return { ok: true, appliedRevision: prior.appliedRevision };
      const mutation = {
        ...candidateBody,
        owner: runtime.owner,
        expectedAppliedRevision: prior.appliedRevision,
      };
      const reply = await runtime.client.publishRuntimeScore(mutation, canSend);
      if (!reply.ok || (reply.result.code !== 'admitted' && reply.result.code !== 'applied')) {
        if (!reply.ok && reply.ambiguous) {
          return unconfirmed(`Runtime Score publication outcome is uncertain: ${reply.message}`);
        }
        return {
          ok: false,
          message:
            reply.ok && reply.result.code === 'rejected'
              ? runtimeScoreRejectionMessage(reply.result, !!runtime.onClipsStatus)
              : `Runtime Score publication: ${reply.ok ? reply.result.code : reply.message}`,
        };
      }
      // Once sent, the original revision owns its result even if a new edit is waiting.
      const settled = await waitForSettledRevision(ownsSession);
      if (settled && ownsSession()) {
        if (settled.appliedRevision === candidate.revision) {
          return { ok: true, appliedRevision: settled.appliedRevision };
        }
        if (settled.appliedRevision === prior.appliedRevision) {
          // A boundary rejection restores the accepted predecessor. Same-ID
          // replay retrieves its retained result without a second adoption.
          const retained = await runtime.client.publishRuntimeScore(mutation);
          if (ownsSession() && retained.ok) {
            if (retained.result.code === 'rejected')
              return {
                ok: false,
                message: runtimeScoreRejectionMessage(retained.result, !!runtime.onClipsStatus),
              };
            if (retained.result.code === 'applied')
              return { ok: true, appliedRevision: candidate.revision };
          }
        }
      }
      return unconfirmed(
        'Runtime Score adoption could not be confirmed. Stop and play to recover.',
      );
    } finally {
      runtime.publicationPending = false;
    }
  }

  /** Admission only reserves a command ID. Its retained result describes the audio boundary. */
  private async awaitRuntimeCommand(
    runtime: RuntimeScoreSession,
    commandId: bigint,
    kind: RuntimeScoreControl['kind'],
    onUnconfirmed?: (commandId: bigint) => void,
  ): Promise<RuntimeScoreControlResult> {
    const deadline = Date.now() + 2000;
    while (runtime === this.runtimeScoreSession && Date.now() < deadline) {
      const status = await this.refreshRuntimeScoreStatus(runtime, commandId).catch(() => null);
      if (status?.result.identity === commandId) {
        const { code } = status.result;
        if (code === 'applied') return { status: 'applied' };
        if (code !== 'admitted') {
          if (code === 'expired' || code === 'unavailable') onUnconfirmed?.(commandId);
          return {
            status: 'rejected',
            reason: `Runtime Score ${kind}: ${code}. Stop and play to recover.`,
          };
        }
      }
      if (runtime === this.runtimeScoreSession) {
        await new Promise<void>((resolve) => setTimeout(resolve, 25));
      }
    }
    onUnconfirmed?.(commandId);
    return {
      status: 'unavailable',
      reason: `Runtime Score ${kind} could not be confirmed. Stop and play to recover.`,
    };
  }

  async runtimeScoreControl(
    request: RuntimeScoreControlRequest,
    onUnconfirmed?: (commandId: bigint) => void,
  ): Promise<RuntimeScoreControlResult> {
    const runtime = this.runtimeScoreSession;
    if (
      !runtime ||
      runtime.onClipsStatus ||
      runtime.owner.sessionId !== BigInt(request.sessionId)
    ) {
      return {
        status: 'unavailable',
        reason: 'Runtime Score is unavailable for this playback session.',
      };
    }
    const input = {
      owner: runtime.owner,
      commandId: runtime.nextCommandId++,
      requiredAppliedRevision: 0n,
    };
    let control: RuntimeScoreControl;
    switch (request.type) {
      case 'seek':
        control = { ...input, kind: request.type, positionBeat: request.positionBeat };
        break;
      case 'set-loop':
        control = { ...input, kind: request.type, loop: request.loop };
        break;
      default:
        control = { ...input, kind: request.type };
        break;
    }
    let result;
    try {
      result = await runtime.client.controlRuntimeScore(control);
    } catch (error) {
      onUnconfirmed?.(control.commandId);
      return {
        status: 'unavailable',
        reason: error instanceof Error ? error.message : String(error),
      };
    }
    if (runtime !== this.runtimeScoreSession) {
      return {
        status: 'unavailable',
        reason: 'The Runtime Score session changed while applying the command.',
      };
    }
    if (!result.ok || (result.result.code !== 'applied' && result.result.code !== 'admitted')) {
      if (!result.ok && result.ambiguous) {
        onUnconfirmed?.(control.commandId);
        void this.refreshRuntimeScoreStatus(runtime);
        return {
          status: 'rejected',
          reason: `Runtime Score control outcome is uncertain: ${result.message}`,
        };
      }
      return {
        status: 'rejected',
        reason: result.ok ? `Runtime Score control: ${result.result.code}` : result.message,
      };
    }
    if (request.type === 'stop') {
      runtime.stopRequested = true;
    }
    const outcome =
      result.result.code === 'applied'
        ? { status: 'applied' as const }
        : await this.awaitRuntimeCommand(runtime, control.commandId, control.kind, onUnconfirmed);
    if (runtime === this.runtimeScoreSession && runtime.nextCommandId === control.commandId + 1n) {
      if (request.type === 'stop' && outcome.status !== 'applied') runtime.stopRequested = false;
      runtime.controlFailure = outcome.status === 'applied' ? undefined : outcome.reason;
      this.sendRuntimeScoreStatus(runtime);
      if (result.result.code === 'applied') void this.refreshRuntimeScoreStatus(runtime);
    }
    return outcome;
  }

  private async handleEngineState(
    snapshot: EngineStateSnapshot,
    source: 'pubsub' | 'poll',
  ): Promise<void> {
    if (!this.awaitingPlaybackTerminalState) {
      return;
    }

    if (snapshot.running && snapshot.sampleRate > 0) {
      this.liveMixerClock = { frame: snapshot.sampleFrames, sampleRate: snapshot.sampleRate };
    }
    if (source === 'pubsub' && snapshot.running) {
      this.sendPlaybackClock({
        sessionId: this.playbackSessionId,
        sampleFrames: snapshot.sampleFrames,
        sequence: snapshot.sequence,
        sampleRate: snapshot.sampleRate,
        ksmps: snapshot.ksmps,
      });
    }
    if (
      this.runtimeScoreSession &&
      typeof snapshot.sampleRate === 'number' &&
      Number.isFinite(snapshot.sampleRate) &&
      snapshot.sampleRate > 0
    ) {
      this.runtimeScoreSession.sampleRate = snapshot.sampleRate;
    }

    if (snapshot.sequence < this.lastEngineStateSequence) {
      return;
    }

    if (snapshot.sequence > this.lastEngineStateSequence) {
      this.lastEngineStateSequence = snapshot.sequence;
      if (snapshot.state !== 'stopped') {
        this.pendingPolledTerminalState = null;
      }
    }

    if (snapshot.state !== 'stopped') {
      return;
    }

    if (source === 'pubsub') {
      this.pendingPolledTerminalState = null;
      await this.finalizePlaybackFromEngine(snapshot, 'pubsub');
      return;
    }

    const now = Date.now();
    if (
      !this.pendingPolledTerminalState ||
      this.pendingPolledTerminalState.snapshot.sequence !== snapshot.sequence
    ) {
      this.pendingPolledTerminalState = { snapshot, firstSeenAt: now };
      return;
    }

    if (now - this.pendingPolledTerminalState.firstSeenAt >= 400) {
      await this.finalizePlaybackFromEngine(snapshot, 'poll');
    }
  }

  private describeTerminalState(
    snapshot: EngineStateSnapshot,
    source: 'pubsub' | 'poll' | 'stop-command',
  ): {
    status: 'stopped' | 'error';
    message: string;
  } {
    const sourceSuffix = source === 'poll' ? ' (reconciled via poll)' : '';

    switch (snapshot.stopReason) {
      case 'completed':
        return { status: 'stopped', message: `Playback finished${sourceSuffix}` };
      case 'stop-requested':
        return { status: 'stopped', message: `Playback stopped${sourceSuffix}` };
      case 'destroyed':
        return { status: 'stopped', message: `Playback stopped${sourceSuffix}` };
      case 'error':
        return {
          status: 'error',
          message: snapshot.lastError
            ? `Engine error: ${snapshot.lastError}${sourceSuffix}`
            : `Engine error${sourceSuffix}`,
        };
      case 'none':
      default:
        return { status: 'stopped', message: `Playback stopped${sourceSuffix}` };
    }
  }

  private clearPendingAutomationSyncs(): void {
    for (const pending of this.pendingAutomationSyncs.values()) {
      clearTimeout(pending.timer);
    }
    this.pendingAutomationSyncs.clear();
    this.lastAutomationSyncAt.clear();
    this.automationSyncGenerations.clear();
  }

  private bumpAutomationSyncGeneration(varName: string): number {
    const generation = this.nextAutomationSyncGeneration++;
    this.automationSyncGenerations.set(varName, generation);
    return generation;
  }

  private isAutomationSyncCurrent(
    client: EngineClient,
    varName: string,
    generation: number,
  ): boolean {
    return (
      this.activeSession?.getClient() === client &&
      this.automationSyncGenerations.get(varName) === generation
    );
  }

  private async finalizePlaybackFromEngine(
    snapshot: EngineStateSnapshot,
    source: 'pubsub' | 'poll' | 'stop-command',
  ): Promise<void> {
    if (!this.awaitingPlaybackTerminalState) {
      return;
    }

    if (this.terminalCleanupPromise) {
      return this.terminalCleanupPromise;
    }

    this.awaitingPlaybackTerminalState = false;
    this.clearStatePolling();
    this.pendingPolledTerminalState = null;
    const { status, message } = this.describeTerminalState(snapshot, source);
    const runtime = this.runtimeScoreSession;
    if (runtime) {
      const terminal =
        !runtime.stopRequested && source !== 'stop-command' && snapshot.stopReason === 'completed'
          ? 'completed'
          : 'stopped';
      if (status === 'error') {
        runtime.diagnostic = { kind: 'failed', reason: message };
      }
      this.sendRuntimeScoreStatus(runtime, terminal);
      this.runtimeScoreSession = null;
    }

    this.terminalCleanupPromise = (async () => {
      const session = this.releaseActiveSession();
      this.setPlayingState(false);
      const stopReason = snapshot.stopReason ?? 'none';
      if (session) {
        await session.shutdown('terminal-state');
      }
      if (status === 'error') {
        this.sendPlaybackError(message);
      } else {
        this.sendPlaybackStatus(status, message);
      }
      this.playbackCompleteCallback?.(stopReason);
    })().finally(() => {
      this.terminalCleanupPromise = null;
    });

    return this.terminalCleanupPromise;
  }

  /** Resolve an explicit legacy constructor path without searching PATH. */
  private findEngine(): string | null {
    if (path.isAbsolute(this.enginePath) && fs.existsSync(this.enginePath)) {
      return this.enginePath;
    }
    return null;
  }

  private broadcastRuntimeScoreStopped(diagnostic?: RuntimeScoreDiagnostic): void {
    const runtime = this.runtimeScoreSession;
    if (!runtime) return;
    if (diagnostic) {
      runtime.diagnostic = diagnostic;
    } else if (!runtime.stopRequested) {
      runtime.diagnostic ??= {
        kind: 'unavailable',
        reason: 'The Runtime Score playback session was stopped.',
      };
    }
    this.sendRuntimeScoreStatus(runtime, 'stopped');
    this.runtimeScoreSession = null;
  }

  private async killEngine(
    runtimeDiagnostic?: RuntimeScoreDiagnostic,
    expectedSession = this.activeSession,
  ): Promise<boolean> {
    if (this.activeSession !== expectedSession) return true;
    this.broadcastRuntimeScoreStopped(runtimeDiagnostic);
    const pendingTerminalCleanup = this.terminalCleanupPromise;
    if (pendingTerminalCleanup) {
      try {
        await pendingTerminalCleanup;
      } catch (error: unknown) {
        console.warn(
          `[EngineBridge] Pending terminal cleanup failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      }
    }
    if (this.activeSession !== expectedSession) return true;

    this.resetPlaybackTracking();
    this.clearPendingAutomationSyncs();
    const session = this.releaseActiveSession();
    this.setPlayingState(false);
    this.terminalCleanupPromise = null;
    if (session) {
      try {
        const result = await session.shutdown('kill');
        if (result.status !== 'cleanup-failed') {
          return true;
        }
        this.recordSessionDiagnostics(
          session,
          'Cleanup failed: process exit could not be confirmed',
        );
      } catch (error: unknown) {
        this.recordSessionDiagnostics(
          session,
          `Cleanup failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      }
      return false;
    }
    return true;
  }

  /**
   * Start a fresh blue-engine process and connect via ZMQ.
   */
  async startEngine(
    isCurrent: () => boolean = () => true,
    requiresClipsVoiceHost = false,
  ): Promise<EngineOperationResult> {
    // Ensure no leftover process
    this.lastDiagnosticReport = null;
    if (!(await this.killEngine())) {
      return {
        ok: false,
        failureCategory: 'cleanup-failed',
        errorMessage: 'The previous Blue Engine session could not be confirmed stopped.',
      };
    }

    let enginePath: string | null = null;
    let csoundLibraryPath: string | undefined;
    if (this.engineRuntime) {
      const probeResult = await this.engineRuntime.probe(undefined, { useConfiguredLibrary: true });
      if (!probeResult.ok || !probeResult.selection) {
        return {
          ok: false,
          failureCategory: classifyEngineProbeFailure(probeResult.errorCode),
          errorMessage: probeResult.message,
        };
      }
      const csound = probeResult.report?.csound;
      if (
        requiresClipsVoiceHost &&
        csound?.runtimeScoreHost &&
        csound.runtimeScoreHost !== 'available'
      ) {
        return { ok: false, runtimeFallbackReason: projectAudioRuntimeRequirement(csound) };
      }
      enginePath = probeResult.selection.executablePath;
      csoundLibraryPath = probeResult.report?.csound.loadedPath || undefined;
      this.enginePath = enginePath;
      this.ownerLivenessSupported = Boolean(
        probeResult.report && hasEngineFeature(probeResult.report.engine, OWNER_LIVENESS_FEATURE),
      );
      this.mixerMeteringSupported = Boolean(
        probeResult.report && hasEngineFeature(probeResult.report.engine, MIXER_METERING_FEATURE),
      );
    } else {
      this.ownerLivenessSupported = false;
      this.mixerMeteringSupported = false;
      enginePath = this.findEngine();
    }

    if (!enginePath) {
      return {
        ok: false,
        failureCategory: 'engine-unavailable',
        errorMessage:
          'Could not resolve an absolute Blue Engine path. Build the workspace engine or select an explicit external engine in Settings.',
      };
    }

    const transport = resolveEngineTransport();
    let tcpAttempts = 0;
    for (;;) {
      const result = await this.startEngineWithTransport(
        enginePath,
        transport,
        isCurrent,
        csoundLibraryPath,
      );
      if (result.retryWithoutOwnerPid) {
        // Keep compatibility with an engine whose probe report was stale or
        // inaccurate, but never optimistically pass the flag to unknown engines.
        continue;
      }
      if (
        transport === 'tcp' &&
        result.failureCategory === 'address-contention' &&
        tcpAttempts < 2
      ) {
        tcpAttempts += 1;
        continue;
      }

      return result;
    }
  }

  private async startEngineWithTransport(
    enginePath: string,
    transport: EngineTransport,
    isCurrent: () => boolean = () => true,
    csoundLibraryPath?: string,
  ): Promise<EngineTransportStartResult> {
    const sharedMemoryDisabled = process.env.BLUE_ENGINE_DISABLE_SHARED_MEMORY === '1';
    const channelMirroringDisabled = process.env.BLUE_ENGINE_DISABLE_CHANNEL_MIRRORING === '1';
    const threadPriorityElevationDisabled =
      process.env.BLUE_ENGINE_DISABLE_THREAD_PRIORITY_ELEVATION === '1';

    const extraArgs: string[] = [];
    if (sharedMemoryDisabled) {
      extraArgs.push('--disable-shared-memory');
    }
    if (channelMirroringDisabled) {
      extraArgs.push('--disable-channel-mirroring');
    }
    if (threadPriorityElevationDisabled) {
      extraArgs.push('--disable-thread-priority-elevation');
    }

    this.stderr = '';
    console.log(`[EngineBridge] Shared memory: ${sharedMemoryDisabled ? 'disabled' : 'enabled'}`);
    console.log(
      `[EngineBridge] Channel mirroring: ${channelMirroringDisabled ? 'disabled' : 'enabled'}`,
    );
    console.log(
      `[EngineBridge] Thread priority elevation: ${threadPriorityElevationDisabled ? 'disabled' : 'enabled'}`,
    );
    console.log(`[EngineBridge] Starting session (${transport}): ${enginePath}`);

    const spawnWorkingDirectory =
      this.workingDirectory &&
      fs.existsSync(this.workingDirectory) &&
      fs.statSync(this.workingDirectory).isDirectory()
        ? this.workingDirectory
        : undefined;

    let port = this.port;
    let pubPort = this.pubPort;
    if (transport === 'tcp') {
      try {
        const tcpPair = await (
          this.bridgeDependencies.allocateEndpoints ?? allocateTcpEndpointPair
        )({
          basePort: this.port,
        });
        port = tcpPair.controlPort;
        pubPort = tcpPair.pubPort;
      } catch (err) {
        // Report bounded address exhaustion instead of silently falling back
        // to the fixed default pair, which another owner may already hold.
        const errorMessage =
          `No isolated TCP endpoint pair available (address-contention): ` +
          `${err instanceof Error ? err.message : String(err)}`;
        console.error(`[EngineBridge] ${errorMessage}`);
        return {
          ok: false,
          failureCategory: 'address-contention',
          retryWithoutOwnerPid: false,
          errorMessage,
        };
      }
    }

    const session = (
      this.bridgeDependencies.createSession ??
      ((request: EngineSessionCreationRequest) => new EngineSession(request))
    )({
      kind: this.engineSessionKind,
      enginePath,
      csoundLibraryPath,
      generation: ++this.playbackSessionId,
      transport,
      port,
      pubPort,
      workingDirectory: spawnWorkingDirectory,
      extraArgs,
      ownerLivenessCapability: this.ownerLivenessSupported,
    });

    session.onOutput((text, type) => {
      if (type === 'stderr') {
        this.stderr += text;
      }
      this.outputCallback?.(text, type);
    });

    const cancelled = {
      ok: false,
      fenced: true,
      fallbackToTcp: false,
      retryWithoutOwnerPid: false,
    };
    if (!isCurrent()) return cancelled;
    try {
      await session.spawn(spawnWorkingDirectory);
    } catch (err: unknown) {
      const errorMessage = err instanceof Error ? err.message : String(err);
      console.error(`[EngineBridge] Spawn error: ${errorMessage}`);
      this.recordSessionDiagnostics(session, `Spawn failed: ${errorMessage}`);
      return {
        ok: false,
        failureCategory: 'engine-unavailable',
        retryWithoutOwnerPid: false,
        errorMessage,
      };
    }

    const readyResult = await session.awaitReady();
    if (!isCurrent()) {
      await session.shutdown('kill');
      return cancelled;
    }
    if (readyResult.status !== 'ready') {
      const stderrMessage = session.getStderr().trim();

      let retryWithoutOwnerPid = false;
      if (this.ownerLivenessSupported && isUnknownOwnerPidOptionError(stderrMessage)) {
        this.ownerLivenessSupported = false;
        retryWithoutOwnerPid = true;
        console.warn(
          '[EngineBridge] Selected blue-engine does not support --owner-pid; ' +
            'retrying without owner lifetime monitoring for this engine.',
        );
      }

      const errorMessage =
        readyResult.errorMessage || stderrMessage || 'The blue-engine process exited immediately.';
      const failureCategory = readyResult.failureCategory ?? 'unexpected';
      this.recordSessionDiagnostics(session, `Startup failed: ${errorMessage}`);
      const cleanupResult = await session.shutdown('readiness-failed');
      if (cleanupResult.status === 'cleanup-failed') {
        const cleanupMessage =
          'Startup failed and the engine process could not be confirmed stopped.';
        this.recordSessionDiagnostics(session, cleanupMessage);
        return {
          ok: false,
          failureCategory: 'cleanup-failed',
          retryWithoutOwnerPid: false,
          errorMessage: `${errorMessage} ${cleanupMessage}`,
        };
      }
      return {
        ok: false,
        failureCategory,
        retryWithoutOwnerPid,
        errorMessage,
      };
    }

    this.activeSession = session;

    session.onEngineState((snapshot) => {
      if (isSessionActive(session, this.activeSession)) {
        void this.handleEngineState(snapshot, 'pubsub');
      }
    });

    void session
      .awaitExit()
      .then(async (lifecycleResult) => {
        if (validateSessionAuthority(session, this.activeSession)) {
          console.log(
            `[EngineBridge] Engine exited: code=${lifecycleResult.exitCode}, signal=${lifecycleResult.signalCode}`,
          );
          const awaitingTerminalState = this.awaitingPlaybackTerminalState;
          const hadPendingTerminalCleanup = this.terminalCleanupPromise !== null;
          const stderrMessage = session.getStderr().trim();
          const sharedExit =
            this.sharedPlayback?.session === session
              ? this.sharedPlayback.onUnexpectedExit
              : undefined;
          const exitSummary = `Engine exited unexpectedly (code: ${lifecycleResult.exitCode}, signal: ${lifecycleResult.signalCode})`;
          const exitDetail = stderrMessage
            ? `Engine error: ${stderrMessage.split('\n').pop()}`
            : `Engine exited before publishing terminal playback state (code: ${lifecycleResult.exitCode}, signal: ${lifecycleResult.signalCode})`;

          const cleanup = (async () => {
            this.recordSessionDiagnostics(session, exitSummary);

            this.broadcastRuntimeScoreStopped({ kind: 'failed', reason: exitDetail });

            this.resetPlaybackTracking();
            this.clearPendingAutomationSyncs();
            this.releaseActiveSession();
            this.setPlayingState(false);

            const cleanupResult = await session.shutdown('process-exit');
            if (cleanupResult.status === 'cleanup-failed') {
              this.recordSessionDiagnostics(session, 'Cleanup failed after process exit');
            }

            if (awaitingTerminalState && !hadPendingTerminalCleanup) {
              this.sendPlaybackError(exitDetail);
            }
          })();
          let trackedCleanup!: Promise<void>;
          trackedCleanup = cleanup.finally(() => {
            if (this.terminalCleanupPromise === trackedCleanup) {
              this.terminalCleanupPromise = null;
            }
          });
          this.terminalCleanupPromise = trackedCleanup;
          // A crashed sidecar cannot answer the next snapshot request. Retire its
          // captured Project Audio generation directly from process exit.
          sharedExit?.(exitSummary);
          await trackedCleanup;
        }
      })
      .catch((error: unknown) => {
        console.error(
          `[EngineBridge] Exit cleanup failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      });

    console.log('[EngineBridge] Engine started successfully');
    return { ok: true, retryWithoutOwnerPid: false };
  }

  /**
   * Stop playback, kill the engine, and reset state.
   */
  async stopEngine(emitStatus = true, message?: string): Promise<void> {
    const sessionId = this.playbackSessionId;
    // A command-ready session can be stopped before START has returned. It
    // has no terminal poller yet, so this stop owns the final notification.
    const notifyClosed = (status: 'stopped' | 'error', detail?: string) => {
      if (
        emitStatus &&
        !this.activeSession &&
        !this.playbackLock &&
        sessionId === this.playbackSessionId
      )
        this.sendPlaybackStatus(status, detail);
    };
    if (this.runtimeScoreSession) {
      this.runtimeScoreSession.stopRequested = true;
    }
    const session = this.activeSession;
    const client = session?.getClient();

    if (session && client && (this.isPlaying || session.isCommandAccepting())) {
      if (emitStatus && this.isPlaying) {
        this.sendPlaybackStatus('stopping', message ?? 'Stopping playback...');
      }

      try {
        const resp = await stopClientWithTimeout(client);
        if (this.activeSession !== session) {
          await this.terminalCleanupPromise;
          return;
        }
        console.log(`[EngineBridge] stop: ${resp.ok ? 'OK' : 'FAILED'} ${resp.message}`);
        if (!resp.ok) {
          await this.killEngine(
            { kind: 'failed', reason: `Engine stop failed: ${resp.message}` },
            session,
          );
          notifyClosed('error', `Engine stop failed: ${resp.message}`);
        } else if (this.terminalCleanupPromise) {
          await this.terminalCleanupPromise;
        } else if (this.awaitingPlaybackTerminalState) {
          const stateResp = await client.getEngineState();
          if (this.activeSession !== session) {
            await this.terminalCleanupPromise;
            return;
          }
          if (!stateResp.ok || !stateResp.state || stateResp.state.state !== 'stopped') {
            throw new Error(stateResp.message || 'Engine did not reach the stopped state');
          }
          await this.finalizePlaybackFromEngine(stateResp.state, 'stop-command');
        } else {
          const closed = await this.killEngine(undefined, session);
          if (closed) notifyClosed('stopped', message);
          else notifyClosed('error', 'The engine could not be confirmed stopped.');
        }
      } catch (err) {
        if (this.activeSession !== session) return;
        console.warn(
          `[EngineBridge] stop command error: ${err instanceof Error ? err.message : String(err)}`,
        );
        const reason = err instanceof Error ? err.message : String(err);
        await this.killEngine({ kind: 'failed', reason }, session);
        notifyClosed('error', reason);
      }

      return;
    }

    const closed = await this.killEngine();
    if (closed) notifyClosed('stopped', message);
    else notifyClosed('error', 'The engine could not be confirmed stopped.');
  }

  /**
   * Play a CSD string — compile and start performance.
   * Destroys any existing engine and starts fresh.
   * Uses a lock to prevent concurrent playback attempts.
   */
  async playCSD(
    csd: string,
    parameters?: Parameter[],
    automationTiming?: AutomationTimingContext,
    workingDirectory?: string | null,
    extraOptions: string[] = [],
    meterBindingMap?: MeterBindingMapPayload,
    fence?: EnginePlaybackFence,
    runtime?: RuntimeScoreStartup,
    shared?: SharedPlaybackStartup & { connect: (handle: SharedPlaybackEngineHandle) => void },
    liveMixer?: LiveMixerStartup,
  ): Promise<EngineOperationResult> {
    if (
      runtime?.onClipsStatus &&
      this.activeSession &&
      this.sharedPlayback?.session === this.activeSession
    ) {
      runtime.onClipsReadersClosed?.();
      return {
        ok: false,
        runtimeFallbackReason:
          'Shared project audio already owns the engine. Use the shared Clip launch and stop controls.',
      };
    }
    if (this.playbackLock) {
      runtime?.onClipsReadersClosed?.();
      console.warn('[EngineBridge] Playback already in progress, ignoring');
      return {
        ok: false,
        failureCategory: 'unexpected',
        errorMessage: 'Playback is already in progress.',
      };
    }
    const playbackLock = Symbol();
    this.playbackLock = playbackLock;
    if (liveMixer) {
      const preparation =
        this.preparingMixer?.documentId === liveMixer.documentId
          ? this.preparingMixer
          : { documentId: liveMixer.documentId, edits: [], values: new Map() };
      this.startingMixer = { lock: playbackLock, startup: liveMixer, preparation };
    }
    this.setWorkingDirectory(workingDirectory);

    let capturedSession: EngineSession | null = null;
    let runtimeSession: RuntimeScoreSession | null = null;
    let pendingStartupCommand: bigint | undefined;
    let observingReaderExit = false;
    let keepParkedMixer = false;

    const abortIfFenced = async (): Promise<EngineOperationResult | null> => {
      const gate = fence?.check();
      if (
        (gate?.ok ?? true) &&
        (!runtime || runtime.isCurrent()) &&
        (!shared || shared.isCurrent()) &&
        this.playbackLock === playbackLock &&
        (!capturedSession || this.activeSession === capturedSession)
      ) {
        return null;
      }
      if (
        this.playbackLock === playbackLock &&
        (!capturedSession || this.activeSession === capturedSession)
      ) {
        await this.killEngine();
      }
      return {
        ok: false,
        fenced: true,
        failureKind: 'project',
        failureCategory: 'unexpected',
        errorMessage: gate?.message ?? 'Playback session is no longer current.',
      };
    };

    const runtimeFallback = async (reason: string): Promise<EngineOperationResult> => {
      const fenced = await abortIfFenced();
      if (fenced) return fenced;
      const cleaned = await this.killEngine();
      capturedSession = null;
      const afterCleanup = await abortIfFenced();
      if (afterCleanup) return afterCleanup;
      return cleaned
        ? { ok: false, runtimeFallbackReason: reason }
        : { ok: false, failureCategory: 'cleanup-failed', errorMessage: reason };
    };

    try {
      const entryFenced = await abortIfFenced();
      if (entryFenced) return entryFenced;

      const { orchestra, score } = parseCSD(csd);
      const options = [...new Set(extraOptions.filter((opt) => opt.trim().length > 0))];

      console.log(`[EngineBridge] CSD: ${csd.length} bytes`);
      console.log(`[EngineBridge] Options: ${JSON.stringify(options)}`);
      console.log(`[EngineBridge] Orchestra: ${orchestra?.length || 0} chars`);
      console.log(`[EngineBridge] Score: ${score?.length || 0} chars`);

      const tempCsdPath = await writeTempCsdSnapshot(csd, this.workingDirectory);
      const preStartFenced = await abortIfFenced();
      if (preStartFenced) return preStartFenced;

      const renderCommandOptions = options.includes('-d') ? [...options] : ['-d', ...options];
      this.outputCallback?.(
        formatRenderCommandLine(renderCommandOptions, tempCsdPath, this.enginePath),
        'stdout',
      );

      const started = await this.startEngine(
        () =>
          this.playbackLock === playbackLock &&
          (!runtime || runtime.isCurrent()) &&
          (!shared || shared.isCurrent()) &&
          (fence?.check().ok ?? true),
        Boolean(runtime?.onClipsStatus || shared),
      );
      const postStartFenced = await abortIfFenced();
      if (postStartFenced) return postStartFenced;
      if (!started.ok) return started;
      capturedSession = this.activeSession;
      if (capturedSession && runtime?.onClipsReadersClosed) {
        observingReaderExit = true;
        void capturedSession.awaitExit().then(runtime.onClipsReadersClosed);
      }
      const postStartEngineFenced = await abortIfFenced();
      if (postStartEngineFenced) return postStartEngineFenced;

      const client = capturedSession?.getClient();
      if (!capturedSession || !client) {
        const cleaned = await this.killEngine();
        return {
          ok: false,
          failureCategory: cleaned ? 'session-unresponsive' : 'cleanup-failed',
          errorMessage: 'Blue Engine client was not ready after startup.',
        };
      }

      if (runtime?.onClipsStatus && !client.supportsRuntimeScoreClips()) {
        return await runtimeFallback(
          'Select a Blue Engine that supports Clips playback and live loop edits in Settings.',
        );
      }
      if (shared && !client.supportsRuntimeScoreShared()) {
        return await runtimeFallback(
          'This Blue Engine does not support shared Score and Clips playback.',
        );
      }

      if (shared?.stockScore && !client.supportsRuntimeScoreSharedStock()) {
        return await runtimeFallback(
          'Select a Blue Engine that supports Csound Score statements in Project Audio.',
        );
      }

      if (!orchestra && !score) {
        console.warn('[EngineBridge] Empty CSD — no orchestra or score to play');
        this.sendPlaybackStatus('error', 'No instruments or score events to play');
        const cleaned = await this.killEngine();
        return {
          ok: false,
          failureCategory: cleaned ? 'unexpected' : 'cleanup-failed',
          errorMessage: 'No instruments or score events to play.',
        };
      }

      for (const opt of options) {
        const optionFenced = await abortIfFenced();
        if (optionFenced) return optionFenced;
        console.log(`[EngineBridge] setOption: ${opt}`);
        try {
          const resp = await client.setOption(opt);
          if (!resp.ok) {
            console.warn(`[EngineBridge] setOption skipped: ${opt} — ${resp.message}`);
          }
        } catch (err: unknown) {
          console.error(
            `[EngineBridge] setOption error: ${opt} — ${err instanceof Error ? err.message : String(err)}`,
          );
        }
      }

      if (orchestra) {
        const preOrcFenced = await abortIfFenced();
        if (preOrcFenced) return preOrcFenced;
        console.log(`[EngineBridge] compileOrc (${orchestra.length} chars)`);
        const resp = await client.compileOrc(orchestra);
        const postOrcFenced = await abortIfFenced();
        if (postOrcFenced) return postOrcFenced;
        console.log(`[EngineBridge] compileOrc: ${resp.ok ? 'OK' : 'FAILED'} ${resp.message}`);
        if (!resp.ok) {
          if (runtime?.onClipsStatus) {
            const diagnostic = capturedSession
              ?.getStderr()
              .split(/\r?\n/)
              .find((line) => /\b(?:syntax error|error:)/i.test(line))
              ?.trim();
            return await runtimeFallback(
              `Csound could not compile the project orchestra. ${diagnostic || resp.message}. See Output for the full diagnostic.`,
            );
          }
          if (runtime || shared)
            return await runtimeFallback(`Runtime Score orchestra compile failed: ${resp.message}`);
          this.sendPlaybackError(`Orchestra compile failed: ${resp.message}`);
          const cleaned = await this.killEngine();
          return {
            ok: false,
            failureKind: cleaned ? 'project' : 'engine',
            failureCategory: cleaned ? classifyProcessError(null, resp.message) : 'cleanup-failed',
            errorMessage: `Orchestra compile failed: ${resp.message}`,
          };
        }
      }

      // The shared graph's globals already hold the compiled cursor values.
      // Seeding them from beat zero would change a parked effect's audible state.
      if ((!shared || shared.stockScore) && parameters && parameters.length > 0) {
        const preAutoFenced = await abortIfFenced();
        if (preAutoFenced) return preAutoFenced;
        if (runtime) {
          const values = [...this.deduplicateParametersByVarName(parameters)].map(
            ([name, parameter]) => ({ name, value: parameter.getValue(runtime.startBeat) }),
          );
          for (let index = 0; index < values.length; index += MAX_BATCH_CHANNELS) {
            const channelFenced = await abortIfFenced();
            if (channelFenced) return channelFenced;
            await this.flushFixedChannelsChunk(
              client,
              values.slice(index, index + MAX_BATCH_CHANNELS),
            );
          }
        } else {
          await this.sendAutomationDefinitions(client, parameters, automationTiming);
        }
        const postParamsFenced = await abortIfFenced();
        if (postParamsFenced) return postParamsFenced;
      }

      if (score) {
        const preScoreFenced = await abortIfFenced();
        if (preScoreFenced) return preScoreFenced;
        console.log(`[EngineBridge] readScore (${score.length} chars)`);
        const resp = await client.readScore(score);
        const postScoreFenced = await abortIfFenced();
        if (postScoreFenced) return postScoreFenced;
        console.log(`[EngineBridge] readScore: ${resp.ok ? 'OK' : 'FAILED'} ${resp.message}`);
        if (!resp.ok) {
          if (runtime || shared)
            return await runtimeFallback(`Runtime Score startup score failed: ${resp.message}`);
          this.sendPlaybackError(`Score read failed: ${resp.message}`);
          const cleaned = await this.killEngine();
          return {
            ok: false,
            failureKind: cleaned ? 'project' : 'engine',
            failureCategory: cleaned ? classifyProcessError(null, resp.message) : 'cleanup-failed',
            errorMessage: `Score read failed: ${resp.message}`,
          };
        }
      }

      const preStartPerfFenced = await abortIfFenced();
      if (preStartPerfFenced) return preStartPerfFenced;

      let sharedOwner: RuntimeScoreOwner | undefined;
      let initialSharedRevision: bigint | undefined;
      if (shared) {
        const readiness = await client.getRuntimeScoreSharedSnapshot();
        const readinessFenced = await abortIfFenced();
        if (readinessFenced) return readinessFenced;
        if (!readiness.ok) return await runtimeFallback(readiness.message);
        sharedOwner = {
          sessionId: shared.sessionId,
          generation: readiness.snapshot.owner.generation,
        };
        const candidate = shared.prepare(readiness.snapshot, sharedOwner);
        initialSharedRevision = candidate.revision;
        const reply = await client.publishRuntimeScoreShared(candidate, shared.isCurrent);
        const publishFenced = await abortIfFenced();
        if (publishFenced) return publishFenced;
        if (
          !reply.ok ||
          (reply.result.code !== 'ready' &&
            reply.result.code !== 'applied' &&
            reply.result.code !== 'reserved')
        ) {
          const detail = reply.ok
            ? shared.describePublicationRejection?.(candidate, reply.result)
            : undefined;
          return await runtimeFallback(
            detail ??
              `Blue Engine could not stage the initial shared revision. ${reply.ok ? reply.result.reason : reply.message}`,
          );
        }
      }

      if (runtime) {
        if (this.engineSessionKind === 'blue-live') {
          return await runtimeFallback('Runtime Score is unavailable for Blue Live sessions.');
        }
        if (!client.supportsRuntimeScore()) {
          return await runtimeFallback('Blue Engine does not support the Runtime Score protocol.');
        }
        const readiness = runtime.onClipsStatus
          ? client.supportsRuntimeScoreClipsFeedback?.() === true
            ? await client
                .getRuntimeScoreClipsFeedback()
                .then((reply) => (reply.ok ? { ok: true as const, status: reply.feedback } : reply))
            : await client.getRuntimeScoreClipsStatus()
          : await client.getRuntimeScoreStatus();
        const readinessFenced = await abortIfFenced();
        if (readinessFenced) return readinessFenced;
        if (!readiness.ok) return await runtimeFallback(readiness.message);
        if (readiness.status.readiness !== 'ready') {
          return await runtimeFallback(
            runtime.onClipsStatus && readiness.status.readiness === 'unqualified'
              ? 'This Csound build or audio output is unavailable for Clips. Check the realtime audio settings and selected Blue Engine.'
              : RUNTIME_SCORE_READINESS_MESSAGES[readiness.status.readiness],
          );
        }
        const owner = {
          sessionId: BigInt(this.playbackSessionId + 1),
          generation: readiness.status.owner.generation,
        };
        const { revision } = runtime.candidate;
        const published = await client.publishRuntimeScore({
          ...runtime.candidate,
          ...(!runtime.onClipsStatus && { loop: revisionLoop(runtime.loop) }),
          owner,
          expectedAppliedRevision: 0n,
        });
        const publishFenced = await abortIfFenced();
        if (publishFenced) return publishFenced;
        if (
          !published.ok ||
          (published.result.code !== 'admitted' && published.result.code !== 'applied')
        ) {
          return await runtimeFallback(
            `Runtime Score startup revision: ${published.ok ? published.result.code : published.message}`,
          );
        }
        if (!runtime.onClipsStatus) {
          const play = await client.controlRuntimeScore({
            owner,
            commandId: 1n,
            requiredAppliedRevision: revision,
            kind: 'play',
            positionBeat: runtime.startBeat,
          });
          const playFenced = await abortIfFenced();
          if (playFenced) return playFenced;
          if (!play.ok || (play.result.code !== 'admitted' && play.result.code !== 'applied')) {
            return await runtimeFallback(
              `Runtime Score startup play: ${play.ok ? play.result.code : play.message}`,
            );
          }
          if (play.result.code === 'admitted') pendingStartupCommand = play.result.identity;
        }
        runtimeSession = {
          client,
          owner,
          documentId: runtime.documentId,
          sampleRate: resolveInitialClipsSampleRate(
            options,
            orchestra,
            runtime.sampleRate ?? automationTiming?.sampleRate,
          ),
          requestedRevision: revision,
          nextCommandId: 2n,
          starting: pendingStartupCommand !== undefined,
          status: null,
          publicationPending: false,
          onClipsStatus: runtime.onClipsStatus,
        };
      }

      console.log(`[EngineBridge] start()`);
      const startResp = await client.start();
      console.log(`[EngineBridge] start: ${startResp.ok ? 'OK' : 'FAILED'} ${startResp.message}`);
      if (!startResp.ok) {
        const failedStartFenced = await abortIfFenced();
        if (failedStartFenced) return failedStartFenced;
        if (runtime || shared)
          return await runtimeFallback(`Runtime Score engine start failed: ${startResp.message}`);
        this.sendPlaybackError(`Engine start failed: ${startResp.message}`);
        const cleaned = await this.killEngine();
        return {
          ok: false,
          failureCategory: cleaned
            ? classifyProcessError(null, startResp.message)
            : 'cleanup-failed',
          errorMessage: `Engine start failed: ${startResp.message}`,
        };
      }

      if (shared && sharedOwner) {
        const deadline = Date.now() + 1500;
        let adopted = false;
        do {
          const state = await client.getRuntimeScoreSharedSnapshot({ owner: sharedOwner });
          const stateFenced = await abortIfFenced();
          if (stateFenced) return stateFenced;
          if (!state.ok) return await runtimeFallback(state.message);
          if (state.snapshot.readiness === 'host-fault')
            return await runtimeFallback(`Project audio failed at frame ${state.snapshot.frame}.`);
          if (state.snapshot.readiness !== 'ready')
            return await runtimeFallback(`Compiled project audio is ${state.snapshot.readiness}.`);
          adopted = state.snapshot.appliedRevision === initialSharedRevision;
          if (!adopted) await new Promise((resolve) => setTimeout(resolve, 10));
        } while (!adopted && Date.now() < deadline);
        if (!adopted)
          return await runtimeFallback(
            'Blue Engine could not confirm its initial shared Score revision.',
          );
        if (liveMixer && !client.supportsLiveMixerRevision())
          return await runtimeFallback('The engine could not enable live mixer effects.');
        if (!shared.stockScore) await this.startLiveMixer(liveMixer, client, capturedSession, true);
        const afterSharedStartFenced = await abortIfFenced();
        if (afterSharedStartFenced) return afterSharedStartFenced;
        const session = capturedSession;
        const owner = sharedOwner;
        keepParkedMixer = Boolean(shared.stockScore && liveMixer);
        let stockMixerStarted = false;
        this.sharedPlayback = { session, onUnexpectedExit: shared.onUnexpectedExit };
        const isCurrent = () => shared.isCurrent() && this.activeSession === session;
        this.subscribeToMeters(session, client, meterBindingMap, isCurrent);
        const requireCurrent = () => {
          if (!isCurrent()) throw new Error('Project audio was replaced or turned off.');
        };
        shared.connect({
          evaluate: client.supportsProjectEvaluate?.()
            ? projectEvaluator(client, owner, isCurrent)
            : undefined,
          input:
            !shared.stockScore && client.supportsProjectInput?.()
              ? { client, owner, isCurrent }
              : undefined,
          orchestra: client.supportsLiveOrchestra?.()
            ? {
                owner,
                send: async (request, canSend) => {
                  requireCurrent();
                  if (
                    request.sessionId !== owner.sessionId ||
                    request.generation !== owner.generation
                  )
                    throw new Error('The Orchestra session changed.');
                  const result = await client.sendOrchestraRevision(
                    request,
                    () => isCurrent() && (!canSend || canSend()),
                  );
                  requireCurrent();
                  if (!result.ok) {
                    if (result.uncertain) throw new Error(result.message);
                    throw new OrchestraFailure('invalid', result.message);
                  }
                  return result.receipt;
                },
              }
            : undefined,
          audition:
            !shared.stockScore && client.supportsSharedAudition?.()
              ? {
                  privateMachines: client.supportsPrivateMachines?.(),
                  machineAutomation: client.supportsMachineAutomation?.(),
                  dependencies: async () => {
                    requireCurrent();
                    const orchestra = client.supportsLiveOrchestra()
                      ? await client.sendOrchestraRevision({ kind: 'status', ...owner }, isCurrent)
                      : undefined;
                    const mixer =
                      liveMixer && client.supportsLiveMixerRevision()
                        ? await client.getMixerRevisionStatus()
                        : undefined;
                    requireCurrent();
                    if (orchestra && !orchestra.ok) throw new Error(orchestra.message);
                    if (mixer && !mixer.ok) throw new Error(mixer.message);
                    return {
                      orchestraRevision: orchestra?.receipt.appliedRevision ?? 0n,
                      mixerRevision: mixer?.status.audibleRevision ?? 0n,
                    };
                  },
                  readSharedTransaction: async (target, after) => {
                    requireCurrent();
                    if (
                      target.sessionId !== owner.sessionId ||
                      target.generation !== owner.generation
                    )
                      throw new Error('The audition session changed.');
                    const status = await client.readSharedTransaction(target, after);
                    requireCurrent();
                    return status;
                  },
                  sendSharedTransaction: async (command, canSend) => {
                    requireCurrent();
                    if (
                      command.owner.sessionId !== owner.sessionId ||
                      command.owner.generation !== owner.generation
                    )
                      throw new Error('The audition session changed.');
                    const result = await client.sendSharedTransaction(
                      command,
                      () => isCurrent() && (!canSend || canSend()),
                    );
                    requireCurrent();
                    return result;
                  },
                }
              : undefined,
          read: async () => {
            requireCurrent();
            const response = await client.getRuntimeScoreSharedSnapshot({ owner });
            requireCurrent();
            if (!response.ok) throw new Error(response.message);
            if (
              response.snapshot.readiness !== 'ready' &&
              response.snapshot.readiness !== 'host-fault'
            )
              throw new Error(`Project audio is ${response.snapshot.readiness}.`);
            this.sharedPositionBeat = response.snapshot.beat;
            return response.snapshot;
          },
          control: async (command) => {
            requireCurrent();
            const response = await client.controlRuntimeScoreShared(command, isCurrent);
            requireCurrent();
            if (!response.ok) throw new Error(response.message);
            if (
              shared.stockScore &&
              liveMixer &&
              command.kind === 'play' &&
              !stockMixerStarted &&
              ['applied', 'reserved', 'ready'].includes(response.result.code)
            ) {
              stockMixerStarted = true;
              void this.startLiveMixer(liveMixer, client, session).catch((error: unknown) => {
                if (isCurrent()) {
                  void this.stopEngine(false);
                  this.sendPlaybackError(error instanceof Error ? error.message : String(error));
                }
              });
            }
            return response.result;
          },
          publish: async (candidate) => {
            requireCurrent();
            const response = await client.publishRuntimeScoreShared(candidate, isCurrent);
            requireCurrent();
            if (!response.ok) throw new Error(response.message);
            return response.result;
          },
          dispose: async () => {
            if (this.startingMixer?.lock === playbackLock) this.startingMixer = null;
            if (this.activeSession === session) await this.stopEngine(false);
          },
        });
        return { ok: true };
      }

      if (runtime || fence?.cancelPendingStart || this.playbackLock !== playbackLock) {
        const afterStartFenced = await abortIfFenced();
        if (afterStartFenced) return afterStartFenced;
        this.runtimeScoreSession = runtimeSession;
        if (runtimeSession?.onClipsStatus && runtime) {
          if (!(await this.confirmClipRevision(runtimeSession, runtime.candidate.revision))) {
            return await runtimeFallback('Blue Engine could not confirm the initial Clips launch.');
          }
          const afterClipFenced = await abortIfFenced();
          if (afterClipFenced) return afterClipFenced;
        }
        if (runtimeSession && pendingStartupCommand !== undefined) {
          const applied = await this.awaitRuntimeCommand(
            runtimeSession,
            pendingStartupCommand,
            'play',
          );
          const afterPlayFenced = await abortIfFenced();
          if (afterPlayFenced) return afterPlayFenced;
          if (applied.status !== 'applied') return await runtimeFallback(applied.reason);
          runtimeSession.starting = false;
        }
      }

      if (liveMixer) {
        await this.startLiveMixer(liveMixer, client, capturedSession, Boolean(runtime));
        const afterMixerFenced = await abortIfFenced();
        if (afterMixerFenced) return afterMixerFenced;
      }

      this.setPlayingState(true);
      this.playbackSessionId += 1;
      this.awaitingPlaybackTerminalState = true;
      this.pendingPolledTerminalState = null;
      this.lastEngineStateSequence = 0;
      this.startStatePolling(this.playbackSessionId);
      if (runtimeSession) void this.refreshRuntimeScoreStatus(runtimeSession);

      this.subscribeToMeters(capturedSession, client, meterBindingMap);

      this.sendPlaybackClock({
        sessionId: this.playbackSessionId,
        sampleFrames: 0,
        sequence: 0,
        sampleRate: automationTiming?.sampleRate,
        ksmps: automationTiming?.ksmps,
      });
      this.sendPlaybackStatus('playing', 'Playing via blue-engine');

      return { ok: true };
    } catch (error) {
      const catchFenced = await abortIfFenced();
      if (catchFenced) return catchFenced;
      if (runtime || shared)
        return await runtimeFallback(error instanceof Error ? error.message : String(error));
      const cleaned = await this.killEngine();
      if (!cleaned) {
        return {
          ok: false,
          failureCategory: 'cleanup-failed',
          errorMessage: 'Engine operation failed and the process could not be confirmed stopped.',
        };
      }
      throw error;
    } finally {
      if (!observingReaderExit) runtime?.onClipsReadersClosed?.();
      if (!keepParkedMixer && this.startingMixer?.lock === playbackLock) this.startingMixer = null;
      if (this.playbackLock === playbackLock) this.playbackLock = null;
    }
  }

  async startSharedPlayback(options: {
    startup: SharedPlaybackStartup;
    csd: string;
    parameters?: Parameter[];
    automationTiming?: AutomationTimingContext;
    workingDirectory?: string | null;
    engineOptions?: string[];
    meterBindingMap?: MeterBindingMapPayload;
    liveMixer?: LiveMixerStartup;
  }): Promise<SharedPlaybackEngineHandle> {
    if (this.activeSession || this.playbackLock)
      throw new Error('Stop the current performance before enabling shared project audio.');
    let handle: SharedPlaybackEngineHandle | undefined;
    const result = await this.playCSD(
      options.csd,
      options.parameters,
      options.automationTiming,
      options.workingDirectory,
      options.engineOptions,
      options.meterBindingMap,
      undefined,
      undefined,
      {
        ...options.startup,
        connect: (value) => {
          handle = value;
        },
      },
      options.liveMixer,
    );
    if (!result.ok || !handle) {
      throw new Error(
        result.runtimeFallbackReason ??
          result.errorMessage ??
          'Blue Engine could not enable shared project audio.',
      );
    }
    return handle;
  }

  private async flushFixedChannelsChunk(
    client: EngineClient,
    entries: readonly { name: string; value: number }[],
  ): Promise<void> {
    if (entries.length === 0) return;
    try {
      if ((await client.setChannels(entries)).ok) return;
    } catch {
      // Startup retains legacy per-channel recovery for unsupported or rejected batches.
    }
    for (const { name, value } of entries) {
      try {
        const response = await client.createChannel(name, value);
        if (!response.ok) await client.setChannel(name, value);
      } catch (err) {
        console.warn(
          `[EngineBridge] createChannel(${name}) error: ${err instanceof Error ? err.message : String(err)}`,
        );
      }
    }
  }

  private async sendAutomationEntry(
    client: EngineClient,
    entry: BatchAutomationEntry,
  ): Promise<void> {
    try {
      const resp = await client.createAutomation(
        entry.name,
        entry.curve,
        entry.enabled,
        entry.resolutionDecimal,
        entry.points,
      );
      if (!resp.ok) {
        console.warn(`[EngineBridge] createAutomation(${entry.name}) failed: ${resp.message}`);
      }
    } catch (err) {
      console.warn(
        `[EngineBridge] createAutomation(${entry.name}) error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  private async flushAutomationEntriesChunk(
    client: EngineClient,
    entries: readonly BatchAutomationEntry[],
  ): Promise<void> {
    if (entries.length === 0) return;
    try {
      const resp = await client.createAutomations(entries);
      if (resp.ok) return;
    } catch {
      // Fallback recovers per item if the batch endpoint rejects or is unavailable.
    }
    for (const entry of entries) {
      await this.sendAutomationEntry(client, entry);
    }
  }

  private async sendAutomationDefinitions(
    client: EngineClient,
    parameters: Parameter[],
    automationTiming?: AutomationTimingContext,
  ): Promise<void> {
    try {
      await client.clearAutomations();
    } catch (err) {
      console.warn(
        `[EngineBridge] clearAutomations failed: ${err instanceof Error ? err.message : String(err)}`,
      );
    }

    const deduplicatedByVarName = this.deduplicateParametersByVarName(parameters);
    for (const varName of deduplicatedByVarName.keys()) {
      this.clearPendingAutomationSync(varName);
      this.bumpAutomationSyncGeneration(varName);
    }
    const supportsBatchAutomations =
      typeof (client as Partial<EngineClient>).createAutomations === 'function';

    if (supportsBatchAutomations) {
      const fixedChannels: { name: string; value: number }[] = [];
      const automatedEntries: BatchAutomationEntry[] = [];
      for (const [varName, param] of deduplicatedByVarName) {
        const points =
          param.isAutomationEnabled() && param.getPointCount() >= 2
            ? getEngineAutomationPoints(
                param,
                automationTiming?.renderStartTime ?? 0,
                automationTiming?.tempoMap,
              )
            : [];
        if (points.length >= 2) {
          automatedEntries.push({
            name: varName,
            curve: mapAutomationCurve(param.getCurve()),
            enabled: true,
            resolutionDecimal: getAutomationResolutionText(param),
            points,
          });
        } else {
          try {
            fixedChannels.push({
              name: varName,
              value: getRuntimeFixedChannelValue(param, automationTiming),
            });
          } catch (err) {
            console.warn(
              `[EngineBridge] createChannel(${varName}) error: ${err instanceof Error ? err.message : String(err)}`,
            );
          }
        }
      }

      for (let i = 0; i < fixedChannels.length; i += MAX_BATCH_CHANNELS) {
        await this.flushFixedChannelsChunk(client, fixedChannels.slice(i, i + MAX_BATCH_CHANNELS));
      }
      for (let i = 0; i < automatedEntries.length; i += MAX_BATCH_AUTOMATIONS) {
        await this.flushAutomationEntriesChunk(
          client,
          automatedEntries.slice(i, i + MAX_BATCH_AUTOMATIONS),
        );
      }
      console.log(`[EngineBridge] Sent ${parameters.length} parameter definitions`);
      return;
    }

    let fixedChannels: { name: string; value: number }[] = [];
    const flushFixedChannels = async () => {
      if (fixedChannels.length === 0) return;
      const entries = fixedChannels;
      fixedChannels = [];
      await this.flushFixedChannelsChunk(client, entries);
    };
    for (const [varName, param] of deduplicatedByVarName) {
      const points =
        param.isAutomationEnabled() && param.getPointCount() >= 2
          ? getEngineAutomationPoints(
              param,
              automationTiming?.renderStartTime ?? 0,
              automationTiming?.tempoMap,
            )
          : [];
      if (points.length >= 2) {
        await flushFixedChannels();
        await this.sendAutomationEntry(client, {
          name: varName,
          curve: mapAutomationCurve(param.getCurve()),
          enabled: true,
          resolutionDecimal: getAutomationResolutionText(param),
          points,
        });
      } else {
        try {
          fixedChannels.push({
            name: varName,
            value: getRuntimeFixedChannelValue(param, automationTiming),
          });
          if (fixedChannels.length === MAX_BATCH_CHANNELS) await flushFixedChannels();
        } catch (err) {
          console.warn(
            `[EngineBridge] createChannel(${varName}) error: ${err instanceof Error ? err.message : String(err)}`,
          );
        }
      }
    }
    await flushFixedChannels();

    console.log(`[EngineBridge] Sent ${parameters.length} parameter definitions`);
  }

  private deduplicateParametersByVarName(parameters: readonly Parameter[]): Map<string, Parameter> {
    const byVarName = new Map<string, Parameter>();
    for (const parameter of parameters) {
      const varName = parameter.getCompilationVarName();
      if (!varName) continue;
      // Preserve latest-occurrence order without emitting duplicate channel names in a batch.
      byVarName.delete(varName);
      byVarName.set(varName, parameter);
    }
    return byVarName;
  }

  private clearPendingAutomationSync(varName: string): void {
    const existing = this.pendingAutomationSyncs.get(varName);
    if (existing) {
      clearTimeout(existing.timer);
      this.pendingAutomationSyncs.delete(varName);
    }
  }

  async syncAutomationParameters(
    parameters: readonly Parameter[],
    automationTiming?: AutomationTimingContext,
  ): Promise<void> {
    const client = this.activeSession?.getClient();
    if (!client) {
      return;
    }

    const deduplicatedByVarName = this.deduplicateParametersByVarName(parameters);
    if (deduplicatedByVarName.size === 0) {
      return;
    }

    const now = Date.now();
    const updateCandidates: Array<{
      parameter: Parameter;
      entry: BatchAutomationEntry;
      generation: number;
    }> = [];
    const deleteCandidates: Array<{
      parameter: Parameter;
      varName: string;
      generation: number;
    }> = [];

    for (const [varName, parameter] of deduplicatedByVarName) {
      this.clearPendingAutomationSync(varName);
      const generation = this.bumpAutomationSyncGeneration(varName);
      this.lastAutomationSyncAt.set(varName, now);

      const runtimePoints =
        parameter.isAutomationEnabled() && parameter.getPointCount() >= 2
          ? getEngineAutomationPoints(
              parameter,
              automationTiming?.renderStartTime ?? 0,
              automationTiming?.tempoMap,
            )
          : [];
      if (runtimePoints.length >= 2) {
        updateCandidates.push({
          parameter,
          entry: {
            name: varName,
            curve: mapAutomationCurve(parameter.getCurve()),
            enabled: true,
            resolutionDecimal: getAutomationResolutionText(parameter),
            points: runtimePoints,
          },
          generation,
        });
      } else {
        deleteCandidates.push({ parameter, varName, generation });
      }
    }

    const supportsBatchUpdate =
      updateCandidates.length >= 2 &&
      typeof (client as Partial<EngineClient>).updateAutomations === 'function';

    if (supportsBatchUpdate) {
      for (let i = 0; i < updateCandidates.length; i += MAX_BATCH_AUTOMATIONS) {
        const chunk = updateCandidates
          .slice(i, i + MAX_BATCH_AUTOMATIONS)
          .filter((item) => this.isAutomationSyncCurrent(client, item.entry.name, item.generation));
        if (chunk.length === 0) {
          continue;
        }
        let batchOk = false;
        try {
          batchOk = (await client.updateAutomations(chunk.map((item) => item.entry))).ok;
        } catch {
          batchOk = false;
        }
        if (!batchOk) {
          for (const item of chunk) {
            if (!this.isAutomationSyncCurrent(client, item.entry.name, item.generation)) {
              continue;
            }
            await this.updateOrCreateAutomation(
              client,
              item.parameter,
              item.entry.name,
              automationTiming,
              item.entry.points,
              item.generation,
            );
          }
        }
      }
    } else {
      for (const item of updateCandidates) {
        if (!this.isAutomationSyncCurrent(client, item.entry.name, item.generation)) {
          continue;
        }
        await this.updateOrCreateAutomation(
          client,
          item.parameter,
          item.entry.name,
          automationTiming,
          item.entry.points,
          item.generation,
        );
      }
    }

    for (const item of deleteCandidates) {
      if (!this.isAutomationSyncCurrent(client, item.varName, item.generation)) {
        continue;
      }
      await this.deleteAutomationAndRestoreChannel(
        client,
        item.parameter,
        item.varName,
        automationTiming,
        item.generation,
      );
    }
  }

  async syncAutomationParameter(
    parameter: Parameter,
    automationTiming?: AutomationTimingContext,
    options: AutomationSyncOptions = {},
  ): Promise<void> {
    const client = this.activeSession?.getClient();
    const varName = parameter.getCompilationVarName();
    if (!client || !varName) {
      return;
    }

    if (options.coalesce === false) {
      this.clearPendingAutomationSync(varName);
      const generation = this.bumpAutomationSyncGeneration(varName);
      this.lastAutomationSyncAt.set(varName, Date.now());
      await this.sendAutomationParameterSync(client, parameter, automationTiming, generation);
      return;
    }

    this.queueAutomationParameterSync(varName, parameter, automationTiming);
  }

  private queueAutomationParameterSync(
    varName: string,
    parameter: Parameter,
    automationTiming?: AutomationTimingContext,
  ): void {
    const now = Date.now();
    const lastSentAt = this.lastAutomationSyncAt.get(varName) ?? 0;
    const elapsed = now - lastSentAt;

    this.clearPendingAutomationSync(varName);
    const generation = this.bumpAutomationSyncGeneration(varName);

    if (elapsed >= this.automationSyncIntervalMs) {
      const client = this.activeSession?.getClient();
      if (!client) {
        return;
      }

      this.lastAutomationSyncAt.set(varName, now);
      void this.sendAutomationParameterSync(client, parameter, automationTiming, generation);
      return;
    }

    const delayMs = this.automationSyncIntervalMs - elapsed;
    const timer = setTimeout(() => {
      const pending = this.pendingAutomationSyncs.get(varName);
      this.pendingAutomationSyncs.delete(varName);
      const client = this.activeSession?.getClient();
      if (
        !pending ||
        !client ||
        !this.isAutomationSyncCurrent(client, varName, pending.generation)
      ) {
        return;
      }

      this.lastAutomationSyncAt.set(varName, Date.now());
      void this.sendAutomationParameterSync(
        client,
        pending.parameter,
        pending.automationTiming,
        pending.generation,
      );
    }, delayMs);

    this.pendingAutomationSyncs.set(varName, {
      parameter,
      automationTiming,
      timer,
      generation,
    });
  }

  private async sendAutomationParameterSync(
    client: EngineClient,
    parameter: Parameter,
    automationTiming?: AutomationTimingContext,
    generation?: number,
  ): Promise<void> {
    const varName = parameter.getCompilationVarName();
    if (!varName) {
      return;
    }
    if (generation !== undefined && !this.isAutomationSyncCurrent(client, varName, generation)) {
      return;
    }

    const runtimePoints =
      parameter.isAutomationEnabled() && parameter.getPointCount() >= 2
        ? getEngineAutomationPoints(
            parameter,
            automationTiming?.renderStartTime ?? 0,
            automationTiming?.tempoMap,
          )
        : [];
    if (runtimePoints.length >= 2) {
      await this.updateOrCreateAutomation(
        client,
        parameter,
        varName,
        automationTiming,
        runtimePoints,
        generation,
      );
      return;
    }

    await this.deleteAutomationAndRestoreChannel(
      client,
      parameter,
      varName,
      automationTiming,
      generation,
    );
  }

  private async updateOrCreateAutomation(
    client: EngineClient,
    parameter: Parameter,
    varName: string,
    automationTiming?: AutomationTimingContext,
    precomputedPoints?: AutomationPoint[],
    generation?: number,
  ): Promise<void> {
    if (generation !== undefined && !this.isAutomationSyncCurrent(client, varName, generation)) {
      return;
    }
    const curveCode = mapAutomationCurve(parameter.getCurve());
    const points =
      precomputedPoints ??
      getEngineAutomationPoints(
        parameter,
        automationTiming?.renderStartTime ?? 0,
        automationTiming?.tempoMap,
      );

    try {
      const updateResp = await client.updateAutomation(
        varName,
        curveCode,
        true,
        getAutomationResolutionText(parameter),
        points,
      );
      if (updateResp.ok) {
        return;
      }

      if (!isAutomationNotFoundMessage(updateResp.message)) {
        console.warn(`[EngineBridge] updateAutomation(${varName}) failed: ${updateResp.message}`);
        return;
      }

      if (generation !== undefined && !this.isAutomationSyncCurrent(client, varName, generation)) {
        return;
      }

      const createResp = await client.createAutomation(
        varName,
        curveCode,
        true,
        getAutomationResolutionText(parameter),
        points,
      );
      if (!createResp.ok) {
        console.warn(
          `[EngineBridge] createAutomation(${varName}) failed after update miss: ${createResp.message}`,
        );
      }
    } catch (err) {
      console.warn(
        `[EngineBridge] updateAutomation(${varName}) error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  private async deleteAutomationAndRestoreChannel(
    client: EngineClient,
    parameter: Parameter,
    varName: string,
    automationTiming?: AutomationTimingContext,
    generation?: number,
  ): Promise<void> {
    if (generation !== undefined && !this.isAutomationSyncCurrent(client, varName, generation)) {
      return;
    }
    try {
      const deleteResp = await client.deleteAutomation(varName);
      if (!deleteResp.ok && !isAutomationNotFoundMessage(deleteResp.message)) {
        console.warn(`[EngineBridge] deleteAutomation(${varName}) failed: ${deleteResp.message}`);
      }
    } catch (err) {
      console.warn(
        `[EngineBridge] deleteAutomation(${varName}) error: ${err instanceof Error ? err.message : String(err)}`,
      );
    }

    if (generation !== undefined && !this.isAutomationSyncCurrent(client, varName, generation)) {
      return;
    }

    const value = getRuntimeFixedChannelValue(parameter, automationTiming);
    try {
      const setResp = await client.setChannel(varName, value);
      if (!setResp.ok) {
        if (
          generation !== undefined &&
          !this.isAutomationSyncCurrent(client, varName, generation)
        ) {
          return;
        }
        const createResp = await client.createChannel(varName, value);
        if (!createResp.ok) {
          console.warn(
            `[EngineBridge] setChannel(${varName}) failed after automation delete: ${setResp.message}`,
          );
        }
      }
    } catch (err) {
      console.warn(
        `[EngineBridge] setChannel(${varName}) error after automation delete: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }

  /**
   * Stop playback. Kills the engine and resets state.
   */
  async stopPlayback(): Promise<void> {
    this.playbackLock = null;
    if (!this.isPlaying && !this.activeSession) {
      this.sendPlaybackStatus('stopped');
      return;
    }

    await this.stopEngine();
  }

  async setChannel(name: string, value: number): Promise<{ ok: boolean; message: string }> {
    const client = this.activeSession?.getClient();
    if (!client) {
      return { ok: false, message: 'no-active-engine-session' };
    }
    this.controlTraffic.writeCommands += 1;
    this.controlTraffic.writeEntries += 1;
    const resp = await client.setChannel(name, value);
    if (!resp.ok) {
      console.warn(`[EngineBridge] setChannel(${name}) failed: ${resp.message}`);
    }
    return resp;
  }

  async getChannel(name: string): Promise<number> {
    const client = this.activeSession?.getClient();
    if (client) {
      this.controlTraffic.readCommands += 1;
      this.controlTraffic.readEntries += 1;
      const resp = await client.getChannel(name);
      if (resp.ok) return resp.value;
    }
    return 0;
  }

  supportsBatchChannels(): boolean {
    const client = this.activeSession?.getClient();
    if (!client) {
      return true;
    }
    if (typeof client.hasVerifiedCapabilities === 'function' && !client.hasVerifiedCapabilities()) {
      return true;
    }
    return typeof client.supportsBatchChannels === 'function'
      ? client.supportsBatchChannels()
      : true;
  }

  /**
   * Session-aware batch channel set: all-or-error on the current engine
   * session only. An unsupported runtime (older engine without the
   * batch-channels capability) surfaces as a failed result, never a silent
   * fallback to unbounded per-channel writes.
   */
  async setChannels(
    entries: readonly { name: string; value: number }[],
    options?: { orderedGateWrite?: boolean },
  ): Promise<BatchChannelWriteResult> {
    const client = this.activeSession?.getClient();
    if (!client) {
      return { ok: false, message: 'no-active-engine-session' };
    }
    this.controlTraffic.writeCommands += 1;
    this.controlTraffic.writeEntries += entries.length;
    return client.setChannels(entries, options);
  }

  /**
   * Session-aware batch channel get: values in request order, no partial
   * results. Fails closed when no session is active.
   */
  async getChannels(
    names: readonly string[],
  ): Promise<{ ok: true; values: number[] } | { ok: false; message: string }> {
    const client = this.activeSession?.getClient();
    if (!client) {
      return { ok: false, message: 'no-active-engine-session' };
    }
    this.controlTraffic.readCommands += 1;
    this.controlTraffic.readEntries += names.length;
    return client.getChannels(names);
  }

  getControlTrafficSnapshot(): EngineControlTrafficObservation {
    return { ...this.controlTraffic };
  }

  getClient(): EngineClient | null {
    return this.activeSession?.getClient() ?? null;
  }

  getActiveSession(): EngineSession | null {
    return this.activeSession;
  }

  isCurrentlyPlaying(): boolean {
    return this.isPlaying;
  }

  async dispose(): Promise<void> {
    this.playbackLock = null;
    const session = this.activeSession;
    const client = session?.getClient();
    if (session && client && session.isCommandAccepting()) {
      await stopClientWithTimeout(client);
    }
    await this.killEngine(undefined, session);
  }

  async killAndWait(): Promise<void> {
    this.playbackLock = null;
    const session = this.activeSession;
    const client = session?.getClient();
    if (session && client && session.isCommandAccepting()) {
      await stopClientWithTimeout(client);
    }
    await this.killEngine(undefined, session);
  }
}

export function parseCSD(csd: string): { orchestra: string; score: string; options: string[] } {
  const options: string[] = [];
  let orchestra = '';
  let score = '';
  // Factory projects can include literal CSD tags in preamble comments.
  const root = /^[ \t]*<CsoundSynthesizer>/m.exec(csd);
  const content = root ? csd.slice(root.index) : csd;

  const optsMatch = content.match(/<CsOptions>([\s\S]*?)<\/CsOptions>/);
  if (optsMatch) {
    const optsText = optsMatch[1].trim();
    for (const line of optsText.split('\n')) {
      const trimmed = line.trim();
      if (trimmed && !trimmed.startsWith(';')) {
        options.push(trimmed);
      }
    }
  }

  const orcMatch = content.match(/<CsInstruments>([\s\S]*?)<\/CsInstruments>/);
  if (orcMatch) {
    orchestra = orcMatch[1].trim();
  }

  const scoMatch = content.match(/<CsScore>([\s\S]*?)<\/CsScore>/);
  if (scoMatch) {
    score = scoMatch[1].trim();
  }

  return { orchestra, score, options };
}

export function mapAutomationCurve(curve: AutomationCurve): AutomationCurveCode {
  switch (curve) {
    case AutomationCurve.STEP:
      return AutomationCurveCode.STEP;
    case AutomationCurve.LINEAR:
      return AutomationCurveCode.LINEAR;
    case AutomationCurve.EXPONENTIAL:
      return AutomationCurveCode.EXPONENTIAL;
    default:
      return AutomationCurveCode.LINEAR;
  }
}

export function getAutomationResolutionText(parameter: Parameter): string {
  const exactParameter = parameter as Parameter & {
    getResolutionText?: () => string;
  };
  if (typeof exactParameter.getResolutionText === 'function') {
    return exactParameter.getResolutionText();
  }
  return String(parameter.getResolution());
}

function isAutomationNotFoundMessage(message: string): boolean {
  return (
    /automation[\s_]+not[\s_]+found/i.test(message) ||
    /not[\s_]+found.*automation/i.test(message) ||
    /no\s+automation\s+for\s+channel/i.test(message)
  );
}

function getRuntimeFixedChannelValue(
  parameter: Parameter,
  automationTiming?: AutomationTimingContext,
): number {
  return parameter.getValue(automationTiming?.renderStartTime ?? 0);
}
