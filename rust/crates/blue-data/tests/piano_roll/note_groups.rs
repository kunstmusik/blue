use super::{CUSTOM, EXAMPLE, add_note, append_to_nested_layer, csd, load, operation, xml};
use blue_data::project::{
    ChangeKind, EditError, PianoNoteMove, PianoNoteResize, PianoRollEdit, PianoRollPatch,
    ProjectDocument,
};
use serde_json::json;

#[test]
fn moves_resizes_and_removes_an_unsorted_group_with_exact_history() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let sibling_projection = doc.piano_roll(sibling).unwrap();
    let sibling_keys = doc.piano_note_keys(sibling).unwrap();
    let capture = |doc: &ProjectDocument| {
        (
            doc.piano_roll(target).unwrap(),
            doc.piano_note_keys(target).unwrap(),
            xml(doc),
            csd(doc),
        )
    };
    let initial = capture(&doc);
    let before_state = doc.history_state();
    let mut expected = initial.0.clone();
    let indices = [2, 0];
    let movement = PianoRollEdit::MoveNotes {
        notes: indices
            .iter()
            .map(|&index| {
                let note = &mut expected.notes[index];
                note.start += 1.;
                note.scale_degree += 1;
                PianoNoteMove {
                    index,
                    start: note.start,
                    octave: note.octave,
                    scale_degree: note.scale_degree,
                }
            })
            .collect(),
    };
    assert_eq!(movement.label(), "Move Piano Roll Notes");
    let moved = doc
        .submit(operation(&doc, target, movement))
        .unwrap()
        .unwrap();
    assert_eq!(moved.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 1);
    let after_move = capture(&doc);
    assert_eq!(after_move.0, expected);
    assert_eq!(after_move.1, initial.1);

    let resize = PianoRollEdit::ResizeNotes {
        notes: indices
            .iter()
            .map(|&index| {
                let note = &mut expected.notes[index];
                note.start += 1.;
                note.duration -= 1.;
                PianoNoteResize {
                    index,
                    start: note.start,
                    duration: note.duration,
                }
            })
            .collect(),
    };
    assert_eq!(resize.label(), "Resize Piano Roll Notes");
    let resized = doc
        .submit(operation(&doc, target, resize))
        .unwrap()
        .unwrap();
    assert_eq!(resized.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 2);
    let after_resize = capture(&doc);
    assert_eq!(after_resize.0, expected);
    assert_eq!(after_resize.1, initial.1);

    let removal = PianoRollEdit::RemoveNotes {
        indices: indices.to_vec(),
    };
    assert_eq!(removal.label(), "Remove Piano Roll Notes");
    let removed = doc
        .submit(operation(&doc, target, removal))
        .unwrap()
        .unwrap();
    assert_eq!(removed.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.revision(), 3);
    let after_removal = capture(&doc);
    let mut expected_keys = initial.1.clone();
    for index in indices {
        expected.notes.remove(index);
        expected.note_details.remove(index);
        expected_keys.remove(index);
    }
    assert_eq!(after_removal.0, expected);
    assert_eq!(after_removal.1, expected_keys);

    for (before, after) in [
        (&initial, &after_move),
        (&after_move, &after_resize),
        (&after_resize, &after_removal),
    ] {
        assert_ne!(after.2, before.2);
        assert_ne!(after.3, before.3);
        let reloaded = load(&after.2);
        assert_eq!(xml(&reloaded), after.2);
        assert_eq!(csd(&reloaded), after.3);
    }

    let mut redo = Vec::new();
    for (inverse, before) in [
        (&removed.inverse, &after_resize),
        (&resized.inverse, &after_move),
        (&moved.inverse, &initial),
    ] {
        redo.push(doc.replay(inverse).unwrap().inverse);
        assert_eq!(&capture(&doc), before);
    }
    assert_eq!(doc.history_state(), before_state);

    for (inverse, after) in redo
        .iter()
        .rev()
        .zip([&after_move, &after_resize, &after_removal])
    {
        doc.replay(inverse).unwrap();
        assert_eq!(&capture(&doc), after);
    }
    assert_eq!(doc.revision(), 9);
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_projection);
    assert_eq!(doc.piano_note_keys(sibling).unwrap(), sibling_keys);
}

