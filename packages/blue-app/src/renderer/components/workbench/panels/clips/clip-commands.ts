import type {
  ClipCellExpected,
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
  ScoreLayerGroupSnapshot,
  TrackRef,
} from '../../../../../shared/project-editor';
import {
  flushProjectDocumentPatches,
  getProjectDocumentRevision,
  getProjectHistoryParticipantContextId,
  reserveProjectHistoryContextSequence,
  useProjectStore,
} from '../../../../stores/project-store';

export interface ClipsContext {
  documentId: string;
  sessionId: number;
  revision: number;
}

export function captureClipsContext(): ClipsContext | null {
  const { documentId, sessionId } = useProjectStore.getState();
  return documentId ? { documentId, sessionId, revision: getProjectDocumentRevision() } : null;
}

export async function commitClipsPatch(
  context: ClipsContext,
  clips: ClipsPatch,
  label: string,
  operationId: string = crypto.randomUUID(),
  isActive = () => true,
): Promise<void> {
  await flushProjectDocumentPatches();
  const current = captureClipsContext();
  if (
    !isActive() ||
    current?.documentId !== context.documentId ||
    current.sessionId !== context.sessionId ||
    current.revision !== context.revision
  ) {
    throw new Error('The project changed. Reopen this action to use the current project.');
  }
  const result = await window.blueAPI.commitProjectHistory({
    documentId: context.documentId,
    expectedRevision: context.revision,
    operationId,
    contextSequence: reserveProjectHistoryContextSequence(),
    origin: { contextId: getProjectHistoryParticipantContextId(), viewId: 'ClipsTopComponent' },
    label,
    patches: [{ clips }],
  });
  // The canonical publication applies the new projection and revision together.
  if (result.status === 'committed' || result.status === 'unchanged') return;
  throw new Error(
    result.status === 'failed'
      ? result.error
      : result.status === 'oversize'
        ? result.explanation
        : (result.reason ?? 'The project changed. Reopen this action.'),
  );
}

export function clipTrackColumns(groups: ScoreLayerGroupSnapshot[]) {
  return groups.flatMap((group) =>
    group.groupType === 'track'
      ? group.layers.map((track) => ({
          groupId: group.groupId,
          trackId: track.layerId,
          groupName: group.name,
          trackName: track.name,
          items: track.items,
        }))
      : [],
  );
}

export type ClipColumn = ReturnType<typeof clipTrackColumns>[number];

export function clipTrackRef(column: ClipColumn, context: ClipsContext): TrackRef {
  return {
    rootGroupId: column.groupId,
    trackId: column.trackId,
    projectSessionId: context.sessionId,
    projectRevision: context.revision,
  };
}

export function clipCellAt(scene: ClipSceneSnapshot, column: ClipColumn) {
  return scene.cells.find(
    (cell) => cell.trackId === column.trackId && cell.groupId === column.groupId,
  );
}

export function expectedClipCell(cell?: ClipCellSnapshot): ClipCellExpected {
  return cell?.kind === 'clip'
    ? { kind: 'clip', clipId: cell.clipId }
    : { kind: cell?.kind ?? 'keep' };
}

export function clipCellName(cell?: ClipCellSnapshot): string {
  return cell?.kind === 'clip' ? cell.name || cell.itemType : cell ? 'Stop' : 'Keep Playing';
}
