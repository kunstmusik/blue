import { liveStatus } from '../../shared/blue-live-status';
import { useBlueLiveStore } from '../stores/blue-live-store';
import { useSyncExternalStore } from 'react';
import type {
  ClipPlaybackResult,
  SharedPlaybackFence,
  SharedPlaybackIntent,
  SharedPlaybackStatus,
  StandaloneClipLaunchRetry,
} from '../../shared/clip-playback';

const subscriptions = new Set<() => void>();
let current: SharedPlaybackStatus | null = null;
let detach: (() => void) | undefined;
let generation = 0;
let applyStatus: ((status: SharedPlaybackStatus) => void) | undefined;

function subscribe(notify: () => void) {
  subscriptions.add(notify);
  if (subscriptions.size === 1) {
    const attachment = ++generation;
    const apply = (next: SharedPlaybackStatus) => {
      if (
        generation !== attachment ||
        (current && BigInt(next.sequence) <= BigInt(current.sequence))
      )
        return;
      current = next;
      // A detached workbench can attach after the ready transition.
      if (next.inputReady !== undefined)
        useBlueLiveStore.getState().setStatusFromSnapshot(liveStatus(next));
      for (const listener of subscriptions) listener();
    };
    detach = window.blueAPI?.onSharedPlaybackStatus?.(apply);
    applyStatus = apply;
    void window.blueAPI?.getSharedPlaybackStatus?.().then(apply, () => {});
  }
  return () => {
    subscriptions.delete(notify);
    if (subscriptions.size) return;
    generation++;
    detach?.();
    detach = undefined;
    applyStatus = undefined;
    current = null;
  };
}

export function useSharedPlaybackStatus(): SharedPlaybackStatus | null {
  return useSyncExternalStore(
    subscribe,
    () => current,
    () => null,
  );
}

export function getSharedPlaybackStatusSnapshot(): SharedPlaybackStatus | null {
  return current;
}

export type SharedPlaybackAction<T = SharedPlaybackIntent> = T extends SharedPlaybackIntent
  ? Omit<T, keyof SharedPlaybackFence>
  : never;

export interface ClipLaunchTarget {
  sceneId: string;
  clipId?: string;
}

export function clipLaunchAddress(
  owner: Pick<SharedPlaybackFence, 'documentId' | 'sessionId'>,
  target: ClipLaunchTarget,
): string {
  return JSON.stringify([owner.documentId, owner.sessionId, target.sceneId, target.clipId]);
}

// Keep an address only while its shared requests are awaiting a result.
const pendingClipLaunches = new Map<string, { inFlight: number; standaloneStarts: number }>();

export function supersedeSharedClipLaunch(
  owner: Pick<SharedPlaybackFence, 'documentId' | 'sessionId'>,
  target: ClipLaunchTarget,
): void {
  const pending = pendingClipLaunches.get(clipLaunchAddress(owner, target));
  if (pending) pending.standaloneStarts++;
}

export class ClipPlaybackError extends Error {
  constructor(readonly failure: Extract<ClipPlaybackResult, { ok: false }>) {
    super(failure.reason);
  }
}

export class StandaloneClipLaunchError extends Error {
  constructor(
    message: string,
    readonly retry: StandaloneClipLaunchRetry,
    readonly launch: Extract<SharedPlaybackAction, { type: 'launch' }>,
    readonly superseded: boolean,
  ) {
    super(message);
  }
}

export async function requestSharedPlayback(
  fence: SharedPlaybackFence,
  action: SharedPlaybackAction,
): Promise<void> {
  const address = action.type === 'launch' ? clipLaunchAddress(fence, action) : null;
  const pending = address
    ? (pendingClipLaunches.get(address) ?? { inFlight: 0, standaloneStarts: 0 })
    : undefined;
  const standaloneStarts = pending?.standaloneStarts;
  if (address && pending) {
    pending.inFlight++;
    pendingClipLaunches.set(address, pending);
  }
  try {
    const result = await window.blueAPI.requestSharedPlayback?.({ ...fence, ...action });
    if (!result?.ok) {
      if (result?.standaloneRetry && action.type === 'launch') {
        applyStatus?.(result.standaloneRetry.status);
        throw new StandaloneClipLaunchError(
          result.reason,
          result.standaloneRetry,
          action,
          pending?.standaloneStarts !== standaloneStarts,
        );
      }
      if (result) throw new ClipPlaybackError(result);
      throw new Error('Shared project audio is unavailable.');
    }
    const accept = applyStatus;
    if (accept) void window.blueAPI.getSharedPlaybackStatus?.().then(accept, () => {});
  } finally {
    if (address && pending) {
      pending.inFlight--;
      if (pending.inFlight === 0) pendingClipLaunches.delete(address);
    }
  }
}
