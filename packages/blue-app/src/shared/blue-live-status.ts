import type { SharedPlaybackStatus } from './clip-playback';
import { isAudioLayoutDiagnostic, type AudioLayoutDiagnostic } from './audio-layout';

export type BlueLiveStatus = 'idle' | 'starting' | 'running' | 'stopping' | 'stopped' | 'error';

export interface BlueLiveStatusSnapshot {
  status: BlueLiveStatus;
  running: boolean;
  sequence?: string;
  repeatArmed?: boolean;
  inputEpoch?: string;
  message?: string;
  sessionId: number;
  projectRevision?: number | null;
  layoutDiagnostic?: AudioLayoutDiagnostic | null;
}

export function isBlueLiveStatusSnapshot(value: unknown): value is BlueLiveStatusSnapshot {
  if (typeof value !== 'object' || value === null) return false;
  const candidate = value as Record<string, unknown>;
  if (
    !['idle', 'starting', 'running', 'stopping', 'stopped', 'error'].includes(
      candidate.status as string,
    ) ||
    (candidate.sequence !== undefined &&
      (typeof candidate.sequence !== 'string' || !/^\d+$/.test(candidate.sequence))) ||
    (candidate.repeatArmed !== undefined && typeof candidate.repeatArmed !== 'boolean') ||
    (candidate.inputEpoch !== undefined &&
      (typeof candidate.inputEpoch !== 'string' || !/^\d{1,20}$/.test(candidate.inputEpoch))) ||
    typeof candidate.running !== 'boolean' ||
    typeof candidate.sessionId !== 'number' ||
    !Number.isFinite(candidate.sessionId)
  ) {
    return false;
  }
  if (candidate.message !== undefined && typeof candidate.message !== 'string') return false;
  if (
    candidate.projectRevision !== undefined &&
    candidate.projectRevision !== null &&
    (typeof candidate.projectRevision !== 'number' || !Number.isFinite(candidate.projectRevision))
  ) {
    return false;
  }
  return (
    candidate.layoutDiagnostic === undefined ||
    candidate.layoutDiagnostic === null ||
    isAudioLayoutDiagnostic(candidate.layoutDiagnostic)
  );
}

/** Compatibility projection for Live consumers. No transport or device of its own. */
export function liveStatus(status: SharedPlaybackStatus): BlueLiveStatusSnapshot {
  const running = status.inputReady === true;
  return {
    sessionId: Number(status.fence?.generation ?? 0),
    projectRevision: status.fence?.documentRevision,
    sequence: status.sequence,
    running,
    repeatArmed: status.repeatArmed,
    inputEpoch: status.inputEpoch ?? '1',
    status: running
      ? 'running'
      : status.readiness === 'preparing'
        ? 'starting'
        : status.readiness === 'failed'
          ? 'error'
          : 'stopped',
    message: status.inputReason ?? (status.readiness === 'failed' ? status.reason : undefined),
  };
}
