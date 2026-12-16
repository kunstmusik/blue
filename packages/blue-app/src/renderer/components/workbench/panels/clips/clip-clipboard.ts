import {
  getLibraryTransferSourceType,
  type LibraryInteractionClipboard,
} from '../../../../../shared/unified-library';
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

export function clipLibraryPasteDisabled(clipboard: LibraryInteractionClipboard | null) {
  if (!clipboard)
    return 'The most recent Library selection is unavailable. Copy the SoundObject again.';
  if (getLibraryTransferSourceType(clipboard.source) !== 'soundObject') {
    return 'Copy a SoundObject from the Library to paste in Clips.';
  }
  if (clipboard.source.kind === 'buffer') return 'Copy an entry still present in the Library.';
  if (clipboard.objectType) {
    const placement = getTrackPlacementForSoundObjectType(clipboard.objectType);
    if (!placement.compatible)
      return placement.reason ?? 'This SoundObject cannot be placed on a Track.';
  }
}

export function clipboardLinksProjectDefinition(clipboard: LibraryInteractionClipboard | null) {
  return clipboard?.source.kind === 'library' && clipboard.source.key.scope === 'projectShared';
}
