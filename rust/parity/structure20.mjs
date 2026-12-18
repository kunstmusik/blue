import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { GenericScore, beatsToTimePosition } = referenceRequire('index.js');

export function structureCases({ add, sparse, replace }) {
  const xml = replace(
    sparse,
    '</soundLayer>',
    '</soundLayer><soundLayer name="Phrases"><backgroundColor>1193046</backgroundColor></soundLayer>',
  );
  add('structure creates, duplicates and deletes a phrase', xml, {
    timeline: true,
    structureStart: 2.5,
  });
}

function capture(project, timelineReference) {
  const score = project.getScore();
  return {
    layers: Array.from(score[0], (layer, index) => ({
      name: layer.getName(),
      path: [0, index],
    })),
    xml: project.saveToString(),
    csd: compilePair(project, () => project.saveToString()),
    timeline: timelineReference(score),
  };
}

export function structureReference(project, start, reload, timelineReference) {
  const score = project.getScore();
  const layer = score[0][1];
  const context = score.getTimeContext();
  assert.equal(layer.length, 0);

  // Equivalent to Electron's Add and paste operations on a sound layer.
  const object = new GenericScore();
  object.setStartTime(beatsToTimePosition(start, object.getStartTime().getTimeBase(), context));
  object.setBackgroundColor(layer.getBackgroundColor());
  layer.push(object);
  const created = capture(project, timelineReference);

  const copy = object.deepCopy();
  const end = start + object.getSubjectiveDuration().toBeats(context);
  copy.setStartTime(beatsToTimePosition(end, object.getStartTime().getTimeBase(), context));
  layer.push(copy);
  const duplicated = capture(project, timelineReference);

  copy.setScoreText('i1 0 2 550 0.2');
  assert.notEqual(object.getScoreText(), copy.getScoreText());
  const edited = capture(project, timelineReference);
  layer.splice(layer.indexOf(object), 1);
  const deleted = capture(project, timelineReference);
  const reopened = capture(reload(deleted.xml), timelineReference);
  assert.deepEqual(reopened, deleted);
  for (const profile of ['toCSD', 'toDiskCSD']) {
    assert.equal(
      new Set([created, duplicated, edited, deleted].map(({ csd }) => csd[profile])).size,
      4,
    );
  }
  return { created, duplicated, edited, deleted, reopened };
}
