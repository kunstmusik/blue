use super::{CUSTOM, EXAMPLE, add_note, append_to_nested_layer, csd, load, operation, xml};
use blue_data::project::{
    ChangeKind, EditError, PianoNoteDetails, PianoNoteProjection, PianoRollEdit, PianoRollPatch,
};
use serde_json::json;

#[test]
fn note_insertion_and_middle_removal_replay_exact_xml_csd_and_keys() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let original = doc.piano_roll(target).unwrap();
    let original_keys = doc.piano_note_keys(target).unwrap();
    let sibling_keys = doc.piano_note_keys(sibling).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);
    let saved = doc.history_state();

    let add = add_note(5., 1., 8, 0);
    assert_eq!(add.label(), "Add Piano Roll Note");
    let added = doc.submit(operation(&doc, target, add)).unwrap().unwrap();
    assert_eq!(added.kind, ChangeKind::PianoRoll);
    let mut expected = original.clone();
    expected.notes.push(PianoNoteProjection {
        start: 5.,
        duration: 1.,
        octave: 8,
        scale_degree: 0,
    });
    expected.note_details.push(PianoNoteDetails {
        note_template: None,
        field_values: vec![],
    });
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    let added_keys = doc.piano_note_keys(target).unwrap();
    let (new_key, old_keys) = added_keys.split_last().unwrap();
    assert_eq!(old_keys, original_keys);
    assert!(!old_keys.contains(new_key));
    assert!(!sibling_keys.contains(new_key));
    let added_xml = xml(&doc);
    let added_csd = csd(&doc);
    assert_ne!(added_csd, original_csd);

    let remove = PianoRollEdit::RemoveNote { index: 4 };
    assert_eq!(remove.label(), "Remove Piano Roll Note");
    let removed = doc
        .submit(operation(&doc, target, remove))
        .unwrap()
        .unwrap();
    assert_eq!(removed.kind, ChangeKind::PianoRoll);
    expected.notes.remove(4);
    expected.note_details.remove(4);
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    let mut removed_keys = added_keys.clone();
    removed_keys.remove(4);
    assert_eq!(doc.piano_note_keys(target).unwrap(), removed_keys);
    let removed_xml = xml(&doc);
    let removed_csd = csd(&doc);
    assert_ne!(removed_csd, added_csd);
    assert_eq!(doc.piano_note_keys(sibling).unwrap(), sibling_keys);
    assert_eq!(doc.piano_roll_targets(), targets);

    for (serialized, scores) in [(&added_xml, &added_csd), (&removed_xml, &removed_csd)] {
        assert!(!serialized.contains("piano-note:"));
        let reopened = load(serialized);
        assert_eq!(xml(&reopened), *serialized);
        assert_eq!(csd(&reopened), *scores);
        let reopened_target = &reopened.piano_roll_targets()[0].id;
        assert!(
            reopened
                .piano_note_keys(reopened_target)
                .unwrap()
                .iter()
                .all(|key| !added_keys.contains(key))
        );
    }

    let redo_remove = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), added_keys);
    assert_eq!(xml(&doc), added_xml);
    assert_eq!(csd(&doc), added_csd);
    let redo_add = doc.replay(&added.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);
    assert_eq!(xml(&doc), original_xml);
    assert_eq!(csd(&doc), original_csd);
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.revision(), 4);

    doc.replay(&redo_add.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), added_keys);
    doc.replay(&redo_remove.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), removed_keys);
    assert_eq!(xml(&doc), removed_xml);
    assert_eq!(csd(&doc), removed_csd);
}

