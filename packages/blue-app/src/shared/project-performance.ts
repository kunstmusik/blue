import type { CompiledMidiInstrumentTarget } from '@blue/data';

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
