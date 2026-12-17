import { it, expect } from 'vite-plus/test';
import { PianoRoll } from './piano-roll';
import { FieldType } from './piano-roll/field-type';
import { PianoNote } from './piano-roll/piano-note';
import { Scale } from './piano-roll/scale';
import { CompileData } from '../compile-data';
import { AddProcessor } from '../note-processors/add-processor';
import { TimeContext } from '../time/time-context';
import { TimePosition } from '../time/time-position';
import { TimeBehavior } from './time-behavior';

function makeRoll() {
  const roll = new PianoRoll();
  roll.setInstrumentId('2.25');
  const scale = new Scale();
  scale.baseFrequency = 200;
  scale.ratios = [1, 1.125, 1.25, 1.5, 1.75];
  roll.setScale(scale);
  roll.setTransposition(1);
  roll.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 17');
  const note = new PianoNote();
  note.start = 4;
  note.initFields(roll.getFieldDefinitions());
  note.getFields()[0]!.setValue(0.0625);
  note.setNoteTemplate('i <INSTR_ID> <START> <DUR> <FREQ> <AMP> 29');
  roll.addNote(note);
  return roll;
}
// Java PianoRoll.generateNotes expands the transposed degree before applying fields.
it.each([
  [0, 300],
  [1, 8.3],
  [2, 99],
] as const)('auditions raw encoding %i with defaults and per-note fields', (mode, pitch) => {
  const roll = makeRoll();
  roll.setPchGenerationMethod(mode);
  const saved = JSON.stringify(roll);
  expect(roll.prepareAudition(8, 2)).toMatchObject({
    startSeconds: 0,
    durationSeconds: -1,
    instrument: 2.25,
    pfields: [pitch, 1, 17],
  });
  expect(roll.prepareAudition(8, 2, 0, 32)).toMatchObject({
    instrument: 32.25,
    pfields: [pitch, 0.0625, 29],
  });
  expect(JSON.stringify(roll)).toBe(saved);
});
it('rounds discrete fields, accepts names and rejects stale and malformed pitches or templates', () => {
  const roll = makeRoll();
  roll.setInstrumentId('bell');
  const field = roll.getFieldDefinitions()[0]!;
  field.setFieldType(FieldType.DISCRETE);
  expect(roll.prepareAudition(8, 2, 0)).toMatchObject({
    instrument: 'bell',
    pfields: [300, 0, 29],
  });
  expect(() => roll.prepareAudition(8, 2, 99)).toThrow();
  expect(() => roll.prepareAudition(8, 5)).toThrow();
  roll.setNoteTemplate('i1 0 1 <MISSING>');
  expect(() => roll.prepareAudition(8, 2)).toThrow();
});

it('keeps authored placement and note processing in the normal Csound score', () => {
  const roll = makeRoll();
  const note = roll.getNotes()[0]!;
  note.octave = 8;
  note.scaleDegree = 2;
  note.duration = 0.75;
  roll.setTimeBehavior(TimeBehavior.NONE);
  roll.setStartTime(TimePosition.beats(3));
  const add = new AddProcessor();
  add.setPfield('4');
  add.setVal('100');
  roll.getNoteProcessorChain().addProcessor(add);

  expect(roll.prepareAudition(8, 2, 0)).toMatchObject({
    startSeconds: 0,
    durationSeconds: -1,
    pfields: [300, 0.0625, 29],
  });
  const score = roll.generateForCSD(new TimeContext(), new CompileData(), 0, -1);
  const authored = score.get(0)!;
  expect([1, 2, 3, 4, 5, 6].map((field) => Number(authored.getPField(field)))).toEqual([
    2.25, 7, 0.75, 400, 0.0625, 29,
  ]);
});
