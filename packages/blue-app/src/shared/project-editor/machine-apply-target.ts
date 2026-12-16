import {
  FrozenSoundObject,
  Instance,
  Machine,
  PatternsLayerGroup,
  PolyObject,
  TrackLayerGroup,
  type BlueData,
  type ScoreObject,
} from '@blue/data';
import type { ScoreObjectEditorTargetSnapshot } from './contract';
import { assignScoreObjectId } from './identity';
import { resolveEditorTarget, resolveTimelineScoreObjects } from './snapshot-score-editor';

/** Resolves an Apply intent by its current placement identity and the canonical Machine it owns. */
export function resolveMachineApplyTarget(
  data: BlueData,
  target: ScoreObjectEditorTargetSnapshot,
): Machine | null {
  const matchingMachine = (object: ScoreObject | null | undefined): Machine | null =>
    object instanceof Machine && object.constructor.name === target.editorObjectType
      ? object
      : null;

  if (target.clips || target.patternSource || target.blueLive) {
    const machine = matchingMachine(resolveEditorTarget(data, target)?.sObj);
    if (!machine) return null;
    if (target.clips) {
      return !target.library ||
        data.getSoundObjectLibrary().getObjectById(target.library.libraryId) === machine
        ? machine
        : null;
    }
    if (target.selectedObjectType !== machine.constructor.name) return null;
    if (target.patternSource) {
      return target.ownerKind === 'timeline' &&
        target.displayContext === 'timeline' &&
        target.selectionId === target.patternSource.sourceObjectId
        ? machine
        : null;
    }
    return target.ownerKind === 'blueLive' &&
      target.displayContext === 'blueLive' &&
      target.selectionId === target.blueLive?.liveObjectId
      ? machine
      : null;
  }

  const placed = resolveTimelineScoreObjects(data, [target.selectionId])?.[0];
  if (!placed || target.selectedObjectType !== placed.constructor.name) return null;
  if (target.ownerKind === 'timeline' && target.displayContext === 'timeline') {
    return matchingMachine(placed);
  }
  return target.ownerKind === 'library' &&
    target.displayContext === 'instance' &&
    placed instanceof Instance &&
    (!target.library || placed.getLibraryId() === target.library.libraryId)
    ? matchingMachine(placed.getSoundObject())
    : null;
}

/** Visits the canonical Machines used in the project, reporting the editor selection for each placement. */
export function visitProjectMachines(
  data: BlueData,
  visit: (machine: Machine, selectionId: string) => void,
): void {
  const ancestors = new Set<ScoreObject>();
  const walk = (object: ScoreObject | null, selectionId?: string): void => {
    if (!object || ancestors.has(object)) return;
    if (object instanceof Machine) {
      visit(object, selectionId ?? assignScoreObjectId(object));
      return;
    }
    ancestors.add(object);
    if (object instanceof Instance) {
      walk(object.getSoundObject(), selectionId ?? assignScoreObjectId(object, 'sobj'));
    } else if (object instanceof FrozenSoundObject) {
      walk(object.getFrozenSoundObject(), selectionId);
    } else if (object instanceof PolyObject) {
      for (const layer of object) {
        for (const child of layer) walk(child);
      }
    }
    ancestors.delete(object);
  };

  for (const group of data.getScore()) {
    if (group instanceof TrackLayerGroup || group instanceof PolyObject) {
      for (const layer of group) {
        for (const object of layer) walk(object);
      }
    } else if (group instanceof PatternsLayerGroup) {
      for (const layer of group) walk(layer.getSoundObject());
    }
  }
  for (const scene of data.getClips().scenes) {
    for (const cell of scene.cells) {
      if (cell.kind === 'clip') walk(cell.item, cell.id);
    }
  }
  const bins = data.getLiveData().getLiveObjectBins();
  for (let column = 0; column < bins.getColumnCount(); column++) {
    for (let row = 0; row < bins.getRowCount(); row++) {
      const cell = bins.getLiveObject(column, row);
      if (cell) walk(cell.getSoundObject(), cell.getUniqueId());
    }
  }
}
