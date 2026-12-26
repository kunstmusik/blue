import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { AudioClip, GenericScore, beatsToDuration, beatsToTimePosition, readAudioClipScoreTempo } =
  referenceRequire('index.js');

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

  const mixed = replace(
    canonical,
    '  </score>',
    '<trackLayerGroup name="Mixed" uniqueId="mixed"><tracks>' +
      '<track uniqueId="arrange" muted="true">' +
      phrase(1, 530) +
      '<audioClip><audioFile>media/held.wav</audioFile><numChannels>2</numChannels>' +
      '<audioDuration>4</audioDuration><startTime>5</startTime><duration>3</duration></audioClip>' +
      phrase(12, 540) +
      '</track></tracks></trackLayerGroup>  </score>',
  );
  const bounded = replace(
    replace(mixed, /(<globalOrcSco>[\s\S]*?<globalSco>)/, '$1t 0 120'),
    '<duration>3</duration></audioClip>',
    '<subjectiveDuration type="SECONDS"><totalSeconds>1.5</totalSeconds></subjectiveDuration>' +
      '<audioTiming version="1" mode="original" endSeconds="1.5"/></audioClip>',
  );
  const donor =
    '<audioClip><name>Donor</name><audioFile>media/take.wav</audioFile>' +
    '<numChannels>2</numChannels><audioDuration>6</audioDuration><fileStart>0.25</fileStart>' +
    '<startTime>16</startTime>';
  for (const [name, project, duration] of [
    ['plain', mixed, '<duration>2</duration>'],
    [
      'bounded Original with Global Score tempo',
      bounded,
      '<subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration>' +
        '<audioTiming version="1" mode="original" endSeconds="1.25"/>',
    ],
  ]) {
    const replacement = donor + duration + '<fadeIn>0.1</fadeIn></audioClip>';
    add(
      'selection edit replaces Track audio ' + name,
      replace(project, '</track>', replacement + '</track>'),
      { selectionCase: { group: 1, row: 0, replacement } },
    );
  }
  add('selection edit on interleaved Track bounded Original with Global Score tempo', bounded, {
    selectionCase: { group: 1, row: 0, transform: { kind: 'reverse' } },
  });
  for (const kind of Object.keys(trackStarts)) {
    const transform = kind === 'shift' ? { kind, beats: -0.5 } : { kind };
    add('selection edit on interleaved Track ' + kind, mixed, {
      selectionCase: { group: 1, row: 0, transform },
    });
  }
}

// TrackLayerGroupCanvas.tsx uses the occupied span [1, 8]. Reversing Score
// start slots or averaging extreme centers would give different results.
const trackStarts = {
  alignLeft: [1, 1],
  alignCenter: [4, 3],
  alignRight: [7, 5],
  followTheLeader: [1, 2],
  reverse: [7, 1],
  shift: [0.5, 4.5],
};

export function selectionReference(
  project,
  { group, row, delta = 2, transform, replacement },
  reload,
  timelineReference,
) {
  const score = project.getScore();
  const context = score.getTimeContext();
  const [first, second, third] = Array.from(score[group]).slice(row);
  const capture = (p) => ({
    xml: p.saveToString(),
    timeline: timelineReference(p.getScore()),
    csd: compilePair(p, () => p.saveToString()),
  });
  const before = capture(project);
  if (transform || replacement) {
    if (replacement) {
      // Electron's patch-score.ts copies a source clip and overrides placement,
      // except that a bounded excerpt retains its own duration. Keep the slot.
      const clip = AudioClip.copyFrom(first[3]);
      clip.setStartTime(first[1].getStartTime());
      if (!clip.getExcerpt()) clip.setSubjectiveDuration(first[1].getSubjectiveDuration());
      first.splice(1, 1, clip);
    } else {
      // Apply the reference starts through the live TypeScript placement model.
      // Preserve authored slots, including the unselected trailing object.
      for (const [slot, beat] of trackStarts[transform.kind].entries()) {
        const item = first[slot];
        const start = item.getStartTime();
        item.setStartTime(beatsToTimePosition(beat, start.getTimeBase(), context));
      }
    }
    const snapshot = (p) => {
      const current = p.getScore();
      const time = current.getTimeContext();
      const clip = current[group][row][1];
      const clock = time.getTempoMap().isEnabled()
        ? time.getTempoMap()
        : readAudioClipScoreTempo(p.getGlobalOrcSco().getGlobalSco())?.clock;
      const startBeat = clip.getStartTime().toBeats(time);
      const durationBeats = clip.getTimelineDurationBeats(time, clock);
      return { ...capture(p), clip: { startBeat, durationBeats } };
    };
    const arranged = snapshot(project);
    const reopened = snapshot(reload(arranged.xml));
    assert.deepEqual(reopened, arranged);
    return { before, arranged, reopened };
  }

  // Electron's score patch converts target beats to the authored start base
  // and appends cross-layer arrivals to the destination in source order.
  const lead = first[0];
  const follow = second[0];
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
