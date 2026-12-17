import { useCallback, useMemo, useSyncExternalStore } from 'react';
import type {
  ClipInstanceFeedbackStatus,
  ClipPendingStopStatus,
  ClipPlaybackRequest,
  ClipPlaybackStatus,
  ClipPlaybackTimingMode,
  ClipPlaybackTimingStatus,
  ClipSceneFeedbackStatus,
  SharedPlaybackStatus,
} from '../../../../../shared/clip-playback';
import { useProjectStore } from '../../../../stores/project-store';
import { captureClipsContext, type ClipsContext } from './clip-commands';
import {
  dismissStandaloneClipRetry,
  handleStandaloneClipLaunchError,
} from './clip-launch-feedback';
import {
  ClipPlaybackError,
  AUDITION_CLIP_LAUNCH_REASON,
  getSharedPlaybackStatusSnapshot,
  requestSharedPlayback,
  supersedeSharedClipLaunch,
  useSharedPlaybackStatus,
} from '../../../../hooks/use-shared-playback';

const EMPTY_PENDING_STOPS: readonly ClipPendingStopStatus[] = [];
const EMPTY_INSTANCES: readonly ClipInstanceFeedbackStatus[] = [];
const STALE_OBSERVATION_MS = 500;

const statusListeners = new Set<() => void>();
let statusSnapshot: ClipPlaybackStatus | null = null;
let attachGeneration = 0;
let readGeneration = 0;
let unsubscribePush: (() => void) | undefined;
let unsubscribeProject: (() => void) | undefined;
let activeDocumentId: string | null = null;
let activeSessionId = 0;
let staleByTimeout = false;
let staleTimer: ReturnType<typeof setTimeout> | null = null;

interface HostClockSnapshot {
  readonly nowMs: number;
  readonly visible: boolean;
  readonly resumedAtMs: number | null;
}

interface HostWindowClock {
  readonly win: Window;
  readonly listeners: Set<() => void>;
  rafId: number | null;
  resumedAtMs: number | null;
  snapshot: HostClockSnapshot;
  cleanupVisibility: (() => void) | null;
}

const hostClocks = new Map<Window, HostWindowClock>();

function hostNow(win: Window): number {
  return win.performance.timeOrigin + win.performance.now();
}

function clearStaleTimer() {
  if (staleTimer !== null) {
    globalThis.clearTimeout(staleTimer);
    staleTimer = null;
  }
}

function isHiddenWindow(win: Window): boolean {
  return win.document?.visibilityState === 'hidden';
}

function hasAnimatableInstances(status: ClipPlaybackStatus | null): boolean {
  if (
    !status ||
    status.performanceId === null ||
    status.timing?.mode !== 'precise' ||
    !status.instances?.length
  ) {
    return false;
  }
  return status.instances.some(
    (instance) =>
      instance.state === 'active' &&
      instance.phaseFrames !== undefined &&
      instance.cycleFrames !== undefined &&
      instance.cycleFrames > 0,
  );
}

function readHostClock(clock: HostWindowClock): HostClockSnapshot {
  return {
    nowMs: hostNow(clock.win),
    visible: !isHiddenWindow(clock.win) && !clock.win.closed,
    resumedAtMs: clock.resumedAtMs,
  };
}

function notifyHostClock(clock: HostWindowClock) {
  clock.snapshot = readHostClock(clock);
  for (const listener of clock.listeners) listener();
}

function stopHostClockRaf(clock: HostWindowClock) {
  if (clock.rafId !== null) {
    clock.win.cancelAnimationFrame?.(clock.rafId);
    clock.rafId = null;
  }
}

function shouldAnimateHostClock(clock: HostWindowClock): boolean {
  const observation = statusSnapshot?.timing;
  return (
    clock.listeners.size > 0 &&
    observation !== undefined &&
    clock.snapshot.visible &&
    (clock.resumedAtMs === null || observation.observedAtMonotonicMs > clock.resumedAtMs) &&
    !staleByTimeout &&
    hasAnimatableInstances(statusSnapshot)
  );
}

