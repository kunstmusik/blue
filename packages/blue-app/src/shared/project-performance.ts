import type { CompiledMidiInstrumentTarget } from '@blue/data';
import type { ScoreObjectEditorTargetSnapshot } from './project-editor';

export const PROJECT_AUDIO_AUDITION = 'project-audio:audition';
export const PROJECT_AUDIO_MACHINE_APPLY = 'project-audio:machine-apply';

export interface ProjectAudioAttempt {
  readonly documentId: string;
  readonly sessionId: number;
  readonly callerId: string;
  readonly attemptId: number;
}

export type ProjectAudioAuditionTarget =
  | { readonly timelineIds: readonly string[] }
  | { readonly librarySessionId: string };

export type ProjectAudioAuditionRequest = ProjectAudioAttempt &
  (
    | { readonly operation: 'start' | 'exclusive'; readonly target: ProjectAudioAuditionTarget }
    | ({ readonly operation: 'cancel' } & (
        | { readonly requestId: string }
        | { readonly targetAttemptId: number }
      ))
  );

export interface ProjectAudioMachineApplyRequest extends ProjectAudioAttempt {
  readonly target: ScoreObjectEditorTargetSnapshot;
  readonly expectedSourceRevision: number;
}

export interface ProjectAudioRequestResult {
  readonly attemptId: number;
  readonly requestId: string | null;
  readonly disposition: 'accepted' | 'rejected' | 'cancelled' | 'superseded' | 'unavailable';
  readonly object?: string;
  readonly dependency?: string;
  readonly reason?: string;
  readonly recovery?: string;
  readonly exclusiveAvailable?: boolean;
}

export interface ProjectAudioAuditionPending {
  readonly requestId: string;
  readonly callerId: string;
  readonly attemptId: number;
  readonly target: ProjectAudioAuditionTarget;
}

export interface ProjectAudioAuditionRun extends ProjectAudioAuditionPending {
  readonly runToken: string;
  readonly positionBeat?: number;
  readonly elapsedSeconds?: number;
}

export interface ProjectAudioAuditionStatus {
  readonly available: boolean;
  readonly reason?: string;
  readonly pending?: ProjectAudioAuditionPending;
  readonly sounding?: ProjectAudioAuditionRun;
}

export interface ProjectAudioMachineApplication {
  readonly state: 'pending' | 'preparing' | 'applied' | 'failed' | 'restart-required';
  readonly authoredRevision: number;
  readonly acceptedRevision?: number;
  readonly reason?: string;
  readonly recovery?: string;
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function nonblank(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0;
}

function counter(value: unknown, minimum = 0): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= minimum;
}

function positiveWireCounter(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    /^[1-9]\d{0,19}$/.test(value) &&
    (value.length < 20 || value <= '18446744073709551615')
  );
}

function onlyKeys(value: Record<string, unknown>, keys: readonly string[]): boolean {
  return Object.keys(value).every((key) => keys.includes(key));
}

function hasAttempt(value: Record<string, unknown>): boolean {
  return (
    nonblank(value.documentId) &&
    counter(value.sessionId, 1) &&
    nonblank(value.callerId) &&
    counter(value.attemptId, 1)
  );
}

const attemptKeys = ['documentId', 'sessionId', 'callerId', 'attemptId'];

export function isProjectAudioAuditionRequest(
  value: unknown,
): value is ProjectAudioAuditionRequest {
  if (!record(value) || !hasAttempt(value)) return false;
  if (value.operation === 'cancel') {
    return (
      (onlyKeys(value, [...attemptKeys, 'operation', 'requestId']) &&
        positiveWireCounter(value.requestId)) ||
      (onlyKeys(value, [...attemptKeys, 'operation', 'targetAttemptId']) &&
        counter(value.targetAttemptId, 1))
    );
  }
  if (
    (value.operation !== 'start' && value.operation !== 'exclusive') ||
    !onlyKeys(value, [...attemptKeys, 'operation', 'target']) ||
    !record(value.target)
  ) {
    return false;
  }
  const { target } = value;
  if (onlyKeys(target, ['librarySessionId'])) return nonblank(target.librarySessionId);
  const ids = target.timelineIds;
  return (
    onlyKeys(target, ['timelineIds']) &&
    Array.isArray(ids) &&
    ids.length > 0 &&
    Array.from(ids).every(nonblank) &&
    new Set(ids).size === ids.length
  );
}

function editorLocation(value: unknown): boolean {
  return (
    record(value) &&
    onlyKeys(value, [
      'rootGroupIndex',
      'containerPath',
      'layerIndex',
      'objectIndex',
      'rootGroupId',
      'layerId',
      'trackId',
      'layerKind',
    ]) &&
    counter(value.rootGroupIndex) &&
    counter(value.layerIndex) &&
    counter(value.objectIndex) &&
    (value.rootGroupId === undefined || nonblank(value.rootGroupId)) &&
    (value.layerId === undefined || nonblank(value.layerId)) &&
    (value.trackId === undefined || nonblank(value.trackId)) &&
    (value.layerKind === undefined ||
      value.layerKind === 'soundObject' ||
      value.layerKind === 'track') &&
    Array.isArray(value.containerPath) &&
    Array.from(value.containerPath).every(
      (step) =>
        record(step) &&
        onlyKeys(step, ['layerIndex', 'objectIndex']) &&
        counter(step.layerIndex) &&
        counter(step.objectIndex),
    )
  );
}

