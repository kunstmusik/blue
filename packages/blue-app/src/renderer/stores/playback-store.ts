import { useEffect } from 'react';
import { toast } from 'sonner';
import { create } from 'zustand';
import {
  createEmptyToolbarProjectTransportSnapshot,
  type PlaybackClockSnapshot,
  type ToolbarProjectTransportSnapshot,
} from '../../shared/project-editor';
import type { ProgramSettingsSnapshot } from '../../shared/program-settings';
import {
  isSharedPlaybackActive,
  type SharedPlaybackFence,
  type SharedPlaybackStatus,
} from '../../shared/clip-playback';
import {
  isTerminalRuntimeScoreTransport,
  type RuntimeScorePlaybackStatus,
} from '../../shared/runtime-score-playback';
import {
  type CaptureRenderStartSeek,
  getProjectDocumentId,
  useProjectStore,
} from './project-store';
import type {
  ProjectAudioAttempt,
  ProjectAudioAuditionTarget,
} from '../../shared/project-performance';
import { createProjectAudioAttempt, requestSharedPlayback } from '../hooks/use-shared-playback';
import { settleHistoryEditors, flushFocusedProjectEditor } from '../lib/history-scope-router';

function showPlaybackError(message?: string): void {
  toast.error('Playback failed', {
    id: 'playback-error',
    description: message,
    classNames: { description: 'whitespace-pre-wrap wrap-anywhere' },
  });
}

export type PlaybackStatus = 'idle' | 'starting' | 'playing' | 'stopping' | 'stopped' | 'error';
export type PlaybackMode = 'normal' | 'audition';
export type PlaybackClockSource = 'idle-anchor' | 'engine-authority' | 'interpolated';

export interface PlaybackClockState {
  sessionId: number;
  sampleFrames: number;
  sequence: number;
  sampleRate: number | null;
  ksmps: number | null;
  receivedAtMs: number;
}

export interface PlaybackDisplayState {
  sampleFrames: number;
  elapsedSeconds: number;
  source: PlaybackClockSource;
}

export type PlaybackTransportAnchor = ToolbarProjectTransportSnapshot;

export function clonePlaybackTransportAnchor(
  transport: ToolbarProjectTransportSnapshot,
): PlaybackTransportAnchor {
  return {
    renderStartTime: transport.renderStartTime,
    renderEndTime: transport.renderEndTime,
    loopRendering: transport.loopRendering,
    tempoMap: {
      enabled: transport.tempoMap.enabled,
      visible: transport.tempoMap.visible,
      points: transport.tempoMap.points.map((point) => ({ ...point })),
    },
    meterMap: {
      entries: transport.meterMap.entries.map((entry) => ({ ...entry })),
    },
    sampleRate: transport.sampleRate,
    smpteFrameRate: transport.smpteFrameRate,
    smpteDropFrame: transport.smpteDropFrame,
  };
}
export interface PlaybackLifecycleIdle {
  readonly phase: 'idle';
  readonly message: string;
}

export interface PlaybackLifecycleStopped {
  readonly phase: 'stopped';
  readonly message: string;
}

export interface PlaybackLifecycleError {
  readonly phase: 'error';
  readonly message: string;
}

interface AuditionOwnership {
  readonly owner: object;
  readonly librarySessionId: string | null;
}

export interface PlaybackLifecycleStarting {
  readonly phase: 'starting';
  readonly audition?: AuditionOwnership;
  readonly attemptId: number;
  readonly mode: PlaybackMode;
  readonly message: string;
  readonly transportAnchor: PlaybackTransportAnchor | null;
  readonly confirmedActive: boolean;
  readonly followApplied: boolean;
}

export interface PlaybackLifecyclePlaying {
  readonly phase: 'playing';
  readonly audition?: AuditionOwnership;
  readonly attemptId: number;
  readonly mode: PlaybackMode;
  readonly message: string;
  readonly transportAnchor: PlaybackTransportAnchor | null;
  readonly followApplied: boolean;
}

export interface PlaybackLifecycleStopping {
  readonly phase: 'stopping';
  readonly audition?: AuditionOwnership;
  readonly attemptId: number;
  readonly mode: PlaybackMode;
  readonly message: string;
  readonly transportAnchor: PlaybackTransportAnchor | null;
  readonly wasPlaying: boolean;
  readonly auditionExplicitlyCleared?: boolean;
}

export type PlaybackLifecycle =
  | PlaybackLifecycleIdle
  | PlaybackLifecycleStopped
  | PlaybackLifecycleError
  | PlaybackLifecycleStarting
  | PlaybackLifecyclePlaying
  | PlaybackLifecycleStopping;

export function isPlaybackLifecycleTerminal(lifecycle: PlaybackLifecycle): boolean {
  return lifecycle.phase === 'idle' || lifecycle.phase === 'stopped' || lifecycle.phase === 'error';
}

export interface ProjectedPlaybackLifecycle {
  auditionOwner: object | null;
  auditionLibrarySessionId: string | null;
  status: PlaybackStatus;
  isPlaying: boolean;
  isAuditioning: boolean;
  message: string;
  transportAnchor: PlaybackTransportAnchor | null;
  mode: PlaybackMode | null;
}

export function projectPlaybackLifecycle(lifecycle: PlaybackLifecycle): ProjectedPlaybackLifecycle {
  switch (lifecycle.phase) {
    case 'idle':
    case 'stopped':
    case 'error':
      return {
        status: lifecycle.phase,
        isPlaying: false,
        isAuditioning: false,
        auditionOwner: null,
        auditionLibrarySessionId: null,
        message: lifecycle.message,
        transportAnchor: null,
        mode: null,
      };
    case 'starting':
      return {
        status: 'starting',
        isPlaying: false,
        isAuditioning: lifecycle.mode === 'audition',
        auditionOwner: lifecycle.mode === 'audition' ? (lifecycle.audition?.owner ?? null) : null,
        auditionLibrarySessionId:
          lifecycle.mode === 'audition' ? (lifecycle.audition?.librarySessionId ?? null) : null,
        message: lifecycle.message,
        transportAnchor: lifecycle.transportAnchor,
        mode: lifecycle.mode,
      };
    case 'playing':
      return {
        status: 'playing',
        isPlaying: true,
        isAuditioning: lifecycle.mode === 'audition',
        auditionOwner: lifecycle.mode === 'audition' ? (lifecycle.audition?.owner ?? null) : null,
        auditionLibrarySessionId:
          lifecycle.mode === 'audition' ? (lifecycle.audition?.librarySessionId ?? null) : null,
        message: lifecycle.message,
        transportAnchor: lifecycle.transportAnchor,
        mode: lifecycle.mode,
      };
    case 'stopping':
      return {
        status: 'stopping',
        isPlaying: lifecycle.wasPlaying,
        isAuditioning: lifecycle.auditionExplicitlyCleared ? false : lifecycle.mode === 'audition',
        auditionOwner:
          !lifecycle.auditionExplicitlyCleared && lifecycle.mode === 'audition'
            ? (lifecycle.audition?.owner ?? null)
            : null,
        auditionLibrarySessionId:
          !lifecycle.auditionExplicitlyCleared && lifecycle.mode === 'audition'
            ? (lifecycle.audition?.librarySessionId ?? null)
            : null,
        message: lifecycle.message,
        transportAnchor: lifecycle.transportAnchor,
        mode: lifecycle.mode,
      };
  }
}

export type PlaybackLifecycleEvent =
  | {
      type: 'start-requested';
      audition?: AuditionOwnership;
      attemptId: number;
      mode: PlaybackMode;
      message?: string;
      transportAnchor?: PlaybackTransportAnchor | null;
    }
  | {
      type: 'start-confirmed';
      attemptId: number;
      playing: boolean;
      defaultAnchor?: PlaybackTransportAnchor | null;
    }
  | {
      type: 'stop-requested';
      message?: string;
    }
  | {
      type: 'status-reported';
      status: PlaybackStatus;
      message?: string;
      renderStartTime?: number;
      auditioning?: boolean;
      attemptId?: number;
      defaultAnchor?: PlaybackTransportAnchor | null;
    }
  | {
      type: 'set-playing-requested';
      playing: boolean;
      attemptId?: number;
      defaultAnchor?: PlaybackTransportAnchor | null;
    }
  | {
      type: 'error-occurred';
      message: string;
    }
  | {
      type: 'reset-requested';
    };

export function hasStartingAuthority(lifecycle: PlaybackLifecycle, attemptId: number): boolean {
  return lifecycle.phase === 'starting' && lifecycle.attemptId === attemptId;
}

