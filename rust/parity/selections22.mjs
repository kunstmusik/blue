import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { GenericScore, beatsToDuration, beatsToTimePosition } = referenceRequire('index.js');

export function selectionEditCases({ add, canonical, replace }) {
  const phrase = (start, pitch) =>
    '<soundObject type="blue.soundObject.GenericScore"><name>Sine Phrase</name>' +
    '<startTime>' +
    start +
    '</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 ' +
    pitch +
    ' 0.2</score></soundObject>';
  const rows = [phrase(1, 510) + phrase(2, 520), phrase(3, 530) + phrase(4, 540), phrase(5, 550)];
  const sound = rows
    .map((items, index) => '<soundLayer name="Row ' + index + '">' + items + '</soundLayer>')
    .join('');
  const clip =
    '<audioClip><audioFile>media/held.wav</audioFile><numChannels>2</numChannels>' +
    '<audioDuration>3</audioDuration><start>1</start><duration>2</duration></audioClip>';
  const tracks = [rows[0], phrase(3, 530) + clip + phrase(4, 540), rows[2]]
    .map(
      (items, index) =>
        '<track name="Row ' +
        index +
        '" uniqueId="selection-track-' +
        index +
        '"' +
        (index === 1 ? ' muted="true"' : '') +
        '>' +
        items +
        '</track>',
    )
    .join('');
  add(
    'selection edit on sound layers',
    replace(canonical, '</soundLayer>', '</soundLayer>' + sound),
    { selectionCase: { group: 0, row: 1 } },
  );
  const mixedTime = replace(
    sound,
    '<startTime>1</startTime>',
    '<startTime type="BBF"><bar>1</bar><beat>2</beat><fraction>0</fraction></startTime>',
  );
  add(
    'selection edit rounds a shared move at each authored precision',
    replace(canonical, '</soundLayer>', '</soundLayer>' + mixedTime),
    { selectionCase: { group: 0, row: 1, delta: 2.125 } },
  );
  add(
    'selection edit on mixed tracks',
    replace(
      canonical,
      '  </score>',
      '<trackLayerGroup name="Tracks" uniqueId="selection-tracks"><tracks>' +
        tracks +
        '</tracks></trackLayerGroup>  </score>',
    ),
    { selectionCase: { group: 1, row: 0 } },
  );
}

export function selectionReference(project, { group, row, delta = 2 }, reload, timelineReference) {
  const score = project.getScore();
  const context = score.getTimeContext();
  const [first, second, third] = Array.from(score[group]).slice(row);
  const lead = first[0];
  const follow = second[0];
  const capture = (p) => ({
    xml: p.saveToString(),
    timeline: timelineReference(p.getScore()),
    csd: compilePair(p, () => p.saveToString()),
  });
  const before = capture(project);

  // Electron's score patch converts target beats to the authored start base
  // and appends cross-layer arrivals to the destination in source order.
  first.splice(0, 1);
  second.splice(0, 1);
  for (const [item, destination] of [
    [lead, second],
    [follow, third],
  ]) {
    const start = item.getStartTime();
    item.setStartTime(
      beatsToTimePosition(start.toBeats(context) + delta, start.getTimeBase(), context),
    );
    destination.push(item);
  }
  const moved = capture(project);

  // Electron's clipboard translates relative start and row offsets, then
  // inserts detached copies with the original authoring bases and color.
  const clipboard = [lead, follow].map((item) => item.deepCopy());
  second.splice(second.indexOf(lead), 1);
  third.splice(third.indexOf(follow), 1);
  const cut = capture(project);
  const firstBeat = clipboard[0].getStartTime().toBeats(context);
  for (const [item, layer] of [
    [clipboard[0], first],
    [clipboard[1], second],
  ]) {
    const start = item.getStartTime();
    const duration = item.getSubjectiveDuration();
    assert.ok(item instanceof GenericScore);
    item.setStartTime(
      beatsToTimePosition(8 + start.toBeats(context) - firstBeat, start.getTimeBase(), context),
    );
    item.setSubjectiveDuration(
      beatsToDuration(duration.toBeats(context), duration.getTimeBase(), context),
    );
    layer.push(item);
  }
  const pasted = capture(project);
  const reopened = capture(reload(pasted.xml));
  assert.deepEqual(reopened, pasted);
  return { before, moved, cut, pasted, reopened };
}
