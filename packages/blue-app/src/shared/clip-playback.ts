import type {
  ProjectAudioAuditionStatus,
  ProjectAudioMachineApplication,
} from './project-performance';
import type { ProjectPerformanceStatus } from './runtime-score-playback';
import { isProjectAudioLifetime, type ProjectAudioLifetime } from './program-settings';

export const CLIP_PLAYBACK_REQUEST = 'clips:playback';
export const CLIP_PLAYBACK_READ = 'clips:read-playback';
export const CLIP_PLAYBACK_STATUS = 'clips:playback-status';
export const CLIP_ELIGIBILITY_READ = 'clips:read-eligibility';
export const CLIP_ELIGIBILITY_CANCEL = 'clips:cancel-eligibility';
export const SHARED_PLAYBACK_READ = 'project-audio:read';
export const SHARED_PLAYBACK_INTENT = 'project-audio:intent';
export const SHARED_PLAYBACK_STATUS = 'project-audio:status';

export interface SharedPlaybackFence {
  readonly documentId: string;
  readonly sessionId: number;
  readonly documentRevision: number;
  readonly generation: string;
  readonly runToken: string;
  readonly appliedRevision: string;
  readonly trackIntents?: Readonly<Record<string, string>>;
}

export type SharedPlaybackIntent = SharedPlaybackFence &
  (
    | {
        type:
          | 'audio-on'
          | 'audio-off'
          | 'join-score'
          | 'return-all'
          | 'stop-all-clips'
          | 'pause'
          | 'resume';
      }
    | { type: 'return-track' | 'return-now'; trackId: string }
    | { type: 'cancel-track'; trackId: string; commandId: string }
    | { type: 'set-lifetime'; lifetime: ProjectAudioLifetime }
    | { type: 'launch'; sceneId: string; clipId?: string }
    | { type: 'stop-track'; trackId: string }
    | { type: 'stop-clip'; trackId: string; clipId: string; instanceId: string }
    | { type: 'seek'; positionBeat: number; fromRenderStart?: true }
  );

export interface SharedPlaybackTrackStatus {
  readonly trackId: string;
  readonly source: 'score' | 'clip' | 'stopped';
  readonly clipId?: string;
  readonly sceneId?: string;
  readonly instanceId?: string;
  readonly clipPhase?: {
    readonly phaseFrames: number;
    readonly cycleFrames: number;
  };
  readonly pending?: {
    readonly commandId: string;
    readonly source: 'score' | 'clip' | 'stopped';
    readonly clipId?: string;
    readonly sceneId?: string;
    readonly beat?: number;
    readonly pass?: string;
    readonly frame?: string;
  };
  readonly issue?: {
    readonly commandId: string;
    readonly reason: string;
    readonly clipId?: string;
  };
}

export interface SharedPlaybackStatus extends Partial<ProjectPerformanceStatus> {
  readonly sequence: string;
  readonly available: boolean;
  readonly fence: SharedPlaybackFence | null;
  readonly desired: ProjectAudioLifetime;
  readonly effective: ProjectAudioLifetime;
  readonly readiness: 'off' | 'preparing' | 'ready' | 'failed';
  readonly transport: 'stopped' | 'playing' | 'paused' | 'draining' | 'completed';
  readonly scoreParticipating: boolean;
  readonly positionBeat?: number;
  readonly bpm?: number;
  readonly sampleRate?: number;
  readonly tracks: readonly SharedPlaybackTrackStatus[];
  readonly audition?: ProjectAudioAuditionStatus;
  readonly machineApplications?: Readonly<Record<string, ProjectAudioMachineApplication>>;
  readonly reason?: string;
}

/** A parked host has no musical playback owner. */
export function isSharedPlaybackActive(status: SharedPlaybackStatus | null): boolean {
  return (
    !!status?.audition?.sounding ||
    (status?.available === true &&
      status.readiness === 'ready' &&
      status.transport !== 'stopped' &&
      status.transport !== 'completed')
  );
}

