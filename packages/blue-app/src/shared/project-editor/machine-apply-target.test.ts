import { describe, expect, it, vi } from 'vite-plus/test';
import { BlueData, Instance, LiveObject, Machine, PolyObject, TrackLayerGroup } from '@blue/data';
import {
  assignScoreObjectId,
  createProjectEditorSnapshot,
  resolveMachineApplyTarget,
  visitProjectMachines,
} from '.';
import { isProjectAudioMachineApplyRequest } from '../project-performance';

function fixture() {
  const data = new BlueData();
  data.getScore().length = 0;
  const group = new TrackLayerGroup();
  const track = group.newLayerAt(0);
  data.getScore().push(group);
  const machine = new Machine();
  const libraryId = data.getSoundObjectLibrary().addObject(machine);
  const link = () => {
    const instance = new Instance();
    instance.setSoundObject(machine);
    instance.setLibraryId(libraryId);
    return instance;
  };
  const placed = link();
  const direct = new Machine();
  track.push(placed, direct);
  const scene = data.getClips().addScene();
  const clip = {
    kind: 'clip',
    item: link(),
    id: 'linked-clip',
    groupId: group.getUniqueId(),
    trackId: track.getUniqueId(),
    mode: 'loop',
  } as const;
  data.getClips().setCell(scene.id, clip);
  const live = new LiveObject();
  live.setUniqueId('linked-live');
  live.setSoundObject(link());
  data.getLiveData().getLiveObjectBins().setLiveObject(0, 0, live);
  return { data, machine, direct, clip, track, placed, live };
}

describe('Machine Apply ownership', () => {
  it('accepts the same linked owner from Score and Clips and rejects a forged linked source', () => {
    const { data, machine, direct } = fixture();
    const snapshot = createProjectEditorSnapshot(data, null);
    const track = snapshot.score!.layerGroups[0]!.layers[0]!;
    const linkedTarget = track.items[0]!.editorTarget;
    const directTarget = track.items[1]!.editorTarget;

    const clip = snapshot.clips!.scenes[0]!.cells[0]!;
    expect(clip.kind).toBe('clip');
    if (clip.kind !== 'clip') throw new Error('Expected a linked Clip');
    for (const target of [linkedTarget, clip.editorTarget]) {
      expect(target.library?.libraryIndex).toBe(-1);
      expect(
        isProjectAudioMachineApplyRequest({
          documentId: 'workbench',
          sessionId: 1,
          attemptId: 1,
          callerId: 'editor',
          target,
          expectedSourceRevision: 0,
        }),
      ).toBe(true);
      expect(resolveMachineApplyTarget(data, target)).toBe(machine);
    }

    const substitute = data.getSoundObjectLibrary().addObject(new Machine());
    expect(
      resolveMachineApplyTarget(data, {
        ...linkedTarget,
        library: { libraryId: substitute, libraryIndex: -1, objectType: 'Machine' },
      }),
    ).toBeNull();
    expect(resolveMachineApplyTarget(data, directTarget)).toBe(direct);
    expect(resolveMachineApplyTarget(data, { ...directTarget, selectionId: 'stale' })).toBeNull();
    expect(
      resolveMachineApplyTarget(data, {
        ...clip.editorTarget,
        selectionId: 'stale-clip',
      }),
    ).toBeNull();
  });

  it('visits canonical nested, linked, Live and Clip placements while guarding cycles', () => {
    const { data, machine, direct, track, placed, live, clip } = fixture();
    const container = new PolyObject();
    const nested = new Machine();
    container.newLayerAt(0).push(nested);
    const cycle = new Instance();
    cycle.setSoundObject(cycle);
    track.push(container, cycle);
    const visit = vi.fn();

    visitProjectMachines(data, visit);

    expect(visit.mock.calls).toEqual([
      [machine, assignScoreObjectId(placed)],
      [direct, assignScoreObjectId(direct)],
      [nested, assignScoreObjectId(nested)],
      [machine, clip.id],
      [machine, live.getUniqueId()],
    ]);
  });
});