function syncHostClock(clock: HostWindowClock) {
  if (shouldAnimateHostClock(clock)) {
    if (clock.rafId !== null || typeof clock.win.requestAnimationFrame !== 'function') return;
    const tick = () => {
      clock.rafId = null;
      if (!shouldAnimateHostClock(clock)) return;
      const observation = statusSnapshot?.timing;
      if (
        observation &&
        hostNow(clock.win) - observation.observedAtMonotonicMs >= STALE_OBSERVATION_MS
      ) {
        markTimedOutStale();
        return;
      }
      notifyHostClock(clock);
      if (shouldAnimateHostClock(clock)) {
        clock.rafId = clock.win.requestAnimationFrame(tick);
      }
    };
    clock.rafId = clock.win.requestAnimationFrame(tick);
  } else {
    stopHostClockRaf(clock);
  }
}

function markTimedOutStale() {
  if (staleByTimeout) return;
  staleByTimeout = true;
  clearStaleTimer();
  for (const clock of hostClocks.values()) {
    stopHostClockRaf(clock);
    notifyHostClock(clock);
  }
  notifyStatusListeners();
}

function scheduleStaleTimer(sequence: number, remainingMs: number) {
  staleTimer = globalThis.setTimeout(() => {
    staleTimer = null;
    if (
      statusSnapshot &&
      statusSnapshot.sequence === sequence &&
      statusSnapshot.performanceId !== null &&
      statusSnapshot.timing?.mode === 'precise'
    ) {
      markTimedOutStale();
    }
  }, remainingMs);
}

function getOrCreateHostClock(win: Window): HostWindowClock {
  let clock = hostClocks.get(win);
  if (clock) return clock;
  const created: HostWindowClock = {
    win,
    listeners: new Set(),
    rafId: null,
    resumedAtMs: null,
    snapshot: NULL_HOST_CLOCK_SNAPSHOT,
    cleanupVisibility: null,
  };
  created.snapshot = readHostClock(created);
  const onVisibilityChange = () => {
    if (!isHiddenWindow(win)) created.resumedAtMs = hostNow(win);
    stopHostClockRaf(created);
    notifyHostClock(created);
  };
  win.document?.addEventListener('visibilitychange', onVisibilityChange);
  created.cleanupVisibility = () =>
    win.document?.removeEventListener('visibilitychange', onVisibilityChange);
  hostClocks.set(win, created);
  return created;
}

function notifyStatusListeners() {
  for (const listener of statusListeners) listener();
}

function isStatusForProject(
  status: ClipPlaybackStatus,
  documentId: string | null,
  sessionId: number,
): boolean {
  return (
    status.sessionId === sessionId &&
    (status.documentId === null || status.documentId === documentId)
  );
}

function resetClocksForProjectChange() {
  clearStaleTimer();
  staleByTimeout = false;
  for (const clock of hostClocks.values()) {
    stopHostClockRaf(clock);
    notifyHostClock(clock);
  }
}

