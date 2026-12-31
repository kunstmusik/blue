import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { matchExampleParameterIds } from './example-parameter-ids.mjs';
import { launcherReference } from './clips.mjs';
import { compilePair } from './exercise.mjs';
import { editReferenceFields, pianoRollFieldCases } from './piano-roll-fields34.mjs';
import { pianoNoteValueCases } from './piano-roll-note-values35.mjs';
import { pianoRollTimingCases } from './piano-roll-timing36.mjs';
import { referenceRequire } from './reference-build.mjs';

const { PianoNote, PianoRoll, Scale, parseScalaScale, readProjectXml, snapValueToBeats } =
  referenceRequire('index.js');
const fixture = '../../examples/soundObjects/pianoRoll.blue';

export function pianoRollCases({ add }) {
  // Run both publication states through the ordinary project XML + dual CSD
  // comparator. No project-code mutations or desktop draft API cross the wire.
  const linked = readFileSync(
    new URL('../fixtures/resource-piano-roll.blue', import.meta.url),
    'utf8',
  );
  const changed = linked.replace(
    /(<soundObject [^>]*objRefId="two">[\s\S]*?<\/soundObject>)/,
    (definition) =>
      definition
        .replace('<name>Phrase</name>', '<name>Edited</name>')
        .replace('<start>0.5</start>', '<start>1</start>')
        .replace('<scaleDegree>0</scaleDegree>', '<scaleDegree>2</scaleDegree>'),
  );
  assert.notEqual(changed, linked);
  add('PianoRoll linked definition before Item Save', linked, { projectCode: [] });
  add('PianoRoll linked definition after Item Save', changed, { projectCode: [] });
  const sourceMove = { type: 'moveNote', index: 0, start: 1, octave: 8, scaleDegree: 4 };
  const clips = readFileSync(
    new URL('../fixtures/clip-source-piano-roll.blue', import.meta.url),
    'utf8',
  );
  add('PianoRoll direct Clips bin source', clips, {
    clipRollMove: sourceMove,
  });
  const source = readFileSync(
    new URL('../fixtures/pattern-source-piano-roll.blue', import.meta.url),
    'utf8',
  );
  add('PianoRoll repeated Pattern row source', source, {
    patternSourceRow: 1,
    pianoRollSteps: [
      { op: sourceMove, sourceStarts: [0, 1, 8, 9] },
      { op: sourceMove },
      { op: { ...sourceMove, index: 1 }, invalid: 'index' },
    ],
  });
  const xml = readFileSync(new URL(fixture, import.meta.url), 'utf8');
  assert.equal(
    createHash('sha256').update(xml).digest('hex'),
    'd80f15a9a1587513a6bbc6b9963415528f60f8beebacb5e81e359e6a362e8975',
    'Review the updated PianoRoll example before generation',
  );
  pianoRollTimingCases(add, xml);
  const move = { type: 'moveNote', index: 0, start: 0.5, octave: 9, scaleDegree: 1 };
  const noteLine = (beat, pitch, duration = '3') =>
    `i1\t${beat}\t${duration}\t${pitch}\t${pitch}\t80\t0\t1`;
  pianoRollTextCases(add, xml, noteLine);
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

  // Reopen the original example after each gesture in the desktop reference.
  // Only the final state of a differential case crosses the reload boundary.
  const chordStart = [originalEvent, noteLine('5.0', '309.80147127654806')];
  const chordPitch = ['284.69629922067605', '337.120440502706'];
  const chordMoved = chordPitch.map((pitch) => noteLine('5.75', pitch));
  const chordTrimmed = chordPitch.map((pitch) => noteLine('6.5', pitch, '2.25'));
  const indices = [0, 2];
  const chord = [
    {
      op: {
        type: 'moveNotes',
        notes: indices.map((index) => ({ index, start: 1, octave: 8, scaleDegree: index + 1 })),
      },
      eventChanges: chordStart.map((line, i) => [line, chordMoved[i]]),
    },
    {
      op: {
        type: 'resizeNotes',
        notes: indices.map((index) => ({ index, start: 2, duration: 3 })),
      },
      eventChanges: chordMoved.map((line, i) => [line, chordTrimmed[i]]),
    },
    {
      op: { type: 'removeNotes', indices },
      eventChanges: chordTrimmed.map((line) => [line]),
    },
  ];
  for (const [i, step] of chord.entries()) {
    add('placed PianoRoll chord reload after ' + step.op.type, xml, {
      pianoRollSteps: chord.slice(0, i + 1),
    });
  }

  const chordCopy = { indices, start: 5, octave: 8, scaleDegree: 0 };
  add('placed PianoRoll chord paste at beat 5', xml, {
    pianoRollSteps: [
      {
        op: copiedPianoNotes(xml, chordCopy),
        copy: chordCopy,
        pasted: ['261.62558', '309.80147127654806'].map((pitch) =>
          noteLine('8.333333333333332', pitch, '2.6666666667'),
        ),
      },
    ],
  });

  // Give the first roll two ordered defaults and one middle note its own values and template.
  const fieldsXml = xml
    .replace('80 0 1</noteTemplate>', '&lt;gain&gt; &lt;route&gt; 1</noteTemplate>')
    .replace(
      '<pianoNote>',
      '<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="100" default="67.5"/>' +
        '<fieldDef name="route" fieldType="DISCRETE" min="0" max="4" default="0.49999999999999994"/><pianoNote>',
    )
    .replace(
      /(<scaleDegree>10<\/scaleDegree>[\s\S]*?)80 0 1<\/noteTemplate>/,
      '$1&lt;gain&gt; &lt;route&gt; 0</noteTemplate>' +
        '<field name="gain" val="71.25"/><field name="route" val="3"/>',
    );
  pianoRollPropertiesCases(add, xml, fieldsXml, noteLine);
  pianoRollScaleCases(add, fieldsXml);
  pianoRollFieldCases(add, fieldsXml, noteLine);
  pianoNoteValueCases(add, fieldsXml, noteLine);
  const append = { type: 'addNote', start: 2, duration: 1, octave: 10, scaleDegree: 0 };
  add('placed PianoRoll note creation', fieldsXml, {
    pianoRollSteps: [
      { op: { ...append, start: -1 }, invalid: 'start' },
      { op: { ...append, start: 1e308, duration: 1e308 }, invalid: 'time' },
      { op: { ...append, duration: 0 }, invalid: 'duration' },
      { op: { ...append, start: 1e16 }, invalid: 'duration' },
      { op: { ...append, scaleDegree: 13 }, invalid: 'pitch' },
      {
        op: append,
        added: {
          event: 'i1\t6.5\t0.75\t2354.63022\t2354.63022\t67.5\t0\t1',
          xml:
            '<pianoNote><octave>10</octave><scaleDegree>0</scaleDegree><start>2</start>' +
            '<duration>1</duration><field name="gain" val="67.5"/>' +
            '<field name="route" val="0"/></pianoNote>',
        },
      },
    ],
  });
  // Existing explicit values are safe. Materializing the fractional default
  // would round it to 1 and produce XML that cannot be read back.
  const invalidDefault = xml.replace(
    /<pianoNote>[\s\S]*?<\/soundObject>/,
    (notes) =>
      '<fieldDef name="route" fieldType="DISCRETE" min="0" max="0.75" default="0.75"/>' +
      notes.replaceAll('</pianoNote>', '<field name="route" val="0"/></pianoNote>'),
  );
  add('placed PianoRoll unsafe note default', invalidDefault, {
    pianoRollSteps: [{ op: append, invalid: 'fieldDefault' }],
  });
  add('placed PianoRoll middle note removal', fieldsXml, {
    pianoRollSteps: [
      { op: { type: 'removeNote', index: 11 }, invalid: 'index' },
      {
        op: { type: 'removeNote', index: 5 },
        removed: {
          event: 'i1\t5.0\t3\t609.11118121882\t609.11118121882\t71.25\t3\t0',
          xml:
            '<pianoNote><octave>8</octave><scaleDegree>10</scaleDegree><start>0</start>' +
            '<duration>4</duration><noteTemplate>' +
            'i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;FREQ&gt; ' +
            '&lt;gain&gt; &lt;route&gt; 0</noteTemplate><field name="gain" val="71.25"/>' +
            '<field name="route" val="3"/></pianoNote>',
        },
      },
    ],
  });

  // The first selected note starts later. Time follows the earliest note, and
  // pitch follows the first selection. The second note carries the override.
  const fieldCopy = { indices: [7, 5], start: 1, octave: 8, scaleDegree: 4 };
  const paste = copiedPianoNotes(fieldsXml, fieldCopy);
  const [first, second] = paste.notes;
  add('placed PianoRoll paste fields and override', fieldsXml, {
    pianoRollSteps: [
      { op: { ...paste, notes: [] }, invalid: 'empty' },
      { op: { ...paste, notes: [first, { ...second, start: -1 }] }, invalid: 'start' },
      { op: { ...paste, notes: [first, { ...second, scaleDegree: 13 }] }, invalid: 'pitch' },
      {
        op: { ...paste, notes: [first, { ...second, fieldValues: [71.25, 3, 1] }] },
        invalid: 'fieldCount',
      },
      {
        op: { ...paste, notes: [first, { ...second, fieldValues: [71.25, 5] }] },
        invalid: 'fieldValue',
      },
      {
        op: { ...paste, notes: [first, { ...second, noteTemplate: 'invalid\0text' }] },
        invalid: 'template',
      },
      {
        op: paste,
        copy: fieldCopy,
        pasted: [
          noteLine('8.333333333333332', '366.84848423206205', '2.6666666667'),
          'i1\t5.666666666666667\t2.6666666667\t662.8239592951401\t662.8239592951401\t71.25\t3\t0',
        ],
      },
    ],
  });

  const moves = [
    { index: 7, start: 3, octave: 8, scaleDegree: 4 },
    { index: 1, start: 1, octave: 9, scaleDegree: 1 },
  ];
  const spans = [
    { index: 7, start: 4, duration: 3 },
    { index: 1, start: 2, duration: 3 },
  ];
  const groupMove = { type: 'moveNotes', notes: moves };
  const groupResize = { type: 'resizeNotes', notes: spans };
  const groupRemove = { type: 'removeNotes', indices: [7, 5] };
  const movedSeventh = noteLine('7.25', '366.84848423206205');
  const resizedSeventh = 'i1\t8.0\t2.25\t366.84848423206205\t366.84848423206205\t80\t0\t1';
  add('placed PianoRoll atomic group edits', fieldsXml, {
    pianoRollSteps: [
      { op: { ...groupMove, notes: [] }, invalid: 'empty' },
      {
        op: { ...groupMove, notes: [moves[0], { ...moves[1], scaleDegree: 13 }] },
        invalid: 'pitch',
      },
      {
        op: groupMove,
        eventChanges: [
          [noteLine('8.0', '337.120440502706'), movedSeventh],
          [noteLine('5.0', '784.87674'), noteLine('5.75', '854.0888976620281')],
        ],
      },
      { op: groupMove },
      { op: { ...groupResize, notes: [spans[0], spans[0]] }, invalid: 'duplicate' },
      {
        op: { ...groupResize, notes: [spans[0], { ...spans[1], duration: 0 }] },
        invalid: 'duration',
      },
      {
        op: groupResize,
        eventChanges: [
          [movedSeventh, resizedSeventh],
          [
            noteLine('5.75', '854.0888976620281'),
            'i1\t6.5\t2.25\t854.0888976620281\t854.0888976620281\t80\t0\t1',
          ],
        ],
      },
      { op: groupResize },
      { op: { ...groupRemove, indices: [7, 11] }, invalid: 'index' },
      {
        op: groupRemove,
        eventChanges: [
          [resizedSeventh],
          ['i1\t5.0\t3\t609.11118121882\t609.11118121882\t71.25\t3\t0'],
        ],
      },
    ],
  });
}

