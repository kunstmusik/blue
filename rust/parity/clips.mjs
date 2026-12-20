import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';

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
    editGrid(project.getClips(), edit);
    const next = state(project);
    return { changed: prior !== next.xml, ...next };
  });
  const { changed: _changed, ...saved } = steps.at(-1);
  assert.deepEqual(state(load(saved.xml)), saved);
  return { before, steps };
}
