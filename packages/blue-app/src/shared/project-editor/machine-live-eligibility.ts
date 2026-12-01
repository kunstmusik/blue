import {
  LIVE_MACHINE_OUTPUT_MESSAGE,
  FrozenSoundObject,
  Instance,
  PolyObject,
  isLiveSoundObjectEligible,
  type BlueData,
  type SoundObject,
} from '@blue/data';
import type { MachineOutputMode } from '@blue/data';

export class LiveMachinePlacementError extends Error {
  constructor() {
    super(LIVE_MACHINE_OUTPUT_MESSAGE);
  }
}

/** Check direct and shared references, including nested Live Space containers. */
export function hasLiveReferenceToMachine(data: BlueData, target: SoundObject): boolean {
  const libraryId = data.getSoundObjectLibrary().findIdForObject(target);
  const visited = new Set<SoundObject>();
  const contains = (object: SoundObject | null): boolean => {
    if (!object || visited.has(object)) return false;
    if (object === target) return true;
    visited.add(object);
    if (object instanceof Instance) {
      return (
        (libraryId !== null && object.getLibraryId() === libraryId) ||
        contains(object.getSoundObject())
      );
    }
    if (object instanceof FrozenSoundObject) return contains(object.getFrozenSoundObject());
    return (
      object instanceof PolyObject && object.some((layer) => layer.some((child) => contains(child)))
    );
  };
  const bins = data.getLiveData().getLiveObjectBins();
  for (let column = 0; column < bins.getColumnCount(); column++) {
    for (let row = 0; row < bins.getRowCount(); row++) {
      if (contains(bins.getLiveObject(column, row)?.getSoundObject() ?? null)) return true;
    }
  }
  return false;
}

export function assertMachineLiveEligibility(
  data: BlueData,
  target: SoundObject,
  outputMode: MachineOutputMode,
): void {
  if (outputMode !== 'SCORE' && hasLiveReferenceToMachine(data, target)) {
    throw new LiveMachinePlacementError();
  }
}

export function assertLiveSoundObjectReplacement(
  data: BlueData,
  target: SoundObject,
  replacement: SoundObject,
): void {
  if (!hasLiveReferenceToMachine(data, target)) return;
  if (!isLiveSoundObjectEligible(replacement)) {
    throw new LiveMachinePlacementError();
  }
}