#[test]
fn new_note_inherits_defaults_and_deletion_restores_historical_payload() {
    let authored = CUSTOM.replace(
        "<pianoNote>",
        r#"<fieldDef name="ACCENT" fieldType="DISCRETE" min="-3" max="3" default="-1.5"/>
  <fieldDef name="EDGE" fieldType="DISCRETE" min="0" max="1" default="0.49999999999999994"/>
  <fieldDef name="INTEGER" fieldType="DISCRETE" min="4503599627370497" max="4503599627370497" default="4503599627370497"/>
  <pianoNote>"#,
    );
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    let original_keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let deletion = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::RemoveNote { index: 0 },
        ))
        .unwrap()
        .unwrap();
    assert!(doc.piano_roll(target).unwrap().notes.is_empty());
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    doc.replay(&deletion.inverse).unwrap();
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), original_keys);

    doc.submit(operation(&doc, target, add_note(4., 0.5, 7, 2)))
        .unwrap()
        .unwrap();
    let edited_xml = xml(&doc);
    let notes: Vec<_> = edited_xml
        .split("<pianoNote>")
        .skip(1)
        .map(|note| note.split_once("</pianoNote>").unwrap().0)
        .collect();
    let [historical, created] = notes.as_slice() else {
        panic!("expected the authored note followed by the new note")
    };
    assert!(historical.contains("<start>-1.25</start>"));
    assert!(historical.contains("<octave>20</octave>"));
    assert!(historical.contains("<noteTemplate>i2 "));
    assert!(historical.contains(r#"<field name="AMP" val="0.25"/>"#));
    assert!(!created.contains("<noteTemplate>"));
    let amp = created.find(r#"<field name="AMP" val="0.5"/>"#).unwrap();
    let accent = created.find(r#"<field name="ACCENT" val="-1"/>"#).unwrap();
    assert!(amp < accent);
    assert!(created.contains(r#"<field name="EDGE" val="0"/>"#));
    assert!(created.contains(r#"<field name="INTEGER" val="4503599627370497"/>"#));
    assert_eq!(xml(&load(&edited_xml)), edited_xml);
}

fn roll_with_fractional_discrete_bounds() -> String {
    append_to_nested_layer(
        &CUSTOM
            .replace(
                r#"fieldType="CONTINUOUS" min="0" max="1" default="0.5""#,
                r#"fieldType="DISCRETE" min="0" max="0.75" default="0.75""#,
            )
            .replace(
                r#"<field name="AMP" val="0.25"/>"#,
                r#"<field name="AMP" val="0"/>"#,
            ),
    )
}

#[test]
fn adding_a_note_with_a_default_that_rounds_out_of_range_preserves_redo() {
    let mut doc = load(&roll_with_fractional_discrete_bounds());
    let target = &doc.piano_roll_targets()[0].id;
    let removed = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::RemoveNote { index: 0 },
        ))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&removed.inverse).unwrap();
    let before_xml = xml(&doc);
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_revision = doc.revision();
    let before_state = doc.history_state();
    assert_eq!(xml(&load(&before_xml)), before_xml);

    assert_eq!(
        doc.submit(operation(&doc, target, add_note(0., 1., 8, 0)))
            .unwrap_err(),
        EditError::InvalidPianoNoteFieldDefault
    );
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
    assert_eq!(doc.revision(), before_revision);
    assert_eq!(doc.history_state(), before_state);
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    assert_eq!(xml(&load(&xml(&doc))), xml(&doc));
}

#[test]
fn loading_a_note_rejects_explicit_and_missing_values_that_round_out_of_range() {
    let source = roll_with_fractional_discrete_bounds();
    let mut doc = load(&source);
    let before = xml(&doc);
    for (replacement, expected) in [
        (
            r#"<field name="AMP" val="0.75"/>"#,
            "Piano note field value rounds outside its declared range.",
        ),
        (
            "",
            "Missing piano note field has a default that rounds outside its declared range.",
        ),
    ] {
        let rejected = source.replace(r#"<field name="AMP" val="0"/>"#, replacement);
        let report = doc.load_xml(&rejected, "bad-field.blue", "different-seed");
        assert!(!report.ok);
        assert_eq!(report.diagnostics[0].issue.message, expected);
        assert_eq!(xml(&doc), before);
    }

    let exact_value = source.replace(
        r#"<field name="AMP" val="0"/>"#,
        r#"<field name="AMP" val="0.49999999999999994"/>"#,
    );
    assert_eq!(xml(&load(&exact_value)), before);
}

#[test]
fn structural_note_rejections_preserve_redo_and_fresh_branches_get_fresh_keys() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let add = add_note(0., 1., 8, 0);
    let stale = operation(&doc, target, PianoRollEdit::RemoveNote { index: 0 });
    let added = doc
        .submit(operation(&doc, target, add.clone()))
        .unwrap()
        .unwrap();
    let original_add_key = doc.piano_note_keys(target).unwrap().pop().unwrap();
    let undone = doc.replay(&added.inverse).unwrap();
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_xml = xml(&doc);
    let before_revision = doc.revision();
    let before_state = doc.history_state();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    for (op, error) in [
        (
            PianoRollEdit::RemoveNote {
                index: before_keys.len(),
            },
            EditError::PianoNoteIndex,
        ),
        (add_note(-1., 1., 8, 0), EditError::InvalidPianoNoteStart),
        (
            add_note(f64::NAN, 1., 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(0., f64::INFINITY, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(1e308, 1e308, 8, 0),
            EditError::InvalidPianoNoteTime,
        ),
        (
            add_note(1e16, 1., 8, 0),
            EditError::InvalidPianoNoteDuration,
        ),
        (add_note(0., 0., 8, 0), EditError::InvalidPianoNoteDuration),
        (add_note(0., -1., 8, 0), EditError::InvalidPianoNoteDuration),
        (add_note(0., 1., 16, 0), EditError::InvalidPianoNotePitch),
        (add_note(0., 1., 8, 13), EditError::InvalidPianoNotePitch),
    ] {
        assert_eq!(doc.submit(operation(&doc, target, op)).unwrap_err(), error);
    }
    assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(doc.revision(), before_revision);
    assert_eq!(doc.history_state(), before_state);

    let mut clone = doc.clone();
    let redone = doc.replay(&undone.inverse).unwrap();
    assert_eq!(
        doc.piano_note_keys(target).unwrap().last(),
        Some(&original_add_key)
    );
    let old_redo = doc.replay(&redone.inverse).unwrap();

    doc.submit(operation(&doc, target, add.clone()))
        .unwrap()
        .unwrap();
    let branch_keys = doc.piano_note_keys(target).unwrap();
    assert!(!branch_keys.contains(&original_add_key));
    clone
        .submit(operation(&clone, target, add.clone()))
        .unwrap()
        .unwrap();
    let clone_key = clone.piano_note_keys(target).unwrap().pop().unwrap();
    assert!(!branch_keys.contains(&clone_key));

    // Identical authored notes are still two distinct notes on the same branch.
    doc.submit(operation(&doc, target, add)).unwrap().unwrap();
    let duplicate_keys = doc.piano_note_keys(target).unwrap();
    let notes = doc.piano_roll(target).unwrap().notes;
    let [.., first, second] = notes.as_slice() else {
        panic!("expected two appended notes")
    };
    assert_eq!(first, second);
    assert_eq!(duplicate_keys[..branch_keys.len()], branch_keys);
    assert_ne!(duplicate_keys.last(), branch_keys.last());
    assert_eq!(
        doc.replay(&old_redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn structural_note_wire_shape_cannot_author_keys_or_restore_payloads() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (op, expected) in [
        (
            add_note(2., 0.5, 7, 3),
            json!({
                "type": "addNote", "start": 2.0, "duration": 0.5, "octave": 7, "scaleDegree": 3
            }),
        ),
        (
            PianoRollEdit::RemoveNote { index: 2 },
            json!({"type": "removeNote", "index": 2}),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), op);
        let value = serde_json::to_value(&patch).unwrap();
        assert_eq!(value["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(value).unwrap(),
            patch
        );
    }
    for op in [
        json!(["addNote", 2, 0.5, 7, 3]),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7}),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7, "scaleDegree": 3, "index": 0}),
        json!({"type": "addNote", "start": 2, "duration": 0.5, "octave": 7, "scaleDegree": 3, "fieldValues": []}),
        json!({"type": "removeNote", "index": -1}),
        json!({"type": "removeNote", "index": 0, "key": "piano-note:forged"}),
        json!({"type": "removeAttached", "index": 0, "key": "piano-note:forged"}),
        json!({"type": "restoreNote", "index": 0, "event": {}}),
    ] {
        let mut value = serde_json::to_value(
            doc.piano_roll_patch(target.clone(), PianoRollEdit::RemoveNote { index: 0 }),
        )
        .unwrap();
        value["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(value).is_err());
    }
}
