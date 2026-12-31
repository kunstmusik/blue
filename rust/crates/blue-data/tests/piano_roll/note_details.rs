use super::{CUSTOM, append_to_nested_layer, csd, field_rows, load, operation, xml};
use blue_data::project::{
    ChangeKind, EditError, PianoFieldValue, PianoRollEdit, PianoRollPatch, ProjectDocument,
};
use serde_json::json;

fn note_details_project() -> ProjectDocument {
    let source = CUSTOM
        .replace("<start>-1.25</start>", "<start>0</start>")
        .replace("<octave>20</octave><scaleDegree>-2</scaleDegree>", "<octave>8</octave><scaleDegree>0</scaleDegree>")
        .replace("&lt;AMP&gt;</noteTemplate>", "&lt;AMP&gt; &lt;STEP&gt;</noteTemplate>")
        .replace(
            "<pianoNote>",
            r#"<fieldDef name="STEP" fieldType="DISCRETE" min="-2.5" max="2.5" default="0"/><pianoNote>"#,
        )
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="STEP" val="-1"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "</soundObject>",
            r#"<pianoNote><start>0</start><duration>1.5</duration><field name="AMP" val="0.75"/><field name="STEP" val="0"/></pianoNote></soundObject>"#,
        );
    load(&append_to_nested_layer(&source))
}

fn field_value(index: usize, value: f64) -> PianoFieldValue {
    PianoFieldValue { index, value }
}

#[test]
fn note_field_batch_preserves_legacy_slots_and_replays_the_exact_csd() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let original = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let baseline = xml(&doc);
    let before_csd = csd(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    assert_eq!(original.notes[0], original.notes[1]);
    assert_eq!(original.note_details[0].field_values, [0.25, -1.]);
    assert_eq!(original.note_details[1].field_values, [0.75, 0.]);
    assert!(original.note_details[0].note_template.is_some());
    assert!(original.note_details[1].note_template.is_none());

    let edit = PianoRollEdit::SetFieldValues {
        field: 1,
        values: vec![field_value(1, -2.), field_value(0, 2.)],
    };
    assert_eq!(edit.label(), "Edit Piano Roll Field Values");
    let change = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), revision + 1);
    let after = doc.piano_roll(target).unwrap();
    let mut expected = original;
    expected.note_details[0].field_values[1] = 2.;
    expected.note_details[1].field_values[1] = -2.;
    assert_eq!(after, expected);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let changed_state = doc.history_state();
    assert_ne!(changed_state, state);
    let saved = xml(&doc);
    assert_eq!(
        field_rows(&saved),
        [
            vec![("STEP".into(), 2.), ("AMP".into(), 0.25)],
            vec![("AMP".into(), 0.75), ("STEP".into(), -2.)],
        ],
    );
    let generated = csd(&doc);
    assert_ne!(generated, before_csd);
    assert!(generated.iter().all(|profile| {
        profile
            .lines()
            .any(|line| line.starts_with("i2\t") && line.ends_with("\t0.25\t2"))
            && profile
                .lines()
                .any(|line| line.starts_with("i1\t") && line.ends_with("\t0.75\t-2"))
    }));
    let reopened = load(&saved);
    let reopened_target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(
        reopened.piano_roll(reopened_target).unwrap().note_details,
        expected.note_details
    );
    assert_eq!(xml(&reopened), saved);
    assert_eq!(csd(&reopened), generated);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), state);
    assert_eq!(xml(&doc), baseline);
    assert_eq!(csd(&doc), before_csd);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), changed_state);
    assert_eq!(xml(&doc), saved);
    assert_eq!(csd(&doc), generated);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
}