function pianoRollTextCases(add, xml, noteLine) {
  const legacy = xml.replace(
    '<pianoNote>',
    '<fieldDef name="gain&#9;old&#13;&#10;level" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>' +
      '<pianoNote><field name="gain&#9;old&#13;&#10;level" val="0.25"/>',
  );
  const definition = {
    fieldType: 'CONTINUOUS',
    minValue: 0,
    maxValue: 1,
    defaultValue: 0.75,
    fieldName: 'gain\told\r\nlevel',
  };
  const update = { type: 'updateField', index: 0, definition };
  const invalid = { ...definition, fieldName: 'new\tname' };
  add('placed PianoRoll text legacy name and surviving assignments', legacy, {
    pianoRollSteps: [
      { op: update, fieldsChanged: true },
      { op: update },
      { op: { ...update, definition: invalid }, invalid: 'definitionName' },
      { op: { type: 'addField', definition: invalid }, invalid: 'definitionName' },
    ],
  });

  const spaced = xml.replaceAll('&lt;START&gt; &lt;DUR&gt;', '&lt;START&gt;&#9;&lt;DUR&gt;');
  const template = 'i <INSTR_ID> <START>\t<DUR> <FREQ> <FREQ> 72 0 1\r\n';
  const set = { type: 'setNoteTemplate', index: 0, template };
  const original = noteLine('5.0', '261.62558');
  add('placed PianoRoll text retains token separators in a note override', spaced, {
    pianoRollSteps: [
      { op: set, replaces: [original, original.replace('\t80\t', '\t72\t')] },
      { op: set },
    ],
  });
  add('placed PianoRoll text retains token separators in the shared template', spaced, {
    pianoRollSteps: [
      {
        op: {
          type: 'setProperties',
          instrumentId: '\t1\r\n',
          template,
          baseFrequency: 261.62558,
          pchGenerationMethod: 0,
          transposition: 0,
        },
        propertyEvents: [original.replace('\t80\t', '\t72\t')],
      },
    ],
  });
}