function applyStatus(next: ClipPlaybackStatus, generation: number) {
  if (generation !== attachGeneration) return;
  const { documentId, sessionId } = useProjectStore.getState();
  if (!isStatusForProject(next, documentId, sessionId)) return;

  if (statusSnapshot && !isStatusForProject(statusSnapshot, documentId, sessionId)) {
    statusSnapshot = null;
  }
  if (statusSnapshot && next.sequence <= statusSnapshot.sequence) return;
  const prior = statusSnapshot?.timing;
  if (
    next.performanceId !== null &&
    next.performanceId === statusSnapshot?.performanceId &&
    (prior?.mode === 'precise' || prior?.mode === 'stale') &&
    next.timing?.mode === 'precise'
  ) {
    if (next.timing.observationFrame < prior.observationFrame) return;
    // A repeated render frame may carry status changes without advancing the native clock.
    if (next.timing.observationFrame === prior.observationFrame) {
      next = { ...next, timing: prior };
    }
  }

  statusSnapshot = next;
  clearStaleTimer();
  staleByTimeout = false;
  if (next.performanceId !== null && next.timing?.mode === 'precise') {
    const ageMs = Math.max(0, hostNow(window) - next.timing.observedAtMonotonicMs);
    const remainingMs = STALE_OBSERVATION_MS - ageMs;
    staleByTimeout = remainingMs <= 0;
    if (!staleByTimeout) scheduleStaleTimer(next.sequence, remainingMs);
  }
  for (const clock of hostClocks.values()) {
    notifyHostClock(clock);
    syncHostClock(clock);
  }
  notifyStatusListeners();
}

function attach() {
  const generation = ++attachGeneration;
  const readGen = ++readGeneration;
  const { documentId, sessionId } = useProjectStore.getState();
  activeDocumentId = documentId;
  activeSessionId = sessionId;
  statusSnapshot = null;
  staleByTimeout = false;
  clearStaleTimer();

  unsubscribeProject = useProjectStore.subscribe((state) => {
    if (state.documentId === activeDocumentId && state.sessionId === activeSessionId) return;
    activeDocumentId = state.documentId;
    activeSessionId = state.sessionId;
    readGeneration++;
    resetClocksForProjectChange();
    if (statusSnapshot !== null) {
      statusSnapshot = null;
      notifyStatusListeners();
    }
  });

  // Subscribe before the initial read so no transition between read and push is lost.
  unsubscribePush = window.blueAPI?.onClipPlaybackStatus?.((next) => {
    applyStatus(next, generation);
  });
  void window.blueAPI
    ?.getClipPlaybackStatus?.()
    .then((next) => {
      if (readGen === readGeneration) applyStatus(next, generation);
    })
    .catch(() => {});
}

function detach() {
  attachGeneration++;
  readGeneration++;
  clearStaleTimer();
  staleByTimeout = false;
  unsubscribePush?.();
  unsubscribePush = undefined;
  unsubscribeProject?.();
  unsubscribeProject = undefined;
  statusSnapshot = null;
  activeDocumentId = null;
  activeSessionId = 0;
  for (const clock of hostClocks.values()) {
    stopHostClockRaf(clock);
  }
}

function subscribeStatus(listener: () => void) {
  const wasEmpty = statusListeners.size === 0;
  statusListeners.add(listener);
  if (wasEmpty) attach();
  return () => {
    statusListeners.delete(listener);
    if (statusListeners.size === 0) detach();
  };
}

interface StoreStatusSnapshot {
  readonly status: ClipPlaybackStatus | null;
  readonly staleByTimeout: boolean;
}

let cachedStoreSnapshot: StoreStatusSnapshot = { status: null, staleByTimeout: false };

function getStoreStatusSnapshot(): StoreStatusSnapshot {
  if (
    cachedStoreSnapshot.status !== statusSnapshot ||
    cachedStoreSnapshot.staleByTimeout !== staleByTimeout
  ) {
    cachedStoreSnapshot = { status: statusSnapshot, staleByTimeout };
  }
  return cachedStoreSnapshot;
}

export type ClipPlaybackAction =
  | { type: 'launch-scene'; sceneId: string }
  | {
      type: 'launch-clip' | 'stop-clip' | 'cancel-launch';
      sceneId: string;
      clipId: string;
    }
  | { type: 'stop-track'; groupId: string; trackId: string }
  | { type: 'stop-all' }
  | {
      type: 'cancel-track-stop';
      groupId: string;
      trackId: string;
      instanceId: string;
      stopRevision: string;
    };

