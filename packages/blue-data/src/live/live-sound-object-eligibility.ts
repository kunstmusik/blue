import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { Instance } from '../sound-objects/instance';
import { Machine } from '../sound-objects/machine';
import { PolyObject } from '../sound-objects/poly-object';
import type { SoundObject } from '../sound-objects/sound-object';

/** Guidance for Machines whose output requires a private instrument in Live Space. */
export const LIVE_MACHINE_OUTPUT_MESSAGE =
  'Live Space supports Machines with Score output. Switch the Machine to Score or remove its Live Space references before changing its output.';

/** Live triggering cannot install a Machine's private instrument resources. */
export function isLiveSoundObjectEligible(root: SoundObject): boolean {
  const visited = new Set<SoundObject>();
  const visit = (object: SoundObject | null): boolean => {
    if (!object || visited.has(object)) return true;
    visited.add(object);
    if (object instanceof Machine) return object.getOutputMode() === 'SCORE';
    if (object instanceof Instance) return visit(object.getSoundObject());
    if (object instanceof FrozenSoundObject) return visit(object.getFrozenSoundObject());
    return !(object instanceof PolyObject) || object.every((layer) => layer.every(visit));
  };
  return visit(root);
}
