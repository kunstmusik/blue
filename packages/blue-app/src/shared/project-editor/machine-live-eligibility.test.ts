import { describe, expect, it } from 'vite-plus/test';
import {
  BlueData,
  FrozenSoundObject,
  GenericScore,
  Instance,
  LiveObject,
  Machine,
  PolyObject,
} from '@blue/data';
import {
  assertLiveSoundObjectReplacement,
  hasLiveReferenceToMachine,
} from './machine-live-eligibility';

describe('Machine Live Space reference validation', () => {
  it('finds nested shared references and admits all valid Machine replacement modes', () => {
    const data = new BlueData();
    const original = new GenericScore();
    const libraryId = data.getSoundObjectLibrary().addObject(original);
    const instance = new Instance();
    instance.setSoundObject(original);
    instance.setLibraryId(libraryId);
    const poly = new PolyObject();
    poly.newLayerAt(0).push(instance);
    const frozen = new FrozenSoundObject();
    frozen.setFrozenSoundObject(poly);
    const live = new LiveObject();
    live.setSoundObject(frozen);
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);

    expect(hasLiveReferenceToMachine(data, original)).toBe(true);
    const replacement = new PolyObject();
    const privateMachine = new Machine();
    replacement.newLayerAt(0).push(privateMachine);
    for (const mode of ['AUDIO', 'SCORE', 'BOTH'] as const) {
      privateMachine.setOutputMode(mode);
      expect(() => assertLiveSoundObjectReplacement(data, original, replacement)).not.toThrow();
    }
  });

  it('handles direct Live objects and cycles without recursion errors', () => {
    const data = new BlueData();
    const machine = new Machine();
    const live = new LiveObject();
    live.setSoundObject(machine);
    data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
    expect(hasLiveReferenceToMachine(data, machine)).toBe(true);

    const cycle = new Instance();
    cycle.setSoundObject(cycle);
    expect(() => assertLiveSoundObjectReplacement(data, machine, cycle)).toThrow(/Live Space/);
    live.setSoundObject(cycle);
    expect(hasLiveReferenceToMachine(data, machine)).toBe(false);
    expect(() => assertLiveSoundObjectReplacement(data, machine, cycle)).not.toThrow();
  });
});
