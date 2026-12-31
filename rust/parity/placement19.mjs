import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { beatsToDuration, beatsToTimePosition } = referenceRequire('index.js');

export function placementCases({ add, sparse, replace }) {
  const timed = replace(
    sparse,
    '<score>',
    `<score><timeContext><tempoMap><enabled>true</enabled>
      <tempoPoint beat="0" tempo="120"/>
    </tempoMap></timeContext>`,
  );
  const xml = replace(
    timed,
    '</soundLayer>',
    `<soundObject type="blue.soundObject.GenericScore">
      <startTime type="SECONDS"><totalSeconds>1.25</totalSeconds></startTime>
      <subjectiveDuration type="BBT"><bars>0</bars><beats>2</beats><ticks>0</ticks></subjectiveDuration>
      <name>Sine Phrase</name><timeBehavior>0</timeBehavior>
      <score>i1 0 2 550 0.2</score>
    </soundObject></soundLayer>`,
  );
  add('placement move and resize of an equal-name sibling', xml, {
    timeline: true,
    placementEdits: [
      { type: 'move', start: 1.5 },
      { type: 'resizeLeft', start: 1.75 },
      { type: 'resizeRight', end: 3.25 },
      { type: 'resizeRight', end: 3.25 },
    ],
  });
}

// Electron uses these TimePosition and TimeDuration conversions for GenericScore geometry.
function editPlacement(object, context, op) {
  const start = object.getStartTime();
  const duration = object.getSubjectiveDuration();
  if (op.type === 'move') {
    object.setStartTime(beatsToTimePosition(op.start, start.getTimeBase(), context));
  } else if (op.type === 'resizeLeft') {
    const end = start.toBeats(context) + duration.toBeats(context);
    const next = beatsToTimePosition(op.start, start.getTimeBase(), context);
    object.setStartTime(next);
    object.setSubjectiveDuration(
      beatsToDuration(end - next.toBeats(context), duration.getTimeBase(), context),
    );
  } else if (op.type === 'resizeRight') {
    object.setSubjectiveDuration(
      beatsToDuration(op.end - start.toBeats(context), duration.getTimeBase(), context),
    );
  } else {
    throw new Error('Unknown placement operation ' + op.type);
  }
}

export function placementReference(project, edits, priorCsd, reload, timelineReference) {
  const score = project.getScore();
  const [first, second] = score[0][0];
  assert.equal(first.getName(), second.getName());
  assert.notEqual(first.getScoreText(), second.getScoreText());
  const context = score.getTimeContext();
  const save = () => project.saveToString();
  let previousXml = save();
  let previousCsd = { toCSD: priorCsd.toCSD, toDiskCSD: priorCsd.toDiskCSD };
  const steps = edits.map((op) => {
    editPlacement(second, context, op);
    const xml = save();
    const changed = xml !== previousXml;
    const csd = compilePair(project, save);
    assert.equal(csd.toCSD !== previousCsd.toCSD, changed);
    assert.equal(csd.toDiskCSD !== previousCsd.toDiskCSD, changed);
    assert.match(csd.toCSD, /^i1\t0\.0\t2\t660\t0\.25$/m);
    previousXml = xml;
    previousCsd = csd;
    return { xml, changed, csd, timeline: timelineReference(score) };
  });
  const reopened = reload(save());
  assert.equal(reopened.saveToString(), save());
  const csd = compilePair(reopened, () => reopened.saveToString());
  const timeline = timelineReference(reopened.getScore());
  assert.deepEqual(csd, previousCsd);
  assert.deepEqual(timeline, steps.at(-1).timeline);
  return { steps, reopened: { csd, timeline } };
}