function pianoRollPropertiesCases(add, xml, fieldsXml, noteLine) {
  const properties = {
    type: 'setProperties',
    instrumentId: '1',
    template: 'i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> 80 0 1',
    baseFrequency: 261.62558,
    pchGenerationMethod: 0,
    transposition: 0,
  };
  const pchXml = xml.replace(
    '<pchGenerationMethod>0</pchGenerationMethod>',
    '<pchGenerationMethod>1</pchGenerationMethod>',
  );
  // Let just the first note inherit the template so the other overrides,
  // including the middle note with custom values, are exercised as well.
  const templateXml = fieldsXml.replace(
    /(<pianoNote>[\s\S]*?)<noteTemplate>[^<]*<\/noteTemplate>/,
    '$1',
  );
  const cases = [
    {
      name: 'instrument ID',
      input: xml,
      changes: { instrumentId: ' Soft Chord ' },
      events: [noteLine('5.0', '261.62558').replace(/^i1/, 'i"Soft Chord"')],
    },
    {
      name: 'base frequency',
      input: xml.replace(
        '<scaleName>bohlen-p_et.scl</scaleName>',
        '<scaleName>Custom tuning</scaleName>',
      ),
      changes: { baseFrequency: 440 },
      events: [noteLine('5.0', '440')],
    },
    {
      name: 'Frequency mode',
      input: pchXml,
      changes: { pchGenerationMethod: 0 },
      events: [noteLine('5.0', '261.62558')],
    },
    {
      name: 'PCH mode',
      input: xml,
      changes: { pchGenerationMethod: 1 },
      events: [noteLine('5.0', '8.0')],
    },
    {
      name: 'MIDI mode',
      input: xml,
      changes: { pchGenerationMethod: 2 },
      events: [noteLine('5.0', '96')],
    },
    {
      name: 'transposition',
      input: xml,
      changes: { transposition: 1 },
      events: [noteLine('5.0', '284.69629922067605')],
    },
  ];
  for (const { name, input, changes, events } of cases) {
    add('placed PianoRoll properties ' + name, input, {
      pianoRollSteps: [{ op: { ...properties, ...changes }, propertyEvents: events }],
    });
  }

  add('placed PianoRoll properties template and note overrides', templateXml, {
    pianoRollSteps: [
      {
        op: {
          ...properties,
          template: 'i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> <gain> <route> 0',
        },
        invalid: 'templateCollision',
      },
      {
        op: {
          ...properties,
          template: 'i  <INSTR_ID> <START> <DUR> <FREQ> <FREQ> <gain> <route> 2  ',
        },
        propertyEvents: [
          'i1\t5.0\t3\t261.62558\t261.62558\t67.5\t0\t2',
          'i1\t5.0\t3\t609.11118121882\t609.11118121882\t71.25\t3\t0',
        ],
      },
    ],
  });

  const changed = {
    ...properties,
    instrumentId: '2',
    template: 'i <INSTR_ID> <START> <DUR> <FREQ> 51',
    baseFrequency: 440,
    pchGenerationMethod: 2,
    transposition: 12,
  };
  add('placed PianoRoll rejected and unchanged properties', xml, {
    pianoRollSteps: [
      { op: { ...changed, instrumentId: 'bad\0id' }, invalid: 'propertyText' },
      { op: { ...changed, template: 'bad\0template' }, invalid: 'propertyText' },
      { op: { ...changed, baseFrequency: 0 }, invalid: 'baseFrequency' },
      { op: { ...changed, pchGenerationMethod: 3 }, invalid: 'pitchMethod' },
      { op: { ...changed, transposition: 2147483648 }, invalid: 'transposition' },
      { op: properties },
    ],
  });
}

