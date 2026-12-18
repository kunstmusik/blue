import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { GenericScore, PolyObject, beatsToDuration, beatsToTimePosition } =
  referenceRequire('index.js');

export function objectPropertyCases({ add }) {
  const xml = readFileSync(
    new URL('../crates/blue-data/tests/targets.blue', import.meta.url),
    'utf8',
  );
  const inner = 2;
  const poly = 1;
  const step = (index, op, rejected = false) => ({ index, op, rejected });
  add('score object properties inside a nested PolyObject', xml, {
    nested: true,
    objectPropertySteps: [
      step(inner, { type: 'rename', name: 'Sine Phrase' }),
      step(inner, { type: 'setColor', color: 0x404040 }),
      step(inner, { type: 'rename', name: 'Sine & Bell' }),
      step(poly, { type: 'rename', name: 'Suite <A>' }),
      step(inner, { type: 'setColor', color: 0xff2468ac }),
      step(poly, { type: 'setStart', beats: 3.5, timeBase: 'SMPTE' }),
      step(inner, { type: 'setStart', beats: 0.5, timeBase: 'FRAME' }),
      step(inner, { type: 'setDuration', beats: 1.5, timeBase: 'BBF' }),
      step(inner, { type: 'setDuration', beats: 0, timeBase: 'BEATS' }, true),
      step(poly, { type: 'setDuration', beats: 3, timeBase: 'SECONDS' }),
      step(poly, { type: 'enableRepeatPoint' }, true),
      step(poly, { type: 'setTimeBehavior', behavior: 'REPEAT_CLASSIC' }),
      step(poly, { type: 'enableRepeatPoint' }),
      step(poly, { type: 'enableRepeatPoint' }),
      step(poly, { type: 'setRepeatPoint', beats: 2, timeBase: 'BBST' }),
      step(poly, { type: 'setTimeBehavior', behavior: 'NONE' }),
      step(poly, { type: 'disableRepeatPoint' }, true),
      step(poly, { type: 'setTimeBehavior', behavior: 'REPEAT' }),
      step(poly, { type: 'setRepeatPoint', beats: 0, timeBase: 'BEATS' }),
      step(inner, { type: 'setTimeBehavior', behavior: 'REPEAT' }),
      step(inner, { type: 'enableRepeatPoint' }),
      step(inner, { type: 'disableRepeatPoint' }),
    ],
  });
}

function placements(project) {
  const [[layer]] = project.getScore();
  const [sibling, poly] = layer;
  assert.ok(poly instanceof PolyObject);
  const [[inner]] = poly;
  assert.ok(sibling instanceof GenericScore && inner instanceof GenericScore);
  return [sibling, poly, inner];
}

function applyReference(item, context, op) {
  // The Electron patch checks AbstractSoundObject for repeat behavior. PolyObject
  // exposes the same authored properties directly through the TypeScript model.
  switch (op.type) {
    case 'rename':
      item.setName(op.name);
      break;
    case 'setColor': {
      const color = op.color | 0xff000000;
      if ((item.getBackgroundColor() | 0xff000000) !== color) item.setBackgroundColor(color);
      break;
    }
    case 'setStart':
      item.setStartTime(beatsToTimePosition(op.beats, op.timeBase, context));
      break;
    case 'setDuration':
      item.setSubjectiveDuration(beatsToDuration(op.beats, op.timeBase, context));
      break;
    case 'setTimeBehavior':
      item.setTimeBehavior(op.behavior);
      break;
    case 'enableRepeatPoint':
      if (!item.getRepeatPoint()) item.setRepeatPoint(item.getSubjectiveDuration());
      break;
    case 'disableRepeatPoint':
      item.setRepeatPoint(null);
      break;
    case 'setRepeatPoint':
      item.setRepeatPoint(op.beats === 0 ? null : beatsToDuration(op.beats, op.timeBase, context));
      break;
    default:
      throw new Error('Unknown score object property edit ' + op.type);
  }
}

export function objectPropertiesReference(project, edits, reload, timelineReference) {
  function capture(current) {
    const score = current.getScore();
    const context = score.getTimeContext();
    const time = (value) => ({ beats: value.toBeats(context), timeBase: value.getTimeBase() });
    const objects = placements(current).map((item) => {
      const repeatPoint = item.getRepeatPoint();
      return {
        name: item.getName(),
        kind: item instanceof PolyObject ? 'polyObject' : 'genericScore',
        backgroundColor: item.getBackgroundColor() | 0xff000000,
        start: time(item.getStartTime()),
        duration: time(item.getSubjectiveDuration()),
        timeBehavior: item.getTimeBehavior(),
        repeatPoint: repeatPoint && time(repeatPoint),
      };
    });
    return {
      objects,
      timeline: timelineReference(score),
      xml: current.saveToString(),
      csd: compilePair(current, () => current.saveToString()),
    };
  }

  const before = capture(project);
  const subjects = placements(project);
  const context = project.getScore().getTimeContext();
  let previous = before;
  const steps = edits.map(({ index, op, rejected }) => {
    if (!rejected) applyReference(subjects[index], context, op);
    const state = capture(project);
    const changed = state.xml !== previous.xml;
    assert.deepEqual(state.objects[0], before.objects[0], 'same-name sibling');
    if (rejected) assert.deepEqual(state, previous);
    previous = state;
    return { changed, ...state };
  });
  const reopened = capture(reload(previous.xml));
  assert.deepEqual(reopened, previous);
  return { before, steps, reopened };
}
