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

  const resize = (start, duration) => ({ type: 'resizeNote', index: 0, start, duration });
  const originalEvent = noteLine('5.0', '261.62558');
  const firstTrimEvent = 'i1\t5.0\t2.25\t261.62558\t261.62558\t80\t0\t1';
  const secondTrimEvent = 'i1\t5.75\t1.5\t261.62558\t261.62558\t80\t0\t1';
  add('placed PianoRoll note first trim', xml, {
    pianoRollSteps: [{ op: resize(0, 3), replaces: [originalEvent, firstTrimEvent] }],
  });
  add('placed PianoRoll resize second note', xml, {
    pianoRollSteps: [
      {
        op: { ...resize(0, 3), index: 1 },
        replaces: [noteLine('5.0', '784.87674'), 'i1\t5.0\t2.25\t784.87674\t784.87674\t80\t0\t1'],
      },
    ],
  });
  add('placed PianoRoll note resize', xml, {
    pianoRollSteps: [
      { op: { ...resize(0, 3), index: 11 }, invalid: 'index' },
      { op: resize(1e308, 1e308), invalid: 'time' },
      { op: resize(0, 0), invalid: 'duration' },
      { op: resize(0, -1), invalid: 'duration' },
      { op: resize(1e16, 1), invalid: 'duration' },
      { op: resize(0, 4) },
      { op: resize(0, 3), replaces: [originalEvent, firstTrimEvent] },
      { op: resize(0, 3) },
      { op: resize(1, 2), replaces: [firstTrimEvent, secondTrimEvent] },
      { op: resize(1, 2) },
    ],
  });
  add('placed PianoRoll note extension', xml, {
    pianoRollSteps: [
      {
        op: resize(0, 12),
        extendsRoll: true,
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
  const steps = edits.map(({ op, invalid, replaces, extendsRoll }) => {
    if (!invalid) {
      const note = roll.getNotes()[op.index];
      if (op.type === 'resizeNote') {
        note.setStart(op.start);
        note.setDuration(op.duration);
      } else {
        note.setStart(op.start);
        note.setOctave(op.octave);
        note.setScaleDegree(op.scaleDegree);
      }
    }
    const snapshot = capture(project);
    const changed = snapshot.xml !== previous.xml;
    assert.equal(changed, Boolean(replaces || extendsRoll));
    if (replaces) {
      const [oldEvent, movedEvent] = replaces;
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const lines = previous.csd[profile].split('\n');
        assert.equal(lines.filter((line) => line === oldEvent).length, 1);
        assert.ok(!lines.includes(movedEvent));
        const expected = lines.map((line) => (line === oldEvent ? movedEvent : line)).sort();
        assert.deepEqual(snapshot.csd[profile].split('\n').sort(), expected);
      }
    } else if (extendsRoll) {
      // The local extent changes from 8 to 12. The placement still spans beats
      // 5–11, so the second chord now starts at 7 and the siblings last 2 beats.
      for (const profile of ['toCSD', 'toDiskCSD']) {
        let retimed = 0;
        const expected = previous.csd[profile].split('\n').map((line) => {
          if (!/^i1\t(5|8)\.0\t3\t/.test(line)) return line;
          retimed++;
          if (line === 'i1\t5.0\t3\t261.62558\t261.62558\t80\t0\t1')
            return 'i1\t5.0\t6\t261.62558\t261.62558\t80\t0\t1';
          return line
            .replace(/^i1\t8\.0\t3\t/, 'i1\t7.0\t2\t')
            .replace(/^i1\t5\.0\t3\t/, 'i1\t5.0\t2\t');
        });
        assert.equal(retimed, 11, profile);
        assert.deepEqual(snapshot.csd[profile].split('\n').sort(), expected.sort(), profile);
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
