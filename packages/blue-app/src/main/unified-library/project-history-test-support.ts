import type { ProjectHistory } from '../project-history';
import { forkProjectGraph } from '../project-history-graph';
import type { ProjectSession } from '../project-session';
import { UnifiedLibraryProjectAdapter } from './project-adapter';

export function createHistoryLibraryAdapter({
  session,
  history,
}: {
  session: ProjectSession;
  history: ProjectHistory;
}) {
  return new UnifiedLibraryProjectAdapter((options) => {
    const snap = session.read();
    if (!options) return { data: snap.data!, sessionId: snap.sessionId, revision: snap.revision };
    const candidate = forkProjectGraph(snap.data!, new Set(options.rootFields));
    return {
      data: candidate,
      sessionId: snap.sessionId,
      revision: snap.revision,
      commit: async (label = 'Update library') => {
        const receipt = await history.commitPreparedStructuralMutation({
          label,
          candidate,
          rootFields: options.rootFields,
          expectedDocumentId: snap.documentId!,
          expectedSessionId: snap.sessionId,
          expectedRevision: snap.revision,
        });
        if (!receipt.changed) throw new Error(receipt.error ?? 'Library did not change');
        return receipt.revision;
      },
    };
  });
}
