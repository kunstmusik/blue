import type { ProjectHistory } from './project-history';
import type { WebContents } from 'electron';
import type { ProjectDocumentUpdatedEvent } from '../shared/project-history';
import { PROJECT_DOCUMENT_UPDATED_CHANNEL } from '../shared/workbench-window-contract';

// A window can close between the registry's liveness check and send(). Retry
// only that renderer, synchronously, before moving on to the other recipients.
export function sendProjectUpdate(contents: WebContents, payload: unknown): void {
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      contents.send(PROJECT_DOCUMENT_UPDATED_CHANNEL, payload);
      return;
    } catch (error) {
      if (contents.isDestroyed()) return;
      if (attempt === 1)
        console.error('[project-history] Renderer delivery failed', contents.id, error);
    }
  }
}

// Publication is already committed. A failed observer cannot block later
// recipients or cause a successful notification to be replayed.
export function notifyProjectObserver(name: string, notify: () => void): void {
  try {
    notify();
  } catch (error) {
    console.error('[project-history] Observer failed', name, error);
  }
}

interface ProjectStateObservers {
  mcp: () => void;
  menu: () => void;
  title: () => void;
}

export function notifyProjectStateObservers(observers: ProjectStateObservers): void {
  notifyProjectObserver('MCP', observers.mcp);
  notifyProjectObserver('menu', observers.menu);
  notifyProjectObserver('title', observers.title);
}

// Called only after the write and any Save As path publication succeeded.
// The checkpoint is authoritative. Its projections and notifications are independent.
export function completeProjectSave(
  history: Pick<ProjectHistory, 'checkpointSave'>,
  observers: ProjectStateObservers & {
    onSavedAs?: () => void;
    publishCheckpoint: () => void;
    complete: () => void;
  },
): void {
  history.checkpointSave();
  if (observers.onSavedAs) notifyProjectObserver('Save As playback', observers.onSavedAs);
  notifyProjectObserver('checkpoint windows', observers.publishCheckpoint);
  notifyProjectStateObservers(observers);
  notifyProjectObserver('save-complete', observers.complete);
}

export function publishProjectUpdateToWindows(
  event: ProjectDocumentUpdatedEvent,
  optimisticMainOnly: boolean,
  windows: {
    hasSecondaryWindows: () => boolean;
    captureDocument: (event: ProjectDocumentUpdatedEvent) => unknown;
    main: (event: ProjectDocumentUpdatedEvent) => void;
    workbench: (event: ProjectDocumentUpdatedEvent) => void;
    effects: (event: ProjectDocumentUpdatedEvent) => void;
    tracks: (event: ProjectDocumentUpdatedEvent) => void;
  },
): void {
  if (optimisticMainOnly) {
    notifyProjectObserver('main window', () =>
      windows.main(event.snapshot === null ? event : { ...event, snapshot: null }),
    );
  }

  // After an optimistic acknowledgement, retry only the missing snapshot.
  // Never replay the main acknowledgement or let a failed capture block observers.
  let update = event;
  if (event.snapshot === null) {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        if (optimisticMainOnly && !windows.hasSecondaryWindows()) return;
        const snapshot = windows.captureDocument(event);
        if (snapshot === null) {
          console.error('[project-history] No current canonical snapshot', event.revision);
          return;
        }
        update = { ...event, snapshot };
        break;
      } catch (error) {
        console.error('[project-history] Fallback snapshot failed', event.revision, error);
        if (attempt === 1) return;
      }
    }
  }
  if (!optimisticMainOnly)
    notifyProjectObserver('workbench windows', () => windows.workbench(update));
  notifyProjectObserver('effect windows', () => windows.effects(update));
  notifyProjectObserver('track instrument windows', () => windows.tracks(update));
}
