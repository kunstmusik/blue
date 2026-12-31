use super::{add_note, csd, load, move_note, operation, resize_note, xml};
use blue_data::project::{
    ChangeKind, EditError, PatternSourcePianoRollPatch, PianoFieldValue, PianoRollEdit,
    PianoRollPatch, ProjectDocument, ProjectOperation, StructureEdit,
};
use serde_json::json;

const SOURCE: &str = include_str!("../../../../fixtures/pattern-source-piano-roll.blue");

fn source(doc: &ProjectDocument, index: usize) -> (String, String) {
    let layer = &doc.keyed_score_timeline()[1].layers[index];
    (
        layer.key.to_opaque_id(),
        layer.objects[0].key.to_opaque_id(),
    )
}

fn edit(doc: &ProjectDocument, row: &str, target: &str, op: PianoRollEdit) -> ProjectOperation {
    ProjectOperation::PatternSourcePianoRoll(doc.pattern_source_piano_roll_patch(
        row.into(),
        target.into(),
        op,
    ))
}

#[test]
fn move_repeats_at_each_trigger_and_preserves_sibling_fields_and_history() {
    let mut doc = load(SOURCE);
    let timeline = doc.keyed_score_timeline();
    let (other_row, other) = source(&doc, 0);
    let (row, target) = source(&doc, 1);
    let projection = |doc: &ProjectDocument| doc.pattern_source_piano_roll(&row, &target).unwrap();
    let keys = |doc: &ProjectDocument| doc.pattern_source_piano_note_keys(&row, &target).unwrap();
    let sibling = doc.pattern_source_piano_roll(&other_row, &other).unwrap();
    let authored = projection(&doc);
    assert_eq!(authored.id, target);
    assert_eq!(authored.note_details[0].field_values, [0.25]);
    assert_eq!(timeline[1].layers[1].active_steps, [0, 2]);
    let original_keys = keys(&doc);
    assert_eq!(original_keys.len(), 1);
    let before = (xml(&doc), csd(&doc), doc.history_state());
    let change = doc
        .submit(edit(&doc, &row, &target, move_note(0, 1., 8, 4)))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::PianoRoll);
    assert!(change.inverse.live_edit().is_none());
    assert_eq!(doc.keyed_score_timeline(), timeline);
    assert_eq!(keys(&doc), original_keys);
    assert_eq!(
        doc.pattern_source_piano_roll(&other_row, &other).unwrap(),
        sibling
    );
    let mut expected = authored;
    expected.notes[0].start = 1.;
    assert_eq!(projection(&doc), expected);
    let after = (xml(&doc), csd(&doc), doc.history_state());
    assert_eq!(
        after.0.replacen("<start>1</start>", "<start>0</start>", 1),
        before.0
    );
    for profile in &after.1 {
        let starts: Vec<_> = profile
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let start = match (fields.next()?, fields.next()?, fields.next()?) {
                    ("i1", start, "0.5") => start,
                    _ => return None,
                };
                Some(start)
            })
            .collect();
        assert_eq!(starts, ["0.0", "8.0", "1.0", "9.0"]);
    }
    let reopened = load(&after.0);
    assert_eq!(xml(&reopened), after.0);
    assert_eq!(csd(&reopened), after.1);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), before);
    assert_eq!(keys(&doc), original_keys);
    let revision = doc.revision();
    assert!(
        doc.submit(edit(&doc, &row, &target, move_note(0, 0., 8, 4)))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        doc.submit(edit(&doc, &row, &target, move_note(1, 1., 8, 4)))
            .unwrap_err(),
        EditError::PianoNoteIndex
    );
    assert_eq!(doc.revision(), revision);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), after);
    assert_eq!(keys(&doc), original_keys);
}

