import type { ProjectInputFence } from '../../shared/project-performance';
import type { BlueLiveNoteTriggerRequest } from '../../shared/project-editor';

/** Resolve the owner from Electron's live workbench main frame, never the payload. */
export function acceptsPerformanceSender(
  event: { sender: { mainFrame: object; isDestroyed(): boolean }; senderFrame: object | null },
  isWorkbench: () => boolean,
): boolean {
  return (
    !event.sender.isDestroyed() &&
    !!event.senderFrame &&
    event.senderFrame === event.sender.mainFrame &&
    isWorkbench()
  );
}

type EvaluationFrame = Pick<Electron.WebFrameMain, 'processId' | 'routingId'>;
type EvaluationEvent = Pick<Electron.IpcMainInvokeEvent, 'frameId' | 'processId'> & {
  sender: { readonly mainFrame: EvaluationFrame; isDestroyed(): boolean };
  readonly senderFrame: EvaluationFrame | null;
};

/** An Electron frame wrapper can survive a reload while the sender routing ID changes. */
export function createEvaluationRequests() {
  const documents = new WeakMap<
    EvaluationEvent['sender'],
    { frameId: number; processId: number; lastRequest: number }
  >();
  return (
    event: EvaluationEvent,
    requestId: number,
    isWorkbench: () => boolean = () => true,
  ): (() => boolean) | undefined => {
    const { sender, frameId, processId } = event;
    const ownsFrame = () => {
      if (sender.isDestroyed()) return false;
      const frame = sender.mainFrame;
      return (
        frame?.routingId === frameId &&
        frame.processId === processId &&
        frame === event.senderFrame &&
        isWorkbench()
      );
    };
    if (!Number.isSafeInteger(requestId) || requestId <= 0 || !ownsFrame()) return;

    let document = documents.get(sender);
    if (!document || document.frameId !== frameId || document.processId !== processId) {
      document = { frameId, processId, lastRequest: 0 };
      documents.set(sender, document);
    }
    if (requestId <= document.lastRequest) return;
    document.lastRequest = requestId;
    return () => documents.get(sender) === document && ownsFrame();
  };
}

export function matchesInputSession(value: unknown, sessionId: number): boolean {
  return value === sessionId && Number.isSafeInteger(sessionId) && sessionId > 0;
}
export function matchesInputFence(
  value: unknown,
  sessionId: number,
  revision: number,
): value is ProjectInputFence {
  if (!value || typeof value !== 'object') return false;
  const fence = value as Partial<ProjectInputFence>;
  return matchesInputSession(fence.sessionId, sessionId) && fence.documentRevision === revision;
}
export function isPerformanceNote(value: unknown): value is BlueLiveNoteTriggerRequest {
  if (!value || typeof value !== 'object') return false;
  const n = value as BlueLiveNoteTriggerRequest;
  const inRange = (v: number, max: number) => Number.isInteger(v) && v >= 0 && v <= max;
  const t = n.target;
  return (
    (n.type === 'noteOn' || n.type === 'noteOff') &&
    typeof n.pressId === 'number' &&
    Number.isSafeInteger(n.pressId) &&
    n.pressId > 0 &&
    typeof n.inputEpoch === 'string' &&
    /^\d{1,20}$/.test(n.inputEpoch) &&
    inRange(n.midiNote, 127) &&
    inRange(n.velocity, 127) &&
    inRange(n.channel, 15) &&
    ['computer', 'hardware', 'mouse'].includes(n.source) &&
    (n.sourceId === undefined || typeof n.sourceId === 'string') &&
    (t === undefined ||
      (!!t &&
        ((t.kind === 'channel' && t.channel === n.channel) ||
          (t.kind === 'track' && typeof t.trackId === 'string') ||
          (t.kind === 'orchestra' && typeof t.assignmentId === 'string'))))
  );
}

/** Window reloads and disconnects terminate only this sender's managed input. */
export function createPerformanceOwners(
  onDisconnect?: (
    input: import('../project-performance').ProjectPerformance,
    owner: bigint,
  ) => void,
) {
  const owners = new WeakMap<
    Electron.WebContents,
    { id: bigint; input: import('../project-performance').ProjectPerformance }
  >();
  const tracked = new WeakSet<Electron.WebContents>();
  return (
    sender: Electron.WebContents,
    input: import('../project-performance').ProjectPerformance,
  ) => {
    if (!tracked.has(sender)) {
      tracked.add(sender);
      const disconnect = () => {
        const current = owners.get(sender);
        owners.delete(sender);
        if (current) {
          onDisconnect?.(current.input, current.id);
          void current.input.release(current.id);
        }
      };
      sender.once('destroyed', disconnect);
      sender.on('render-process-gone', disconnect);
      sender.on('did-start-navigation', (details) => {
        if (details.isMainFrame && !details.isSameDocument) disconnect();
      });
    }
    let owner = owners.get(sender);
    if (owner?.input !== input) {
      owner = { id: input.allocateOwner(), input };
      owners.set(sender, owner);
    }
    return {
      id: owner.id,
      current: () => owners.get(sender) === owner && !sender.isDestroyed() && input.isRunning(),
    };
  };
}

export function isRollRequest(
  value: unknown,
): value is import('../../shared/project-performance').PianoRollAuditionRequest {
  if (!value || typeof value !== 'object') return false;
  const r = value as import('../../shared/project-performance').PianoRollAuditionRequest;
  if (r.companionIndices !== undefined) {
    if (r.noteIndex === undefined || !Array.isArray(r.companionIndices)) return false;
    const seen = new Set([r.noteIndex]);
    for (const index of r.companionIndices) {
      if (!Number.isSafeInteger(index) || index < 0 || seen.has(index)) return false;
      seen.add(index);
    }
  }
  return (
    ['begin', 'replace', 'end'].includes(r.type) &&
    typeof r.gestureId === 'string' &&
    r.gestureId.length > 0 &&
    Number.isSafeInteger(r.sequence) &&
    r.sequence > 0 &&
    typeof r.inputEpoch === 'string' &&
    /^\d{1,20}$/.test(r.inputEpoch) &&
    Number.isSafeInteger(r.documentRevision) &&
    r.documentRevision >= 0 &&
    Number.isSafeInteger(r.octave) &&
    Number.isSafeInteger(r.scaleDegree) &&
    (r.noteIndex === undefined || (Number.isSafeInteger(r.noteIndex) && r.noteIndex >= 0)) &&
    (r.libraryEditorSessionId === undefined || typeof r.libraryEditorSessionId === 'string') &&
    !!r.target &&
    typeof r.target.selectionId === 'string'
  );
}