#[test]
fn rejects_invalid_groups_atomically_and_no_ops_keep_redo() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let stale = operation(
        &doc,
        target,
        PianoRollEdit::RemoveNotes {
            indices: vec![0, 1],
        },
    );
    let added = doc
        .submit(operation(&doc, target, add_note(0., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&added.inverse).unwrap();
    let initial = doc.piano_roll(target).unwrap();
    let before_keys = doc.piano_note_keys(target).unwrap();
    let before_xml = xml(&doc);
    let before_state = doc.history_state();
    let before_revision = doc.revision();
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);

    let unchanged_moves: Vec<_> = [2, 0]
        .iter()
        .map(|&index| {
            let note = &initial.notes[index];
            PianoNoteMove {
                index,
                start: note.start,
                octave: note.octave,
                scale_degree: note.scale_degree,
            }
        })
        .collect();
    let unchanged_resizes: Vec<_> = [2, 0]
        .iter()
        .map(|&index| {
            let note = &initial.notes[index];
            PianoNoteResize {
                index,
                start: note.start,
                duration: note.duration,
            }
        })
        .collect();
    let [first_move, last_move] = [unchanged_moves[0], unchanged_moves[1]];
    let [first_resize, last_resize] = [unchanged_resizes[0], unchanged_resizes[1]];

    for (op, error) in [
        (
            PianoRollEdit::MoveNotes { notes: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::ResizeNotes { notes: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::RemoveNotes { indices: vec![] },
            EditError::EmptyPianoNoteSelection,
        ),
        (
            PianoRollEdit::MoveNotes {
                notes: vec![first_move, first_move],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::ResizeNotes {
                notes: vec![first_resize, first_resize],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::RemoveNotes {
                indices: vec![2, 0, 2],
            },
            EditError::DuplicatePianoNoteIndex,
        ),
        (
            PianoRollEdit::RemoveNotes {
                indices: vec![0, initial.notes.len()],
            },
            EditError::PianoNoteIndex,
        ),
        (
            PianoRollEdit::MoveNotes {
                notes: vec![
                    PianoNoteMove {
                        start: first_move.start + 1.,
                        ..first_move
                    },
                    PianoNoteMove {
                        octave: 16,
                        ..last_move
                    },
                ],
            },
            EditError::InvalidPianoNotePitch,
        ),
        (
            PianoRollEdit::ResizeNotes {
                notes: vec![
                    PianoNoteResize {
                        start: first_resize.start + 1.,
                        ..first_resize
                    },
                    PianoNoteResize {
                        duration: 0.,
                        ..last_resize
                    },
                ],
            },
            EditError::InvalidPianoNoteDuration,
        ),
    ] {
        assert_eq!(doc.submit(operation(&doc, target, op)).unwrap_err(), error);
        assert_eq!(doc.piano_note_keys(target).unwrap(), before_keys);
        assert_eq!(doc.piano_roll(target).unwrap(), initial);
        assert_eq!(doc.revision(), before_revision);
        assert_eq!(doc.history_state(), before_state);
        assert_eq!(xml(&doc), before_xml);
    }
    for op in [
        PianoRollEdit::MoveNotes {
            notes: unchanged_moves,
        },
        PianoRollEdit::ResizeNotes {
            notes: unchanged_resizes,
        },
    ] {
        assert!(doc.submit(operation(&doc, target, op)).unwrap().is_none());
        assert_eq!(doc.revision(), before_revision);
        assert_eq!(doc.history_state(), before_state);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.piano_roll(target).unwrap().notes.len(),
        initial.notes.len() + 1
    );
}

#[test]
fn grouped_edits_preserve_historical_no_ops_and_restore_detached_payloads() {
    let authored = CUSTOM.replace("<duration>1.5</duration>", "<duration>0</duration>");
    let mut doc = load(&append_to_nested_layer(&authored));
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, add_note(1., 1., 8, 0)))
        .unwrap()
        .unwrap();
    let original_xml = xml(&doc);
    let original_notes = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let historical = &original_notes.notes[0];
    let new = &original_notes.notes[1];
    let resize = PianoRollEdit::ResizeNotes {
        notes: vec![
            PianoNoteResize {
                index: 1,
                start: new.start,
                duration: 1.5,
            },
            PianoNoteResize {
                index: 0,
                start: historical.start,
                duration: historical.duration,
            },
        ],
    };
    let resized = doc
        .submit(operation(&doc, target, resize))
        .unwrap()
        .unwrap();
    assert_eq!(&doc.piano_roll(target).unwrap().notes[0], historical);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let resized_xml = xml(&doc);
    let removal = PianoRollEdit::RemoveNotes {
        indices: vec![1, 0],
    };
    let removed = doc
        .submit(operation(&doc, target, removal))
        .unwrap()
        .unwrap();
    assert!(doc.piano_roll(target).unwrap().notes.is_empty());
    assert!(doc.piano_note_keys(target).unwrap().is_empty());
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(xml(&doc), resized_xml);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&resized.inverse).unwrap();
    assert_eq!(xml(&doc), original_xml);
}

#[test]
fn standalone_piano_note_group_members_require_named_fields() {
    let movement = json!({"index": 0, "start": 1.0, "octave": 8, "scaleDegree": 1});
    let decoded = serde_json::from_value::<PianoNoteMove>(movement.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), movement);
    for invalid in [
        json!([0, 1, 8, 1]),
        json!({"index": 0, "start": 1, "octave": 8, "scaleDegree": 1, "duration": 2}),
        json!({"index": 0, "start": 1, "octave": 8, "scale_degree": 1}),
    ] {
        assert!(serde_json::from_value::<PianoNoteMove>(invalid).is_err());
    }

    let resize = json!({"index": 0, "start": 1.0, "duration": 2.0});
    let decoded = serde_json::from_value::<PianoNoteResize>(resize.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), resize);
    for invalid in [
        json!([0, 1, 2]),
        json!({"index": 0, "start": 1, "duration": 2, "octave": 8}),
        json!({"index": 0, "start": 1}),
    ] {
        assert!(serde_json::from_value::<PianoNoteResize>(invalid).is_err());
    }
}