export function transitionPlaybackLifecycle(
  current: PlaybackLifecycle,
  event: PlaybackLifecycleEvent,
): PlaybackLifecycle {
  switch (event.type) {
    case 'start-requested': {
      return {
        phase: 'starting',
        attemptId: event.attemptId,
        mode: event.mode,
        audition: event.mode === 'audition' ? event.audition : undefined,
        message:
          event.message ||
          (event.mode === 'audition' ? 'Preparing audition...' : 'Preparing playback...'),
        transportAnchor: event.transportAnchor ?? null,
        confirmedActive: false,
        followApplied: false,
      };
    }

    case 'start-confirmed': {
      if (current.phase === 'starting' && current.attemptId === event.attemptId) {
        if (event.playing) {
          return {
            phase: 'playing',
            attemptId: current.attemptId,
            mode: current.mode,
            audition: current.audition,
            message:
              current.mode === 'audition'
                ? 'Auditioning selected ScoreObjects'
                : 'Playing via blue-engine',
            transportAnchor: current.transportAnchor ?? event.defaultAnchor ?? null,
            followApplied: true,
          };
        }
        return {
          phase: 'stopped',
          message: '',
        };
      }
      if (current.phase === 'playing' && current.attemptId === event.attemptId) {
        if (event.playing && !current.followApplied && current.mode === 'normal') {
          return {
            ...current,
            followApplied: true,
          };
        }
        return current;
      }
      return current;
    }

    case 'stop-requested': {
      if (
        current.phase === 'starting' ||
        current.phase === 'playing' ||
        current.phase === 'stopping'
      ) {
        const wasPlaying =
          current.phase === 'playing'
            ? true
            : current.phase === 'starting'
              ? current.confirmedActive
              : current.wasPlaying;

        return {
          phase: 'stopping',
          attemptId: current.attemptId,
          mode: current.mode,
          audition: current.audition,
          transportAnchor: current.transportAnchor,
          message: event.message || 'Stopping playback...',
          wasPlaying,
          auditionExplicitlyCleared: true,
        };
      }
      return current;
    }

    case 'status-reported': {
      switch (event.status) {
        case 'starting': {
          if (current.phase === 'starting' || current.phase === 'playing') {
            const mode =
              event.auditioning !== undefined
                ? event.auditioning
                  ? 'audition'
                  : 'normal'
                : current.mode;
            const transportAnchor =
              event.renderStartTime !== undefined && Number.isFinite(event.renderStartTime)
                ? clonePlaybackTransportAnchor({
                    ...(current.transportAnchor ??
                      event.defaultAnchor ??
                      createEmptyToolbarProjectTransportSnapshot()),
                    renderStartTime: event.renderStartTime,
                  })
                : current.transportAnchor;
            return {
              phase: 'starting',
              attemptId: current.attemptId,
              mode,
              audition: mode === 'audition' ? current.audition : undefined,
              message: event.message || current.message,
              transportAnchor,
              confirmedActive: current.phase === 'playing' || current.confirmedActive,
              followApplied: current.followApplied,
            };
          }
          const attemptId = event.attemptId ?? 1;
          const mode = event.auditioning ? 'audition' : 'normal';
          const transportAnchor =
            event.renderStartTime !== undefined && Number.isFinite(event.renderStartTime)
              ? clonePlaybackTransportAnchor({
                  ...(event.defaultAnchor ?? createEmptyToolbarProjectTransportSnapshot()),
                  renderStartTime: event.renderStartTime,
                })
              : mode === 'normal' && event.defaultAnchor
                ? clonePlaybackTransportAnchor(event.defaultAnchor)
                : null;
          return {
            phase: 'starting',
            attemptId,
            mode,
            message:
              event.message ||
              (mode === 'audition' ? 'Preparing audition...' : 'Preparing playback...'),
            transportAnchor,
            confirmedActive: false,
            followApplied: false,
          };
        }

        case 'playing': {
          const activeAttemptId =
            !isPlaybackLifecycleTerminal(current) && 'attemptId' in current
              ? current.attemptId
              : (event.attemptId ?? 1);

          const activeMode =
            event.auditioning !== undefined
              ? event.auditioning
                ? 'audition'
                : 'normal'
              : !isPlaybackLifecycleTerminal(current) && 'mode' in current
                ? current.mode
                : 'normal';

          let activeAnchor: PlaybackTransportAnchor | null = null;
          if (event.renderStartTime !== undefined && Number.isFinite(event.renderStartTime)) {
            activeAnchor = clonePlaybackTransportAnchor({
              ...((!isPlaybackLifecycleTerminal(current) && 'transportAnchor' in current
                ? current.transportAnchor
                : null) ??
                event.defaultAnchor ??
                createEmptyToolbarProjectTransportSnapshot()),
              renderStartTime: event.renderStartTime,
            });
          } else if (
            !isPlaybackLifecycleTerminal(current) &&
            'transportAnchor' in current &&
            current.transportAnchor !== null
          ) {
            activeAnchor = current.transportAnchor;
          } else if (activeMode === 'normal' && event.defaultAnchor) {
            activeAnchor = clonePlaybackTransportAnchor(event.defaultAnchor);
          }

          const alreadyApplied =
            current.phase === 'playing' ||
            (!isPlaybackLifecycleTerminal(current) && 'followApplied' in current
              ? current.followApplied
              : false);

          const shouldApplyFollow = activeMode === 'normal' && !alreadyApplied;

          return {
            phase: 'playing',
            attemptId: activeAttemptId,
            mode: activeMode,
            audition:
              activeMode === 'audition' && 'audition' in current ? current.audition : undefined,
            message:
              event.message ||
              (activeMode === 'audition'
                ? 'Auditioning selected ScoreObjects'
                : 'Playing via blue-engine'),
            transportAnchor: activeAnchor,
            followApplied: alreadyApplied || shouldApplyFollow,
          };
        }

        case 'stopping': {
          const activeAttemptId =
            !isPlaybackLifecycleTerminal(current) && 'attemptId' in current
              ? current.attemptId
              : (event.attemptId ?? 1);

          const activeMode =
            event.auditioning !== undefined
              ? event.auditioning
                ? 'audition'
                : 'normal'
              : !isPlaybackLifecycleTerminal(current) && 'mode' in current
                ? current.mode
                : 'normal';

          let activeAnchor: PlaybackTransportAnchor | null = null;
          if (event.renderStartTime !== undefined && Number.isFinite(event.renderStartTime)) {
            activeAnchor = clonePlaybackTransportAnchor({
              ...((!isPlaybackLifecycleTerminal(current) && 'transportAnchor' in current
                ? current.transportAnchor
                : null) ??
                event.defaultAnchor ??
                createEmptyToolbarProjectTransportSnapshot()),
              renderStartTime: event.renderStartTime,
            });
          } else if (!isPlaybackLifecycleTerminal(current) && 'transportAnchor' in current) {
            activeAnchor = current.transportAnchor;
          }

          return {
            phase: 'stopping',
            attemptId: activeAttemptId,
            mode: activeMode,
            audition:
              activeMode === 'audition' && 'audition' in current ? current.audition : undefined,
            transportAnchor: activeAnchor,
            message: event.message || 'Stopping playback...',
            wasPlaying: true,
            auditionExplicitlyCleared: event.auditioning === false,
          };
        }

        case 'stopped': {
          return {
            phase: 'stopped',
            message: event.message || '',
          };
        }

        case 'idle': {
          return {
            phase: 'idle',
            message: event.message || '',
          };
        }

        case 'error': {
          return {
            phase: 'error',
            message: event.message || 'Playback error',
          };
        }
      }
    }

    case 'set-playing-requested': {
      if (event.playing) {
        if (current.phase === 'starting') {
          return {
            phase: 'playing',
            attemptId: current.attemptId,
            mode: current.mode,
            audition: current.audition,
            message:
              current.message ||
              (current.mode === 'audition'
                ? 'Auditioning selected ScoreObjects'
                : 'Playing via blue-engine'),
            transportAnchor:
              current.transportAnchor ??
              (event.defaultAnchor ? clonePlaybackTransportAnchor(event.defaultAnchor) : null),
            followApplied: current.followApplied || current.mode === 'normal',
          };
        }
        if (current.phase === 'playing') {
          return current;
        }
        if (current.phase === 'stopping') {
          return {
            ...current,
            wasPlaying: true,
          };
        }
        return {
          phase: 'playing',
          attemptId: event.attemptId ?? 1,
          mode: 'normal',
          message: 'Playing via blue-engine',
          transportAnchor: event.defaultAnchor
            ? clonePlaybackTransportAnchor(event.defaultAnchor)
            : null,
          followApplied: true,
        };
      }
      if (!isPlaybackLifecycleTerminal(current)) {
        return {
          phase: 'stopped',
          message: '',
        };
      }
      return current;
    }

    case 'error-occurred': {
      return {
        phase: 'error',
        message: event.message,
      };
    }

    case 'reset-requested': {
      return {
        phase: 'idle',
        message: '',
      };
    }
  }
}

