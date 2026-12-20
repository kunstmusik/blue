use super::{
    CUSTOM, EXAMPLE, add_note, append_to_nested_layer, csd, field_rows, load, operation, xml,
};
use blue_data::project::{
    ChangeKind, EditError, PianoFieldDefinition, PianoFieldType, PianoRollEdit, PianoRollPatch,
};
use serde_json::json;

fn field_definition(
    name: &str,
    field_type: PianoFieldType,
    min_value: f64,
    max_value: f64,
    default_value: f64,
) -> PianoFieldDefinition {
    PianoFieldDefinition {
        field_name: name.into(),
        field_type,
        min_value,
        max_value,
        default_value,
    }
}

#[test]
fn field_changes_relink_note_values_and_replay_exact_legacy_order() {
    let source = CUSTOM
        .replace(
            "<pianoNote>",
            r#"<fieldDef name="ALT" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/><pianoNote>"#,
        )
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="ALT" val="0.6"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "</soundObject>",
            r#"<pianoNote><start>2</start><field name="AMP" val="0.75"/><field name="ALT" val="0.8"/></pianoNote></soundObject>"#,
        );
    let mut doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let saved = doc.history_state();
    let baseline = xml(&doc);
    let generated = csd(&doc);
    let discrete = field_definition("MIX", PianoFieldType::Discrete, -2., 3., 2.);
    let renamed = field_definition(
        "Tone & \"Pitch\"",
        PianoFieldType::Continuous,
        -1.,
        2.,
        0.75,
    );
    let rename = renamed.field_name.as_str();
    let row = |values: &[(&str, f64)]| {
        values
            .iter()
            .map(|&(name, value)| (name.to_owned(), value))
            .collect::<Vec<_>>()
    };

    let cases = [
        (
            PianoRollEdit::AddField {
                definition: discrete.clone(),
            },
            "Add Piano Roll Field",
            vec![
                roll.field_definitions[0].clone(),
                roll.field_definitions[1].clone(),
                discrete.clone(),
            ],
            vec![
                row(&[("ALT", 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), ("ALT", 0.8), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::UpdateField {
                index: 1,
                definition: renamed.clone(),
            },
            "Edit Piano Roll Field",
            vec![
                roll.field_definitions[0].clone(),
                renamed.clone(),
                discrete.clone(),
            ],
            vec![
                row(&[(rename, 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), (rename, 0.8), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            "Move Piano Roll Field",
            vec![
                renamed.clone(),
                roll.field_definitions[0].clone(),
                discrete.clone(),
            ],
            vec![
                row(&[(rename, 0.6), ("AMP", 0.25), ("MIX", 2.)]),
                row(&[(rename, 0.8), ("AMP", 0.75), ("MIX", 2.)]),
            ],
        ),
        (
            PianoRollEdit::RemoveField { index: 0 },
            "Remove Piano Roll Field",
            vec![roll.field_definitions[0].clone(), discrete],
            vec![
                row(&[("AMP", 0.25), ("MIX", 2.)]),
                row(&[("AMP", 0.75), ("MIX", 2.)]),
            ],
        ),
    ];
    let mut revisions = vec![(baseline, saved.clone())];
    let mut inverses = Vec::new();
    for (edit, label, definitions, rows) in cases {
        assert_eq!(edit.label(), label);
        let revision = doc.revision();
        let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::PianoRoll);
        assert_eq!(doc.revision(), revision + 1);
        assert_ne!(doc.history_state(), saved);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let edited = doc.piano_roll(target).unwrap();
        assert_eq!(edited.field_definitions, definitions);
        assert_eq!(edited.notes, roll.notes);
        assert_eq!(edited.template, roll.template);
        let snapshot = xml(&doc);
        assert_eq!(field_rows(&snapshot), rows);
        let reopened = load(&snapshot);
        assert_eq!(xml(&reopened), snapshot);
        assert_eq!(csd(&reopened), generated);
        assert_eq!(csd(&doc), generated);
        revisions.push((snapshot, doc.history_state()));
        inverses.push(change.inverse);
    }
    let mut redos = Vec::new();
    for (inverse, (snapshot, state)) in inverses.iter().rev().zip(revisions.iter().rev().skip(1)) {
        redos.push(doc.replay(inverse).unwrap().inverse);
        assert_eq!(xml(&doc), *snapshot);
        assert_eq!(doc.history_state(), *state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
    for (redo, (snapshot, state)) in redos.iter().rev().zip(revisions.iter().skip(1)) {
        doc.replay(redo).unwrap();
        assert_eq!(xml(&doc), *snapshot);
        assert_eq!(doc.history_state(), *state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
}

#[test]
fn updating_a_default_cannot_publish_a_blank_legacy_name() {
    for name in ["   ", "&#9;", "&#65279;"] {
        let source = append_to_nested_layer(&format!(
            r#"<soundObject type="blue.soundObject.PianoRoll">
               <fieldDef name="{name}" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>
            </soundObject>"#
        ));
        let mut doc = load(&source);
        let target = &doc.piano_roll_targets()[0].id;
        let mut definition = doc.piano_roll(target).unwrap().field_definitions.remove(0);
        definition.default_value = 0.75;
        let state = (doc.revision(), doc.history_state(), xml(&doc));
        let edit = PianoRollEdit::UpdateField {
            index: 0,
            definition,
        };
        assert_eq!(
            doc.submit(operation(&doc, target, edit)).unwrap_err(),
            EditError::InvalidPianoFieldName
        );
        assert_eq!((doc.revision(), doc.history_state(), xml(&doc)), state);
    }
}

#[test]
fn updates_legacy_field_settings_in_place_and_replays_exact_xml_and_csd() {
    for (name, escaped) in [
        ("LANE\t\r\nGAIN", "LANE&#9;&#13;&#10;GAIN"),
        ("START", "START"),
    ] {
        let source = append_to_nested_layer(&format!(
            r#"<soundObject type="blue.soundObject.PianoRoll">
              <name>Roll</name>
              <noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;{escaped}&gt; 0.5</noteTemplate>
              <fieldDef name="{escaped}" fieldType="CONTINUOUS" min="0" max="4" default="0.5"/>
              <fieldDef name="AUX" fieldType="CONTINUOUS" min="0" max="1" default="0"/>
              <pianoNote>
                <start>1</start>
                <field name="AUX" val="0.25"/><field name="{escaped}" val="1"/>
              </pianoNote>
              <pianoNote>
                <start>0</start>
                <field name="{escaped}" val="2"/><field name="AUX" val="0.75"/>
              </pianoNote>
            </soundObject>"#,
        ));
        let mut doc = load(&source);
        let target = &doc.piano_roll_targets()[0].id;
        let before = doc.piano_roll(target).unwrap();
        let saved = doc.history_state();
        let revision = doc.revision();
        let baseline = xml(&doc);
        let generated = csd(&doc);
        let keys = doc.piano_note_keys(target).unwrap();
        let rows = vec![
            vec![("AUX".into(), 0.25), (name.into(), 1.)],
            vec![(name.into(), 2.), ("AUX".into(), 0.75)],
        ];
        assert_eq!(before.field_definitions[0].field_name, name);
        assert_eq!(field_rows(&baseline), rows);
        let token = format!("<{name}>");
        assert!(before.template.contains(&token));
        assert!(generated.iter().all(|profile| !profile.contains(&token)));

        let definition = field_definition(name, PianoFieldType::Discrete, -1., 3., 3.);
        let edit = PianoRollEdit::UpdateField {
            index: 0,
            definition: definition.clone(),
        };
        let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::PianoRoll);
        assert_eq!(doc.revision(), revision + 1);
        let changed = doc.history_state();
        assert_ne!(changed, saved);

        let mut expected = before.clone();
        expected.field_definitions[0] = definition;
        assert_eq!(doc.piano_roll(target).unwrap(), expected);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let edited = xml(&doc);
        assert_eq!(
            edited,
            baseline.replacen(
                &format!(
                    r#"name="{escaped}" fieldType="CONTINUOUS" min="0" max="4" default="0.5""#
                ),
                &format!(r#"name="{escaped}" fieldType="DISCRETE" min="-1" max="3" default="3""#),
                1
            )
        );
        assert_eq!(field_rows(&edited), rows);
        assert_eq!(csd(&doc), generated);

        let reopened = load(&edited);
        let reopened_id = reopened.piano_roll_targets().remove(0).id;
        expected.id = reopened_id.clone();
        assert_eq!(reopened.piano_roll(&reopened_id).unwrap(), expected);
        assert_eq!(xml(&reopened), edited);
        assert_eq!(csd(&reopened), generated);

        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), saved);
        assert_eq!(doc.piano_roll(target).unwrap(), before);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        assert_eq!(xml(&doc), baseline);
        let revision = doc.revision();

        for (definition, error) in [
            (
                field_definition(name, PianoFieldType::Discrete, 4., 3., 3.),
                EditError::InvalidPianoFieldDefinition,
            ),
            (
                field_definition(name, PianoFieldType::Discrete, 2., 3., 3.),
                EditError::InvalidPianoNoteFieldValue,
            ),
            (
                field_definition("pasted\tname", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::InvalidPianoFieldName,
            ),
            (
                field_definition("AUX", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::DuplicatePianoFieldName,
            ),
            (
                field_definition("GAIN", PianoFieldType::Discrete, 0., 3., 3.),
                EditError::PianoFieldTemplateReference,
            ),
        ] {
            let edit = PianoRollEdit::UpdateField {
                index: 0,
                definition,
            };
            assert_eq!(
                doc.submit(operation(&doc, target, edit)).unwrap_err(),
                error
            );
        }
        let add = PianoRollEdit::AddField {
            definition: before.field_definitions[0].clone(),
        };
        assert_eq!(
            doc.submit(operation(&doc, target, add)).unwrap_err(),
            EditError::InvalidPianoFieldName,
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), saved);
        assert_eq!(xml(&doc), baseline);

        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), changed);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        assert_eq!(xml(&doc), edited);
        assert_eq!(csd(&doc), generated);
    }
}

#[test]
fn changed_field_defaults_apply_only_to_future_notes_and_zero_is_equivalent() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let index = doc.piano_roll(target).unwrap().field_definitions.len();
    let mut definition = field_definition(" AUX ", PianoFieldType::Continuous, -0., 1., 0.25);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::AddField {
            definition: definition.clone(),
        },
    ))
    .unwrap()
    .unwrap();

    let revision = doc.revision();
    definition.min_value = 0.;
    assert!(
        doc.submit(operation(
            &doc,
            target,
            PianoRollEdit::UpdateField {
                index,
                definition: definition.clone()
            }
        ))
        .unwrap()
        .is_none()
    );
    assert_eq!(doc.revision(), revision);

    definition.default_value = 0.75;
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::UpdateField { index, definition },
    ))
    .unwrap()
    .unwrap();
    doc.submit(operation(&doc, target, add_note(16., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let snapshot = xml(&doc);
    let rows = field_rows(&snapshot);
    let (last, existing) = rows.split_last().unwrap();
    assert!(
        existing
            .iter()
            .all(|row| row[index] == (" AUX ".into(), 0.25))
    );
    assert_eq!(last[index], (" AUX ".into(), 0.75));
    assert_eq!(xml(&load(&snapshot)), snapshot);
}

#[test]
fn invalid_field_edits_and_no_ops_keep_xml_keys_and_redo() {
    // AMP is referenced only by the note override.
    let source = CUSTOM.replacen("&lt;AMP&gt;</noteTemplate>", "0.5</noteTemplate>", 1);
    let mut doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let existing = roll.field_definitions[0].clone();
    let stale = operation(&doc, target, PianoRollEdit::RemoveField { index: 0 });
    let change = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::AddField {
                definition: field_definition("AUX", PianoFieldType::Continuous, 0., 1., 0.25),
            },
        ))
        .unwrap()
        .unwrap();
    let after_add = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let snapshot = xml(&doc);
    let keys = doc.piano_note_keys(target).unwrap();
    let untouched = csd(&doc);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    for (edit, expected) in [
        (
            PianoRollEdit::RemoveField { index: 0 },
            EditError::PianoFieldTemplateReference,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("GAIN", PianoFieldType::Continuous, 0., 1., 0.5),
            },
            EditError::PianoFieldTemplateReference,
        ),
        (
            PianoRollEdit::AddField {
                definition: existing.clone(),
            },
            EditError::DuplicatePianoFieldName,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("AMP", PianoFieldType::Continuous, 0.5, 1., 0.5),
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition: field_definition("AMP", PianoFieldType::Discrete, 0., 1., 1.),
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            EditError::PianoFieldIndex,
        ),
        (
            PianoRollEdit::RemoveField { index: usize::MAX },
            EditError::PianoFieldIndex,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, target, edit)).unwrap_err(),
            expected
        );
    }
    for name in [
        "",
        " ",
        "\t ",
        "\u{feff}",
        " \u{feff}\u{a0} ",
        "BE<LT",
        "X>Y",
        "X\nY",
        "X\0Y",
        "START",
        "DUR",
        "FREQ",
        "INSTR_ID",
        "INSTR_NAME",
    ] {
        let definition = field_definition(name, PianoFieldType::Continuous, 0., 1., 0.);
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::AddField { definition }
            ))
            .unwrap_err(),
            EditError::InvalidPianoFieldName,
            "{name:?}",
        );
    }
    for definition in [
        field_definition("WRONG", PianoFieldType::Discrete, 0., 1., 0.5),
        field_definition("WRONG", PianoFieldType::Continuous, 1., 0., 0.),
        field_definition("WRONG", PianoFieldType::Continuous, 0., 1., 1.5),
        field_definition(
            "WRONG",
            PianoFieldType::Continuous,
            f64::NEG_INFINITY,
            1.,
            0.,
        ),
        field_definition("WRONG", PianoFieldType::Continuous, 0., f64::INFINITY, 0.),
        field_definition("WRONG", PianoFieldType::Continuous, 0., 1., f64::NAN),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::AddField { definition }
            ))
            .unwrap_err(),
            EditError::InvalidPianoFieldDefinition,
        );
    }
    for edit in [
        PianoRollEdit::MoveField { index: 0, to: 0 },
        PianoRollEdit::UpdateField {
            index: 0,
            definition: existing,
        },
    ] {
        assert!(doc.submit(operation(&doc, target, edit)).unwrap().is_none());
    }
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), snapshot);
    assert_eq!(csd(&doc), untouched);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), after_add);
}

