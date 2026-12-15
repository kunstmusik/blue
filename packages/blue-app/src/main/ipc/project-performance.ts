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
export function createPerformanceOwners() {
  let next = 2n;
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
        if (current) void current.input.release(current.id);
      };
      sender.once('destroyed', disconnect);
      sender.on('render-process-gone', disconnect);
      sender.on('did-start-navigation', (details) => {
        if (details.isMainFrame && !details.isSameDocument) disconnect();
      });
    }
    let owner = owners.get(sender);
    if (owner?.input !== input) {
      owner = { id: next++, input };
      owners.set(sender, owner);
    }
    return {
      id: owner.id,
      current: () => owners.get(sender) === owner && !sender.isDestroyed() && input.isRunning(),
    };
  };
}