type RuntimeTransportAction = 'pause' | 'resume' | 'stop';
type SharedTransportAction = 'join-score' | 'pause' | 'resume';

interface LocalAuditionAttempt extends ProjectAudioAttempt {
  readonly owner?: object;
  readonly target: ProjectAudioAuditionTarget;
  accepted?: boolean;
  exclusive?: boolean;
}

export function selectPreparingAudition(state: PlaybackState): boolean {
  return Boolean(state.localAuditionAttempt || state.sharedPlaybackStatus?.audition?.pending);
}

export function selectSharedPlayheadBeat(state: PlaybackState): number | null {
  const status = state.sharedPlaybackStatus;
  if (status?.audition?.sounding) return status.audition.sounding.positionBeat ?? null;
  return isSharedPlaybackActive(status) ? (status?.positionBeat ?? null) : null;
}

export interface PlaybackState {
  lifecycle: PlaybackLifecycle;
  waitingForPlayEdits: boolean;
  isPlaying: boolean;
  isAuditioning: boolean;
  auditionOwner: object | null;
  auditionLibrarySessionId: string | null;
  status: PlaybackStatus;
  mode: PlaybackMode | null;
  message: string;
  /** Active follow state for the current playback session (may be suspended). */
  followPlayback: boolean;
  /** Hydrated durable preference; restores active state when a session ends. */
  savedFollowPlayback: boolean;
  followPlaybackOnStart: boolean;
  playbackFps: number;
  latencyCorrection: number;
  clock: PlaybackClockState | null;
  display: PlaybackDisplayState;
  transportAnchor: PlaybackTransportAnchor | null;
  runtimeScoreStatus: RuntimeScorePlaybackStatus | null;
  sharedPlaybackStatus: SharedPlaybackStatus | null;
  localAuditionAttempt: LocalAuditionAttempt | null;
  runtimeControlPending: { type: RuntimeTransportAction; sessionId: number } | null;
  runtimeControlError: string | null;
}

export interface PlaybackActions {
  playAfterEdits: (action: 'play' | 'toggle' | 'fresh') => Promise<void>;
  togglePlay: () => Promise<void>;
  startFresh: () => Promise<void>;
  auditionScoreObjects: (
    objectIds: string[] | { librarySessionId: string },
    owner?: object,
  ) => Promise<void>;
  stopAuditioning: (owner?: object) => Promise<void>;
  stop: () => Promise<void>;
  setPlaying: (playing: boolean) => void;
  setStatus: (info: {
    status: string;
    message?: string;
    renderStartTime?: number;
    auditioning?: boolean;
  }) => void;
  setError: (error: string) => void;
  acceptPlaybackClock: (snapshot: PlaybackClockSnapshot) => void;
  acceptRuntimeScoreStatus: (status: RuntimeScorePlaybackStatus) => void;
  acceptSharedPlaybackStatus: (status: SharedPlaybackStatus) => void;
  controlRuntimeScore: (
    type: RuntimeTransportAction | 'seek',
    positionBeat?: number,
  ) => Promise<void>;
  seekRuntimeScore: (positionBeat: number) => Promise<void>;
  controlSharedPlayback: (type: SharedTransportAction) => Promise<void>;
  /** Explicit user toggle (toolbar, native menu, `F`): persists immediately. */
  toggleFollowPlayback: () => void;
  /** Explicit user action: updates active + saved follow and persists it. */
  setFollowPlaybackEnabled: (enabled: boolean) => void;
  /**
   * Main-originated resolved follow value (native menu / settings window).
   * Applies active + saved state without persisting again; main already wrote
   * the durable preference before sending the command.
   */
  applyResolvedFollowPlayback: (enabled: boolean) => void;
  /**
   * Session-only suspension from manual horizontal navigation. Never touches
   * the durable preference; mirrors the active state to the native menu.
   */
  suspendFollowForSession: () => void;
  /** Ends the session's follow override: active state returns to the saved value. */
  restoreFollowFromSaved: () => void;
  /** Explicit user toggle of the follow-on-start preference; persists it. */
  toggleFollowPlaybackOnStart: () => void;
  /** Main-originated resolved on-start value; does not persist again. */
  applyResolvedFollowPlaybackOnStart: (enabled: boolean) => void;
  /** Main-originated saved display cadence; main already persisted it. */
  applyResolvedPlaybackFps: (fps: number) => void;
  hydrateFromProgramSettings: (settings: ProgramSettingsSnapshot) => void;
  tickDisplay: () => void;
  reset: () => void;
}

export const DEFAULT_PLAYBACK_FPS = 30;
export const PLAYBACK_DISPLAY_TICK_MS = Math.round(1000 / DEFAULT_PLAYBACK_FPS);

export function normalizePlaybackFps(fps: unknown): number {
  return typeof fps === 'number' && Number.isFinite(fps) && fps >= 1 && fps <= 120
    ? Math.round(fps)
    : DEFAULT_PLAYBACK_FPS;
}

export function getPlaybackDisplayTickMs(playbackFps: number): number {
  const normalized = normalizePlaybackFps(playbackFps);
  return Math.max(8, Math.round(1000 / normalized));
}

let activeDisplayTickerConsumers = 0;
let sharedDisplayTimerId: ReturnType<typeof setInterval> | null = null;
let sharedDisplayTimerIntervalMs = 0;

function syncSharedDisplayTimer(intervalMs: number): void {
  if (activeDisplayTickerConsumers <= 0) {
    if (sharedDisplayTimerId !== null) {
      clearInterval(sharedDisplayTimerId);
      sharedDisplayTimerId = null;
      sharedDisplayTimerIntervalMs = 0;
    }
    return;
  }
  if (sharedDisplayTimerId !== null && sharedDisplayTimerIntervalMs === intervalMs) {
    return;
  }
  if (sharedDisplayTimerId !== null) {
    clearInterval(sharedDisplayTimerId);
  }
  sharedDisplayTimerIntervalMs = intervalMs;
  sharedDisplayTimerId = setInterval(() => {
    usePlaybackStore.getState().tickDisplay();
  }, intervalMs);
}

/**
 * Ref-counted display clock hook shared by ScorePanel and ToolbarDisplays so
 * active playback runs at most one interval timer paced by `playbackFps`.
 */
export function usePlaybackDisplayTicker(active: boolean): void {
  const playbackFps = usePlaybackStore((s) => s.playbackFps);
  const hasClock = usePlaybackStore((s) => s.clock !== null);
  const intervalMs = getPlaybackDisplayTickMs(playbackFps);

  useEffect(() => {
    if (!active || !hasClock) return;
    activeDisplayTickerConsumers += 1;
    syncSharedDisplayTimer(intervalMs);
    return () => {
      activeDisplayTickerConsumers = Math.max(0, activeDisplayTickerConsumers - 1);
      syncSharedDisplayTimer(intervalMs);
    };
  }, [active, hasClock, intervalMs]);
}

export const IDLE_PLAYBACK_DISPLAY: Readonly<PlaybackDisplayState> = Object.freeze({
  sampleFrames: 0,
  elapsedSeconds: 0,
  source: 'idle-anchor',
});

export function createIdlePlaybackDisplayState(): PlaybackDisplayState {
  return IDLE_PLAYBACK_DISPLAY;
}

export function derivePlaybackDisplayState(
  clock: PlaybackClockState,
  nowMs: number,
): PlaybackDisplayState {
  const sampleRate = clock.sampleRate && clock.sampleRate > 0 ? clock.sampleRate : null;
  const elapsedMs = Math.max(0, nowMs - clock.receivedAtMs);
  const interpolatedFrames =
    sampleRate !== null ? clock.sampleFrames + (elapsedMs / 1000) * sampleRate : clock.sampleFrames;
  const elapsedSeconds = sampleRate !== null ? interpolatedFrames / sampleRate : interpolatedFrames;

  return {
    sampleFrames: interpolatedFrames,
    elapsedSeconds,
    source: elapsedMs > 0 ? 'interpolated' : 'engine-authority',
  };
}

