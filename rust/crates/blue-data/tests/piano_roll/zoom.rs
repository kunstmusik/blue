use super::{EXAMPLE, csd, load, operation, xml};
use blue_data::project::{ChangeKind, EditError, PianoRollEdit, PianoRollPatch, PianoRollZoom};
use serde_json::json;

#[test]
fn steps_both_axes_and_replays_zoom_without_changing_notes_or_csd() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let initial = doc.piano_roll(target).unwrap();
    let sibling_before = doc.piano_roll(sibling).unwrap();
    let notes = doc.piano_note_keys(target).unwrap();
    let original_xml = xml(&doc);
    let original_csd = csd(&doc);
    let original_history = doc.history_state();

    let edit = PianoRollEdit::Zoom {
        direction: PianoRollZoom::HorizontalIn,
    };
    assert_eq!(edit.label(), "Zoom Piano Roll");
    let stale = operation(&doc, target, edit.clone());
    let horizontal = doc.submit(operation(&doc, target, edit)).unwrap().unwrap();
    assert_eq!(horizontal.kind, ChangeKind::PianoRoll);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let vertical = doc
        .submit(operation(
            &doc,
            target,
            PianoRollEdit::Zoom {
                direction: PianoRollZoom::VerticalIn,
            },
        ))
        .unwrap()
        .unwrap();
    let expected = blue_data::project::PianoRollProjection {
        pixel_second: initial.pixel_second + 8,
        note_height: initial.note_height + 1,
        ..initial.clone()
    };
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    assert_eq!(doc.piano_note_keys(target).unwrap(), notes);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_before);
    assert_eq!(csd(&doc), original_csd);
    let saved = xml(&doc);
    let reopened = load(&saved);
    let reopened_target = &reopened.piano_roll_targets()[0].id;
    assert_eq!(
        reopened.piano_roll(reopened_target).unwrap(),
        blue_data::project::PianoRollProjection {
            id: reopened_target.clone(),
            ..expected
        }
    );
    assert_eq!(xml(&reopened), saved);
    assert_eq!(csd(&reopened), original_csd);

    let redo_vertical = doc.replay(&vertical.inverse).unwrap();
    let redo_horizontal = doc.replay(&horizontal.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap(), initial);
    assert_eq!(doc.history_state(), original_history);
    assert_eq!(xml(&doc), original_xml);
    doc.replay(&redo_horizontal.inverse).unwrap();
    doc.replay(&redo_vertical.inverse).unwrap();
    assert_eq!(doc.revision(), 6);
    assert_eq!(xml(&doc), saved);
    assert_eq!(doc.piano_note_keys(target).unwrap(), notes);
}

#[test]
fn zoom_uses_directional_limits_and_undo_restores_legacy_values() {
    let xml_with_scale = |pixel, height| {
        EXAMPLE.replace("\r\n", "\n").replacen(
            "<pixelSecond>64</pixelSecond>\n        <noteHeight>15</noteHeight>",
            &format!(
                "<pixelSecond>{pixel}</pixelSecond>\n        <noteHeight>{height}</noteHeight>"
            ),
            1,
        )
    };
    let mut doc = load(&xml_with_scale(516, 4));
    let target = &doc.piano_roll_targets()[0].id;
    let original = doc.piano_roll(target).unwrap();
    assert_eq!((original.pixel_second, original.note_height), (516, 4));
    for (direction, expected) in [
        (PianoRollZoom::HorizontalIn, (512, 4)),
        (PianoRollZoom::HorizontalOut, (508, 4)),
        (PianoRollZoom::VerticalIn, (516, 5)),
        (PianoRollZoom::VerticalOut, (516, 5)),
    ] {
        let edit = doc
            .submit(operation(&doc, target, PianoRollEdit::Zoom { direction }))
            .unwrap()
            .unwrap();
        let edited = doc.piano_roll(target).unwrap();
        assert_eq!((edited.pixel_second, edited.note_height), expected);
        doc.replay(&edit.inverse).unwrap();
        assert_eq!(doc.piano_roll(target).unwrap(), original);
    }

    for (pixel, height, horizontal, vertical) in [
        (
            512,
            25,
            PianoRollZoom::HorizontalIn,
            PianoRollZoom::VerticalIn,
        ),
        (
            16,
            5,
            PianoRollZoom::HorizontalOut,
            PianoRollZoom::VerticalOut,
        ),
    ] {
        let mut doc = load(&xml_with_scale(pixel, height));
        let target = &doc.piano_roll_targets()[0].id;
        let changed = doc
            .submit(operation(
                &doc,
                target,
                PianoRollEdit::Zoom {
                    direction: if horizontal == PianoRollZoom::HorizontalIn {
                        PianoRollZoom::HorizontalOut
                    } else {
                        PianoRollZoom::HorizontalIn
                    },
                },
            ))
            .unwrap()
            .unwrap();
        let redo = doc.replay(&changed.inverse).unwrap();
        let revision = doc.revision();
        let history = doc.history_state();
        for direction in [horizontal, vertical] {
            assert!(
                doc.submit(operation(&doc, target, PianoRollEdit::Zoom { direction }))
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), history);
        doc.replay(&redo.inverse).unwrap();
    }
}

#[test]
fn zoom_wire_accepts_only_named_directions() {
    let doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let patch =
        |op| json!({"document": doc.document_id(), "revision": 0, "target": target, "op": op});
    let accepted: PianoRollPatch =
        serde_json::from_value(patch(json!({"type": "zoom", "direction": "verticalOut"}))).unwrap();
    assert_eq!(
        accepted.op,
        PianoRollEdit::Zoom {
            direction: PianoRollZoom::VerticalOut,
        }
    );
    for op in [
        json!(["zoom", "verticalOut"]),
        json!({"type": "zoom"}),
        json!({"type": "zoom", "direction": "up"}),
        json!({"type": "zoom", "direction": "horizontalIn", "pixelSecond": 200}),
        json!({"type": "restoreZoom", "noteHeight": 15, "pixelSecond": 64}),
    ] {
        assert!(serde_json::from_value::<PianoRollPatch>(patch(op)).is_err());
    }
}