function pianoRollScaleCases(add, xml) {
  const importScale = (text) => ({ type: 'importScale', text });
  const ratios = importScale(
    '\uFEFF! Tuning example\r\nNarrow & wide\r\n 2 \r\n  ! skipped\r\n3/2 fifth\r\n3 period\r\n',
  );
  const cents = importScale('Cents scale\r3\r-1200.0 descending\r+100.0 step\r2400.0 period');
  const reset = { type: 'resetScale' };

  add('placed PianoRoll scale import with non-octave ratios', xml, {
    pianoRollSteps: [
      { op: importScale('Truncated\n3\n3/2\n3'), invalid: 'scaleCount' },
      { op: importScale('Invalid ratio\n1\n2/0'), invalid: 'scaleRatio' },
      { op: importScale('Invalid cents\n1\n1.2.3'), invalid: 'scaleCents' },
      { op: importScale('Overflow\n1\n12345678.0'), invalid: 'scaleInterval' },
      { op: ratios, scaleChanged: true },
      { op: importScale('Narrow & wide\n2\n6/4\n6/2') },
    ],
  });

  // With unison as the only degree, the authored degree six raises the
  // non-octave period to the sixth power during CSD generation.
  add('placed PianoRoll scale import with a single 4/3 period', xml, {
    pianoRollSteps: [{ op: importScale('Scala\n1\n4/3'), scaleChanged: true }],
  });

  add('placed PianoRoll scale import with cents', xml, {
    pianoRollSteps: [{ op: cents, scaleChanged: true }],
  });

  const lastBitCents = importScale('Non-octave cents\n4\n508.0\n606.15234375\n727.734375\n1100.0');
  add('placed PianoRoll scale import with a 1100-cent period', xml, {
    pianoRollSteps: [{ op: lastBitCents, scaleChanged: true }],
  });

  // Start every Rust host from the live TypeScript save. The import must
  // preserve the document revision, full XML and both CSD profiles.
  const reference = readProjectXml(xml, { kind: 'project', label: 'Scala cents source' });
  assert.ok(reference.ok, JSON.stringify(reference.diagnostics));
  const [roll] = pianoRolls(reference.value);
  roll.setScale(parseScalaScale(lastBitCents.text));
  add('placed PianoRoll scale reimport after TypeScript save', reference.value.saveToString(), {
    pianoRollSteps: [{ op: lastBitCents }],
  });

  add('placed PianoRoll scale reset to default', xml, {
    pianoRollSteps: [
      { op: ratios, scaleChanged: true },
      { op: reset, scaleChanged: true },
      { op: reset },
    ],
  });
}

