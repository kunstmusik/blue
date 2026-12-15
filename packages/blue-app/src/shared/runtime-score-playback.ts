export type {
  ProjectPerformanceStatus,
  ProjectInputFence,
  ProjectInputOutcome,
} from './project-performance';
export const RUNTIME_SCORE_CONTROL_CHANNEL = 'runtime-score:control';
export const RUNTIME_SCORE_STATUS_CHANNEL = 'runtime-score:status';

export type RuntimeScoreControlRequest = { readonly sessionId: number } & (
  | { readonly type: 'pause' | 'resume' | 'stop' }
  | { readonly type: 'seek'; readonly positionBeat: number }
  | {
      readonly type: 'set-loop';
      readonly loop: {
        readonly startBeat: number;
        readonly endBeat: number;
      } | null;
    }
);

export type RuntimeScoreControlResult =
  | { readonly status: 'applied' }
  | { readonly status: 'rejected' | 'unavailable'; readonly reason: string };

export type RuntimeScorePlaybackStatus = {
  /** Monotonic across publications, including session and playback-path changes. */
  readonly sequence: number;
  readonly sessionId: number;
  readonly documentId?: string;
} & (
  | { readonly path: 'static'; readonly reason?: string }
  | {
      readonly path: 'runtime';
      readonly transport: 'starting' | 'playing' | 'paused' | 'draining' | 'stopped' | 'completed';
      readonly positionBeat: number;
      readonly positionSeconds: number;
      readonly loopPass?: string;
      readonly appliedFrame?: string;
      readonly lastControlId?: string;
      readonly controlFailure?: string;
      readonly connectionError?: string;
      readonly requestedRevision: number | null;
      readonly acceptedRevision: number | null;
      readonly appliedRevision: number | null;
      readonly diagnostic?: {
        readonly kind: 'pending' | 'unavailable' | 'failed';
        readonly reason: string;
      };
    }
);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isProjectBeat(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

export function isRuntimeScoreControlRequest(value: unknown): value is RuntimeScoreControlRequest {
  if (
    !isRecord(value) ||
    typeof value.sessionId !== 'number' ||
    !Number.isSafeInteger(value.sessionId) ||
    value.sessionId <= 0
  )
    return false;
  switch (value.type) {
    case 'pause':
    case 'resume':
    case 'stop':
      return Object.keys(value).length === 2;
    case 'seek':
      return Object.keys(value).length === 3 && isProjectBeat(value.positionBeat);
    case 'set-loop':
      return (
        Object.keys(value).length === 3 &&
        (value.loop === null ||
          (isRecord(value.loop) &&
            Object.keys(value.loop).length === 2 &&
            isProjectBeat(value.loop.startBeat) &&
            isProjectBeat(value.loop.endBeat) &&
            value.loop.startBeat < value.loop.endBeat))
      );
    default:
      return false;
  }
}

export function isTerminalRuntimeScoreTransport(
  transport: Extract<RuntimeScorePlaybackStatus, { path: 'runtime' }>['transport'],
): boolean {
  return transport === 'stopped' || transport === 'completed';
}