export function observedClipPerformanceId(context: ClipsContext) {
  return statusSnapshot && isStatusForProject(statusSnapshot, context.documentId, context.sessionId)
    ? statusSnapshot.performanceId
    : undefined;
}

export function handleClipLaunchFailure(error: unknown): boolean {
  return handleStandaloneClipLaunchError(error, statusSnapshot);
}

export async function requestClipPlayback(
  action: ClipPlaybackAction,
  context: ClipsContext,
  performanceId: string | null | undefined,
) {
  let command: ClipPlaybackRequest;
  if (action.type === 'cancel-track-stop') {
    if (!performanceId) return;
    command = { ...context, performanceId, ...action };
  } else if (action.type === 'stop-track' || action.type === 'stop-all') {
    command = { ...context, performanceId: performanceId ?? null, ...action };
  } else {
    command = {
      ...context,
      ...(performanceId !== undefined ? { performanceId } : {}),
      ...action,
    };
  }
  if (command.type === 'launch-clip' || command.type === 'launch-scene') {
    const audio = getSharedPlaybackStatusSnapshot();
    if (
      audio?.audition?.sounding &&
      audio.fence?.documentId === context.documentId &&
      audio.fence.sessionId === context.sessionId
    ) {
      throw new Error(AUDITION_CLIP_LAUNCH_REASON);
    }
    supersedeSharedClipLaunch(context, command);
    dismissStandaloneClipRetry(context, command);
  }
  const result = await window.blueAPI.requestClipPlayback(command);
  if (!result.ok) throw new ClipPlaybackError(result);
}

async function requestBinPlayback(
  action: { type: 'launch-clip' | 'stop-clip'; sceneId: string; clipId: string },
  trackId: string,
  observedShared: SharedPlaybackStatus | null,
) {
  const context = captureClipsContext();
  if (!context) throw new Error('Open a project to launch clips.');
  const standalone = observedClipPerformanceId(context);
  const shared =
    observedShared ?? (action.type === 'launch-clip' ? getSharedPlaybackStatusSnapshot() : null);
  const fence = shared?.fence;
  if (
    observedShared?.fence &&
    (fence?.documentId !== context.documentId || fence.sessionId !== context.sessionId)
  ) {
    throw new Error('The project changed. Use the current playback controls.');
  }
  if (
    shared?.available &&
    shared.readiness !== 'failed' &&
    fence?.documentId === context.documentId &&
    fence.sessionId === context.sessionId &&
    (!standalone || shared.readiness === 'ready')
  ) {
    if (fence.documentRevision !== context.revision) {
      throw new Error('The project changed. Use the current playback controls.');
    }
    if (action.type === 'launch-clip') {
      return requestSharedPlayback(fence, {
        type: 'launch',
        sceneId: action.sceneId,
        clipId: action.clipId,
      });
    }
    const active = shared.tracks.find(
      (track) =>
        track.trackId === trackId &&
        track.source === 'clip' &&
        track.sceneId === action.sceneId &&
        track.clipId === action.clipId,
    );
    if (!active?.instanceId) throw new Error('That Clip instance is no longer playing.');
    return requestSharedPlayback(fence, {
      type: 'stop-clip',
      trackId,
      clipId: action.clipId,
      instanceId: active.instanceId,
    });
  }
  await requestClipPlayback(action, context, standalone);
}

const launchClip = (
  sceneId: string,
  clipId: string,
  trackId: string,
  shared: SharedPlaybackStatus | null,
) => requestBinPlayback({ type: 'launch-clip', sceneId, clipId }, trackId, shared);
const stopClip = (
  sceneId: string,
  clipId: string,
  trackId: string,
  shared: SharedPlaybackStatus | null,
) => requestBinPlayback({ type: 'stop-clip', sceneId, clipId }, trackId, shared);

