export function pianoNoteValueCases(add, xml, noteLine) {
  // The sixth note authors its values in reverse definition order while all
  // other notes load defaults. Update both kinds through the same field index.
  const conventional = xml.replace(
    /(<pianoNote>[\s\S]*?)<noteTemplate>[^<]*<\/noteTemplate>/,
    '$1<noteTemplate/>',
  );
  const mixed = conventional.replace(
    '<field name="gain" val="71.25"/><field name="route" val="3"/>',
    '<field name="route" val="3"/><field name="gain" val="71.25"/>',
  );
  const value = (index, value) => ({ index, value });
  const setFieldValues = (field, values) => ({ type: 'setFieldValues', field, values });
  const setNoteTemplate = (index, template) => ({ type: 'setNoteTemplate', index, template });
  const event = (pitch, gain, route, suffix) =>
    noteLine('5.0', pitch).replace('\t80\t0\t1', '\t' + [gain, route, suffix].join('\t'));
  const first = (gain, route, suffix) => event('261.62558', gain, route, suffix);
  const sixth = (gain, route, suffix) => event('609.11118121882', gain, route, suffix);

  const firstGain = setFieldValues(0, [value(5, 80.25), value(0, 62.5)]);
  add(
    'placed PianoRoll note value batches preserve legacy slots and use the declared field',
    mixed,
    {
      pianoRollSteps: [
        {
          op: {
            type: 'updateField',
            index: 0,
            definition: {
              fieldName: 'gain',
              fieldType: 'CONTINUOUS',
              minValue: 0,
              maxValue: 100,
              defaultValue: 70,
            },
          },
          fieldsChanged: true,
        },
        {
          op: firstGain,
          eventChanges: [
            [first(67.5, 0, 1), first(62.5, 0, 1)],
            [sixth(71.25, 3, 0), sixth(80.25, 3, 0)],
          ],
        },
        { op: firstGain },
        {
          op: setFieldValues(1, [value(0, 1), value(5, 4)]),
          eventChanges: [
            [first(62.5, 0, 1), first(62.5, 1, 1)],
            [sixth(80.25, 3, 0), sixth(80.25, 4, 0)],
          ],
        },
      ],
    },
  );

  const global = 'i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> <gain> <route> 1';
  const override = setNoteTemplate(0, global.slice(0, -1) + '2');
  add('placed PianoRoll note value templates override and inherit', conventional, {
    pianoRollSteps: [
      { op: override, replaces: [first(67.5, 0, 1), first(67.5, 0, 2)] },
      { op: override },
      { op: setNoteTemplate(0, ''), replaces: [first(67.5, 0, 2), first(67.5, 0, 1)] },
      { op: setNoteTemplate(0, '') },
      { op: setNoteTemplate(5, global), replaces: [sixth(71.25, 3, 0), sixth(71.25, 3, 1)] },
      { op: setNoteTemplate(5, global) },
      { op: override, replaces: [first(67.5, 0, 1), first(67.5, 0, 2)] },
    ],
  });

  add('placed PianoRoll note value rejections leave every note unchanged', mixed, {
    pianoRollSteps: [
      { op: setFieldValues(0, []), invalid: 'empty' },
      { op: setFieldValues(2, [value(0, 1)]), invalid: 'definitionIndex' },
      { op: setFieldValues(0, [value(0, 60), value(0, 62)]), invalid: 'duplicate' },
      { op: setFieldValues(0, [value(0, 60), value(11, 60)]), invalid: 'index' },
      { op: setFieldValues(0, [value(0, 60), value(5, 120)]), invalid: 'fieldValue' },
      { op: setFieldValues(1, [value(0, 2), value(5, 2.25)]), invalid: 'fieldValue' },
      { op: setNoteTemplate(11, 'i1 0 1 440'), invalid: 'index' },
      { op: setNoteTemplate(0, 'forbidden\0character'), invalid: 'template' },
    ],
  });
}
