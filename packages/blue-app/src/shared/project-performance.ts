import type { CompiledMidiInstrumentTarget } from '@blue/data';

export interface ProjectInputFence {
  readonly sessionId: number;
  readonly documentRevision: number;
}

export interface ProjectPerformanceStatus {
  readonly inputReady: boolean;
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
