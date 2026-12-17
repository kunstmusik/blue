import type { WebContents } from 'electron';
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