#[test]
fn nested_note_template_references_guard_field_rename_removal_and_order() {
    for (instrument, template) in [
        (
            "1",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;route&gt;&gt;",
        ),
        (
            "1",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;START&gt;&gt;",
        ),
        (
            "1",
            r#"i "a&lt;b" &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;gain&lt;route&gt;&gt;"#,
        ),
        (
            "Lead &lt;gain",
            "i \"&lt;INSTR_NAME&gt;&lt;route&gt;&gt;\" &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt;",
        ),
    ] {
        let source = CUSTOM
            .replace("<start>-1.25</start>", "<start>0</start>")
            .replace(
                "<pianoNote>",
                &format!(
                    "<instrumentId>{instrument}</instrumentId>\n{}\n{}\n<pianoNote>",
                    r#"<fieldDef name="route" fieldType="DISCRETE" min="0" max="2" default="0"/>"#,
                    r#"<fieldDef name="gain0" fieldType="CONTINUOUS" min="0" max="80" default="67.5"/>"#,
                ),
            )
            .replace(
                "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;",
                template,
            );
        let mut doc = load(&append_to_nested_layer(&source));
        let target = &doc.piano_roll_targets()[0].id;
        let generated = csd(&doc);
        assert!(
            generated
                .iter()
                .all(|profile| profile.contains("67.5") && !profile.contains("<gain"))
        );
        let snapshot = xml(&doc);
        let state = doc.history_state();
        let revision = doc.revision();
        let mut definition = doc.piano_roll(target).unwrap().field_definitions[2].clone();
        definition.field_name = "gain2".into();

        for edit in [
            PianoRollEdit::RemoveField { index: 2 },
            PianoRollEdit::UpdateField {
                index: 2,
                definition,
            },
            PianoRollEdit::MoveField { index: 2, to: 1 },
        ] {
            assert_eq!(
                doc.submit(operation(&doc, target, edit)).unwrap_err(),
                EditError::PianoFieldTemplateReference,
                "{template}",
            );
        }
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), snapshot);
        assert_eq!(csd(&doc), generated);
    }
}