export const SHARED_EVALUATION_GUIDANCE = 'Turn Project Audio on to evaluate code.';

export function codeEvaluationTarget(realtime: boolean, shared: SharedPlaybackStatus | null) {
  if (shared?.readiness === 'ready') return 'shared';
  return realtime ? 'realtime' : 'none';
}

function isWireCounter(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    /^(?:0|[1-9]\d{0,19})$/.test(value) &&
    (value.length < 20 || value <= '18446744073709551615')
  );
}

export function isSharedPlaybackIntent(value: unknown): value is SharedPlaybackIntent {
  if (!value || typeof value !== 'object') return false;
  const request = value as Partial<SharedPlaybackFence> & Record<string, unknown>;
  const nonempty = (id: unknown): id is string =>
    typeof id === 'string' && id.length > 0 && id.length <= 1024;
  const trackIntents = request.trackIntents;
  if (
    !nonempty(request.documentId) ||
    !Number.isSafeInteger(request.sessionId) ||
    request.sessionId! <= 0 ||
    !Number.isSafeInteger(request.documentRevision) ||
    request.documentRevision! < 0 ||
    !isWireCounter(request.generation) ||
    !isWireCounter(request.runToken) ||
    !isWireCounter(request.appliedRevision) ||
    (trackIntents !== undefined &&
      (!trackIntents ||
        typeof trackIntents !== 'object' ||
        Array.isArray(trackIntents) ||
        Object.entries(trackIntents).length > 4096 ||
        Object.entries(trackIntents).some(
          ([trackId, identity]) => !nonempty(trackId) || !isWireCounter(identity),
        )))
  )
    return false;
  const keys = (...payload: string[]) =>
    Object.keys(request).every((key) =>
      [
        'type',
        'documentId',
        'sessionId',
        'documentRevision',
        'generation',
        'runToken',
        'appliedRevision',
        'trackIntents',
        ...payload,
      ].includes(key),
    );
  switch (request.type) {
    case 'audio-on':
    case 'audio-off':
    case 'join-score':
    case 'return-all':
    case 'stop-all-clips':
    case 'pause':
    case 'resume':
      return keys();
    case 'seek':
      return (
        keys('positionBeat', 'fromRenderStart') &&
        (request.fromRenderStart === undefined || request.fromRenderStart === true) &&
        typeof request.positionBeat === 'number' &&
        Number.isFinite(request.positionBeat) &&
        request.positionBeat >= 0
      );
    case 'return-track':
    case 'return-now':
    case 'stop-track':
      return keys('trackId') && nonempty(request.trackId);
    case 'cancel-track':
      return (
        keys('trackId', 'commandId') &&
        nonempty(request.trackId) &&
        isWireCounter(request.commandId) &&
        request.commandId !== '0'
      );
    case 'stop-clip':
      return (
        keys('trackId', 'clipId', 'instanceId') &&
        nonempty(request.trackId) &&
        nonempty(request.clipId) &&
        isWireCounter(request.instanceId) &&
        request.instanceId !== '0'
      );
    case 'set-lifetime':
      return keys('lifetime') && isProjectAudioLifetime(request.lifetime);
    case 'launch':
      return (
        keys('sceneId', 'clipId') &&
        nonempty(request.sceneId) &&
        (request.clipId === undefined || nonempty(request.clipId))
      );
    default:
      return false;
  }
}

export type ClipPlaybackRequest = {
  documentId: string;
  sessionId: number;
  revision: number;
} & (
  | { type: 'launch-scene'; sceneId: string; performanceId?: string | null }
  | {
      type: 'launch-clip' | 'stop-clip' | 'cancel-launch';
      sceneId: string;
      clipId: string;
      performanceId?: string | null;
    }
  | {
      type: 'stop-track';
      performanceId: string | null;
      groupId: string;
      trackId: string;
    }
  | {
      type: 'stop-all';
      performanceId: string | null;
    }
  | {
      type: 'cancel-track-stop';
      performanceId: string;
      groupId: string;
      trackId: string;
      instanceId: string;
      stopRevision: string;
    }
);