/** Mirrors the active follow state to the main-process native-menu cache. */
function mirrorFollowState(enabled: boolean): void {
  window.blueAPI?.syncFollowPlaybackState?.(enabled);
}

/**
 * Applies the follow-on-start rule for a confirmed new playback session:
 * enabled starts the session with follow active; disabled starts from the
 * saved follow preference without forcing it on. Internal loops, seeks, and
 * engine position restarts never re-run this rule.
 */
function applyFollowOnStartRule(
  state: PlaybackState,
  set: (partial: Partial<PlaybackState>) => void,
): void {
  const next = state.followPlaybackOnStart ? true : state.savedFollowPlayback;
  if (state.followPlayback === next) return;
  set({ followPlayback: next });
  mirrorFollowState(next);
}

/** Restores the active follow state from the saved preference at session end. */
function restoreFollowFromSaved(
  state: PlaybackState,
  set: (partial: Partial<PlaybackState>) => void,
): void {
  if (state.followPlayback === state.savedFollowPlayback) return;
  set({ followPlayback: state.savedFollowPlayback });
  mirrorFollowState(state.savedFollowPlayback);
}

let nextAttemptIdentity = 0;
let retiredSessionWatermark = 0;
let lastRuntimeStatusSequence = 0;
let retiredRuntimeSession = 0;
let preserveRuntimeStatusOnTerminalSetStatus = false;

export function __testResetPlaybackSessionWatermark(): void {
  retiredSessionWatermark = 0;
  lastRuntimeStatusSequence = 0;
  retiredRuntimeSession = 0;
  preserveRuntimeStatusOnTerminalSetStatus = false;
}

function retireRuntimeScoreSession(status: RuntimeScorePlaybackStatus | null): void {
  if (status?.path === 'runtime') {
    retiredRuntimeSession = Math.max(retiredRuntimeSession, status.sessionId);
  }
}

function isAttemptCurrent(lifecycle: PlaybackLifecycle, attemptId: number): boolean {
  return (
    !isPlaybackLifecycleTerminal(lifecycle) &&
    'attemptId' in lifecycle &&
    lifecycle.attemptId === attemptId
  );
}

const initialLifecycle: PlaybackLifecycleIdle = {
  phase: 'idle',
  message: '',
};