function pianoRolls(project, sourceRow) {
  if (sourceRow !== undefined) {
    const roll = project.getScore()[1][sourceRow].getSoundObject();
    assert.ok(roll instanceof PianoRoll);
    return [roll];
  }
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

function copiedPianoNotes(xml, { indices, start, octave, scaleDegree }) {
  const report = readProjectXml(xml, { kind: 'project', label: 'copy source' });
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const [roll] = pianoRolls(report.value);
  const authored = roll.getNotes();
  const selected = indices.map((index) => authored[index]);
  const earliest = Math.min(...selected.map((note) => note.getStart()));
  const degrees = roll.getScale().getNumScaleDegrees();
  const pitch = (octave, degree) => octave * degrees + degree;
  const shift =
    pitch(octave, scaleDegree) - pitch(selected[0].getOctave(), selected[0].getScaleDegree());
  return {
    type: 'pasteNotes',
    notes: selected.map((note) => {
      const movedPitch = pitch(note.getOctave(), note.getScaleDegree()) + shift;
      const movedOctave = Math.floor(movedPitch / degrees);
      const values = new Map(
        note.getFields().map((field) => [field.getFieldDef(), field.getValue()]),
      );
      return {
        start: start + (note.getStart() - earliest),
        duration: note.getDuration(),
        octave: movedOctave,
        scaleDegree: movedPitch - movedOctave * degrees,
        fieldValues: roll.getFieldDefinitions().map((definition) => values.get(definition)),
        noteTemplate: note.getNoteTemplate(),
      };
    }),
  };
}

export function clipRollReference(name, xml, move) {
  const report = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  function owners(current) {
    const scenes = current.getClips().scenes;
    return ['one', 'two'].map((id, index) => {
      const cell = scenes[index].cells.find((c) => c.id === id);
      assert.ok(cell.item instanceof PianoRoll);
      return cell.item;
    });
  }
  function capture(current) {
    const rolls = owners(current).map((roll) => ({
      notes: roll.getNotes().map(({ start, duration, octave, scaleDegree }) => ({
        start,
        duration,
        octave,
        scaleDegree,
      })),
      noteDetails: roll.getNotes().map((note) => ({
        noteTemplate: note.getNoteTemplate() || null,
        fieldValues: note.getFields().map((field) => field.getValue()),
      })),
    }));
    return { rolls, xml: current.saveToString(), launcher: launcherReference(current) };
  }

  const before = capture(report.value);
  const note = owners(report.value)[1].getNotes()[move.index];
  note.setStart(move.start);
  note.setOctave(move.octave);
  note.setScaleDegree(move.scaleDegree);
  const after = capture(report.value);
  assert.deepEqual(after.rolls[0], before.rolls[0]);
  assert.deepEqual(after.launcher.slice(0, 2), before.launcher.slice(0, 2));
  assert.deepEqual(
    before.launcher.map((clip) => clip.clipId),
    ['one', 'text', 'two'],
  );
  assert.equal(before.launcher[2].events[0].startBeat, 0.5);
  assert.equal(after.launcher[2].events[0].startBeat, move.start);
  const reloaded = readProjectXml(after.xml, { kind: 'project', label: 'saved.blue' });
  assert.ok(reloaded.ok, JSON.stringify(reloaded.diagnostics));
  const reopened = capture(reloaded.value);
  assert.deepEqual(reopened, after);
  return {
    report: { ok: report.ok, diagnostics: report.diagnostics },
    pianoRoll: {
      before,
      steps: [{ changed: true, ...after }],
      reopened,
      diagnostics: reloaded.diagnostics,
    },
  };
}

export function pianoRollReference(name, xml, edits, sourceRow) {
  const report = readProjectXml(xml, { kind: 'project', label: name });
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const project = report.value;
  function capture(current) {
    const context = current.getScore().getTimeContext();
    const rolls = pianoRolls(current, sourceRow).map((roll) => {
      const pchGenerationMethod = roll.getPchGenerationMethod();
      const midi = pchGenerationMethod === 2;
      const scale = roll.getScale();
      const snapValue = roll.getSnapValueEnum();
      const snapEnabled = roll.isSnapEnabled();
      const global = current.getScore().getTimeState();
      const ruler = roll.isUseGlobalRuler() ? global : roll;
      const definitions = roll.getFieldDefinitions();
      const notes = roll.getNotes();
      return {
        notes: notes.map(({ start, duration, octave, scaleDegree }) => ({
          start,
          duration,
          octave,
          scaleDegree,
        })),
        noteDetails: notes.map((note) => {
          const values = note.getFields();
          return {
            noteTemplate: note.getNoteTemplate() || null,
            fieldValues: definitions.map((definition) =>
              values
                .find((field) => field.getFieldDef().getFieldName() === definition.getFieldName())
                .getValue(),
            ),
          };
        }),
        fieldDefinitions: definitions.map((definition) => ({
          fieldName: definition.getFieldName(),
          fieldType: definition.getFieldType(),
          minValue: definition.getMinValue(),
          maxValue: definition.getMaxValue(),
          defaultValue: definition.getDefaultValue(),
        })),
        degrees: midi ? 12 : scale.getNumScaleDegrees(),
        midi,
        durationBeats: roll.getSubjectiveDuration().toBeats(context),
        pixelSecond: roll.getPixelSecond(),
        noteHeight: roll.getNoteHeight(),
        snapEnabled,
        snapValue,
        snapBeats: snapEnabled
          ? snapValueToBeats(snapValue, 60, 24, 44100, roll.getPixelSecond())
          : null,
        useGlobalRuler: roll.isUseGlobalRuler(),
        primaryTimeDisplay: roll.getPrimaryTimeDisplay(),
        secondaryRulerEnabled: roll.isSecondaryRulerEnabled(),
        secondaryTimeDisplay: roll.getSecondaryTimeDisplay(),
        effectivePrimaryTimeDisplay: roll.isUseGlobalRuler()
          ? global.getTimeDisplay()
          : roll.getPrimaryTimeDisplay(),
        effectiveSecondaryTimeDisplay: ruler.isSecondaryRulerEnabled()
          ? ruler.getSecondaryTimeDisplay()
          : null,
        instrumentId: roll.getInstrumentId(),
        template: roll.getNoteTemplate(),
        scaleName: scale.scaleName,
        baseFrequency: scale.baseFrequency,
        pchGenerationMethod,
        transposition: roll.getTransposition(),
      };
    });
    return {
      rolls,
      xml: current.saveToString(),
      csd: compilePair(current, () => current.saveToString()),
    };
  }

  const before = capture(project);
  const [roll] = pianoRolls(project, sourceRow);
  const starts = (csd) =>
    Array.from(csd.matchAll(/^i1\t([^\t]+)\t0\.5\t/gm), (m) => Number(m[1])).sort((a, b) => a - b);
  if (sourceRow !== undefined) {
    for (const score of Object.values(before.csd)) assert.deepEqual(starts(score), [0, 0, 8, 8]);
  } else {
    assert.deepEqual(before.rolls[0].notes[0], {
      start: 0,
      duration: 4,
      octave: 8,
      scaleDegree: 0,
    });
  }
  let previous = before;
  const steps = edits.map((step) => {
    const {
      op,
      invalid,
      replaces,
      extendsRoll,
      added,
      removed,
      eventChanges,
      sourceStarts,
      pasted,
      propertyEvents,
      scaleChanged,
      fieldsChanged,
      timingChanged,
    } = step;
    if (invalid && op.type === 'importScale') {
      assert.throws(() => parseScalaScale(op.text), /Invalid Scala/);
    }
    if (!invalid) {
      switch (op.type) {
        case 'importScale':
          roll.setScale(parseScalaScale(op.text));
          break;
        case 'resetScale':
          roll.setScale(new Scale());
          break;
        case 'addField':
        case 'updateField':
        case 'removeField':
        case 'moveField':
          editReferenceFields(roll, op);
          break;
        case 'setNoteTemplate': {
          const note = roll.getNotes()[op.index];
          note.setNoteTemplate(
            !op.template || op.template === roll.getNoteTemplate() ? null : op.template,
          );
          break;
        }
        case 'setFieldValues': {
          const notes = roll.getNotes();
          const name = roll.getFieldDefinitions()[op.field].getFieldName();
          for (const { index, value } of op.values) {
            notes[index]
              .getFields()
              .find((field) => field.getFieldDef().getFieldName() === name)
              .setValue(value);
          }
          break;
        }
        case 'setSnap':
          roll.setSnapEnabled(op.enabled);
          roll.setSnapValueEnum(op.value);
          break;
        case 'setRuler':
          roll.setUseGlobalRuler(op.useGlobalRuler);
          roll.setPrimaryTimeDisplay(op.primaryTimeDisplay);
          roll.setSecondaryRulerEnabled(op.secondaryRulerEnabled);
          roll.setSecondaryTimeDisplay(op.secondaryTimeDisplay);
          break;
        case 'setProperties':
          roll.setInstrumentId(op.instrumentId);
          roll.setNoteTemplate(op.template);
          roll.getScale().baseFrequency = op.baseFrequency;
          roll.setPchGenerationMethod(op.pchGenerationMethod);
          roll.setTransposition(op.transposition);
          break;
        case 'addNote':
        case 'pasteNotes': {
          const records = op.type === 'addNote' ? [op] : op.notes;
          const definitions = roll.getFieldDefinitions();
          for (const record of records) {
            const note = new PianoNote();
            note.setStart(record.start);
            note.setDuration(record.duration);
            note.setOctave(record.octave);
            note.setScaleDegree(record.scaleDegree);
            note.initFields(definitions);
            if (op.type === 'pasteNotes') {
              note.setNoteTemplate(record.noteTemplate);
              const fields = note.getFields();
              record.fieldValues.forEach((value, index) => fields[index].setValue(value));
            }
            roll.addNote(note);
          }
          break;
        }
        case 'removeNote':
        case 'removeNotes': {
          const indices = new Set(op.type === 'removeNote' ? [op.index] : op.indices);
          roll.setNotes(roll.getNotes().filter((_, index) => !indices.has(index)));
          break;
        }
        case 'resizeNote':
        case 'resizeNotes': {
          const spans = op.type === 'resizeNote' ? [op] : op.notes;
          const notes = roll.getNotes();
          for (const { index, start, duration } of spans) {
            notes[index].setStart(start);
            notes[index].setDuration(duration);
          }
          break;
        }
        case 'moveNote':
        case 'moveNotes': {
          const positions = op.type === 'moveNote' ? [op] : op.notes;
          const notes = roll.getNotes();
          for (const { index, start, octave, scaleDegree } of positions) {
            notes[index].setStart(start);
            notes[index].setOctave(octave);
            notes[index].setScaleDegree(scaleDegree);
          }
          break;
        }
        default:
          assert.fail('Unexpected PianoRoll edit ' + op.type);
      }
    }
    const snapshot = capture(project);
    const changed = snapshot.xml !== previous.xml;
    assert.equal(
      changed,
      Boolean(
        replaces ||
        eventChanges ||
        sourceStarts ||
        extendsRoll ||
        added ||
        removed ||
        pasted ||
        propertyEvents ||
        scaleChanged ||
        fieldsChanged ||
        timingChanged,
      ),
    );
    if (sourceStarts) {
      for (const score of Object.values(snapshot.csd)) {
        assert.deepEqual(starts(score), sourceStarts);
      }
    } else if (replaces || eventChanges) {
      const changes = eventChanges ?? [replaces];
      const removedEvents = changes.map(([oldEvent]) => oldEvent);
      const addedEvents = changes.flatMap(([, newEvent]) =>
        newEvent === undefined ? [] : [newEvent],
      );
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const lines = previous.csd[profile].split('\n');
        for (const oldEvent of removedEvents) {
          assert.equal(lines.filter((line) => line === oldEvent).length, 1, profile);
        }
        for (const newEvent of addedEvents) {
          assert.ok(!lines.includes(newEvent), profile);
        }
        const expected = lines.filter((line) => !removedEvents.includes(line)).concat(addedEvents);
        assert.deepEqual(snapshot.csd[profile].split('\n').sort(), expected.sort(), profile);
      }
    } else if (added || removed) {
      const delta = added ?? removed;
      const noteXmls = (source) =>
        source
          .match(/<pianoNote>[\s\S]*?<\/pianoNote>/g)
          .map((note) => note.replace(/>\s+</g, '><'));
      const expected = noteXmls(previous.xml);
      if (added) {
        expected.splice(previous.rolls[0].notes.length, 0, delta.xml);
      } else {
        assert.deepEqual(expected.splice(op.index, 1), [delta.xml]);
      }
      assert.deepEqual(noteXmls(snapshot.xml), expected);
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const lines = previous.csd[profile].split('\n');
        assert.equal(lines.filter((line) => line === delta.event).length, added ? 0 : 1, profile);
        const changedLines = added
          ? [...lines, delta.event]
          : lines.filter((line) => line !== delta.event);
        assert.deepEqual(snapshot.csd[profile].split('\n').sort(), changedLines.sort(), profile);
      }
    } else if (pasted) {
      const appended = op.notes.map(
        ({ fieldValues: _fields, noteTemplate: _template, ...note }) => note,
      );
      assert.deepEqual(snapshot.rolls[0].notes, [...previous.rolls[0].notes, ...appended]);
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const beforeLines = previous.csd[profile].split('\n');
        const afterLines = snapshot.csd[profile].split('\n');
        for (const event of pasted) {
          assert.ok(!beforeLines.includes(event), profile);
          assert.equal(afterLines.filter((line) => line === event).length, 1, profile);
        }
      }
    } else if (propertyEvents) {
      const { type: _type, ...settings } = op;
      const midi = settings.pchGenerationMethod === 2;
      assert.deepEqual(snapshot.rolls, [
        {
          ...previous.rolls[0],
          ...settings,
          midi,
          degrees: midi ? 12 : roll.getScale().getNumScaleDegrees(),
        },
        ...previous.rolls.slice(1),
      ]);
      for (const profile of ['toCSD', 'toDiskCSD']) {
        const lines = snapshot.csd[profile].split('\n');
        assert.ok(!previous.csd[profile].split('\n').includes(propertyEvents[0]), profile);
        for (const event of propertyEvents) {
          assert.equal(lines.filter((line) => line === event).length, 1, profile);
        }
      }
    } else if (timingChanged) {
      const { type, ...ruler } = op;
      const scoreRuler = project.getScore().getTimeState();
      const settings =
        type === 'setSnap'
          ? { snapEnabled: op.enabled, snapValue: op.value, snapBeats: snapshot.rolls[0].snapBeats }
          : {
              ...ruler,
              effectivePrimaryTimeDisplay: op.useGlobalRuler
                ? scoreRuler.getTimeDisplay()
                : op.primaryTimeDisplay,
              effectiveSecondaryTimeDisplay: op.useGlobalRuler
                ? scoreRuler.isSecondaryRulerEnabled()
                  ? scoreRuler.getSecondaryTimeDisplay()
                  : null
                : op.secondaryRulerEnabled
                  ? op.secondaryTimeDisplay
                  : null,
            };
      assert.deepEqual(snapshot.rolls, [
        { ...previous.rolls[0], ...settings },
        ...previous.rolls.slice(1),
      ]);
      assert.deepEqual(snapshot.csd, previous.csd);
    } else if (fieldsChanged) {
      const { fieldDefinitions, noteDetails } = snapshot.rolls[0];
      assert.deepEqual(snapshot.rolls, [
        { ...previous.rolls[0], fieldDefinitions, noteDetails },
        ...previous.rolls.slice(1),
      ]);
      assert.deepEqual(
        noteDetails.map(({ noteTemplate }) => noteTemplate),
        previous.rolls[0].noteDetails.map(({ noteTemplate }) => noteTemplate),
      );
      assert.deepEqual(snapshot.csd, previous.csd);
    } else if (scaleChanged) {
      const withoutFirstScale = (source) => source.replace(/<scale>[\s\S]*?<\/scale>/, '');
      assert.equal(withoutFirstScale(snapshot.xml), withoutFirstScale(previous.xml));
      const { scaleName, baseFrequency, degrees } = snapshot.rolls[0];
      assert.deepEqual(snapshot.rolls, [
        { ...previous.rolls[0], scaleName, baseFrequency, degrees },
        ...previous.rolls.slice(1),
      ]);
      assert.equal(baseFrequency, 261.625565);
      for (const profile of ['toCSD', 'toDiskCSD']) {
        assert.notEqual(snapshot.csd[profile], previous.csd[profile], profile);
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