export interface StandaloneClipLaunchRetry {
  readonly status: SharedPlaybackStatus;
  readonly trackIds: readonly string[];
}

export type ClipPlaybackResult =
  | { ok: true }
  | {
      ok: false;
      reason: string;
      /** Track intent assigned by main to this launch, also published in the shared fence. */
      launchIntentId?: string;
      missingInstrument?: number;
      standaloneRetry?: StandaloneClipLaunchRetry;
    };

export interface ClipPendingStopStatus {
  groupId: string;
  trackId: string;
  clipId: string;
  instanceId: string;
  stopRevision: string;
  stopFrame?: number;
  quantizationLabel: string;
}

export type ClipPlaybackTimingMode = 'precise' | 'v5-fallback' | 'stale' | 'unavailable';

export interface ClipPlaybackTimingStatus {
  readonly mode: ClipPlaybackTimingMode;
  readonly sampleRate: number;
  readonly observationFrame: number;
  /** The original native-read timestamp as performance.timeOrigin + performance.now(). */
  readonly observedAtMonotonicMs: number;
  readonly reason?: string;
}

export type ClipPlaybackReaderMode =
  | 'direct-excerpt'
  | 'direct-legacy'
  | 'prepared-excerpt'
  | 'prepared-legacy';

export interface ClipAudioSourceFeedback {
  readonly mediaIdentity: string;
  readonly sourceSampleRate: number;
  readonly sourceFrames: number;
  readonly readerMode: ClipPlaybackReaderMode;
  readonly excerptStartSeconds?: number;
  readonly excerptEndSeconds?: number;
  readonly fileStartTime: number;
  readonly looping: boolean;
  readonly reverse: boolean;
  readonly preparedOutputFrames?: number;
}

export interface ClipInstanceFeedbackStatus {
  readonly instanceId: string;
  readonly sceneId: string;
  readonly groupId: string;
  readonly trackId: string;
  readonly clipId: string;
  readonly state: 'queued' | 'active';
  readonly audibleRevision?: string;
  readonly phaseFrames?: number;
  readonly cycleFrames?: number;
  readonly stopRevision?: string;
  readonly stopFrame?: number;
  readonly audioSource?: ClipAudioSourceFeedback;
}

export type ClipSceneFeedbackMode = 'silent' | 'single' | 'mixed';

export interface ClipSceneFeedbackStatus {
  readonly mode: ClipSceneFeedbackMode;
  readonly contributingSceneIds: readonly string[];
}

export interface ClipPlaybackStatus {
  documentId: string | null;
  sessionId: number;
  performanceId: string | null;
  sequence: number;
  playingClipIds: readonly string[];
  queuedClipIds?: readonly string[];
  pendingStops?: readonly ClipPendingStopStatus[];
  timing?: ClipPlaybackTimingStatus;
  instances?: readonly ClipInstanceFeedbackStatus[];
  sceneFeedback?: ClipSceneFeedbackStatus;
  clockRunning?: boolean;
  preparing?: boolean;
  error?: string;
}

export type ClipEligibilityStatus = 'passed' | 'blocked' | 'outstanding';
export type ClipEligibilityReasonKind = 'project' | 'track' | 'bin';

export interface ClipEligibilityReason {
  readonly kind: ClipEligibilityReasonKind;
  readonly status: 'blocked' | 'outstanding';
  readonly code: string;
  readonly message: string;
  readonly remedy?: string;
  readonly sceneId?: string;
  readonly groupId?: string;
  readonly trackId?: string;
  readonly clipId?: string;
}

export interface ClipEligibilityRequest {
  documentId: string;
  sessionId: number;
  revision: number;
  sceneId: string;
  clipId?: string;
}