/** Project an active clip instance's output phase clamped at stopFrame, wrap, or one-shot end. */
export function projectClipInstancePhase(
  instance: Pick<ClipInstanceFeedbackStatus, 'state' | 'phaseFrames' | 'cycleFrames' | 'stopFrame'>,
  timing: Pick<ClipPlaybackTimingStatus, 'mode' | 'sampleRate' | 'observationFrame'> | undefined,
  elapsedSeconds: number,
): number | null {
  if (
    instance.state !== 'active' ||
    !timing ||
    timing.mode !== 'precise' ||
    !Number.isFinite(timing.sampleRate) ||
    timing.sampleRate <= 0 ||
    instance.phaseFrames === undefined ||
    instance.cycleFrames === undefined ||
    instance.cycleFrames <= 0 ||
    !Number.isFinite(elapsedSeconds)
  ) {
    return null;
  }
  const safeElapsed = Math.max(0, elapsedSeconds);
  let projected = instance.phaseFrames + safeElapsed * timing.sampleRate;
  if (instance.stopFrame !== undefined) {
    const framesUntilStop = Math.max(0, instance.stopFrame - timing.observationFrame);
    projected = Math.min(projected, instance.phaseFrames + framesUntilStop);
  }
  return Math.max(0, Math.min(projected, instance.cycleFrames - 1));
}

const NULL_HOST_CLOCK_SNAPSHOT: HostClockSnapshot = {
  nowMs: 0,
  visible: false,
  resumedAtMs: null,
};

/**
 * Subscribe to the single shared host-window rAF loop only while `enabled` is true.
 * Returns the bounded output phase in frames for one active clip instance.
 */
export function useClipInstancePhase(
  instance: ClipInstanceFeedbackStatus | null | undefined,
  timing: ClipPlaybackTimingStatus | undefined,
  timingMode: ClipPlaybackTimingMode | undefined,
  hostDocument: Document | null | undefined,
  holdStale = false,
): number | null {
  const hostWin = hostDocument?.defaultView ?? (typeof window !== 'undefined' ? window : null);
  const enabled =
    hostWin !== null &&
    instance?.state === 'active' &&
    instance.phaseFrames !== undefined &&
    instance.cycleFrames !== undefined &&
    instance.cycleFrames > 0;

  const subscribeClock = useCallback(
    (listener: () => void) => {
      if (!enabled || !hostWin) return () => {};
      const clock = getOrCreateHostClock(hostWin);
      clock.listeners.add(listener);
      syncHostClock(clock);
      return () => {
        clock.listeners.delete(listener);
        if (clock.listeners.size === 0) {
          stopHostClockRaf(clock);
          clock.cleanupVisibility?.();
          hostClocks.delete(hostWin);
        } else {
          syncHostClock(clock);
        }
      };
    },
    [enabled, hostWin],
  );

  const getClockSnapshot = useCallback(
    () =>
      enabled && hostWin
        ? (hostClocks.get(hostWin)?.snapshot ?? NULL_HOST_CLOCK_SNAPSHOT)
        : NULL_HOST_CLOCK_SNAPSHOT,
    [enabled, hostWin],
  );

  const clockSnapshot = useSyncExternalStore(
    subscribeClock,
    getClockSnapshot,
    () => NULL_HOST_CLOCK_SNAPSHOT,
  );

  if (
    !instance ||
    instance.state !== 'active' ||
    !timing ||
    !clockSnapshot.visible ||
    (clockSnapshot.resumedAtMs !== null &&
      timing.observedAtMonotonicMs <= clockSnapshot.resumedAtMs)
  )
    return null;
  if (timingMode === 'stale') {
    return holdStale ? (instance.phaseFrames ?? null) : null;
  }
  if (timingMode !== 'precise' || timing.mode !== 'precise') {
    return null;
  }
  const elapsedSeconds = (clockSnapshot.nowMs - timing.observedAtMonotonicMs) / 1000;
  if (elapsedSeconds >= STALE_OBSERVATION_MS / 1000) return null;
  return projectClipInstancePhase(instance, timing, elapsedSeconds);
}

