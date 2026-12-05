import { BlueData, TrackLayerGroup } from '@blue/data';
import type { ClipsPatch, ProjectDocumentPatch } from '../shared/project-editor/contract';
import { clipsPatchActionLabel } from '../shared/project-editor/patch-clips';
import type { ProjectRuntimeReconciliation } from './project-runtime-reconciliation';
import { ProjectSession } from './project-session';
import { ProjectHistory } from './project-history';
import { MockHistoryContext } from './project-history-test-support';

export function clipsHistory(reconciliation?: ProjectRuntimeReconciliation) {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  group.newLayerAt(0);
  group.newLayerAt(1);
  data.getScore().push(group);
  const session = new ProjectSession();
  session.replace(data, null);
  const history = new ProjectHistory({ session, reconciliation });
  history.markClean();
  const context = new MockHistoryContext('clips-test');
  const documentId = session.read().documentId!;
  const revision = () => session.read().revision;
  const track = (index = 0) => ({
    rootGroupId: group.getUniqueId(),
    trackId: group[index].getUniqueId(),
    projectRevision: revision(),
    projectSessionId: session.read().sessionId,
  });
  const request = (patch: ClipsPatch) =>
    context.nextCommitRequest(documentId, revision(), clipsPatchActionLabel(patch), [
      { clips: patch },
    ]);
  const apply = (patch: ClipsPatch) => history.commit(request(patch));
  const commit = (patch: ProjectDocumentPatch) =>
    history.commit(context.nextCommitRequest(documentId, revision(), 'Edit Score', [patch]));
  const undo = () => history.undo(context.nextUndoRequest(documentId, revision()));
  const redo = () => history.redo(context.nextRedoRequest(documentId, revision()));
  return {
    data,
    group,
    session,
    history,
    context,
    documentId,
    revision,
    track,
    request,
    apply,
    commit,
    undo,
    redo,
  };
}
