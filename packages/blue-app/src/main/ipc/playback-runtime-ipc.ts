import {
  isRuntimeScoreControlRequest,
  RUNTIME_SCORE_CONTROL_CHANNEL,
  type RuntimeScoreControlResult,
} from '../../shared/runtime-score-playback';
import {
  CLIP_ELIGIBILITY_CANCEL,
  CLIP_ELIGIBILITY_READ,
  CLIP_PLAYBACK_READ,
  CLIP_PLAYBACK_REQUEST,
  SHARED_PLAYBACK_READ,
  SHARED_PLAYBACK_INTENT,
  isClipEligibilityRequest,
  type ClipEligibilityRequest,
  type ClipEligibilityResult,
} from '../../shared/clip-playback';
import type { IpcMainInvokeEvent, WebContents } from 'electron';
import {
  registerIpcTransaction,
  type IpcMainEventListener,
  type IpcMainInvokeHandler,
  type IpcMainLike,
} from './ipc-registration';

export const PLAYBACK_RUNTIME_IPC_CHANNELS = [
  'toggle-play',
  'restart-playback',
  'stop-playback',
  RUNTIME_SCORE_CONTROL_CHANNEL,
  CLIP_PLAYBACK_REQUEST,
  CLIP_PLAYBACK_READ,
  SHARED_PLAYBACK_READ,
  SHARED_PLAYBACK_INTENT,
  CLIP_ELIGIBILITY_READ,
  CLIP_ELIGIBILITY_CANCEL,
  'audition-score-objects',
  'sync-audition-score-object-availability',
  'sync-follow-playback-state',
  'generate-csd-to-screen',
  'generate-realtime-csd-to-screen',
  'generate-csd-to-disk',
  'blue-live:toggle',
  'blue-live:stop',
  'blue-live:recompile',
  'blue-live:all-notes-off',
  'blue-live:trigger-note',
  'blue-live:trigger-objects',
  'blue-live:get-status',
  'engine:evaluate-code',
  'repl-console:open',
  'repl-console:evaluate',
  'repl-console:reinitialize',
  'repl-console:close',
  'javascript-runtime:reinitialize',
  'java-runtime:reinitialize',
  'java-runtime:reinitialize-jython',
  'send-bsb-realtime-control-update',
  'send-mixer-realtime-level-update',
  'send-mixer-realtime-pan-update',
  'send-effect-realtime-update',
  'render-to-disk',
  'freeze-score-objects',
  'cancel-render-operation',
] as const;

export type PlaybackRuntimeIpcChannel = (typeof PLAYBACK_RUNTIME_IPC_CHANNELS)[number];
export type PlaybackRuntimeListenerChannel =
  | 'sync-audition-score-object-availability'
  | 'sync-follow-playback-state';

export interface PlaybackRuntimeIpcOptions {
  readonly ipcMain: IpcMainLike;
  readonly handlers: Readonly<
    Record<Exclude<PlaybackRuntimeIpcChannel, PlaybackRuntimeListenerChannel>, IpcMainInvokeHandler>
  >;
  readonly listeners: Readonly<Record<PlaybackRuntimeListenerChannel, IpcMainEventListener>>;
}

function isEligibilityRequestId(id: unknown): id is string {
  return typeof id === 'string' && id.length <= 64 && id.trim().length > 0;
}

export function createClipEligibilityHandlers(
  assess: (request: ClipEligibilityRequest, signal: AbortSignal) => Promise<ClipEligibilityResult>,
) {
  const senders = new WeakMap<
    WebContents,
    {
      pending: Map<string, AbortController>;
      onDestroyed: () => void;
    }
  >();

  return {
    async read({ sender }: IpcMainInvokeEvent, request: unknown, id: unknown) {
      if (!isClipEligibilityRequest(request) || !isEligibilityRequestId(id)) {
        throw new Error('The clip eligibility request is invalid.');
      }
      let owner = senders.get(sender);
      if (!owner) {
        const pending = new Map<string, AbortController>();
        const onDestroyed = () => {
          for (const controller of pending.values()) controller.abort();
        };
        owner = { pending, onDestroyed };
        senders.set(sender, owner);
        sender.once('destroyed', onDestroyed);
      }
      if (owner.pending.has(id))
        throw new Error('The clip eligibility request is already running.');
      const controller = new AbortController();
      owner.pending.set(id, controller);
      try {
        return await assess(request, controller.signal);
      } finally {
        owner.pending.delete(id);
        if (owner.pending.size === 0) {
          sender.removeListener('destroyed', owner.onDestroyed);
          senders.delete(sender);
        }
      }
    },
    cancel({ sender }: IpcMainInvokeEvent, id: unknown) {
      if (isEligibilityRequestId(id)) senders.get(sender)?.pending.get(id)?.abort();
    },
  };
}

export function registerPlaybackRuntimeIpc(options: PlaybackRuntimeIpcOptions): () => void {
  return registerIpcTransaction(options.ipcMain, 'playback-runtime', (scope) => {
    for (const channel of PLAYBACK_RUNTIME_IPC_CHANNELS) {
      if (
        channel === 'sync-audition-score-object-availability' ||
        channel === 'sync-follow-playback-state'
      ) {
        scope.on(channel, options.listeners[channel]);
      } else if (channel === RUNTIME_SCORE_CONTROL_CHANNEL) {
        scope.handle(channel, (event, request: unknown) => {
          if (!isRuntimeScoreControlRequest(request)) {
            return {
              status: 'rejected',
              reason: 'The Runtime Score transport request is invalid.',
            } satisfies RuntimeScoreControlResult;
          }
          return options.handlers[channel](event, request);
        });
      } else {
        scope.handle(channel, options.handlers[channel]);
      }
    }
  });
}
