import type { BlueData } from '../blue-data';
import type { CopyMode } from '../deep-copyable';
import { AudioClip } from '../score/audio/audio-clip';
import type { TrackItem } from '../score/track/track';
import { Instance } from '../sound-objects/instance';
import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { PolyObject } from '../sound-objects/poly-object';
import type { SoundObject } from '../sound-objects/sound-object';
import { getTrackPlacementForSoundObject } from '../sound-objects/sound-object-registry';
import { TimePosition } from '../time/time-position';

/** A candidate replacement for one existing project-library definition. */
export interface ClipLibraryReplacement {
  /** Current definition whose incoming library references will be redirected. */
  previous: SoundObject;
  /** Candidate definition to validate without changing the project or any references. */
  next: SoundObject;
}

/**
 * Checks Track compatibility, positive duration and all embedded library references without generating content.
 * @param replacement - Optional prospective library edit. References to its canonical previous definition
 * are checked against the candidate, including indirect references; the live graph is left intact.
 * @throws If the item, an audio path or its library dependencies are ineligible.
 */
export function assertClipItem(
  data: BlueData,
  item: TrackItem,
  replacement?: ClipLibraryReplacement,
): void {
  if (item instanceof AudioClip) {
    if (!item.getAudioFile().trim()) throw new Error('An audio clip needs a nonblank file path.');
  } else {
    // Check references before Track admission, which follows Instance chains.
    const targetOf = (instance: Instance): SoundObject => {
      const reference = instance.getSoundObject();
      if (!reference || !data.getSoundObjectLibrary().containsObject(reference)) {
        throw new Error('A clip Instance must resolve to a definition in this project library.');
      }
      return replacement && reference === replacement.previous ? replacement.next : reference;
    };
    const visiting = new Set<SoundObject>();
    const visited = new Set<SoundObject>();
    const checkReferences = (object: SoundObject): void => {
      if (visited.has(object)) return;
      if (visiting.has(object))
        throw new Error('A clip cannot use a cyclic library or object reference.');
      visiting.add(object);
      if (object instanceof Instance) {
        checkReferences(targetOf(object));
      } else if (object instanceof FrozenSoundObject) {
        const nested = object.getFrozenSoundObject();
        if (nested) checkReferences(nested);
      } else if (object instanceof PolyObject) {
        for (const layer of object) for (const child of layer) checkReferences(child);
      }
      visiting.delete(object);
      visited.add(object);
    };
    checkReferences(item);
    let target = item;
    while (target instanceof Instance) target = targetOf(target);
    const admission = getTrackPlacementForSoundObject(target);
    if (!admission.compatible)
      throw new Error(admission.reason ?? 'This sound object is incompatible with Tracks.');
  }
  const duration = item.getSubjectiveDuration().toBeats(data.getScore().getTimeContext());
  if (!Number.isFinite(duration) || duration <= 0)
    throw new Error('A clip needs a finite positive duration.');
}

export function cloneTrackItem(item: TrackItem, mode: CopyMode): TrackItem {
  return item instanceof AudioClip ? AudioClip.copyFrom(item) : item.deepCopy(mode);
}

/** Copies an eligible source into Clips with its outer position set to beat zero; file and library targets stay shared. */
export function copyClipItem(data: BlueData, item: TrackItem): TrackItem {
  assertClipItem(data, item);
  const copy = cloneTrackItem(item, 'duplication');
  copy.setStartTime(TimePosition.beats(0));
  return copy;
}