#[test]
fn source_clipboard_and_duplicate_notes_keep_distinct_keys_across_history_and_row_moves() {
    let mut doc = load(SOURCE);
    let (row, target) = source(&doc, 1);
    let keys = |doc: &ProjectDocument| doc.pattern_source_piano_note_keys(&row, &target).unwrap();
    let copy = doc
        .copy_pattern_source_piano_notes(&row, &target, &[0])
        .unwrap();
    let roll = doc.pattern_source_piano_roll(&row, &target).unwrap();
    let paste = copy.paste_at(&roll, 0., 8, 4).unwrap();
    let patch = |doc: &ProjectDocument, op| edit(doc, &row, &target, op);
    let stale = patch(&doc, paste.clone());
    let original = keys(&doc);
    doc.submit(ProjectOperation::Structure(doc.structure_patch(
        StructureEdit::MoveLayer {
            layer: row.clone(),
            index: 0,
        },
    )))
    .unwrap()
    .unwrap();
    assert_eq!(source(&doc, 0), (row.clone(), target.clone()));
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let added = doc.submit(patch(&doc, paste.clone())).unwrap().unwrap();
    let pair = keys(&doc);
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0], original[0]);
    assert_ne!(pair[0], pair[1]);
    let pasted = doc.pattern_source_piano_roll(&row, &target).unwrap();
    assert_eq!(pasted.notes[0], pasted.notes[1]);
    assert_eq!(pasted.note_details[0], pasted.note_details[1]);
    let resized = doc
        .submit(patch(&doc, resize_note(1, 0., 1.)))
        .unwrap()
        .unwrap();
    assert_eq!(keys(&doc), pair);
    let removed = doc
        .submit(patch(&doc, PianoRollEdit::RemoveNote { index: 0 }))
        .unwrap()
        .unwrap();
    assert_eq!(keys(&doc), pair[1..]);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(keys(&doc), pair);
    doc.replay(&resized.inverse).unwrap();
    doc.replay(&added.inverse).unwrap();
    assert_eq!(keys(&doc), original);
    doc.submit(patch(&doc, paste)).unwrap().unwrap();
    assert_ne!(keys(&doc)[1], pair[1]);
}

