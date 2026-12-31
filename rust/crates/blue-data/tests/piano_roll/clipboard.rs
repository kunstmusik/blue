use super::{CUSTOM, EXAMPLE, append_to_nested_layer, csd, load, operation, xml};
use blue_data::project::{
    ChangeKind, EditError, PianoNotePaste, PianoRollEdit, PianoRollPatch, ProjectDocument,
};
use serde_json::json;

#[test]
fn detached_phrase_pastes_in_selection_order_with_fresh_keys_and_exact_branch_history() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let source = &targets[0].id;
    let target = &targets[1].id;
    let source_keys = doc.piano_note_keys(source).unwrap();
    let destination = doc.piano_roll(target).unwrap();
    let original_keys = doc.piano_note_keys(target).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);
    let revision = doc.revision();
    let clipboard = doc.copy_piano_notes(source, &[7, 5]).unwrap();
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), original_xml);
    let paste = clipboard.paste_at(&destination, 2., 8, 4).unwrap();
    assert_eq!(paste.label(), "Paste Piano Roll Notes");
    let PianoRollEdit::PasteNotes { notes } = &paste else {
        unreachable!()
    };
    assert_eq!(notes.len(), 2);
    assert_eq!(
        (notes[0].start, notes[0].octave, notes[0].scale_degree),
        (6., 8, 4)
    );
    assert_eq!(
        (notes[1].start, notes[1].octave, notes[1].scale_degree),
        (2., 8, 11)
    );

    let first = doc
        .submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(first.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), revision + 1);
    let first_keys = doc.piano_note_keys(target).unwrap();
    let first_xml = xml(&doc);
    let first_csd = csd(&doc);
    assert_eq!(doc.piano_note_keys(source).unwrap(), source_keys);
    assert_eq!(first_keys[..original_keys.len()], original_keys);
    assert_eq!(first_keys.len(), original_keys.len() + 2);
    assert!(!original_keys.contains(&first_keys[original_keys.len()]));
    assert_ne!(
        first_keys[first_keys.len() - 2],
        first_keys[first_keys.len() - 1]
    );
    assert_ne!(first_csd, original_csd);
    let reopened = load(&first_xml);
    assert_eq!(xml(&reopened), first_xml);
    assert_eq!(csd(&reopened), first_csd);

    let repeat = doc
        .submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    let repeated_keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(repeated_keys[..first_keys.len()], first_keys);
    assert!(
        repeated_keys[first_keys.len()..]
            .iter()
            .all(|key| !first_keys.contains(key))
    );
    let redo_repeat = doc.replay(&repeat.inverse).unwrap();
    let redo_first = doc.replay(&first.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);
    assert_eq!(xml(&doc), original_xml);
    assert_eq!(csd(&doc), original_csd);
    doc.replay(&redo_first.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), first_keys);
    assert_eq!(xml(&doc), first_xml);
    assert_eq!(csd(&doc), first_csd);

    let branch = doc.submit(operation(&doc, target, paste)).unwrap().unwrap();
    let branch_keys = doc.piano_note_keys(target).unwrap();
    assert_eq!(branch_keys[..first_keys.len()], first_keys);
    assert!(
        branch_keys[first_keys.len()..]
            .iter()
            .all(|key| !repeated_keys.contains(key))
    );
    doc.replay(&branch.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), first_keys);
    assert_eq!(
        doc.replay(&redo_repeat.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
}

#[test]
fn copied_values_follow_columns_moved_in_the_same_roll_and_refuse_missing_fields() {
    let authored = CUSTOM.replace(
        "<pianoNote>",
        r#"<fieldDef name="EXTRA" fieldType="CONTINUOUS" min="0" max="1" default="0.75"/><pianoNote>"#,
    );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let clipboard = doc.copy_piano_notes(target, &[0]).unwrap();
    let paste =
        |doc: &ProjectDocument| clipboard.paste_at(&doc.piano_roll(target).unwrap(), 3., 8, 0);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::MoveField { index: 0, to: 1 },
    ))
    .unwrap()
    .unwrap();
    let PianoRollEdit::PasteNotes { notes } = paste(&doc).unwrap() else {
        unreachable!()
    };
    assert_eq!(notes[0].field_values, [0.75, 0.25]);
    doc.submit(operation(
        &doc,
        target,
        PianoRollEdit::RemoveField { index: 0 },
    ))
    .unwrap()
    .unwrap();
    assert_eq!(
        paste(&doc).unwrap_err(),
        EditError::PianoClipboardFieldChanged
    );
}