#[test]
fn field_patch_wire_requires_named_operations_and_complete_definitions() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets()[0].id.clone();
    let definition = field_definition("CHOICE", PianoFieldType::Discrete, 0., 3., 1.);
    let payload = json!({
        "fieldName": "CHOICE",
        "fieldType": "DISCRETE",
        "minValue": 0.,
        "maxValue": 3.,
        "defaultValue": 1.,
    });
    for (edit, expected) in [
        (
            PianoRollEdit::AddField {
                definition: definition.clone(),
            },
            json!({"type":"addField", "definition":payload}),
        ),
        (
            PianoRollEdit::UpdateField {
                index: 0,
                definition,
            },
            json!({"type":"updateField", "index":0, "definition":payload}),
        ),
        (
            PianoRollEdit::RemoveField { index: 0 },
            json!({"type":"removeField", "index":0}),
        ),
        (
            PianoRollEdit::MoveField { index: 0, to: 1 },
            json!({"type":"moveField", "index":0, "to":1}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let serialized = serde_json::to_value(&patch).unwrap();
        assert_eq!(serialized["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(serialized).unwrap(),
            patch
        );
    }
    let mut envelope =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveField { index: 0 }))
            .unwrap();
    for op in [
        json!(["removeField", 0]),
        json!({"type":"addField", "definition":["CHOICE","DISCRETE",0,3,1]}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"Discrete","minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":{"CONTINUOUS":null},"minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"updateField", "index":0, "definition":{"fieldName":"CHOICE","fieldType":{"DISCRETE":null},"minValue":0,"maxValue":3,"defaultValue":1}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"DISCRETE","minValue":0,"maxValue":3}}),
        json!({"type":"addField", "definition":{"fieldName":"CHOICE","fieldType":"DISCRETE","minValue":0,"maxValue":3,"defaultValue":1,"unknown":false}}),
        json!({"type":"updateField", "index":0}),
        json!({"type":"moveField", "index":0, "to":1, "other":0}),
        json!({"type":"restoreField", "index":0}),
    ] {
        envelope["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(envelope.clone()).is_err());
    }
}