#[test]
fn both_opaque_keys_must_still_name_the_direct_source_in_the_current_document() {
    let mut doc = load(SOURCE);
    let timeline = doc.keyed_score_timeline();
    let (row, target) = source(&doc, 1);
    let (sibling, _) = source(&doc, 0);
    let (other_row, other) = source(&doc, 2);
    let (poly_row, poly) = source(&doc, 3);
    let nested = timeline[1].layers[3].objects[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let placed = doc.piano_roll_targets();
    assert_eq!(placed.len(), 1);
    let before = (xml(&doc), doc.revision(), doc.history_state());
    for (owner, id, error) in [
        (&sibling, &target, EditError::UnsupportedPatternGridTarget),
        (&other_row, &other, EditError::UnsupportedPianoRollTarget),
        (&poly_row, &poly, EditError::UnsupportedPianoRollTarget),
        (&poly_row, &nested, EditError::UnsupportedPatternGridTarget),
        (&row, &placed[0].id, EditError::UnsupportedPatternGridTarget),
        (&target, &row, EditError::InvalidPatternGridTarget),
    ] {
        assert_eq!(doc.pattern_source_piano_roll(owner, id).unwrap_err(), error);
        assert_eq!(
            doc.pattern_source_piano_note_keys(owner, id).unwrap_err(),
            error
        );
        assert_eq!(
            doc.copy_pattern_source_piano_notes(owner, id, &[0])
                .unwrap_err(),
            error
        );
        let command = edit(&doc, owner, id, move_note(0, 1., 8, 0));
        assert_eq!(doc.submit(command).unwrap_err(), error);
    }
    assert!(doc.piano_roll(&target).is_err());
    assert!(doc.piano_note_keys(&target).is_err());
    assert!(doc.copy_piano_notes(&target, &[0]).is_err());
    assert_eq!(
        doc.submit(operation(&doc, &target, move_note(0, 1., 8, 0)))
            .unwrap_err(),
        EditError::UnsupportedPianoRollTarget
    );
    let patch =
        doc.pattern_source_piano_roll_patch(row.clone(), target.clone(), move_note(0, 1., 8, 0));
    let before_json = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<PatternSourcePianoRollPatch>(before_json.clone()).unwrap(),
        patch
    );
    assert!(serde_json::from_value::<PianoRollPatch>(before_json.clone()).is_err());
    for op in [
        json!({"type":"restore"}),
        json!({"type":"resetScale","extra":true}),
        json!(["resetScale"]),
    ] {
        let mut invalid = before_json.clone();
        invalid["op"] = op;
        assert!(serde_json::from_value::<PatternSourcePianoRollPatch>(invalid).is_err());
    }
    let mut foreign = patch.clone();
    foreign.document.push('x');
    assert_eq!(
        doc.submit(ProjectOperation::PatternSourcePianoRoll(foreign))
            .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!((xml(&doc), doc.revision(), doc.history_state()), before);
    let removed = doc
        .submit(ProjectOperation::Structure(doc.structure_patch(
            StructureEdit::RemoveLayer { layer: row.clone() },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.submit(ProjectOperation::PatternSourcePianoRoll(patch))
            .unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(
        doc.submit(edit(&doc, &row, &target, move_note(0, 1., 8, 0)))
            .unwrap_err(),
        EditError::MissingPatternGridTarget
    );
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), timeline);
}

#[test]
fn adding_resizing_and_setting_amplitude_restore_exact_source_states_until_branching() {
    let mut doc = load(SOURCE);
    let (row, target) = source(&doc, 1);
    let patch = |doc: &ProjectDocument, op| edit(doc, &row, &target, op);
    let roll = |doc: &ProjectDocument| doc.pattern_source_piano_roll(&row, &target).unwrap();
    let keys = |doc: &ProjectDocument| doc.pattern_source_piano_note_keys(&row, &target).unwrap();
    let snapshot = |doc: &ProjectDocument| (xml(doc), keys(doc), doc.history_state());
    let before = snapshot(&doc);
    let add = doc
        .submit(patch(&doc, add_note(1., 0.5, 8, 7)))
        .unwrap()
        .unwrap();
    let added = snapshot(&doc);
    assert_eq!(added.1.len(), 2);
    assert_eq!(added.1[0], before.1[0]);
    assert_ne!(added.1[0], added.1[1]);
    assert_eq!(roll(&doc).note_details[1].field_values, [0.25]);
    let resize = doc
        .submit(patch(&doc, resize_note(1, 1.25, 1.)))
        .unwrap()
        .unwrap();
    let resized = snapshot(&doc);
    let note = &roll(&doc).notes[1];
    assert_eq!((note.start, note.duration), (1.25, 1.));
    assert_eq!(resized.1, added.1);
    let amp = |value| PianoRollEdit::SetFieldValues {
        field: 0,
        values: vec![PianoFieldValue { index: 1, value }],
    };
    let change = doc.submit(patch(&doc, amp(0.75))).unwrap().unwrap();
    let changed = snapshot(&doc);
    assert_eq!(changed.1, added.1);
    let details = roll(&doc).note_details;
    assert_eq!(details[0].field_values, [0.25]);
    assert_eq!(details[1].field_values, [0.75]);

    let redo_amp = doc.replay(&change.inverse).unwrap();
    assert_eq!(snapshot(&doc), resized);
    let redo_resize = doc.replay(&resize.inverse).unwrap();
    assert_eq!(snapshot(&doc), added);
    let redo_add = doc.replay(&add.inverse).unwrap();
    assert_eq!(snapshot(&doc), before);
    doc.replay(&redo_add.inverse).unwrap();
    assert_eq!(snapshot(&doc), added);
    doc.replay(&redo_resize.inverse).unwrap();
    assert_eq!(snapshot(&doc), resized);
    let revision = doc.revision();
    assert!(doc.submit(patch(&doc, amp(0.25))).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    let undo_amp = doc.replay(&redo_amp.inverse).unwrap();
    assert_eq!(snapshot(&doc), changed);
    let stale = doc.replay(&undo_amp.inverse).unwrap();
    doc.submit(patch(&doc, amp(0.5))).unwrap().unwrap();
    let branch = snapshot(&doc);
    assert_ne!(branch.2, changed.2);
    assert_eq!(
        doc.replay(&stale.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_eq!(snapshot(&doc), branch);
}
