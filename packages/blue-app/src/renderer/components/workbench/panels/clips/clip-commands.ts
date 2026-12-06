import type {
  ClipCellExpected,
  ClipCellSnapshot,
  ClipSceneSnapshot,
  ClipsPatch,
  ScoreLayerGroupSnapshot,
  TrackRef,
} from '../../../../../shared/project-editor';
import {
  acceptProjectDocumentRevision,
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
  allowDuringSettlement = false,
): Promise<void> {
  await flushProjectDocumentPatches({ allowDuringSettlement });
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
  if (result.status === 'committed' || result.status === 'unchanged') {
    // The history boundary may need to acknowledge this receipt before
    // the renderer receives the matching canonical publication.
    const { documentId, sessionId } = useProjectStore.getState();
    if (
      allowDuringSettlement &&
      documentId === context.documentId &&
      sessionId === context.sessionId
    ) {
      acceptProjectDocumentRevision(sessionId, result.revision);
    }
    return;
  }
  throw new Error(
    result.status === 'failed'
      ? result.error
      : result.status === 'oversize'
        ? result.explanation
        : (result.reason ?? 'The project changed. Reopen this action.'),
  );
}

export function clipTrackColumns(groups: ScoreLayerGroupSnapshot[]) {
  return groups
    .flatMap((group) =>
      group.groupType === 'track'
        ? group.layers.map((track) => ({
            groupId: group.groupId,
            trackId: track.layerId,
            groupName: group.name,
            trackName: track.name.trim(),
            items: track.items,
          }))
        : [],
    )
    .map((column, index) => ({ ...column, trackName: column.trackName || 'Track ' + (index + 1) }));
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

export function clipBinTransferTarget(
  context: ClipsContext,
  sceneId: string,
  column: ClipColumn,
  cell?: ClipCellSnapshot,
) {
  return { sceneId, track: clipTrackRef(column, context), expected: expectedClipCell(cell) };
}

export function describeClipBinTransfer(
  verb: string,
  scene: ClipSceneSnapshot,
  column: ClipColumn,
  cell?: ClipCellSnapshot,
) {
  const address = [scene.name, column.groupName, column.trackName].filter(Boolean).join(' / ');
  return `${verb} to ${address}${cell ? `, replacing ${clipCellName(cell)}` : ''}.`;
}