export const usePlaybackStore = create<PlaybackState & PlaybackActions>()((set, get) => {
  type RuntimeControlOutcome = 'admitted' | 'rejected' | 'unavailable' | 'error' | 'skipped';
  let sharedSeekAttempt = 0;
  // A pending preview can be stopped without changing the idle lifecycle.
  // Invalidate delayed Play on intent, before waiting for any IPC response.
  let transportIntent = 0;
  function beginTransportIntent(waitingForPlayEdits = false) {
    const intent = ++transportIntent;
    if (get().waitingForPlayEdits !== waitingForPlayEdits) set({ waitingForPlayEdits });
    return intent;
  }
  // Explicit audition cancellation can outlast a host status update.
  let cancelledAuditionAttemptId: number | undefined;
  const isCurrentSharedRun = (fence: SharedPlaybackFence) => {
    const latest = get().sharedPlaybackStatus;
    return (
      (latest?.available || latest?.audition?.sounding) &&
      latest.fence?.documentId === fence.documentId &&
      latest.fence.sessionId === fence.sessionId &&
      latest.fence.generation === fence.generation &&
      latest.fence.runToken === fence.runToken
    );
  };

  let dispatchedAudition: LocalAuditionAttempt | null = null;

  const requestAudition = async (
    operation: 'start' | 'exclusive',
    target: ProjectAudioAuditionTarget,
    owner?: object,
  ) => {
    const request = window.blueAPI?.requestScoreObjectAudition;
    const { documentId, sessionId } = useProjectStore.getState();
    if (!request || !documentId) return;
    // An exclusive request retains its editor owner while the device closes.
    // Main cannot accept another preview during that handoff.
    if (get().localAuditionAttempt?.exclusive) return;
    const attempt = createProjectAudioAttempt({ documentId, sessionId });
    beginTransportIntent();
    const local: LocalAuditionAttempt = {
      ...attempt,
      owner,
      target,
      exclusive: operation === 'exclusive',
    };
    set({ localAuditionAttempt: local });
    const isCurrentProject = () => {
      const project = useProjectStore.getState();
      return project.documentId === documentId && project.sessionId === sessionId;
    };
    const isCurrent = () => get().localAuditionAttempt === local && isCurrentProject();
    try {
      await settleHistoryEditors();
      if (!isCurrent()) return;
      flushFocusedProjectEditor();
      await useProjectStore.getState().flushPendingPatches();
      if (!isCurrent()) return;
      const previousLifecycle = get().lifecycle;
      dispatchedAudition = local;
      const result = await request({ ...attempt, operation, target });
      if (!isCurrent()) return;
      if (result.disposition === 'accepted') {
        local.accepted = true;
        if (local.exclusive) {
          // The invoke may win the race with the first status push. Never
          // resurrect a terminal transition received during this request.
          if (
            get().lifecycle === previousLifecycle &&
            isPlaybackLifecycleTerminal(previousLifecycle)
          )
            get().setStatus({ status: 'playing', auditioning: true });
          const active = get().lifecycle;
          if (
            (active.phase === 'playing' || active.phase === 'starting') &&
            active.mode === 'audition'
          ) {
            const owned = {
              ...active,
              mode: 'audition' as const,
              audition: {
                owner: local.owner ?? {},
                librarySessionId: 'librarySessionId' in target ? target.librarySessionId : null,
              },
            };
            set({
              lifecycle: owned,
              ...projectPlaybackLifecycle(owned),
              localAuditionAttempt: null,
            });
          } else set({ localAuditionAttempt: null });
          return;
        }
        const statusRead = window.blueAPI.getSharedPlaybackStatus?.();
        if (!statusRead) {
          set({ localAuditionAttempt: null });
          return;
        }
        void statusRead.then(
          (status) => {
            if (isCurrentProject()) get().acceptSharedPlaybackStatus(status);
            const pending = get().sharedPlaybackStatus?.audition?.pending;
            if (
              isCurrent() &&
              (pending?.callerId !== local.callerId || pending.attemptId !== local.attemptId)
            ) {
              set({ localAuditionAttempt: null });
            }
          },
          () => {
            if (isCurrent()) set({ localAuditionAttempt: null });
          },
        );
        return;
      }
      set({ localAuditionAttempt: null });
      if (result.disposition === 'cancelled' || result.disposition === 'superseded') return;
      toast.error('Could not audition selection', {
        id: 'project-audio-audition',
        description: [result.object, result.dependency, result.reason, result.recovery]
          .filter(Boolean)
          .join(' · '),
        action:
          operation === 'start' && result.exclusiveAvailable
            ? {
                label: 'Render selection separately',
                onClick: () => {
                  if (isCurrentProject() && !selectPreparingAudition(get()) && !get().isPlaying) {
                    void requestAudition('exclusive', target, owner);
                  }
                },
              }
            : undefined,
      });
    } catch (error) {
      if (!isCurrent()) return;
      set({ localAuditionAttempt: null });
      toast.error('Could not audition selection', {
        id: 'project-audio-audition',
        description: error instanceof Error ? error.message : String(error),
      });
    } finally {
      if (dispatchedAudition === local) dispatchedAudition = null;
    }
  };

  const dispatchRuntimeTransportControl = async (
    type: RuntimeTransportAction,
  ): Promise<RuntimeControlOutcome> => {
    const { runtimeScoreStatus: status, runtimeControlPending: pending } = get();
    if (
      status?.path !== 'runtime' ||
      isTerminalRuntimeScoreTransport(status.transport) ||
      (pending && (type !== 'stop' || pending.type === 'stop'))
    ) {
      return 'skipped';
    }

    const controlApi = window.blueAPI?.controlRuntimeScore;
    if (!controlApi) {
      set({
        runtimeControlPending: null,
        runtimeControlError: 'Runtime Score control is unavailable.',
      });
      return 'unavailable';
    }

    beginTransportIntent();
    const request = { type, sessionId: status.sessionId };
    set({ runtimeControlPending: request, runtimeControlError: null });
    let outcome: Exclude<RuntimeControlOutcome, 'admitted' | 'skipped'> = 'error';
    let message: string;
    try {
      const result = await controlApi(request);
      if (result.status === 'applied') return 'admitted';
      outcome = result.status;
      message = result.reason;
    } catch (error) {
      message = error instanceof Error ? error.message : String(error);
    }
    if (get().runtimeControlPending === request) {
      set({ runtimeControlPending: null, runtimeControlError: message });
    }
    return outcome;
  };

  const dispatchRuntimeSeekControl = async (
    positionBeat: number,
    renderStartRevision?: number,
  ): Promise<void> => {
    if (typeof positionBeat !== 'number' || !Number.isFinite(positionBeat) || positionBeat < 0) {
      return;
    }
    const shared = get().sharedPlaybackStatus;
    if (shared?.audition?.sounding) {
      if (renderStartRevision === undefined) {
        toast.error('Stop auditioning to seek the project.', { id: 'audition-seek' });
      }
      return;
    }
    if (
      shared?.available &&
      shared.fence &&
      (shared.transport === 'playing' || shared.transport === 'paused')
    ) {
      const fence = shared.fence;
      const attempt = ++sharedSeekAttempt;
      const toastId = 'shared-playback-seek-error';
      if (toast.getToasts().some(({ id }) => id === toastId)) toast.dismiss(toastId);
      try {
        if (renderStartRevision === undefined) {
          await requestSharedPlayback(fence, { type: 'seek', positionBeat });
        } else {
          await requestSharedPlayback(
            { ...fence, documentRevision: renderStartRevision },
            { type: 'seek', positionBeat, fromRenderStart: true },
          );
        }
      } catch (error) {
        if (attempt === sharedSeekAttempt && isCurrentSharedRun(fence)) {
          toast.error('Could not seek playback', {
            id: toastId,
            description: error instanceof Error ? error.message : String(error),
          });
        }
      }
      return;
    }
    if (renderStartRevision !== undefined) return;
    const status = get().runtimeScoreStatus;
    if (status?.path !== 'runtime' || isTerminalRuntimeScoreTransport(status.transport)) {
      return;
    }
    const controlApi = window.blueAPI?.controlRuntimeScore;
    if (!controlApi) return;

    const request = {
      type: 'seek' as const,
      sessionId: status.sessionId,
      positionBeat,
    };
    if (get().runtimeControlError !== null) {
      set({ runtimeControlError: null });
    }
    let message: string;
    try {
      const result = await controlApi(request);
      if (result.status === 'applied') return;
      message = result.reason;
    } catch (error) {
      message = error instanceof Error ? error.message : String(error);
    }
    const latest = get().runtimeScoreStatus;
    if (
      latest?.path === 'runtime' &&
      latest.sessionId === status.sessionId &&
      !isTerminalRuntimeScoreTransport(latest.transport)
    ) {
      set({ runtimeControlError: message });
    }
  };

  (globalThis as unknown as Record<symbol, CaptureRenderStartSeek>)[
    Symbol.for('blue.renderer.runtimeScoreSeekHandler')
  ] = (positionBeat, changed) => {
    const { runtimeScoreStatus: status, sharedPlaybackStatus: shared } = get();
    if (shared?.audition?.sounding) return;
    if (
      shared?.available &&
      shared.fence &&
      (shared.transport === 'playing' || shared.transport === 'paused')
    ) {
      const expected = shared.fence;
      return (revision) => {
        if (isCurrentSharedRun(expected)) void dispatchRuntimeSeekControl(positionBeat, revision);
      };
    }
    // Standalone Runtime Score already reanchors changed starts on publication.
    if (changed || status?.path !== 'runtime' || isTerminalRuntimeScoreTransport(status.transport))
      return;
    return () => {
      if (get().runtimeScoreStatus?.sessionId === status.sessionId) {
        void get().seekRuntimeScore(positionBeat);
      }
    };
  };

  function toggleAction(state: PlaybackState) {
    if (state.status === 'starting' || state.status === 'stopping') return 'busy';
    const shared = state.sharedPlaybackStatus;
    if (shared?.audition?.sounding) return 'return-to-score';
    if (shared?.available && shared.fence) {
      if (shared.transport === 'paused') return 'resume';
      if (shared.transport === 'playing' && !shared.scoreParticipating) return 'join-score';
    }
    const runtime = state.runtimeScoreStatus;
    if (runtime?.path === 'runtime' && runtime.transport === 'draining') return 'fresh';
    if (!state.isPlaying) return 'play';
    return runtime?.path === 'runtime' && runtime.transport === 'paused'
      ? 'resume-runtime'
      : 'stop';
  }

  // UI commands have already drained the edit queue and checked their owner.
  // Dispatch synchronously from that check so a preview cannot take over in
  // a second flush. Direct store calls still perform their own flush.
  const dispatchPlay = async (fresh: boolean, editsFlushed: boolean): Promise<void> => {
    const intent = beginTransportIntent();
    const action = fresh ? 'fresh' : toggleAction(get());
    switch (action) {
      case 'busy':
        return;
      case 'stop':
        return get().stop();
      case 'return-to-score': {
        const shared = get().sharedPlaybackStatus;
        const sounding = shared?.audition?.sounding;
        if (!editsFlushed) await useProjectStore.getState().flushPendingPatches();
        if (
          intent === transportIntent &&
          shared?.fence &&
          sounding &&
          isCurrentSharedRun(shared.fence) &&
          get().sharedPlaybackStatus?.audition?.sounding?.runToken === sounding.runToken
        )
          await get().controlSharedPlayback('join-score');
        return;
      }
      case 'resume':
      case 'join-score':
        return get().controlSharedPlayback(action);
      case 'resume-runtime':
        await get().controlRuntimeScore('resume');
        return;
      case 'fresh':
        retireRuntimeScoreSession(get().runtimeScoreStatus);
        break;
      case 'play':
        break;
    }
    const attemptId = ++nextAttemptIdentity;
    const projectTransport = useProjectStore.getState().transport;
    const transportAnchor = clonePlaybackTransportAnchor(projectTransport);

    const startingLifecycle = transitionPlaybackLifecycle(get().lifecycle, {
      type: 'start-requested',
      attemptId,
      mode: 'normal',
      message: 'Preparing playback...',
      transportAnchor,
    });

    set({
      lifecycle: startingLifecycle,
      ...projectPlaybackLifecycle(startingLifecycle),
      runtimeScoreStatus: null,
      runtimeControlPending: null,
      runtimeControlError: null,
      clock: null,
      display: IDLE_PLAYBACK_DISPLAY,
    });

    try {
      if (!editsFlushed) await useProjectStore.getState().flushPendingPatches();

      if (!hasStartingAuthority(get().lifecycle, attemptId)) {
        return;
      }

      const playing =
        action === 'fresh'
          ? await window.blueAPI.restartPlayback()
          : await window.blueAPI.togglePlay();

      const current = get().lifecycle;
      const transitioned = transitionPlaybackLifecycle(current, {
        type: 'start-confirmed',
        attemptId,
        playing,
        defaultAnchor: transportAnchor,
      });

      if (transitioned !== current) {
        set({
          lifecycle: transitioned,
          ...projectPlaybackLifecycle(transitioned),
          ...(transitioned.phase === 'stopped'
            ? { clock: null, display: IDLE_PLAYBACK_DISPLAY }
            : {}),
        });

        if (
          transitioned.phase === 'playing' &&
          ('followApplied' in current ? !current.followApplied : true) &&
          transitioned.mode === 'normal'
        ) {
          applyFollowOnStartRule(get(), set);
        } else if (transitioned.phase === 'stopped') {
          restoreFollowFromSaved(get(), set);
        }
      }
    } catch (err: unknown) {
      if (isAttemptCurrent(get().lifecycle, attemptId)) {
        get().setError(err instanceof Error ? err.message : String(err));
      }
    }
  };

  let pendingStop: Promise<void> | undefined;
  const stopPlayback = async () => {
    beginTransportIntent();
    const state = get();
    const cancelAudition =
      selectPreparingAudition(state) || state.sharedPlaybackStatus?.audition?.sounding;
    if (state.localAuditionAttempt) set({ localAuditionAttempt: null });
    const runtime = state.runtimeScoreStatus;
    if (
      !cancelAudition &&
      runtime?.path === 'runtime' &&
      runtime.transport !== 'starting' &&
      !isTerminalRuntimeScoreTransport(runtime.transport)
    ) {
      const outcome = await dispatchRuntimeTransportControl('stop');
      const latestRuntime = get().runtimeScoreStatus;
      const stillActiveRuntime =
        latestRuntime?.path === 'runtime' &&
        !isTerminalRuntimeScoreTransport(latestRuntime.transport);
      if (outcome === 'admitted' || !stillActiveRuntime) {
        return;
      }
    }
    const current = get().lifecycle;
    const transitioned = transitionPlaybackLifecycle(current, {
      type: 'stop-requested',
    });

    if (transitioned !== current) {
      set({
        lifecycle: transitioned,
        ...projectPlaybackLifecycle(transitioned),
      });
    }

    await window.blueAPI.stopPlayback();
    // A cold or parked host may only publish stopped → stopped. In that
    // case the completed Stop itself confirms this unstarted attempt.
    const latest = get();
    if (
      transitioned.phase === 'stopping' &&
      !transitioned.wasPlaying &&
      transitioned.mode === 'normal' &&
      latest.lifecycle === transitioned &&
      latest.sharedPlaybackStatus &&
      !isSharedPlaybackActive(latest.sharedPlaybackStatus)
    )
      latest.setStatus({ status: 'stopped' });
  };

  return {
    lifecycle: initialLifecycle,
    waitingForPlayEdits: false,
    ...projectPlaybackLifecycle(initialLifecycle),
    followPlayback: true,
    savedFollowPlayback: true,
    followPlaybackOnStart: true,
    playbackFps: DEFAULT_PLAYBACK_FPS,
    latencyCorrection: 0,
    clock: null,
    display: IDLE_PLAYBACK_DISPLAY,
    runtimeScoreStatus: null,
    sharedPlaybackStatus: null,
    localAuditionAttempt: null,
    runtimeControlPending: null,
    runtimeControlError: null,

    playAfterEdits: async (action) => {
      // F9 and Space decide Stop at the keypress. A pending preview can
      // take over while edits flush, changing the meaning of a later toggle.
      if (action === 'toggle') {
        const requested = toggleAction(get());
        if (requested === 'busy') return;
        if (requested === 'stop') return get().stop();
      }
      const intent = beginTransportIntent(true);
      const state = get();
      const before = state.lifecycle;
      const earlierStop = pendingStop;
      // Supersede a local preview still settling its editor. Once sent, it
      // can become audible during the flush and Play must follow that owner.
      const local = state.localAuditionAttempt;
      if (local && !local.accepted && local !== dispatchedAudition)
        set({ localAuditionAttempt: null });
      const pending = get().localAuditionAttempt ?? state.sharedPlaybackStatus?.audition?.pending;
      const { documentId, sessionId } = useProjectStore.getState();
      try {
        await useProjectStore.getState().flushPendingPatches();
        if (earlierStop && intent === transportIntent) await earlierStop;
      } finally {
        if (intent === transportIntent) set({ waitingForPlayEdits: false });
      }
      const project = useProjectStore.getState();
      const playback = get();
      const current = playback.lifecycle;
      const sounding = playback.sharedPlaybackStatus?.audition?.sounding;
      if (
        intent !== transportIntent ||
        documentId !== project.documentId ||
        sessionId !== project.sessionId
      )
        return;

      // A preview already known to this request may take over during the
      // flush. Leave a later preview from another editor alone.
      const knownPreview = [pending, state.sharedPlaybackStatus?.audition?.sounding].some(
        (preview) =>
          preview &&
          sounding &&
          preview.callerId === sounding.callerId &&
          preview.attemptId === sounding.attemptId,
      );
      if (sounding && !knownPreview) return;

      // OSC explicitly requests a fresh Score even when an earlier start or
      // return to the Score completes while its edits are being committed.
      if (action === 'fresh') return dispatchPlay(true, true);
      if (
        action === 'play' &&
        playback.isAuditioning &&
        !sounding &&
        (local?.exclusive ||
          (before.phase === 'playing' &&
            before.mode === 'audition' &&
            current.phase === 'playing' &&
            current.attemptId === before.attemptId))
      )
        return dispatchPlay(true, true);

      // Every request still here intends to start, join or resume. If the
      // old run finished, start from stopped. If the Score already started,
      // a second toggle would stop it.
      if (toggleAction(playback) === 'stop') return;
      await dispatchPlay(false, true);
    },

    togglePlay: () => dispatchPlay(false, false),
    startFresh: () => dispatchPlay(true, false),

    auditionScoreObjects: async (objectIds, owner) => {
      if (window.blueAPI?.requestScoreObjectAudition) {
        if (get().status === 'stopping' || (Array.isArray(objectIds) && !objectIds.length)) return;
        await requestAudition(
          'start',
          Array.isArray(objectIds) ? { timelineIds: [...objectIds] } : { ...objectIds },
          owner,
        );
        return;
      }
      if (
        (Array.isArray(objectIds) && objectIds.length === 0) ||
        get().status === 'starting' ||
        get().status === 'stopping'
      ) {
        return;
      }

      retireRuntimeScoreSession(get().runtimeScoreStatus);
      const attemptId = ++nextAttemptIdentity;

      const startingLifecycle = transitionPlaybackLifecycle(get().lifecycle, {
        type: 'start-requested',
        attemptId,
        mode: 'audition',
        audition: {
          owner: owner ?? {},
          librarySessionId: Array.isArray(objectIds) ? null : objectIds.librarySessionId,
        },
        message: 'Preparing audition...',
        transportAnchor: null,
      });

      set({
        lifecycle: startingLifecycle,
        ...projectPlaybackLifecycle(startingLifecycle),
        runtimeScoreStatus: null,
        runtimeControlPending: null,
        runtimeControlError: null,
        clock: null,
        display: IDLE_PLAYBACK_DISPLAY,
      });

      try {
        await useProjectStore.getState().flushPendingPatches();

        if (!hasStartingAuthority(get().lifecycle, attemptId)) {
          return;
        }

        const playing = await window.blueAPI.auditionScoreObjects(
          Array.isArray(objectIds) ? [...objectIds] : objectIds,
        );

        const current = get().lifecycle;
        const transitioned = transitionPlaybackLifecycle(current, {
          type: 'start-confirmed',
          attemptId,
          playing,
          defaultAnchor: null,
        });

        if (transitioned !== current) {
          set({
            lifecycle: transitioned,
            ...projectPlaybackLifecycle(transitioned),
            ...(transitioned.phase === 'stopped'
              ? { clock: null, display: IDLE_PLAYBACK_DISPLAY }
              : {}),
          });

          if (transitioned.phase === 'stopped') {
            restoreFollowFromSaved(get(), set);
          }
        }
      } catch (err: unknown) {
        if (
          cancelledAuditionAttemptId !== attemptId &&
          isAttemptCurrent(get().lifecycle, attemptId)
        ) {
          get().setError(err instanceof Error ? err.message : String(err));
        }
      }
    },

    stopAuditioning: async (owner) => {
      const state = get();
      const local = state.localAuditionAttempt;
      const request = window.blueAPI?.requestScoreObjectAudition;
      if (request && local && (!owner || local.owner === owner)) {
        beginTransportIntent();
        set({ localAuditionAttempt: null });
        const pending = state.sharedPlaybackStatus?.audition?.pending;
        const authoritativePending =
          pending?.callerId === local.callerId && pending.attemptId === local.attemptId;
        if (local.accepted || dispatchedAudition === local || authoritativePending) {
          const attempt = createProjectAudioAttempt({
            documentId: local.documentId,
            sessionId: local.sessionId,
          });
          try {
            await request({
              ...attempt,
              operation: 'cancel',
              ...(authoritativePending
                ? { requestId: pending.requestId }
                : { targetAttemptId: local.attemptId }),
            });
          } catch (error) {
            const project = useProjectStore.getState();
            if (project.documentId === local.documentId && project.sessionId === local.sessionId) {
              toast.error('Could not cancel audition', {
                description: error instanceof Error ? error.message : String(error),
              });
            }
          }
        }
        return;
      }
      if (!state.isAuditioning || (owner && state.auditionOwner !== owner)) return;
      const current = get().lifecycle;
      if ('attemptId' in current) cancelledAuditionAttemptId = current.attemptId;
      await get().stop();
    },

    stop: async () => {
      const stopping = stopPlayback();
      pendingStop = stopping;
      try {
        await stopping;
      } finally {
        if (pendingStop === stopping) pendingStop = undefined;
      }
    },

    setPlaying: (playing) => {
      const current = get().lifecycle;
      if (!playing && !isPlaybackLifecycleTerminal(current)) {
        const currentClock = get().clock;
        if (currentClock !== null) {
          retiredSessionWatermark = Math.max(retiredSessionWatermark, currentClock.sessionId);
        }
      }

      const defaultAnchor = clonePlaybackTransportAnchor(useProjectStore.getState().transport);
      const attemptId = ++nextAttemptIdentity;

      const transitioned = transitionPlaybackLifecycle(current, {
        type: 'set-playing-requested',
        playing,
        attemptId,
        defaultAnchor,
      });

      if (transitioned === current) {
        return;
      }

      set({
        lifecycle: transitioned,
        ...projectPlaybackLifecycle(transitioned),
        ...(!playing ? { clock: null, display: IDLE_PLAYBACK_DISPLAY } : {}),
      });

      if (playing) {
        if (
          (current.phase === 'starting' && current.mode === 'normal' && !current.followApplied) ||
          isPlaybackLifecycleTerminal(current)
        ) {
          applyFollowOnStartRule(get(), set);
        }
      } else {
        restoreFollowFromSaved(get(), set);
      }
    },

    setStatus: ({ status, message, renderStartTime, auditioning }) => {
      const current = get().lifecycle;
      const normalizedStatus: PlaybackStatus =
        status === 'starting' ||
        status === 'playing' ||
        status === 'stopping' ||
        status === 'stopped' ||
        status === 'error'
          ? status
          : 'idle';

      if (
        normalizedStatus === 'stopped' ||
        normalizedStatus === 'idle' ||
        normalizedStatus === 'error'
      ) {
        const currentClock = get().clock;
        if (currentClock !== null) {
          retiredSessionWatermark = Math.max(retiredSessionWatermark, currentClock.sessionId);
        }
      }

      const defaultAnchor = clonePlaybackTransportAnchor(useProjectStore.getState().transport);
      const attemptId = ++nextAttemptIdentity;

      const transitioned = transitionPlaybackLifecycle(current, {
        type: 'status-reported',
        status: normalizedStatus,
        message,
        renderStartTime,
        auditioning,
        attemptId,
        defaultAnchor,
      });

      if (normalizedStatus === 'error') showPlaybackError(message);

      const isTerminal = isPlaybackLifecycleTerminal(transitioned);
      const currentRuntime = get().runtimeScoreStatus;
      const hasActiveRuntimeStatus =
        currentRuntime?.path === 'runtime' &&
        !isTerminalRuntimeScoreTransport(currentRuntime.transport);
      const shouldRetireRuntime =
        isTerminal && !preserveRuntimeStatusOnTerminalSetStatus && hasActiveRuntimeStatus;
      if (shouldRetireRuntime) {
        retireRuntimeScoreSession(currentRuntime);
      }

      const isNowPlaying = transitioned.phase === 'playing';
      const wasAlreadyPlaying =
        get().isPlaying || (!isPlaybackLifecycleTerminal(current) && current.phase === 'playing');
      const shouldApplyFollow =
        isNowPlaying &&
        transitioned.mode === 'normal' &&
        !wasAlreadyPlaying &&
        (!('followApplied' in current) || !current.followApplied);

      set({
        lifecycle: transitioned,
        ...projectPlaybackLifecycle(transitioned),
        ...(isTerminal ? { clock: null, display: IDLE_PLAYBACK_DISPLAY } : {}),
        ...(shouldRetireRuntime
          ? {
              runtimeScoreStatus: null,
              runtimeControlPending: null,
              runtimeControlError: null,
            }
          : isTerminal && !preserveRuntimeStatusOnTerminalSetStatus
            ? { runtimeControlPending: null }
            : {}),
        ...(normalizedStatus === 'starting' && isPlaybackLifecycleTerminal(current)
          ? { clock: null, display: IDLE_PLAYBACK_DISPLAY }
          : {}),
      });

      if (shouldApplyFollow) {
        applyFollowOnStartRule(get(), set);
      } else if (isTerminal) {
        restoreFollowFromSaved(get(), set);
      }
    },

    setError: (error) => {
      showPlaybackError(error);
      retireRuntimeScoreSession(get().runtimeScoreStatus);
      const currentClock = get().clock;
      if (currentClock !== null) {
        retiredSessionWatermark = Math.max(retiredSessionWatermark, currentClock.sessionId);
      }
      const transitioned = transitionPlaybackLifecycle(get().lifecycle, {
        type: 'error-occurred',
        message: error,
      });
      set({
        lifecycle: transitioned,
        ...projectPlaybackLifecycle(transitioned),
        runtimeScoreStatus: null,
        runtimeControlPending: null,
        runtimeControlError: null,
        clock: null,
        display: IDLE_PLAYBACK_DISPLAY,
      });
      restoreFollowFromSaved(get(), set);
    },

    // Main's ordered snapshots own the sounding run. A local request records patch
    // flushing and caller ownership until that run is published or the request settles.
    acceptSharedPlaybackStatus: (status) => {
      const project = useProjectStore.getState();
      const state = get();
      const fence = status.fence;
      if (
        (fence
          ? fence.documentId !== project.documentId || fence.sessionId !== project.sessionId
          : status.available || status.audition?.pending || status.audition?.sounding) ||
        (state.sharedPlaybackStatus &&
          BigInt(state.sharedPlaybackStatus.sequence) >= BigInt(status.sequence)) ||
        (fence &&
          state.sharedPlaybackStatus?.fence &&
          BigInt(fence.generation) < BigInt(state.sharedPlaybackStatus.fence.generation))
      )
        return;

      const sounding = status.audition?.sounding;
      const previousRun = state.sharedPlaybackStatus?.audition?.sounding;
      const local = state.localAuditionAttempt;
      const ownSounding =
        sounding && local?.callerId === sounding.callerId && local.attemptId === sounding.attemptId;
      const sameRun =
        sounding &&
        previousRun &&
        sounding.runToken === previousRun.runToken &&
        fence?.generation === state.sharedPlaybackStatus?.fence?.generation;
      const active = isSharedPlaybackActive(status);
      const wasActive = isSharedPlaybackActive(state.sharedPlaybackStatus);
      const pending = status.audition?.pending;
      const ownPending =
        pending && local?.callerId === pending.callerId && local.attemptId === pending.attemptId;
      const clearSettledAttempt = !local?.exclusive && local?.accepted && !ownPending;
      if (
        sounding &&
        (!sameRun || (!state.isAuditioning && state.lifecycle.phase !== 'stopping'))
      ) {
        const ownership = {
          owner: (ownSounding ? local.owner : sameRun ? state.auditionOwner : null) ?? {},
          librarySessionId:
            'librarySessionId' in sounding.target ? sounding.target.librarySessionId : null,
        };
        const auditionLifecycle: PlaybackLifecyclePlaying = {
          phase: 'playing',
          attemptId: ++nextAttemptIdentity,
          mode: 'audition',
          message: 'Auditioning selected ScoreObjects',
          audition: ownership,
          transportAnchor: null,
          followApplied: false,
        };
        retireRuntimeScoreSession(state.runtimeScoreStatus);
        set({
          lifecycle: auditionLifecycle,
          ...projectPlaybackLifecycle(auditionLifecycle),
          runtimeScoreStatus: null,
          runtimeControlPending: null,
          runtimeControlError: null,
          clock: null,
          display: IDLE_PLAYBACK_DISPLAY,
          sharedPlaybackStatus: status,
          ...((ownSounding || clearSettledAttempt) && { localAuditionAttempt: null }),
        });
        return;
      }
      if (active && (!wasActive || (previousRun && !sounding)))
        state.setStatus({ status: 'playing', auditioning: false });
      if (!active && wasActive)
        state.setStatus({
          status: status.readiness === 'failed' ? 'error' : 'stopped',
          message: status.reason,
        });
      set({
        sharedPlaybackStatus: status,
        ...(clearSettledAttempt && { localAuditionAttempt: null }),
        ...(active && { clock: null, display: IDLE_PLAYBACK_DISPLAY }),
      });
    },

    controlSharedPlayback: async (type) => {
      const status = get().sharedPlaybackStatus;
      if (!status?.fence) return;
      if (status.audition?.sounding) {
        if (type !== 'join-score') return;
      } else if (!status.available || status.readiness !== 'ready') return;
      beginTransportIntent();
      const fence = status.fence;
      try {
        await requestSharedPlayback(fence, { type });
      } catch (error) {
        if (isCurrentSharedRun(fence)) {
          const title =
            type === 'join-score'
              ? 'Could not join Score'
              : type === 'pause'
                ? 'Could not pause playback'
                : 'Could not resume playback';
          toast.error(title, {
            description: error instanceof Error ? error.message : String(error),
          });
        }
      }
    },

    acceptRuntimeScoreStatus: (status) => {
      const state = get();
      const current = state.runtimeScoreStatus;
      if (
        status.sequence <= lastRuntimeStatusSequence ||
        (status.path === 'runtime' && current && status.sessionId < current.sessionId) ||
        (status.path === 'runtime' && status.sessionId <= retiredRuntimeSession) ||
        (status.documentId && status.documentId !== getProjectDocumentId())
      )
        return;

      lastRuntimeStatusSequence = status.sequence;
      if (status.path === 'static') {
        retireRuntimeScoreSession(current);
        set({ runtimeScoreStatus: status, runtimeControlPending: null, runtimeControlError: null });
        return;
      }

      const { transport } = status;
      const terminal = isTerminalRuntimeScoreTransport(transport);
      const pending = state.runtimeControlPending;
      const appliedOrObsolete =
        Boolean(status.controlFailure) ||
        !pending ||
        pending.sessionId !== status.sessionId ||
        terminal ||
        (pending.type === 'pause' && transport === 'paused') ||
        (pending.type === 'resume' && transport === 'playing');
      if (terminal) retireRuntimeScoreSession(status);
      set({
        runtimeScoreStatus: status,
        runtimeControlPending: appliedOrObsolete ? null : pending,
        runtimeControlError:
          status.controlFailure ??
          (current?.path === 'runtime' &&
          current.sessionId === status.sessionId &&
          !current.controlFailure
            ? state.runtimeControlError
            : null),
        clock: null,
      });

      if (!state.isAuditioning) {
        if (terminal) {
          preserveRuntimeStatusOnTerminalSetStatus = true;
          try {
            state.setStatus({
              status: 'stopped',
              message: transport === 'completed' ? 'Runtime Score playback completed.' : undefined,
            });
          } finally {
            preserveRuntimeStatusOnTerminalSetStatus = false;
          }
        } else if (transport === 'starting') {
          if (state.status !== 'starting' && state.status !== 'stopping')
            state.setStatus({ status: 'starting' });
        } else if (state.status !== 'playing' && state.status !== 'stopping') {
          state.setStatus({ status: 'playing' });
        }
      }
    },

    controlRuntimeScore: async (type, positionBeat) => {
      if (type === 'seek') {
        if (positionBeat !== undefined) {
          await dispatchRuntimeSeekControl(positionBeat);
        }
        return;
      }
      await dispatchRuntimeTransportControl(type);
    },

    seekRuntimeScore: async (positionBeat) => {
      await dispatchRuntimeSeekControl(positionBeat);
    },

    acceptPlaybackClock: (snapshot) => {
      set((state) => {
        if (
          isPlaybackLifecycleTerminal(state.lifecycle) ||
          state.runtimeScoreStatus?.path === 'runtime' ||
          isSharedPlaybackActive(state.sharedPlaybackStatus)
        ) {
          return state;
        }

        if (snapshot.sessionId <= retiredSessionWatermark) {
          return state;
        }

        const currentClock = state.clock;

        if (currentClock && currentClock.sessionId === snapshot.sessionId) {
          if (snapshot.sequence < currentClock.sequence) {
            return state;
          }
        }

        if (currentClock && snapshot.sessionId < currentClock.sessionId) {
          return state;
        }

        if (currentClock && snapshot.sessionId > currentClock.sessionId) {
          retiredSessionWatermark = Math.max(retiredSessionWatermark, currentClock.sessionId);
        }

        const isSameSession =
          currentClock !== null && currentClock.sessionId === snapshot.sessionId;
        const sampleRate = snapshot.sampleRate ?? (isSameSession ? currentClock.sampleRate : null);
        const ksmps = snapshot.ksmps ?? (isSameSession ? currentClock.ksmps : null);
        const receivedAtMs = Date.now();
        const nextClock: PlaybackClockState = {
          sessionId: snapshot.sessionId,
          sampleFrames: snapshot.sampleFrames,
          sequence: snapshot.sequence,
          sampleRate,
          ksmps,
          receivedAtMs,
        };

        return {
          clock: nextClock,
          display: derivePlaybackDisplayState(nextClock, receivedAtMs),
        };
      });
    },

    toggleFollowPlayback: () => {
      get().setFollowPlaybackEnabled(!get().followPlayback);
    },

    setFollowPlaybackEnabled: (enabled) => {
      const previousSaved = get().savedFollowPlayback;
      set({ followPlayback: enabled, savedFollowPlayback: enabled });
      mirrorFollowState(enabled);

      const updatePreferences = window.blueAPI?.updatePlaybackPreferences;
      if (!updatePreferences) return;

      void updatePreferences({ followPlayback: enabled })
        .then((result) => {
          if (!result?.ok && get().savedFollowPlayback === enabled) {
            set({ savedFollowPlayback: previousSaved });
          }
        })
        .catch(() => {
          if (get().savedFollowPlayback === enabled) {
            set({ savedFollowPlayback: previousSaved });
          }
        });
    },

    applyResolvedFollowPlayback: (enabled) => {
      set({ followPlayback: enabled, savedFollowPlayback: enabled });
    },

    suspendFollowForSession: () => {
      const state = get();
      if (!state.isPlaying || !state.followPlayback) return;
      set({ followPlayback: false });
      mirrorFollowState(false);
    },

    restoreFollowFromSaved: () => {
      restoreFollowFromSaved(get(), set);
    },

    toggleFollowPlaybackOnStart: () => {
      const previous = get().followPlaybackOnStart;
      const next = !previous;
      set({ followPlaybackOnStart: next });

      const updatePreferences = window.blueAPI?.updatePlaybackPreferences;
      if (!updatePreferences) return;

      void updatePreferences({ followPlaybackOnStart: next })
        .then((result) => {
          if (!result?.ok && get().followPlaybackOnStart === next) {
            set({ followPlaybackOnStart: previous });
          }
        })
        .catch(() => {
          if (get().followPlaybackOnStart === next) {
            set({ followPlaybackOnStart: previous });
          }
        });
    },

    applyResolvedFollowPlaybackOnStart: (enabled) => {
      set({ followPlaybackOnStart: enabled });
    },

    applyResolvedPlaybackFps: (fps) => {
      const playbackFps = normalizePlaybackFps(fps);
      if (get().playbackFps !== playbackFps) set({ playbackFps });
    },

    hydrateFromProgramSettings: (settings) => {
      const savedFollowPlayback = settings.playback.followPlayback;
      const playbackFps = normalizePlaybackFps(settings.playback.playbackFps);
      set({
        followPlayback: savedFollowPlayback,
        savedFollowPlayback,
        followPlaybackOnStart: settings.playback.followPlaybackOnStart,
        playbackFps,
        latencyCorrection: settings.playback.playbackLatencyCorrection,
      });
    },

    tickDisplay: () => {
      const state = get();
      const { clock, latencyCorrection } = state;
      if (!clock) return;
      const raw = derivePlaybackDisplayState(clock, Date.now());
      if (latencyCorrection !== 0 && raw.source !== 'idle-anchor') {
        const sampleRate = clock.sampleRate && clock.sampleRate > 0 ? clock.sampleRate : null;
        if (sampleRate) {
          const correctedFrames = Math.max(0, raw.sampleFrames - latencyCorrection * sampleRate);
          raw.sampleFrames = correctedFrames;
          raw.elapsedSeconds = correctedFrames / sampleRate;
        }
      }
      const prev = state.display;
      if (
        prev.source === raw.source &&
        Math.abs(prev.sampleFrames - raw.sampleFrames) < 1 &&
        Math.abs(prev.elapsedSeconds - raw.elapsedSeconds) < 0.001
      ) {
        return;
      }
      set({ display: raw });
    },

    reset: () => {
      beginTransportIntent();
      pendingStop = undefined;
      const {
        savedFollowPlayback,
        followPlayback,
        followPlaybackOnStart,
        playbackFps,
        runtimeScoreStatus,
      } = get();
      retireRuntimeScoreSession(runtimeScoreStatus);
      const idleLifecycle = transitionPlaybackLifecycle(get().lifecycle, {
        type: 'reset-requested',
      });
      set({
        lifecycle: idleLifecycle,
        ...projectPlaybackLifecycle(idleLifecycle),
        followPlayback: savedFollowPlayback,
        savedFollowPlayback,
        followPlaybackOnStart,
        playbackFps,
        latencyCorrection: 0,
        runtimeScoreStatus: null,
        sharedPlaybackStatus: null,
        localAuditionAttempt: null,
        runtimeControlPending: null,
        runtimeControlError: null,
        clock: null,
        display: IDLE_PLAYBACK_DISPLAY,
      });
      if (followPlayback !== savedFollowPlayback) {
        mirrorFollowState(savedFollowPlayback);
      }
    },
  };
});
