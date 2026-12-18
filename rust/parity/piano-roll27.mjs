import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { matchExampleParameterIds } from './example-parameter-ids.mjs';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { PianoRoll, getSnapValue, readProjectXml } = referenceRequire('index.js');
const fixture = '../../examples/soundObjects/pianoRoll.blue';

export function pianoRollCases({ add }) {
  const xml = readFileSync(new URL(fixture, import.meta.url), 'utf8');
  assert.equal(
    createHash('sha256').update(xml).digest('hex'),
    'd80f15a9a1587513a6bbc6b9963415528f60f8beebacb5e81e359e6a362e8975',
    'Review the updated PianoRoll example before generation',
  );
  const move = { type: 'moveNote', index: 0, start: 0.5, octave: 9, scaleDegree: 1 };
  const noteLine = (beat, pitch) => `i1\t${beat}\t3\t${pitch}\t${pitch}\t80\t0\t1`;
  const moved = noteLine('5.375', '854.0888976620281');
  add('placed PianoRoll note move', xml, {
    pianoRollSteps: [
      { op: { ...move, index: 11 }, invalid: 'index' },
      { op: { ...move, scaleDegree: 13 }, invalid: 'pitch' },
      { op: { ...move, start: 0, octave: 8, scaleDegree: 0 } },
      { op: move, replaces: [noteLine('5.0', '261.62558'), moved] },
      { op: move },
      {
        op: { ...move, start: 1, octave: 2, scaleDegree: 0 },
        replaces: [moved, noteLine('5.75', '0.3588828257887517')],
      },
    ],
  });

  // Change only the first roll to octave.pitch-class with a negative transposition.
  const pchXml = xml
    .replace(
      '<pchGenerationMethod>0</pchGenerationMethod>',
      '<pchGenerationMethod>1</pchGenerationMethod>',
    )
    .replace('<transposition>0</transposition>', '<transposition>-17</transposition>');
  add('placed PianoRoll PCH note move', pchXml, {
    pianoRollSteps: [
      {
        op: { ...move, start: 1, octave: 8, scaleDegree: 4 },
        replaces: [noteLine('5.0', '6.9'), noteLine('5.75', '6.13')],
      },
    ],
  });
}

function pianoRolls(project) {
  const rolls = [];
  for (const group of project.getScore()) {
    for (const layer of group) {
      for (const item of layer) {
        if (item instanceof PianoRoll) rolls.push(item);
      }
    }
  }
  assert.deepEqual(
    rolls.map((roll) => roll.getName()),
    Array(3).fill('PianoRoll'),
  );
  const context = project.getScore().getTimeContext();
  assert.deepEqual(
    rolls.map((roll) => roll.getStartTime().toBeats(context)),
    [5, 0, 2],
  );
  return rolls;
}

export function pianoRollReference(name, xml, edits) {
  const report = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const project = report.value;
  function capture(current) {
    const context = current.getScore().getTimeContext();
    const rolls = pianoRolls(current).map((roll) => {
      const midi = roll.getPchGenerationMethod() === 2;
      const snapValue = roll.getSnapValueEnum();
      const snap = getSnapValue(snapValue);
      assert.equal(snap.category, 'MUSICAL');
      return {
        notes: roll.getNotes().map(({ start, duration, octave, scaleDegree }) => ({
          start,
          duration,
          octave,
          scaleDegree,
        })),
        degrees: midi ? 12 : roll.getScale().getNumScaleDegrees(),
        midi,
        durationBeats: roll.getSubjectiveDuration().toBeats(context),
        pixelSecond: roll.getPixelSecond(),
        noteHeight: roll.getNoteHeight(),
        snapEnabled: roll.isSnapEnabled(),
        snapValue,
        snapBeats: snap.baseValue,
        template: roll.getNoteTemplate(),
      };
    });
    return {
      rolls,
      xml: current.saveToString(),
      csd: compilePair(current, () => current.saveToString()),
    };
  }

  const before = capture(project);
  const [roll] = pianoRolls(project);
  assert.equal(before.rolls[0].degrees, 13);
  assert.deepEqual(before.rolls[0].notes[0], { start: 0, duration: 4, octave: 8, scaleDegree: 0 });
  let previous = before;
  const steps = edits.map(({ op, invalid, replaces }) => {
    if (!invalid) {
      const note = roll.getNotes()[op.index];
      note.setStart(op.start);
      note.setOctave(op.octave);
      note.setScaleDegree(op.scaleDegree);
    }
    const snapshot = capture(project);
    const changed = snapshot.xml !== previous.xml;
    assert.equal(changed, Boolean(replaces));
    if (replaces) {
      const [oldEvent, movedEvent] = replaces;
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const lines = previous.csd[profile].split('\n');
        assert.equal(lines.filter((line) => line === oldEvent).length, 1);
        assert.ok(!lines.includes(movedEvent));
        const expected = lines.map((line) => (line === oldEvent ? movedEvent : line)).sort();
        assert.deepEqual(snapshot.csd[profile].split('\n').sort(), expected);
      }
    } else {
      assert.deepEqual(snapshot, previous);
    }
    previous = snapshot;
    return { changed, ...snapshot };
  });
  const reloaded = readProjectXml(previous.xml, { kind: 'project', label: 'saved.blue' });
  assert.ok(reloaded.ok, JSON.stringify(reloaded.diagnostics));
  const reopened = capture(reloaded.value);
  assert.deepEqual(reopened, previous);
  return {
    report: { ok: report.ok, diagnostics: report.diagnostics },
    pianoRoll: { before, steps, reopened, diagnostics: reloaded.diagnostics },
  };
}

export function verifyPianoRoll(actual, expected, label) {
  const sort = (issues) =>
    issues.toSorted((a, b) => a.code.localeCompare(b.code) || a.path.localeCompare(b.path));
  assert.equal(actual.report.ok, true, label);
  assert.deepEqual(sort(actual.report.diagnostics), sort(expected.report.diagnostics), label);
  const { before, steps, reopened, diagnostics } = actual.pianoRoll;
  const reference = expected.pianoRoll;
  assert.deepEqual(
    sort(diagnostics),
    sort(reference.diagnostics),
    label + ' canonical diagnostics',
  );

  const normalize = matchExampleParameterIds(before.xml, reference.before.xml, label);
  function compare(snapshot, expectedSnapshot, stage) {
    assert.deepEqual(
      { ...snapshot, xml: normalize(snapshot.xml) },
      expectedSnapshot,
      label + ' ' + stage,
    );
  }

  compare(before, reference.before, 'original');
  assert.equal(steps.length, reference.steps.length, label);
  for (const [index, snapshot] of steps.entries()) {
    compare(snapshot, reference.steps[index], 'edit ' + index);
  }
  compare(reopened, reference.reopened, 'canonical reload');
}
