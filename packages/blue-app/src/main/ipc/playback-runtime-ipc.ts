import type { BlueData } from '@blue/data';
import type {
  ProjectAudioAttempt,
  ProjectAudioAuditionRequest,
  ProjectAudioAuditionTarget,
  ProjectAudioRequestResult,
} from '../../shared/project-performance';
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
import {
  LIVE_ORCHESTRA_APPLY,
  LIVE_ORCHESTRA_READ,
  LIVE_ORCHESTRA_STATUS,
  getLiveOrchestraSnapshotForBinding,
  isLiveOrchestraApplyRequest,
  sameLiveOrchestraOwner,
  type LiveOrchestraApplyRequest,
  type LiveOrchestraApplyResult,
  type LiveOrchestraSenderBinding,
  type LiveOrchestraStatusSnapshot,
} from '../../shared/live-orchestra';
import type { IpcMainInvokeEvent, WebContents } from 'electron';
import {
  registerIpcTransaction,
  type IpcMainEventListener,
  type IpcMainInvokeHandler,
  type IpcMainLike,
} from './ipc-registration';

interface AuditionDependencies {
  allowed(event: IpcMainInvokeEvent): boolean;
  read(): { data: BlueData | null; documentId: string | null; sessionId: number; revision: number };
  available(): boolean;
  canYield(): boolean;
  confirm(): Promise<boolean>;
  render(target: ProjectAudioAuditionTarget, current: () => boolean): Promise<boolean>;
  shared(
    sender: number,
    request: ProjectAudioAuditionRequest,
    data: BlueData,
  ): Promise<ProjectAudioRequestResult>;
  stop(): Promise<void>;
}

/** A confirmation is replaceable. Once approved, only its owner or an external
 * Stop can cancel the handoff, including the interval before an engine exists. */
export function createAuditionDispatcher(deps: AuditionDependencies) {
  const gate = createAudioAttemptGate(deps.allowed, deps.read);
  let active: { sender: number; request: ProjectAudioAttempt; rendering: boolean } | undefined;
  let restartIntent = 0;
  function captureStart() {
    const intent = restartIntent;
    const { sessionId, documentId } = deps.read();
    return () => {
      const project = deps.read();
      return (
        intent === restartIntent &&
        sessionId === project.sessionId &&
        documentId === project.documentId
      );
    };
  }

  async function dispatch(
    event: IpcMainInvokeEvent,
    request: ProjectAudioAuditionRequest,
    accept = gate,
  ): Promise<ProjectAudioRequestResult> {
    const result = { attemptId: request.attemptId, requestId: null };
    if (!accept(event, request)) return { ...result, disposition: 'superseded' };
    const sender = event.sender.id;
    const { data, revision } = deps.read();
    if (request.operation === 'cancel') {
      if (
        'targetAttemptId' in request &&
        active?.sender === sender &&
        active.request.documentId === request.documentId &&
        active.request.sessionId === request.sessionId &&
        active.request.callerId === request.callerId &&
        active.request.attemptId === request.targetAttemptId
      ) {
        active = undefined;
        return { ...result, disposition: 'cancelled' };
      }
      if (!data) return { ...result, disposition: 'superseded' };
      return deps.shared(sender, request, data);
    }

    if (!data || active?.rendering || !deps.available())
      return {
        ...result,
        disposition: 'unavailable',
        reason: 'Finish the exclusive performance before auditioning.',
      };

    try {
      if (request.operation === 'start') {
        active = undefined;
        return await deps.shared(sender, request, data);
      }
      if (!deps.canYield())
        return {
          ...result,
          disposition: 'unavailable',
          reason: 'Stop playback and release live input first.',
        };
      const attempt = { sender, request, rendering: false };
      active = attempt;
      const current = () => {
        const project = deps.read();
        return (
          active === attempt &&
          project.data === data &&
          project.revision === revision &&
          project.sessionId === request.sessionId &&
          deps.allowed(event)
        );
      };
      try {
        if (!(await deps.confirm()) || !current() || !deps.available() || !deps.canYield())
          return { ...result, disposition: 'cancelled' };
        attempt.rendering = true;
        if (await deps.render(request.target, current))
          return { ...result, disposition: 'accepted' };
        if (!current()) return { ...result, disposition: 'cancelled' };
        return {
          ...result,
          disposition: 'rejected',
          reason: 'Could not start the separate render. Check the Output panel for details.',
        };
      } catch (error) {
        if (!current()) return { ...result, disposition: 'cancelled' };
        throw error;
      } finally {
        if (active === attempt) active = undefined;
      }
    } catch (error) {
      return {
        ...result,
        disposition: 'rejected',
        reason: error instanceof Error ? error.message : String(error),
      };
    }
  }

  return {
    dispatch,
    captureStart,
    // Play project can wait for a pending start and then for the old engine
    // to close. Only the external Stop below invalidates that handoff.
    async restart(options: {
      pending: Promise<boolean> | null;
      join(): Promise<boolean> | null;
      needsStop(): boolean;
      start(current: () => boolean): Promise<boolean>;
    }) {
      ++restartIntent;
      const current = captureStart();
      if (options.pending) await options.pending;
      if (!current()) return false;
      const joined = options.join();
      if (joined) return joined;
      if (options.needsStop()) await deps.stop();
      return current() && options.start(current);
    },
    stop() {
      ++restartIntent;
      active = undefined;
      return deps.stop();
    },
  };
}