function editorTarget(value: unknown): boolean {
  if (
    !record(value) ||
    !onlyKeys(value, [
      'selectionId',
      'selectedObjectType',
      'editorObjectType',
      'ownerKind',
      'displayContext',
      'location',
      'sourceInstanceLocation',
      'library',
      'blueLive',
      'clips',
      'patternSource',
      'supportsTimeBehavior',
      'supportsRepeatPoint',
      'supportsNoteProcessorChain',
    ]) ||
    !nonblank(value.selectionId) ||
    !nonblank(value.selectedObjectType) ||
    !nonblank(value.editorObjectType) ||
    typeof value.displayContext !== 'string' ||
    !['timeline', 'library', 'instance', 'blueLive', 'clips'].includes(value.displayContext) ||
    typeof value.supportsTimeBehavior !== 'boolean' ||
    typeof value.supportsRepeatPoint !== 'boolean' ||
    typeof value.supportsNoteProcessorChain !== 'boolean' ||
    (value.location !== undefined && !editorLocation(value.location)) ||
    (value.sourceInstanceLocation !== undefined && !editorLocation(value.sourceInstanceLocation))
  ) {
    return false;
  }
  const { library, blueLive, clips, patternSource } = value;
  if (
    library !== undefined &&
    (!record(library) ||
      !onlyKeys(library, ['libraryId', 'libraryIndex', 'objectType']) ||
      !nonblank(library.libraryId) ||
      !counter(library.libraryIndex, -1) ||
      !nonblank(library.objectType))
  ) {
    return false;
  }
  if (
    blueLive !== undefined &&
    (!record(blueLive) ||
      !onlyKeys(blueLive, ['liveObjectId', 'column', 'row']) ||
      !nonblank(blueLive.liveObjectId) ||
      !counter(blueLive.column) ||
      !counter(blueLive.row))
  ) {
    return false;
  }
  if (
    clips !== undefined &&
    (!record(clips) ||
      !onlyKeys(clips, ['groupId', 'trackId', 'sceneId', 'clipId']) ||
      !nonblank(clips.groupId) ||
      !nonblank(clips.trackId) ||
      !nonblank(clips.sceneId) ||
      !nonblank(clips.clipId))
  ) {
    return false;
  }
  if (
    patternSource !== undefined &&
    (!record(patternSource) ||
      !onlyKeys(patternSource, ['groupId', 'layerId', 'sourceObjectId']) ||
      !nonblank(patternSource.groupId) ||
      !nonblank(patternSource.layerId) ||
      !nonblank(patternSource.sourceObjectId))
  ) {
    return false;
  }
  switch (value.ownerKind) {
    case 'timeline':
      return value.location !== undefined || patternSource !== undefined;
    case 'library':
      return (
        library !== undefined ||
        (value.displayContext === 'instance' &&
          (value.sourceInstanceLocation !== undefined || clips !== undefined))
      );
    case 'blueLive':
      return blueLive !== undefined;
    case 'clips':
      return clips !== undefined;
    default:
      return false;
  }
}

export function isProjectAudioMachineApplyRequest(
  value: unknown,
): value is ProjectAudioMachineApplyRequest {
  return (
    record(value) &&
    hasAttempt(value) &&
    onlyKeys(value, [...attemptKeys, 'expectedSourceRevision', 'target']) &&
    counter(value.expectedSourceRevision) &&
    editorTarget(value.target)
  );
}

export interface ProjectInputFence {
  readonly sessionId: number;
  readonly documentRevision: number;
  readonly inputEpoch?: string;
}

export interface ProjectPerformanceStatus {
  readonly evaluationReady?: boolean;
  readonly inputReady: boolean;
  readonly inputEpoch?: string;
  readonly inputReason?: string;
  readonly liveOnly: boolean;
  readonly powerHeld: boolean;
  readonly repeatArmed: boolean;
  readonly appliedTargets: readonly CompiledMidiInstrumentTarget[];
}

export interface ProjectInputOutcome {
  readonly ok: boolean;
  readonly message?: string;
}

export interface PianoRollAuditionRequest extends ProjectInputFence {
  readonly inputEpoch: string;
  readonly type: 'begin' | 'replace' | 'end';
  readonly gestureId: string;
  readonly sequence: number;
  readonly target: import('./project-editor').ScoreObjectEditorTargetSnapshot;
  readonly libraryEditorSessionId?: string;
  readonly octave: number;
  readonly scaleDegree: number;
  readonly noteIndex?: number;
  /** Other selected notes that overlap the grabbed note at pointer down. */
  readonly companionIndices?: readonly number[];
}

type RollSpan = { readonly start: number; readonly duration: number };

export function overlapsRollNote(a: RollSpan, b: RollSpan): boolean {
  const start = Math.max(a.start, b.start);
  const end = Math.min(a.start + a.duration, b.start + b.duration);
  // An end computed as 0.1 + 0.2 and a start at 0.3 share the same beat.
  return end - start > Number.EPSILON * Math.max(Math.abs(start), Math.abs(end));
}

export interface EvaluateCodeRequest {
  editorKind: 'orc' | 'sco';
  sourcePanelId: string;
  requestId: number;
  text: string;
  fence: import('./clip-playback').SharedPlaybackFence | null;
  ordinary?: boolean;
}
export interface EvaluateCodeResult extends ProjectInputOutcome {
  routedTo: 'shared' | 'realtime' | 'none';
  disposition?: 'evaluated' | 'submitted' | 'runtime-failure' | 'unknown' | 'rejected';
}