#[test]
fn pasted_overrides_and_definition_order_survive_xml_with_historical_zero_length() {
    let authored = CUSTOM
        .replace("<pianoNote>", r#"<fieldDef name="EXTRA" fieldType="CONTINUOUS" min="0" max="3" default="1"/><pianoNote>"#)
        .replace("<duration>1.5</duration>", "<duration>0</duration>")
        .replace(
            r#"<field name="AMP" val="0.25"/>"#,
            r#"<field name="EXTRA" val="2.5"/><field name="AMP" val="0.25"/>"#,
        )
        .replace(
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>",
            "i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;&#13;\n\t</noteTemplate>",
        );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let destination = doc.piano_roll(target).unwrap();
    let clipboard = doc.copy_piano_notes(target, &[0]).unwrap();
    let paste = clipboard.paste_at(&destination, 3., 8, 0).unwrap();
    let PianoRollEdit::PasteNotes { notes } = &paste else {
        unreachable!()
    };
    assert_eq!(notes[0].start, 3.);
    assert_eq!(notes[0].duration, 0.);
    assert_eq!(notes[0].field_values, [0.25, 2.5]);
    assert_eq!(
        notes[0].note_template.as_deref(),
        Some("i2 <START> <DUR> <FREQ> <AMP>\r\n\t")
    );
    doc.submit(operation(&doc, target, paste.clone()))
        .unwrap()
        .unwrap();
    let pasted_xml = xml(&doc);
    assert!(pasted_xml.contains("&lt;AMP&gt;&#13;\n\t</noteTemplate>"));
    let reopened = load(&pasted_xml);
    let target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(xml(&reopened), pasted_xml);
    assert_eq!(
        reopened
            .copy_piano_notes(target, &[1])
            .unwrap()
            .paste_at(&destination, 3., 8, 0)
            .unwrap(),
        paste
    );
}

#[test]
fn phrase_relocation_uses_source_intervals_in_destination_degrees() {
    let source = load(EXAMPLE);
    let source_target = &source.piano_roll_targets()[0].id;
    let clipboard = source.copy_piano_notes(source_target, &[0, 1]).unwrap();
    let midi = CUSTOM.replace(
        "<name>Roll</name>",
        "<name>Roll</name><pchGenerationMethod>2</pchGenerationMethod>",
    );
    let destination = load(&append_to_nested_layer(&midi));
    let target = &destination.piano_roll_targets()[0].id;
    let roll = destination.piano_roll(target).unwrap();
    assert!(roll.midi);
    let result = clipboard.paste_at(&roll, 1., 8, 0).unwrap();
    let PianoRollEdit::PasteNotes { notes } = result else {
        unreachable!()
    };
    assert_eq!((notes[0].octave, notes[0].scale_degree), (8, 0));
    assert_eq!((notes[1].octave, notes[1].scale_degree), (9, 1));
    assert_eq!(
        clipboard.paste_at(&roll, 1., 10, 0).unwrap_err(),
        EditError::InvalidPianoNotePitch
    );

    let far_xml = CUSTOM
        .replace("<start>-1.25</start>", "<start>-1e308</start>")
        .replace(
            "<octave>20</octave><scaleDegree>-2</scaleDegree>",
            "<octave>8</octave><scaleDegree>0</scaleDegree>",
        )
        .replace(
            "</soundObject>",
            "<pianoNote><start>1e308</start><duration>0</duration></pianoNote></soundObject>",
        );
    let far_source = load(&append_to_nested_layer(&far_xml));
    let far_target = &far_source.piano_roll_targets()[0].id;
    let far = far_source.copy_piano_notes(far_target, &[0, 1]).unwrap();
    assert_eq!(
        far.paste_at(&roll, 0., 8, 0).unwrap_err(),
        EditError::InvalidPianoNoteTime
    );
}

#[test]
fn phrase_relocation_rejects_separate_starts_that_round_to_one_beat() {
    let source = CUSTOM
        .replace("<start>-1.25</start><duration>1.5</duration>", "<start>0</start><duration>0</duration>")
        .replace("<octave>20</octave><scaleDegree>-2</scaleDegree>", "<octave>8</octave><scaleDegree>0</scaleDegree>")
        .replace(
            "</soundObject>",
            "<pianoNote><start>3</start><duration>0</duration></pianoNote><pianoNote><start>4</start><duration>0</duration></pianoNote></soundObject>",
        );
    let doc = load(&append_to_nested_layer(&source));
    let target = &doc.piano_roll_targets()[0].id;
    let clipboard = doc.copy_piano_notes(target, &[0, 1, 2]).unwrap();
    let roll = doc.piano_roll(target).unwrap();
    assert_eq!(
        clipboard.paste_at(&roll, 1e16, 8, 0).unwrap_err(),
        EditError::CollapsedPianoNoteInterval
    );
}

#[test]
fn invalid_paste_members_preserve_project_keys_revision_and_redo() {
    let mut doc = load(&append_to_nested_layer(CUSTOM));
    let target = &doc.piano_roll_targets()[0].id;
    for (indices, error) in [
        (vec![], EditError::EmptyPianoNoteSelection),
        (vec![0, 0], EditError::DuplicatePianoNoteIndex),
        (vec![0, 1], EditError::PianoNoteIndex),
    ] {
        assert_eq!(doc.copy_piano_notes(target, &indices).unwrap_err(), error);
    }
    let note = PianoNotePaste {
        start: 2.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
        field_values: vec![],
        note_template: None,
    };
    let valid = PianoRollEdit::PasteNotes {
        notes: vec![note.clone()],
    };
    let stale = operation(&doc, target, valid.clone());
    let added = doc.submit(operation(&doc, target, valid)).unwrap().unwrap();
    assert!(xml(&doc).contains(r#"<field name="AMP" val="0.5"/>"#));
    let redo = doc.replay(&added.inverse).unwrap();
    let initial_keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_state = doc.history_state();
    let initial_revision = doc.revision();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert_eq!(
        doc.submit(operation(
            &doc,
            target,
            PianoRollEdit::PasteNotes { notes: vec![] }
        ))
        .unwrap_err(),
        EditError::EmptyPianoNoteSelection
    );

    for (last, error) in [
        (
            PianoNotePaste {
                start: -0.5,
                ..note.clone()
            },
            EditError::InvalidPianoNoteStart,
        ),
        (
            PianoNotePaste {
                start: 1e308,
                duration: 1e308,
                ..note.clone()
            },
            EditError::InvalidPianoNoteTime,
        ),
        (
            PianoNotePaste {
                start: 1e16,
                duration: 1.,
                ..note.clone()
            },
            EditError::InvalidPianoNoteDuration,
        ),
        (
            PianoNotePaste {
                scale_degree: -1,
                ..note.clone()
            },
            EditError::InvalidPianoNotePitch,
        ),
        (
            PianoNotePaste {
                field_values: vec![0., 0.],
                ..note.clone()
            },
            EditError::PianoNoteFieldCount,
        ),
        (
            PianoNotePaste {
                field_values: vec![1.1],
                ..note.clone()
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoNotePaste {
                field_values: vec![f64::NAN],
                ..note.clone()
            },
            EditError::InvalidPianoNoteFieldValue,
        ),
        (
            PianoNotePaste {
                note_template: Some("i2\0".into()),
                ..note.clone()
            },
            EditError::InvalidPianoNoteTemplate,
        ),
        (
            PianoNotePaste {
                note_template: Some("i2\x0b".into()),
                ..note.clone()
            },
            EditError::InvalidPianoNoteTemplate,
        ),
    ] {
        let paste = PianoRollEdit::PasteNotes {
            notes: vec![note.clone(), last],
        };
        assert_eq!(
            doc.submit(operation(&doc, target, paste)).unwrap_err(),
            error
        );
        assert_eq!(doc.piano_note_keys(target).unwrap(), initial_keys);
        assert_eq!(doc.revision(), initial_revision);
        assert_eq!(doc.history_state(), initial_state);
        assert_eq!(xml(&doc), initial_xml);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.piano_note_keys(target).unwrap().len(),
        initial_keys.len() + 1
    );
}

#[test]
fn paste_records_require_six_named_fields_with_an_explicit_nullable_template() {
    let value = json!({
        "start": 1.0, "duration": 2.0, "octave": 8, "scaleDegree": 0,
        "fieldValues": [], "noteTemplate": null
    });
    let note = serde_json::from_value::<PianoNotePaste>(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(note).unwrap(), value);

    let mut missing = value.clone();
    missing.as_object_mut().unwrap().remove("noteTemplate");
    let mut unknown = value.clone();
    unknown["index"] = json!(0);
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let patch =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for invalid in [missing, unknown, json!([1, 2, 8, 0, [], null])] {
        assert!(serde_json::from_value::<PianoNotePaste>(invalid.clone()).is_err());
        let mut bad_patch = patch.clone();
        bad_patch["op"] = json!({ "type": "pasteNotes", "notes": [value, invalid] });
        assert!(serde_json::from_value::<PianoRollPatch>(bad_patch).is_err());
    }
}

#[test]
fn oversized_default_field_expansion_rejects_before_allocating_note_keys() {
    let extra_defs: String = (1..501)
        .map(|index| {
            format!(
                r#"<fieldDef name="extra{index}" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>"#
            )
        })
        .collect();
    let roll = CUSTOM.replace("<pianoNote>", &format!("{extra_defs}<pianoNote>"));
    let source = append_to_nested_layer(&roll);
    let mut doc = load(&source);
    let mut control = load(&source);
    let target = doc.piano_roll_targets().remove(0).id;
    let control_target = control.piano_roll_targets().remove(0).id;
    let note = PianoNotePaste {
        start: 1.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
        field_values: vec![],
        note_template: None,
    };
    let before_xml = xml(&doc);
    let before_keys = doc.piano_note_keys(&target).unwrap();
    let before_state = doc.history_state();
    let before_revision = doc.revision();
    let oversized = PianoRollEdit::PasteNotes {
        notes: vec![note.clone(); 700],
    };
    assert_eq!(
        doc.submit(operation(&doc, &target, oversized)).unwrap_err(),
        EditError::PianoNotePasteXmlLimit
    );
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.piano_note_keys(&target).unwrap(), before_keys);
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(doc.revision(), before_revision);

    let valid = PianoRollEdit::PasteNotes { notes: vec![note] };
    doc.submit(operation(&doc, &target, valid.clone()))
        .unwrap()
        .unwrap();
    control
        .submit(operation(&control, &control_target, valid))
        .unwrap()
        .unwrap();
    let next_key = doc
        .piano_note_keys(&target)
        .unwrap()
        .pop()
        .unwrap()
        .to_opaque_id();
    let control_key = control
        .piano_note_keys(&control_target)
        .unwrap()
        .pop()
        .unwrap()
        .to_opaque_id();
    // Independent loads use distinct namespaces but identical ordinals.
    let (namespace, ordinal) = next_key.rsplit_once(':').unwrap();
    let (control_namespace, control_ordinal) = control_key.rsplit_once(':').unwrap();
    assert_ne!(namespace, control_namespace);
    assert_eq!(ordinal, control_ordinal);
    assert_eq!(xml(&doc), xml(&control));
}
