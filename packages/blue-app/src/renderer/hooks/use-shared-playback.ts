import { useSyncExternalStore } from 'react';
import type {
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

export class StandaloneClipLaunchError extends Error {
  constructor(
    message: string,
    readonly retry: StandaloneClipLaunchRetry,
    readonly launch: Extract<SharedPlaybackAction, { type: 'launch' }>,
  ) {
    super(message);
  }
}

export async function requestSharedPlayback(
  fence: SharedPlaybackFence,
  action: SharedPlaybackAction,
): Promise<void> {
  const result = await window.blueAPI.requestSharedPlayback?.({ ...fence, ...action });
  if (!result?.ok) {
    if (result?.standaloneRetry && action.type === 'launch') {
      applyStatus?.(result.standaloneRetry.status);
      throw new StandaloneClipLaunchError(result.reason, result.standaloneRetry, action);
    }
    throw new Error(result?.reason ?? 'Shared project audio is unavailable.');
  }
  const accept = applyStatus;
  if (accept) void window.blueAPI.getSharedPlaybackStatus?.().then(accept, () => {});
}
