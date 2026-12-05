import { getTrackPlacementForSoundObjectType } from '@blue/data';
import type { ClipCellSnapshot } from '../../../../../shared/project-editor';
import type { ScoreObjectClipboardEntry } from '../../../../stores/score-selection-store';

export function clipClipboardEntry(
  cell: Extract<ClipCellSnapshot, { kind: 'clip' }>,
  serializedXml: string,
): ScoreObjectClipboardEntry {
  return {
    objectId: cell.clipId,
    objectType: cell.itemType,
    name: cell.name,
    backgroundColor: 0xff000000 | Number.parseInt(cell.color.slice(1), 16),
    startBeats: 0,
    durationBeats: cell.durationBeats,
    durationTimeBase: cell.durationTimeBase,
    layerIndex: 0,
    groupId: 'clips',
    isContainer: cell.itemType === 'PolyObject',
    serializedXml,
    clipMode: cell.mode,
  };
}

export function clipPasteDisabled(
  clipboard: readonly ScoreObjectClipboardEntry[],
): string | undefined {
  if (!clipboard.length) return 'Copy or cut a SoundObject first.';
  if (clipboard.length !== 1)
    return 'A clip bin holds one SoundObject. Copy one object to paste here.';
  const entry = clipboard[0]!;
  if (entry.objectType !== 'AudioClip') {
    const placement = getTrackPlacementForSoundObjectType(entry.objectType);
    if (!placement.compatible)
      return placement.reason ?? 'This SoundObject cannot be placed on a Track.';
  }
  if (!entry.serializedXml && !entry.editorTarget) return 'The copied SoundObject is unavailable.';
}