export interface ClipEligibilityResult {
  documentId: string;
  sessionId: number;
  revision: number;
  mediaAnchor: string | null;
  sceneId: string;
  clipId?: string;
  status: ClipEligibilityStatus;
  reasons: readonly ClipEligibilityReason[];
  deferredChecks: readonly string[];
}

const MAX_U64 = 18446744073709551615n;
const POSITIVE_DECIMAL_RE = /^[1-9]\d*$/;

function isRecord(input: unknown): input is Record<string, unknown> {
  return Boolean(input) && typeof input === 'object' && !Array.isArray(input);
}

function isNonEmptyId(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0;
}

function isNonNegativeSafeInteger(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

function isPositiveU64Decimal(value: unknown): value is string {
  return typeof value === 'string' && POSITIVE_DECIMAL_RE.test(value) && BigInt(value) <= MAX_U64;
}

function isNonNegativeFinite(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

function isPositiveFinite(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0;
}

function isIdList(value: unknown): value is readonly string[] {
  return Array.isArray(value) && value.every(isNonEmptyId);
}

const TIMING_MODES = new Set<ClipPlaybackTimingMode>([
  'precise',
  'v5-fallback',
  'stale',
  'unavailable',
]);
const READER_MODES = new Set<ClipPlaybackReaderMode>([
  'direct-excerpt',
  'direct-legacy',
  'prepared-excerpt',
  'prepared-legacy',
]);
const SCENE_FEEDBACK_MODES = new Set<ClipSceneFeedbackMode>(['silent', 'single', 'mixed']);

export function isClipPlaybackTimingStatus(input: unknown): input is ClipPlaybackTimingStatus {
  if (!isRecord(input)) return false;
  const { mode, sampleRate, observationFrame, observedAtMonotonicMs, reason } = input;
  if (
    typeof mode !== 'string' ||
    !TIMING_MODES.has(mode as ClipPlaybackTimingMode) ||
    !isNonNegativeFinite(sampleRate) ||
    !isNonNegativeSafeInteger(observationFrame) ||
    !isNonNegativeFinite(observedAtMonotonicMs)
  )
    return false;
  if (mode === 'precise' && sampleRate <= 0) return false;
  const hasReason = Object.hasOwn(input, 'reason');
  if (
    hasReason &&
    reason !== undefined &&
    (typeof reason !== 'string' || reason.trim().length === 0)
  )
    return false;
  return Object.keys(input).length === 4 + (hasReason ? 1 : 0);
}

export function isClipAudioSourceFeedback(input: unknown): input is ClipAudioSourceFeedback {
  if (!isRecord(input)) return false;
  const {
    mediaIdentity,
    sourceSampleRate,
    sourceFrames,
    readerMode,
    excerptStartSeconds,
    excerptEndSeconds,
    fileStartTime,
    looping,
    reverse,
    preparedOutputFrames,
  } = input;
  if (
    !isNonEmptyId(mediaIdentity) ||
    !isPositiveFinite(sourceSampleRate) ||
    !isNonNegativeSafeInteger(sourceFrames) ||
    sourceFrames <= 0 ||
    typeof readerMode !== 'string' ||
    !READER_MODES.has(readerMode as ClipPlaybackReaderMode) ||
    !isNonNegativeFinite(fileStartTime) ||
    typeof looping !== 'boolean' ||
    typeof reverse !== 'boolean'
  )
    return false;

  const optionalKeys = [
    'excerptStartSeconds',
    'excerptEndSeconds',
    'preparedOutputFrames',
  ] as const;
  let optionalCount = 0;
  for (const key of optionalKeys) {
    if (Object.hasOwn(input, key)) optionalCount++;
  }
  if (Object.keys(input).length !== 7 + optionalCount) return false;

  if (excerptStartSeconds !== undefined && !isNonNegativeFinite(excerptStartSeconds)) return false;
  if (excerptEndSeconds !== undefined && !isNonNegativeFinite(excerptEndSeconds)) return false;
  if (
    (excerptStartSeconds === undefined) !== (excerptEndSeconds === undefined) ||
    (excerptStartSeconds !== undefined &&
      excerptEndSeconds !== undefined &&
      excerptEndSeconds <= excerptStartSeconds)
  )
    return false;
  if (
    preparedOutputFrames !== undefined &&
    (!isNonNegativeSafeInteger(preparedOutputFrames) || preparedOutputFrames <= 0)
  )
    return false;
  return true;
}

export function isClipInstanceFeedbackStatus(input: unknown): input is ClipInstanceFeedbackStatus {
  if (!isRecord(input)) return false;
  const {
    instanceId,
    sceneId,
    groupId,
    trackId,
    clipId,
    state,
    audibleRevision,
    phaseFrames,
    cycleFrames,
    stopRevision,
    stopFrame,
    audioSource,
  } = input;
  if (
    !isPositiveU64Decimal(instanceId) ||
    !isNonEmptyId(sceneId) ||
    !isNonEmptyId(groupId) ||
    !isNonEmptyId(trackId) ||
    !isNonEmptyId(clipId) ||
    (state !== 'queued' && state !== 'active')
  )
    return false;

  const optionalKeys = [
    'audibleRevision',
    'phaseFrames',
    'cycleFrames',
    'stopRevision',
    'stopFrame',
    'audioSource',
  ] as const;
  let optionalCount = 0;
  for (const key of optionalKeys) {
    if (Object.hasOwn(input, key)) optionalCount++;
  }
  if (Object.keys(input).length !== 6 + optionalCount) return false;

  if (audibleRevision !== undefined && !isPositiveU64Decimal(audibleRevision)) return false;
  if (phaseFrames !== undefined && !isNonNegativeSafeInteger(phaseFrames)) return false;
  if (cycleFrames !== undefined && (!isNonNegativeSafeInteger(cycleFrames) || cycleFrames <= 0))
    return false;
  if (stopRevision !== undefined && !isPositiveU64Decimal(stopRevision)) return false;
  if (stopFrame !== undefined && (!isNonNegativeSafeInteger(stopFrame) || stopFrame <= 0))
    return false;
  if (audioSource !== undefined && !isClipAudioSourceFeedback(audioSource)) return false;

  if (state === 'queued') {
    if (
      audibleRevision !== undefined ||
      phaseFrames !== undefined ||
      cycleFrames !== undefined ||
      stopRevision !== undefined ||
      stopFrame !== undefined
    )
      return false;
  } else {
    if (cycleFrames !== undefined && phaseFrames !== undefined && phaseFrames >= cycleFrames)
      return false;
    if (stopFrame !== undefined && stopRevision === undefined) return false;
  }
  return true;
}

export function isClipSceneFeedbackStatus(input: unknown): input is ClipSceneFeedbackStatus {
  if (!isRecord(input)) return false;
  const { mode, contributingSceneIds } = input;
  if (
    typeof mode !== 'string' ||
    !SCENE_FEEDBACK_MODES.has(mode as ClipSceneFeedbackMode) ||
    !isIdList(contributingSceneIds) ||
    new Set(contributingSceneIds).size !== contributingSceneIds.length ||
    Object.keys(input).length !== 2
  )
    return false;
  if (mode === 'silent') return contributingSceneIds.length === 0;
  if (mode === 'single') return contributingSceneIds.length === 1;
  return contributingSceneIds.length >= 2;
}

export function isClipPendingStopStatus(input: unknown): input is ClipPendingStopStatus {
  if (!isRecord(input)) return false;
  const { groupId, trackId, clipId, instanceId, stopRevision, quantizationLabel, stopFrame } =
    input;
  if (
    !isNonEmptyId(groupId) ||
    !isNonEmptyId(trackId) ||
    !isNonEmptyId(clipId) ||
    !isPositiveU64Decimal(instanceId) ||
    !isPositiveU64Decimal(stopRevision) ||
    !isNonEmptyId(quantizationLabel)
  )
    return false;
  const hasStopFrame = Object.hasOwn(input, 'stopFrame');
  if (hasStopFrame && stopFrame !== undefined && !isNonNegativeSafeInteger(stopFrame)) return false;
  return Object.keys(input).length === 6 + (hasStopFrame ? 1 : 0);
}

export function isClipPlaybackRequest(input: unknown): input is ClipPlaybackRequest {
  if (!isRecord(input)) return false;
  if (
    !isNonEmptyId(input.documentId) ||
    !isNonNegativeSafeInteger(input.sessionId) ||
    !isNonNegativeSafeInteger(input.revision)
  )
    return false;

  const hasPerformanceId = Object.hasOwn(input, 'performanceId');
  const performanceId = input.performanceId;

  switch (input.type) {
    case 'launch-scene': {
      if (!isNonEmptyId(input.sceneId)) return false;
      if (
        hasPerformanceId &&
        performanceId !== undefined &&
        performanceId !== null &&
        !isNonEmptyId(performanceId)
      )
        return false;
      return Object.keys(input).length === 5 + (hasPerformanceId ? 1 : 0);
    }
    case 'launch-clip':
    case 'stop-clip':
    case 'cancel-launch': {
      if (!isNonEmptyId(input.sceneId) || !isNonEmptyId(input.clipId)) return false;
      if (
        hasPerformanceId &&
        performanceId !== undefined &&
        performanceId !== null &&
        !isNonEmptyId(performanceId)
      )
        return false;
      return Object.keys(input).length === 6 + (hasPerformanceId ? 1 : 0);
    }
    case 'stop-track': {
      return (
        hasPerformanceId &&
        (performanceId === null || isNonEmptyId(performanceId)) &&
        isNonEmptyId(input.groupId) &&
        isNonEmptyId(input.trackId) &&
        Object.keys(input).length === 7
      );
    }
    case 'stop-all': {
      return (
        hasPerformanceId &&
        (performanceId === null || isNonEmptyId(performanceId)) &&
        Object.keys(input).length === 5
      );
    }
    case 'cancel-track-stop': {
      return (
        hasPerformanceId &&
        isNonEmptyId(performanceId) &&
        isNonEmptyId(input.groupId) &&
        isNonEmptyId(input.trackId) &&
        isPositiveU64Decimal(input.instanceId) &&
        isPositiveU64Decimal(input.stopRevision) &&
        Object.keys(input).length === 9
      );
    }
    default:
      return false;
  }
}

const STATUS_OPTIONAL_KEYS = [
  'queuedClipIds',
  'pendingStops',
  'timing',
  'instances',
  'sceneFeedback',
  'clockRunning',
  'preparing',
  'error',
] as const;

export function isClipPlaybackStatus(input: unknown): input is ClipPlaybackStatus {
  if (!isRecord(input)) return false;
  const { documentId, sessionId, performanceId, sequence, playingClipIds } = input;
  if (
    (documentId !== null && !isNonEmptyId(documentId)) ||
    !isNonNegativeSafeInteger(sessionId) ||
    (performanceId !== null && !isNonEmptyId(performanceId)) ||
    !isNonNegativeSafeInteger(sequence) ||
    !isIdList(playingClipIds)
  )
    return false;

  let optionalCount = 0;
  for (const key of STATUS_OPTIONAL_KEYS) {
    if (Object.hasOwn(input, key)) optionalCount++;
  }
  if (Object.keys(input).length !== 5 + optionalCount) return false;

  const {
    queuedClipIds,
    pendingStops,
    timing,
    instances,
    sceneFeedback,
    clockRunning,
    preparing,
    error,
  } = input;
  if (queuedClipIds !== undefined && !isIdList(queuedClipIds)) return false;
  if (
    pendingStops !== undefined &&
    (!Array.isArray(pendingStops) || !pendingStops.every(isClipPendingStopStatus))
  )
    return false;
  if (timing !== undefined && !isClipPlaybackTimingStatus(timing)) return false;
  if (
    instances !== undefined &&
    (!Array.isArray(instances) || !instances.every(isClipInstanceFeedbackStatus))
  )
    return false;
  if (sceneFeedback !== undefined && !isClipSceneFeedbackStatus(sceneFeedback)) return false;
  if (clockRunning !== undefined && typeof clockRunning !== 'boolean') return false;
  if (preparing !== undefined && typeof preparing !== 'boolean') return false;
  if (error !== undefined && (typeof error !== 'string' || error.trim().length === 0)) return false;

  if (documentId === null && performanceId !== null) return false;
  if (
    performanceId === null &&
    (playingClipIds.length > 0 ||
      (queuedClipIds?.length ?? 0) > 0 ||
      (pendingStops?.length ?? 0) > 0 ||
      (instances?.length ?? 0) > 0 ||
      (sceneFeedback !== undefined && sceneFeedback.mode !== 'silent') ||
      preparing === true ||
      clockRunning === true)
  )
    return false;
  if (preparing === true && clockRunning === true) return false;

  return true;
}

export function isClipEligibilityRequest(input: unknown): input is ClipEligibilityRequest {
  if (!isRecord(input)) return false;
  if (
    !isNonEmptyId(input.documentId) ||
    !isNonNegativeSafeInteger(input.sessionId) ||
    !isNonNegativeSafeInteger(input.revision) ||
    !isNonEmptyId(input.sceneId)
  )
    return false;
  const hasClipId = Object.hasOwn(input, 'clipId');
  if (hasClipId && input.clipId !== undefined && !isNonEmptyId(input.clipId)) return false;
  return Object.keys(input).length === 4 + (hasClipId ? 1 : 0);
}

const ELIGIBILITY_REASON_KEYS = new Set([
  'kind',
  'status',
  'code',
  'message',
  'remedy',
  'sceneId',
  'groupId',
  'trackId',
  'clipId',
]);

function isClipEligibilityReason(input: unknown): input is ClipEligibilityReason {
  if (!isRecord(input) || Object.keys(input).some((key) => !ELIGIBILITY_REASON_KEYS.has(key)))
    return false;
  const { kind, status, code, message, remedy, sceneId, groupId, trackId, clipId } = input;
  return (
    (kind === 'project' || kind === 'track' || kind === 'bin') &&
    (status === 'blocked' || status === 'outstanding') &&
    isNonEmptyId(code) &&
    isNonEmptyId(message) &&
    (remedy === undefined || isNonEmptyId(remedy)) &&
    (sceneId === undefined ? kind === 'project' : isNonEmptyId(sceneId)) &&
    (groupId === undefined
      ? trackId === undefined && kind !== 'track'
      : isNonEmptyId(groupId) && isNonEmptyId(trackId)) &&
    (clipId === undefined || isNonEmptyId(clipId))
  );
}

export function isClipEligibilityResult(
  input: unknown,
  request: ClipEligibilityRequest,
): input is ClipEligibilityResult {
  if (!isRecord(input)) return false;
  const { mediaAnchor, status, reasons, deferredChecks, ...target } = input;
  if (
    !isClipEligibilityRequest(target) ||
    target.documentId !== request.documentId ||
    target.sessionId !== request.sessionId ||
    target.revision !== request.revision ||
    target.sceneId !== request.sceneId ||
    target.clipId !== request.clipId ||
    (mediaAnchor !== null && !isNonEmptyId(mediaAnchor)) ||
    !isIdList(deferredChecks) ||
    !Array.isArray(reasons) ||
    !reasons.every(
      (reason) =>
        isClipEligibilityReason(reason) &&
        (reason.sceneId === undefined || reason.sceneId === target.sceneId) &&
        (target.clipId === undefined ||
          reason.clipId === undefined ||
          reason.clipId === target.clipId),
    )
  ) {
    return false;
  }
  const expectedStatus = reasons.some((reason) => reason.status === 'blocked')
    ? 'blocked'
    : reasons.length > 0
      ? 'outstanding'
      : 'passed';
  return status === expectedStatus;
}