export const PLAYBACK_RUNTIME_IPC_CHANNELS = [
  'toggle-play',
  'restart-playback',
  'stop-playback',
  RUNTIME_SCORE_CONTROL_CHANNEL,
  CLIP_PLAYBACK_REQUEST,
  CLIP_PLAYBACK_READ,
  SHARED_PLAYBACK_READ,
  SHARED_PLAYBACK_INTENT,
  LIVE_ORCHESTRA_READ,
  LIVE_ORCHESTRA_APPLY,
  CLIP_ELIGIBILITY_READ,
  CLIP_ELIGIBILITY_CANCEL,
  'audition-score-objects',
  'project-audio:audition',
  'project-audio:machine-apply',
  'sync-audition-score-object-availability',
  'sync-follow-playback-state',
  'generate-csd-to-screen',
  'generate-realtime-csd-to-screen',
  'generate-csd-to-disk',
  'blue-live:all-notes-off',
  'blue-live:trigger-note',
  'blue-live:set-repeat',
  'blue-live:trigger-objects',
  'engine:evaluate-code',
  'project:audition-piano-roll',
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
  'send-mixer-realtime-send-update',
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

interface LiveOrchestraHandlerOptions {
  readonly read: () => LiveOrchestraStatusSnapshot | null;
  readonly apply: (
    request: LiveOrchestraApplyRequest,
  ) => LiveOrchestraApplyResult | Promise<LiveOrchestraApplyResult>;
  readonly binding: (sender: WebContents) => LiveOrchestraSenderBinding;
}

export function createLiveOrchestraHandlers(options: LiveOrchestraHandlerOptions) {
  function bindingFor(sender: WebContents): LiveOrchestraSenderBinding {
    if (sender.isDestroyed() || sender.isCrashed()) return null;
    const frame = sender.mainFrame;
    if (frame.detached || frame.isDestroyed()) return null;
    return options.binding(sender);
  }

  function requestBinding(event: IpcMainInvokeEvent): LiveOrchestraSenderBinding {
    const binding = bindingFor(event.sender);
    return binding && event.senderFrame === event.sender.mainFrame ? binding : null;
  }

  return {
    read(event: IpcMainInvokeEvent) {
      const binding = requestBinding(event);
      return binding ? getLiveOrchestraSnapshotForBinding(options.read(), binding) : null;
    },

    apply(
      event: IpcMainInvokeEvent,
      value: unknown,
    ): LiveOrchestraApplyResult | Promise<LiveOrchestraApplyResult> {
      if (!isLiveOrchestraApplyRequest(value))
        return {
          status: 'refused',
          reason: { code: 'invalid-request', message: 'The Apply to Audio request is invalid.' },
        };

      const binding = requestBinding(event);
      if (!binding || (binding !== 'project' && !sameLiveOrchestraOwner(binding, value.owner)))
        return {
          status: 'refused',
          correlation: value.correlation,
          reason: { code: 'unauthorized', message: 'This editor does not own that instrument.' },
        };

      const status = options.read();
      if (
        !status ||
        status.documentId !== value.documentId ||
        status.generation !== value.generation
      )
        return {
          status: 'refused',
          correlation: value.correlation,
          reason: { code: 'stale-session', message: 'The project or audio session has changed.' },
        };

      const owner = status.owners.find((entry) => sameLiveOrchestraOwner(entry.owner, value.owner));
      if (owner?.authored.version !== value.expectedVersion)
        return {
          status: 'refused',
          correlation: value.correlation,
          reason: {
            code: 'stale-version',
            message: 'The committed instrument version changed. Try Apply to Audio again.',
          },
        };
      return options.apply(value);
    },

    publish(sender: WebContents, snapshot: LiveOrchestraStatusSnapshot | null): void {
      const binding = bindingFor(sender);
      if (binding)
        sender.send(LIVE_ORCHESTRA_STATUS, getLiveOrchestraSnapshotForBinding(snapshot, binding));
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

/** Attempts are ordered per sender and renderer lifetime. Check the canonical document first. */
export function createAudioAttemptGate(
  allowed: (event: IpcMainInvokeEvent) => boolean,
  read: () => { documentId: string | null; sessionId: number },
) {
  const attempts = new WeakMap<WebContents, Map<string, number>>();
  return (event: IpcMainInvokeEvent, request: ProjectAudioAttempt) => {
    const project = read();
    if (
      !allowed(event) ||
      request.documentId !== project.documentId ||
      request.sessionId !== project.sessionId
    )
      return false;
    const values = attempts.get(event.sender) ?? new Map<string, number>();
    const key = JSON.stringify([request.sessionId, request.callerId]);
    if ((values.get(key) ?? 0) >= request.attemptId) return false;
    values.set(key, request.attemptId);
    attempts.set(event.sender, values);
    return true;
  };
}
