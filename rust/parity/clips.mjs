import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { TrackLayerGroup, prepareClipPlayback, prepareClipPlacement } = referenceRequire('index.js');

export function launcherReference(project) {
  const selection = project
    .getClips()
    .scenes.flatMap((row) =>
      row.cells.filter((c) => c.kind === 'clip').map((c) => ({ sceneId: row.id, clipId: c.id })),
    );
  const prepared = prepareClipPlayback(project, selection);
  assert.ok(prepared.eligible, JSON.stringify(prepared.reasons));
  const tracks = [...project.getScore()]
    .filter((group) => group instanceof TrackLayerGroup)
    .flatMap((group) => [...group].map((track) => [group.getUniqueId(), track.getUniqueId()]));
  return prepared.clips.map(({ clipId, groupId, trackId, durationBeats, loop, events }, index) => ({
    clipId,
    trackKey: tracks.findIndex(([group, track]) => group === groupId && track === trackId) + 1,
    instanceId: String(index + 1),
    lengthBeats: durationBeats,
    looping: loop,
    events: events.map(({ key, startBeat, endBeat, pfields }) => {
      const [source, sourceOrder] = JSON.parse(key);
      assert.equal(source, clipId);
      return {
        key: String(sourceOrder + 1),
        sourceOrder,
        startBeat,
        endBeat,
        pfields: [...pfields],
      };
    }),
  }));
}

function editGrid(grid, edit) {
  const { slot, sceneId, value } = edit;
  switch (edit.type) {
    case 'setLaunchMode':
      grid.launchMode = value;
      break;
    case 'setLaunchQuantization':
      grid.launchQuantization = value;
      break;
    case 'updateScene':
      Object.assign(grid.getScene(sceneId), { name: edit.name, color: edit.color });
      break;
    case 'setClipText':
      grid.getCell(slot.sceneId, slot.groupId, slot.trackId).item.setScoreText(edit.text);
      break;
    case 'updateClip':
      grid.getCell(slot.sceneId, slot.groupId, slot.trackId).mode = edit.mode;
      break;
    case 'moveScene':
      grid.moveScene(sceneId, edit.beforeSceneId ?? null);
      break;
    case 'setStop':
      grid.setCell(slot.sceneId, { groupId: slot.groupId, trackId: slot.trackId, kind: 'stop' });
      break;
    case 'clearCell':
      grid.clearCell(slot.sceneId, slot.groupId, slot.trackId);
      break;
    case 'removeScene':
      grid.removeScene(sceneId);
      break;
    default:
      throw new Error('Unknown grid edit ' + edit.type);
  }
}

export function clipsReference(project, edits, load) {
  const state = (p) => ({ xml: p.saveToString(), ...compilePair(p, () => p.saveToString()) });
  const before = state(project);
  const steps = edits.map((edit) => {
    const prior = project.saveToString();
    if (edit.place) {
      const { preview, placements } = prepareClipPlacement(project, edit.place);
      assert.deepEqual(preview.blockers, []);
      assert.ok(placements.length);
      for (const { track, item } of placements) track.push(item);
    } else editGrid(project.getClips(), edit);
    const next = state(project);
    return { changed: prior !== next.xml, ...next };
  });
  const { changed: _changed, ...saved } = steps.at(-1);
  assert.deepEqual(state(load(saved.xml)), saved);
  return { before, steps };
}
