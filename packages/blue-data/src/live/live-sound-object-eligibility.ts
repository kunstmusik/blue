import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { Instance } from '../sound-objects/instance';
import { PolyObject } from '../sound-objects/poly-object';
import type { SoundObject } from '../sound-objects/sound-object';

/** Diagnostic when a Live placement's references do not form a finite acyclic graph. */
export const LIVE_MACHINE_OUTPUT_MESSAGE =
  'Live Space requires an acyclic sound object reference graph.';

/** Checks structural placement eligibility independently of runtime support for active output modes. */
export function isLiveSoundObjectEligible(root: SoundObject): boolean {
  const visited = new Set<SoundObject>();
  const active = new Set<SoundObject>();
  const visit = (object: SoundObject | null): boolean => {
    if (!object || visited.has(object)) return true;
    if (active.has(object)) return false;
    active.add(object);
    const eligible =
      object instanceof Instance
        ? visit(object.getSoundObject())
        : object instanceof FrozenSoundObject
          ? visit(object.getFrozenSoundObject())
          : !(object instanceof PolyObject) || object.every((layer) => layer.every(visit));
    active.delete(object);
    if (eligible) visited.add(object);
    return eligible;
  };
  return visit(root);
}
