import { clipboardLibraryRefs, readClipboardItem } from './sound-object-clipboard';
import {
  AudioClip,
  copyClipItem,
  createClipId,
  createSoundObject,
  getAllSoundObjectTypeDescriptors,
  isClipLaunchMode,
  isClipLaunchQuantization,
  TimePosition,
  describeInvalidXmlCharacter,
  prepareClipPlacement,
  type BlueData,
  type SceneCell,
  type LiveObject,
} from '@blue/data';
import type {
  ClipCellExpected,
  ClipsPatch,
  ProjectDocumentPatchContext,
  TrackRef,
} from './contract';
import { assignScoreObjectId, getScoreObjectId, recordScoreObjectIdForData } from './identity';
import { resolveTrackRef } from './patch-score-objects';

// These need a file or library source, a nested Score layer, or legacy migration.
const nonStandaloneTypes = new Set([
  'AudioFile',
  'FrozenSoundObject',
  'Instance',
  'ObjectBuilder',
  'PolyObject',
  'Sound',
]);
export const CLIP_SOUND_OBJECT_TYPES = getAllSoundObjectTypeDescriptors()
  .filter(
    (descriptor) =>
      descriptor.trackPlacement === 'compatible' && !nonStandaloneTypes.has(descriptor.typeName),
  )
  .map((descriptor) => descriptor.typeName)
  .sort((a, b) => a.localeCompare(b));

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}
function keys(value: Record<string, unknown>, ...allowed: string[]): boolean {
  return Object.keys(value).every((key) => allowed.includes(key));
}
function id(value: unknown): value is string {
  return typeof value === 'string' && !!value.trim();
}
function revision(value: unknown): boolean {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}
function trackRef(value: unknown): value is TrackRef {
  return (
    record(value) &&
    keys(value, 'rootGroupId', 'trackId', 'projectSessionId', 'projectRevision') &&
    id(value.rootGroupId) &&
    id(value.trackId) &&
    revision(value.projectSessionId) &&
    revision(value.projectRevision)
  );
}
function expected(value: unknown): boolean {
  return (
    record(value) &&
    (value.kind === 'clip'
      ? keys(value, 'kind', 'clipId') && id(value.clipId)
      : keys(value, 'kind') && (value.kind === 'keep' || value.kind === 'stop'))
  );
}
function editedFields(value: Record<string, unknown>): boolean {
  return (
    (value.name === undefined || id(value.name)) &&
    (value.color === undefined ||
      (typeof value.color === 'string' && /^#[0-9a-f]{6}$/i.test(value.color)))
  );
}

export function isClipsPatch(value: unknown): value is ClipsPatch {
  if (!record(value)) return false;
  if (value.type === 'createScene') return keys(value, 'type');
  if (value.type === 'setLaunchMode')
    return keys(value, 'type', 'value') && isClipLaunchMode(value.value);
  if (value.type === 'setLaunchQuantization')
    return keys(value, 'type', 'value') && isClipLaunchQuantization(value.value);
  if (!id(value.sceneId)) return false;
  const row = ['type', 'sceneId'];
  switch (value.type) {
    case 'removeScene':
    case 'duplicateScene':
      return keys(value, ...row);
    case 'moveScene':
      return (
        keys(value, ...row, 'beforeSceneId') &&
        (value.beforeSceneId === null || id(value.beforeSceneId))
      );
    case 'updateScene':
      return (
        keys(value, ...row, 'name', 'color') &&
        (value.name !== undefined || value.color !== undefined) &&
        editedFields(value)
      );
    case 'place':
      return (
        keys(value, ...row, 'clipId', 'previewRevision', 'startBeat', 'durationBeats') &&
        revision(value.previewRevision) &&
        (value.clipId === undefined || id(value.clipId)) &&
        typeof value.startBeat === 'number' &&
        Number.isFinite(value.startBeat) &&
        value.startBeat >= 0 &&
        (value.durationBeats === undefined ||
          (typeof value.durationBeats === 'number' &&
            Number.isFinite(value.durationBeats) &&
            value.durationBeats > 0))
      );
  }
  if (!trackRef(value.track)) return false;
  const slot = [...row, 'track'];
  switch (value.type) {
    case 'clearCell':
    case 'setStop':
      return keys(value, ...slot, 'expected') && expected(value.expected);
    case 'pasteClip':
      return (
        keys(value, ...slot, 'clipId', 'expected', 'mode', 'serializedXml') &&
        id(value.clipId) &&
        expected(value.expected) &&
        id(value.serializedXml) &&
        (value.mode === 'oneShot' || value.mode === 'loop')
      );
    case 'createClip':
      return (
        keys(value, ...slot, 'clipId', 'objectType', 'expected') &&
        id(value.clipId) &&
        typeof value.objectType === 'string' &&
        CLIP_SOUND_OBJECT_TYPES.includes(value.objectType) &&
        expected(value.expected) &&
        (value.expected as ClipCellExpected).kind !== 'clip'
      );
    case 'updateClip':
      return (
        keys(value, ...slot, 'clipId', 'name', 'color', 'mode') &&
        id(value.clipId) &&
        editedFields(value) &&
        (value.name !== undefined || value.color !== undefined || value.mode !== undefined) &&
        (value.mode === undefined || value.mode === 'oneShot' || value.mode === 'loop')
      );
    case 'duplicateClip':
      return (
        keys(value, ...slot, 'clipId', 'destinationSceneId', 'expected') &&
        id(value.clipId) &&
        id(value.destinationSceneId) &&
        expected(value.expected)
      );
    case 'transferClip': {
      const source = value.source;
      const fields = [...slot, 'source', 'expected', 'intent'];
      return (
        (value.intent === 'move'
          ? keys(value, ...fields)
          : value.intent === 'copy' &&
            keys(value, ...fields, 'newClipId') &&
            id(value.newClipId)) &&
        expected(value.expected) &&
        record(source) &&
        keys(source, 'sceneId', 'track', 'clipId') &&
        id(source.sceneId) &&
        id(source.clipId) &&
        trackRef(source.track) &&
        source.track.projectSessionId === value.track.projectSessionId &&
        source.track.projectRevision === value.track.projectRevision
      );
    }
    case 'copyLive':
      return (
        keys(value, ...slot, 'liveObjectId', 'expected') &&
        id(value.liveObjectId) &&
        expected(value.expected)
      );
    case 'copyScore': {
      const source = value.source;
      return (
        keys(value, ...slot, 'source', 'expected') &&
        expected(value.expected) &&
        record(source) &&
        keys(source, 'track', 'objectId', 'objectIndex') &&
        trackRef(source.track) &&
        id(source.objectId) &&
        (source.objectIndex === undefined || revision(source.objectIndex))
      );
    }
    default:
      return false;
  }
}

export function clipsPatchActionLabel(patch: ClipsPatch): string {
  switch (patch.type) {
    case 'setLaunchMode':
      return 'Change clip launch mode';
    case 'setLaunchQuantization':
      return 'Change clip launch quantization';
    case 'createScene':
      return 'Create scene';
    case 'duplicateScene':
      return 'Duplicate scene';
    case 'removeScene':
      return 'Remove scene';
    case 'moveScene':
      return 'Reorder scenes';
    case 'updateScene':
      return patch.name !== undefined ? 'Rename scene' : 'Change scene color';
    case 'setStop':
      return 'Add stop marker';
    case 'clearCell':
      return patch.expected.kind === 'stop' ? 'Remove stop marker' : 'Clear clip slot';
    case 'createClip':
      return 'Create ' + patch.objectType + ' clip';
    case 'pasteClip':
      return 'Paste clip';
    case 'copyScore':
      return 'Copy Score item to Clips';
    case 'copyLive':
      return 'Copy Blue Live object to Clips';
    case 'duplicateClip':
      return 'Duplicate clip';
    case 'transferClip':
      return patch.intent === 'move' ? 'Move clip' : 'Copy clip';
    case 'updateClip':
      return patch.mode !== undefined
        ? patch.mode === 'loop'
          ? 'Set clip to Loop'
          : 'Set clip to One-shot'
        : patch.name !== undefined
          ? 'Rename clip'
          : 'Change clip color';
    case 'place':
      return patch.clipId ? 'Place clip in Score' : 'Place scene in Score';
  }
}

export function matchesExpectedClipCell(
  cell: SceneCell | undefined,
  expected: ClipCellExpected,
): boolean {
  return (
    (cell?.kind ?? 'keep') === expected.kind &&
    (expected.kind !== 'clip' || (cell?.kind === 'clip' && cell.id === expected.clipId))
  );
}

function checkExpected(cell: SceneCell | undefined, expected: ClipCellExpected): void {
  if (!matchesExpectedClipCell(cell, expected)) {
    throw new Error('The scene slot has changed. Choose the destination again.');
  }
}

function validateRename(name: string | undefined, kind: 'scene' | 'clip'): void {
  if (name === undefined) return;
  const reason = describeInvalidXmlCharacter(name);
  if (reason) throw new Error(`Invalid ${kind} name. ${reason}`);
}

export function applyClipsPatch(
  data: BlueData,
  patch: ClipsPatch,
  context?: ProjectDocumentPatchContext,
): boolean {
  const clips = data.getClips();
  if (patch.type === 'setLaunchMode') {
    if (patch.value === clips.launchMode) return false;
    clips.launchMode = patch.value;
    return true;
  }
  if (patch.type === 'setLaunchQuantization') {
    if (patch.value === clips.launchQuantization) return false;
    clips.launchQuantization = patch.value;
    return true;
  }
  if (patch.type === 'createScene') {
    clips.addScene();
    return true;
  }
  if (!clips.getScene(patch.sceneId)) throw new Error('The selected scene no longer exists.');
  switch (patch.type) {
    case 'removeScene':
      return clips.removeScene(patch.sceneId);
    case 'duplicateScene':
      clips.duplicateScene(patch.sceneId);
      return true;
    case 'moveScene':
      return clips.moveScene(patch.sceneId, patch.beforeSceneId);
    case 'updateScene': {
      validateRename(patch.name, 'scene');
      const renamed = patch.name !== undefined && clips.renameScene(patch.sceneId, patch.name);
      const recolored =
        patch.color !== undefined && clips.setSceneColor(patch.sceneId, patch.color);
      return renamed || recolored;
    }
    case 'place': {
      if (context?.projectRevision !== patch.previewRevision)
        throw new Error('The placement preview is stale. Refresh it before placing.');
      const { preview, placements } = prepareClipPlacement(data, patch);
      if (preview.blockers.length) throw new Error(preview.blockers.join('\n'));
      for (const { track, item } of placements) {
        context.relocateClipMedia?.(item, 'score');
        const objectId = assignScoreObjectId(item, item instanceof AudioClip ? 'aclp' : 'sobj');
        recordScoreObjectIdForData(data, objectId);
        context.recordPlacementId?.(objectId);
        track.push(item);
      }
      return placements.length > 0;
    }
  }
  const target = resolveTrackRef(data.getScore(), patch.track, context);
  if (!target) throw new Error('The destination Track has changed. Choose it again.');
  const { rootGroupId: groupId, trackId } = patch.track;
  const cell = clips.getCell(patch.sceneId, groupId, trackId);
  if (patch.type === 'duplicateClip' || patch.type === 'updateClip') {
    if (cell?.kind !== 'clip' || cell.id !== patch.clipId)
      throw new Error('The source clip has changed. Choose it again.');
    if (patch.type === 'duplicateClip') {
      if (patch.sceneId === patch.destinationSceneId)
        throw new Error('Choose another scene for the duplicate.');
      checkExpected(clips.getCell(patch.destinationSceneId, groupId, trackId), patch.expected);
      return clips.setCell(patch.destinationSceneId, {
        ...cell,
        id: createClipId(),
        item: copyClipItem(data, cell.item),
      });
    }
    validateRename(patch.name, 'clip');
    let changed = false;
    if (patch.name !== undefined && patch.name !== cell.item.getName()) {
      cell.item.setName(patch.name);
      changed = true;
    }
    if (patch.color !== undefined) {
      const color = Number.parseInt(patch.color.slice(1), 16);
      if ((cell.item.getBackgroundColor() & 0xffffff) !== color) {
        cell.item.setBackgroundColor(0xff000000 | color);
        changed = true;
      }
    }
    if (patch.mode !== undefined && patch.mode !== cell.mode) {
      cell.mode = patch.mode;
      changed = true;
    }
    return changed;
  }
  checkExpected(cell, patch.expected);
  switch (patch.type) {
    case 'transferClip': {
      const { sceneId: sourceSceneId, track: sourceTrack, clipId } = patch.source;
      if (!resolveTrackRef(data.getScore(), sourceTrack, context))
        throw new Error('The source Track has changed. Choose it again.');
      const { rootGroupId: sourceGroupId, trackId: sourceTrackId } = sourceTrack;
      const source = clips.getCell(sourceSceneId, sourceGroupId, sourceTrackId);
      if (source?.kind !== 'clip' || source.id !== clipId)
        throw new Error('The source clip has changed. Choose it again.');
      if (source === cell) return false;
      if (patch.intent === 'copy') {
        if (cell?.kind === 'clip' && cell.id === patch.newClipId)
          throw new Error('A copied clip needs a new identity.');
        return clips.setCell(patch.sceneId, {
          ...source,
          groupId,
          trackId,
          id: patch.newClipId,
          item: copyClipItem(data, source.item),
        });
      }
      clips.clearCell(sourceSceneId, sourceGroupId, sourceTrackId);
      return clips.setCell(patch.sceneId, { ...source, groupId, trackId });
    }
    case 'pasteClip': {
      if (cell?.kind === 'clip' && cell.id === patch.clipId)
        throw new Error('A pasted clip needs a new identity.');
      const item = copyClipItem(
        data,
        readClipboardItem(patch.serializedXml, clipboardLibraryRefs(data.getSoundObjectLibrary())),
      );
      context?.relocateClipMedia?.(item, 'clips');
      return clips.setCell(patch.sceneId, {
        kind: 'clip',
        groupId,
        trackId,
        id: patch.clipId,
        mode: patch.mode,
        item,
      });
    }
    case 'createClip': {
      const item =
        CLIP_SOUND_OBJECT_TYPES.includes(patch.objectType) && createSoundObject(patch.objectType);
      if (!item || cell?.kind === 'clip')
        throw new Error('Choose a registered SoundObject for an empty clip slot.');
      item.setStartTime(TimePosition.beats(0));
      return clips.setCell(patch.sceneId, {
        kind: 'clip',
        groupId,
        trackId,
        id: patch.clipId,
        mode: 'oneShot',
        item,
      });
    }
    case 'setStop':
      return clips.setCell(patch.sceneId, { groupId, trackId, kind: 'stop' });
    case 'clearCell':
      return clips.clearCell(patch.sceneId, groupId, trackId);
    case 'copyScore': {
      if (patch.source.track.rootGroupId !== groupId || patch.source.track.trackId !== trackId)
        throw new Error('Score copies must use the source Track.');
      const ref = patch.source;
      if (
        ref.track.projectSessionId !== patch.track.projectSessionId ||
        ref.track.projectRevision !== patch.track.projectRevision
      )
        throw new Error('The Score source has changed. Choose it again.');
      const matches = target.track.filter((item) => getScoreObjectId(item) === ref.objectId);
      if (
        matches.length !== 1 ||
        (ref.objectIndex !== undefined && target.track[ref.objectIndex] !== matches[0])
      )
        throw new Error('The Score source is missing or ambiguous. Choose it again.');
      const item = copyClipItem(data, matches[0]);
      context?.relocateClipMedia?.(item, 'clips');
      return clips.setCell(patch.sceneId, {
        kind: 'clip',
        groupId,
        trackId,
        id: createClipId(),
        mode: 'oneShot',
        item,
      });
    }
    case 'copyLive': {
      const bins = data.getLiveData().getLiveObjectBins();
      let sourceObject: LiveObject | null = null;
      for (let column = 0; column < bins.getColumnCount(); column++) {
        for (let row = 0; row < bins.getRowCount(); row++) {
          const live = bins.getLiveObject(column, row);
          if (live?.getUniqueId() !== patch.liveObjectId) continue;
          if (sourceObject)
            throw new Error('The Blue Live source ID is ambiguous. Choose a unique source.');
          sourceObject = live;
        }
      }
      if (!sourceObject) throw new Error('The Blue Live source has changed. Choose it again.');
      const source = sourceObject.getSoundObject();
      if (!source) throw new Error('The Blue Live source has no SoundObject to copy.');
      const item = copyClipItem(data, source);
      context?.relocateClipMedia?.(item, 'clips');
      return clips.setCell(patch.sceneId, {
        kind: 'clip',
        groupId,
        trackId,
        id: createClipId(),
        mode: 'oneShot',
        item,
      });
    }
  }
}
