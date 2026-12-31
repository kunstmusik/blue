import { referenceRequire } from './reference-build.mjs';

const { FieldDef } = referenceRequire('index.js');

export function pianoRollFieldCases(add, xml, noteLine) {
  // One legacy note authors its field values in reverse definition order,
  // and only its template override references route.
  const authored = xml
    .replace('&lt;gain&gt; &lt;route&gt; 1</noteTemplate>', '&lt;gain&gt; 0 1</noteTemplate>')
    .replace('default="0.49999999999999994"', 'default="0"')
    .replace(
      '<field name="gain" val="71.25"/><field name="route" val="3"/>',
      '<field name="route" val="3"/><field name="gain" val="71.25"/>',
    );
  const gain = {
    fieldName: 'gain',
    fieldType: 'CONTINUOUS',
    minValue: 0,
    maxValue: 100,
    defaultValue: 67.5,
  };
  const route = {
    fieldName: 'route',
    fieldType: 'DISCRETE',
    minValue: 0,
    maxValue: 4,
    defaultValue: 0,
  };
  const color = { ...route, fieldName: 'color', defaultValue: 2 };
  const addField = (definition) => ({ type: 'addField', definition });
  const updateField = (index, definition) => ({ type: 'updateField', index, definition });
  const moveField = (index, to) => ({ type: 'moveField', index, to });
  const removeField = (index) => ({ type: 'removeField', index });

  add('placed PianoRoll field edits preserve authored values and defaults', authored, {
    pianoRollSteps: [
      { op: addField(color), fieldsChanged: true },
      {
        op: updateField(2, { ...color, fieldName: 'shade', defaultValue: 3 }),
        fieldsChanged: true,
      },
      { op: updateField(0, { ...gain, maxValue: 90, defaultValue: 68 }), fieldsChanged: true },
      { op: moveField(2, 0), fieldsChanged: true },
      { op: removeField(0), fieldsChanged: true },
      {
        op: { type: 'addNote', start: 2, duration: 1, octave: 8, scaleDegree: 0 },
        added: {
          xml:
            '<pianoNote><octave>8</octave><scaleDegree>0</scaleDegree><start>2</start><duration>1</duration>' +
            '<field name="gain" val="68"/><field name="route" val="0"/></pianoNote>',
          event: noteLine('6.5', '261.62558', '0.75').replace('\t80\t0\t1', '\t68\t0\t1'),
        },
      },
    ],
  });

  add('placed PianoRoll field type change and referenced move survive reload', authored, {
    pianoRollSteps: [
      { op: updateField(1, { ...route, fieldType: 'CONTINUOUS' }), fieldsChanged: true },
      { op: moveField(1, 0), fieldsChanged: true },
    ],
  });
  add('placed PianoRoll field rejections and unchanged operations', authored, {
    pianoRollSteps: [
      { op: addField(gain), invalid: 'definitionDuplicate' },
      { op: addField({ ...color, fieldName: 'START' }), invalid: 'definitionName' },
      { op: addField({ ...color, defaultValue: 0.5 }), invalid: 'definitionContents' },
      { op: moveField(0, 2), invalid: 'definitionIndex' },
      {
        op: updateField(0, { ...gain, fieldName: 'volume' }),
        invalid: 'definitionReferenced',
      },
      { op: removeField(1), invalid: 'definitionReferenced' },
      {
        op: updateField(0, { ...gain, fieldType: 'DISCRETE', defaultValue: 65 }),
        invalid: 'fieldValue',
      },
      { op: updateField(0, { ...gain, maxValue: 70, defaultValue: 65 }), invalid: 'fieldValue' },
      { op: updateField(1, route) },
      { op: moveField(1, 1) },
    ],
  });
}

function fieldDefinition({ fieldName, fieldType, minValue, maxValue, defaultValue }) {
  const definition = new FieldDef();
  definition.setFieldName(fieldName);
  definition.setFieldType(fieldType);
  definition.setMinValue(minValue);
  definition.setMaxValue(maxValue);
  definition.setDefaultValue(defaultValue);
  return definition;
}

// The live TypeScript objects own serialization, type conversion and code
// generation. Reuse its reorder for conventional notes with definition-ordered
// entries. Rust keeps legacy note entry order, so restore that order here. Match
// by name for the other edits since TypeScript falls back by index for new names.
export function editReferenceFields(roll, op) {
  const notes = roll.getNotes();
  const original = roll.getFieldDefinitions().map((definition) => definition.getFieldName());
  const definitions = roll.getFieldDefinitions();
  const oldName = original[op.index];

  switch (op.type) {
    case 'addField':
      definitions.push(fieldDefinition(op.definition));
      break;
    case 'updateField':
      definitions[op.index] = fieldDefinition(op.definition);
      break;
    case 'removeField':
      definitions.splice(op.index, 1);
      break;
    case 'moveField': {
      const [moved] = definitions.splice(op.index, 1);
      definitions.splice(op.to, 0, moved);
      break;
    }
  }

  roll.setFieldDefinitions(definitions);
  const rebuilt = roll.getNotes();
  const byName = new Map(
    roll.getFieldDefinitions().map((definition) => [definition.getFieldName(), definition]),
  );
  roll.setNotes(
    notes.map((note, index) => {
      const fields = note.getFields();
      const values = new Map(
        fields.map((field) => [field.getFieldDef().getFieldName(), field.getValue()]),
      );
      let names = Array.from(values.keys());
      if (op.type === 'moveField' && names.every((name, position) => name === original[position])) {
        return rebuilt[index];
      }
      if (op.type === 'addField') {
        names.push(op.definition.fieldName);
      } else if (op.type === 'updateField') {
        const { fieldName } = op.definition;
        names = names.map((name) => (name === oldName ? fieldName : name));
        values.set(fieldName, values.get(oldName));
      } else if (op.type === 'removeField') {
        names = names.filter((name) => name !== oldName);
      }
      note.initFields(names.map((name) => byName.get(name)));
      for (const field of note.getFields()) {
        const value = values.get(field.getFieldDef().getFieldName());
        if (value !== undefined) field.setValue(value);
      }
      return note;
    }),
  );
}