export function useClipPlayback() {
  const { status, staleByTimeout: timedOut } = useSyncExternalStore(
    subscribeStatus,
    getStoreStatusSnapshot,
    getStoreStatusSnapshot,
  );
  const documentId = useProjectStore((s) => s.documentId);
  const sessionId = useProjectStore((s) => s.sessionId);
  const sharedStatus = useSharedPlaybackStatus();
  const shared =
    sharedStatus?.available &&
    sharedStatus.fence?.documentId === documentId &&
    sharedStatus.fence.sessionId === sessionId
      ? sharedStatus
      : null;
  const auditioning =
    !!sharedStatus?.audition?.sounding &&
    sharedStatus.fence?.documentId === documentId &&
    sharedStatus.fence.sessionId === sessionId;
  const liveShared = shared?.readiness === 'ready' && !auditioning ? shared : null;
  // The two transports have different instance identities and clock domains.
  const current =
    !auditioning &&
    !liveShared &&
    status &&
    status.sessionId === sessionId &&
    status.documentId === documentId
      ? status
      : null;
  const playingClipIds = useMemo(
    () =>
      new Set(
        liveShared?.tracks.flatMap(({ clipId }) => (clipId ? [clipId] : [])) ??
          current?.playingClipIds,
      ),
    [current?.playingClipIds, liveShared?.tracks],
  );
  const queuedClipIds = useMemo(
    () =>
      new Set(
        liveShared?.tracks.flatMap(({ pending }) => (pending?.clipId ? [pending.clipId] : [])) ??
          current?.queuedClipIds,
      ),
    [current?.queuedClipIds, liveShared?.tracks],
  );
  const pendingStops = useMemo(
    () => current?.pendingStops ?? EMPTY_PENDING_STOPS,
    [current?.pendingStops],
  );
  const instances = useMemo(() => current?.instances ?? EMPTY_INSTANCES, [current?.instances]);
  const timingMode: ClipPlaybackTimingMode | undefined = liveShared
    ? liveShared.tracks.some((track) => track.source === 'clip')
      ? 'unavailable'
      : undefined
    : current?.timing && timedOut && current.timing.mode === 'precise'
      ? 'stale'
      : current?.timing?.mode;
  const timing: ClipPlaybackTimingStatus | undefined = useMemo(
    () =>
      current?.timing
        ? timingMode && timingMode !== current.timing.mode
          ? {
              ...current.timing,
              mode: timingMode,
              reason: 'No fresh playback timing observation arrived within 500 ms.',
            }
          : current.timing
        : undefined,
    [current?.timing, timingMode],
  );
  const sceneFeedback = useMemo<ClipSceneFeedbackStatus | undefined>(() => {
    if (!liveShared) return current?.sceneFeedback;
    const contributingSceneIds = [
      ...new Set(liveShared.tracks.flatMap(({ sceneId }) => (sceneId ? [sceneId] : []))),
    ];
    const mode =
      contributingSceneIds.length === 0
        ? 'silent'
        : contributingSceneIds.length === 1
          ? 'single'
          : 'mixed';
    return { mode, contributingSceneIds };
  }, [current?.sceneFeedback, liveShared?.tracks]);

  return {
    playingClipIds,
    queuedClipIds,
    pendingStops,
    instances,
    timing,
    timingMode,
    sceneFeedback,
    shared,
    performanceId:
      status && isStatusForProject(status, documentId, sessionId) ? status.performanceId : null,
    clockRunning: liveShared
      ? liveShared.transport === 'playing'
      : (current?.clockRunning ?? false),
    preparing: shared?.readiness === 'preparing' || (current?.preparing ?? false),
    error: current?.error,
    sharedDiagnostic: auditioning ? AUDITION_CLIP_LAUNCH_REASON : shared?.reason,
    auditioning,
    launchClip,
    stopClip,
  };
}