#[test]
fn grouped_note_patches_require_strict_named_members() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let template =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::RemoveNote { index: 0 }))
            .unwrap();
    for op in [
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1.0, "octave": 8, "scaleDegree": 1}]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1.0, "duration": 2.0}]}),
        json!({"type": "removeNotes", "indices": [0, 2]}),
    ] {
        let mut value = template.clone();
        value["op"] = op;
        let patch = serde_json::from_value::<PianoRollPatch>(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(patch).unwrap(), value);
    }
    for op in [
        json!({"type": "moveNotes", "notes": [[0, 1, 8, 1]]}),
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1, "octave": 8, "scaleDegree": 1, "duration": 2}]}),
        json!({"type": "moveNotes", "notes": [{"index": 0, "start": 1, "octave": 8, "scale_degree": 1}]}),
        json!({"type": "resizeNotes", "notes": [[0, 1, 2]]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1, "duration": 2, "octave": 8}]}),
        json!({"type": "resizeNotes", "notes": [{"index": 0, "start": 1}]}),
        json!({"type": "removeNotes", "indices": [-1]}),
        json!({"type": "removeNotes", "notes": [{"index": 0}]}),
        json!({"type": "restoreGroup", "indices": [0, 2]}),
    ] {
        let mut value = template.clone();
        value["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(value).is_err());
    }
}