#[test]
fn note_template_override_replays_and_clears_to_inheritance() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let before = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let baseline = xml(&doc);
    let generated = csd(&doc);
    let state = doc.history_state();
    let template = "  i1 <START> <DUR> <FREQ> <AMP> <STEP> 77  ";
    let change = PianoRollEdit::SetNoteTemplate {
        index: 1,
        template: template.into(),
    };
    assert_eq!(change.label(), "Edit Piano Roll Note Template");

    for inherit in ["", before.template.as_str()] {
        let overridden = doc
            .submit(operation(&doc, target, change.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(overridden.kind, ChangeKind::PianoRoll);
        let override_state = doc.history_state();
        let roll = doc.piano_roll(target).unwrap();
        let mut expected = before.clone();
        expected.note_details[1].note_template = Some(template.into());
        assert_eq!(roll, expected);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
        let saved = xml(&doc);
        let overridden_csd = csd(&doc);
        assert!(overridden_csd.iter().all(|profile| {
            profile
                .lines()
                .any(|line| line.starts_with("i1\t") && line.ends_with("\t0.75\t0\t77"))
        }));
        let reopened = load(&saved);
        let reopened_target = &reopened.piano_roll_targets()[0].id;
        assert_eq!(
            reopened.piano_roll(reopened_target).unwrap().note_details,
            expected.note_details
        );
        assert_eq!(xml(&reopened), saved);
        assert_eq!(csd(&reopened), overridden_csd);

        let removed = doc
            .submit(operation(
                &doc,
                target,
                PianoRollEdit::SetNoteTemplate {
                    index: 1,
                    template: inherit.into(),
                },
            ))
            .unwrap()
            .unwrap();
        assert_eq!(doc.piano_roll(target).unwrap(), before);
        assert_eq!(xml(&doc), baseline);
        assert_eq!(csd(&doc), generated);
        let removed_state = doc.history_state();
        assert_ne!(removed_state, state);

        let redo_remove = doc.replay(&removed.inverse).unwrap();
        assert_eq!(doc.history_state(), override_state);
        assert_eq!(xml(&doc), saved);
        let redo_override = doc.replay(&overridden.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), baseline);
        doc.replay(&redo_override.inverse).unwrap();
        assert_eq!(csd(&doc), overridden_csd);
        let undo_remove = doc.replay(&redo_remove.inverse).unwrap();
        assert_eq!(doc.history_state(), removed_state);
        assert_eq!(xml(&doc), baseline);

        doc.replay(&undo_remove.inverse).unwrap();
        // Replaying the corresponding undo from the exact same state restores
        // the saved history token before exercising the other inheritance spelling.
        doc.replay(&overridden.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    }
}

#[test]
fn invalid_note_details_batches_and_no_ops_preserve_redo() {
    let mut doc = note_details_project();
    let target = &doc.piano_roll_targets()[0].id;
    let roll = doc.piano_roll(target).unwrap();
    let stale = operation(
        &doc,
        target,
        PianoRollEdit::SetFieldValues {
            field: 1,
            values: vec![field_value(0, 2.)],
        },
    );
    let change = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::MoveField { index: 0, to: 1 },
        ))
        .unwrap()
        .unwrap();
    let edited = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let snapshot = xml(&doc);
    let generated = csd(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    let keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);

    for (field, values, error) in [
        (2, vec![field_value(0, 2.)], EditError::PianoFieldIndex),
        (1, vec![], EditError::EmptyPianoNoteSelection),
        (
            1,
            vec![field_value(0, 2.), field_value(0, 1.)],
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(2, 1.)],
            EditError::PianoNoteIndex,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, 0.5)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, -1.5)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            1,
            vec![field_value(0, 2.), field_value(1, 3.)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, -0.1)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, f64::NAN)],
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            0,
            vec![field_value(0, 0.3), field_value(1, f64::INFINITY)],
            EditError::InvalidPianoNoteFieldValue,
        ),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::SetFieldValues { field, values }
            ))
            .unwrap_err(),
            error,
        );
    }
    for (index, template, error) in [
        (0, "i1\0", EditError::InvalidPianoNoteTemplate),
        (2, "i1 0 1", EditError::PianoNoteIndex),
    ] {
        assert_eq!(
            doc.submit(operation(
                &doc,
                target,
                PianoRollEdit::SetNoteTemplate {
                    index,
                    template: template.into(),
                }
            ))
            .unwrap_err(),
            error
        );
    }
    for edit in [
        PianoRollEdit::SetFieldValues {
            field: 1,
            values: vec![field_value(0, -1.), field_value(1, -0.)],
        },
        PianoRollEdit::SetNoteTemplate {
            index: 0,
            template: roll.note_details[0].note_template.clone().unwrap(),
        },
        PianoRollEdit::SetNoteTemplate {
            index: 1,
            template: roll.template.clone(),
        },
    ] {
        assert!(doc.submit(operation(&doc, target, edit)).unwrap().is_none());
    }
    assert_eq!(doc.piano_roll(target).unwrap(), roll);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), snapshot);
    assert_eq!(csd(&doc), generated);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), edited);
}

#[test]
fn note_details_patch_wire_requires_named_bounded_values_and_explicit_template_text() {
    let doc = note_details_project();
    let target = doc.piano_roll_targets()[0].id.clone();
    for (edit, expected) in [
        (
            PianoRollEdit::SetNoteTemplate {
                index: 0,
                template: String::new(),
            },
            json!({"type":"setNoteTemplate", "index":0, "template":""}),
        ),
        (
            PianoRollEdit::SetFieldValues {
                field: 1,
                values: vec![field_value(0, 2.)],
            },
            json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":2.}]}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let wire = serde_json::to_value(&patch).unwrap();
        assert_eq!(wire["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(wire).unwrap(),
            patch
        );
    }
    let mut wire =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for op in [
        json!({"type":"setNoteTemplate", "index":0, "template":null}),
        json!({"type":"setNoteTemplate", "index":0}),
        json!({"type":"setNoteTemplate", "index":0, "template":"", "preserve":true}),
        json!({"type":"setFieldValues", "field":1, "values":[[0,2.]]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":2.,"slot":1}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0,"value":"2"}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":0}]}),
        json!({"type":"setFieldValues", "field":1, "values":[{"index":-1,"value":2.}]}),
        json!({"type":"restoreNoteDetails", "index":0, "template":""}),
    ] {
        wire["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    }
}
