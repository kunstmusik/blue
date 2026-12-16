import type { SharedPlaybackStatus } from './clip-playback';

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
