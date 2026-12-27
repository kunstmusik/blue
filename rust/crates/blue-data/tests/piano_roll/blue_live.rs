use super::{add_note, load, move_note, resize_note, xml};
use blue_data::project::{
    BlueLiveEdit, BlueLivePianoRollPatch, BlueLiveSlot, ChangeKind, EditError, LiveEdit,
    PianoRollEdit, PianoRollPatch, ProjectDocument, ProjectOperation,
};
use serde_json::json;

const SOURCE: &str = include_str!("../../../../fixtures/blue-live-piano-roll.blue");
const FIRST: BlueLiveSlot = BlueLiveSlot { column: 0, row: 0 };
const SECOND: BlueLiveSlot = BlueLiveSlot { column: 0, row: 1 };
const FREE: BlueLiveSlot = BlueLiveSlot { column: 1, row: 1 };

fn edit(
    doc: &ProjectDocument,
    slot: &BlueLiveSlot,
    target: &str,
    op: PianoRollEdit,
) -> ProjectOperation {
    ProjectOperation::BlueLivePianoRoll(doc.blue_live_piano_roll_patch(*slot, target.into(), op))
}

fn live(doc: &ProjectDocument, op: BlueLiveEdit) -> ProjectOperation {
    ProjectOperation::BlueLive(doc.blue_live_patch(op))
}

#[test]
fn direct_roll_changes_only_its_disabled_cell_and_survives_replay_and_reload() {
    let mut doc = load(SOURCE);
    let owner = SECOND;
    let projection = |d: &ProjectDocument| d.blue_live_piano_roll(&owner, "two").unwrap();
    let keys = |d: &ProjectDocument| d.blue_live_piano_note_keys(&owner, "two").unwrap();
    let sibling = doc.blue_live_piano_roll(&FIRST, "one").unwrap();
    let placed = doc.piano_roll_targets()[0].id.clone();
    let before = (xml(&doc), doc.history_state());
    let score = doc.piano_roll(&placed).unwrap();
    let mut expected = projection(&doc);
    assert!(doc.piano_note_keys(&placed).unwrap().is_empty());
    assert_eq!(expected.id, "two");
    assert_eq!(expected.notes[0].start, 0.5);
    assert_eq!(expected.note_details[0].field_values, [0.25]);
    let original = keys(&doc);
    assert_ne!(
        original,
        doc.blue_live_piano_note_keys(&FIRST, "one").unwrap()
    );
    let change = doc
        .submit(edit(&doc, &owner, "two", move_note(0, 1., 8, 4)))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::BlueLive);
    assert!(change.inverse.retained_bytes() < before.0.len());
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Preference));
    expected.notes[0].start = 1.;
    expected.notes[0].scale_degree = 4;
    assert_eq!(projection(&doc), expected);
    assert_eq!(doc.piano_roll(&placed).unwrap(), score);
    assert_eq!(doc.blue_live_piano_roll(&FIRST, "one").unwrap(), sibling);
    assert_eq!(keys(&doc), original);
    let after = (xml(&doc), doc.history_state());
    let reopened = load(&after.0);
    assert_eq!(projection(&reopened), expected);
    assert_eq!(xml(&reopened), after.0);
    assert_ne!(keys(&reopened), original);
    let redo = doc.replay(&change.inverse).unwrap();
    assert!(doc.revision() > 1);
    assert_eq!((xml(&doc), doc.history_state()), before);
    let revision = doc.revision();
    assert!(
        doc.submit(edit(&doc, &owner, "two", move_note(0, 0.5, 8, 0)))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        doc.submit(edit(&doc, &owner, "two", move_note(1, 1., 8, 0)))
            .unwrap_err(),
        EditError::PianoNoteIndex
    );
    assert_eq!(doc.revision(), revision);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!((xml(&doc), doc.history_state()), after);
    assert_eq!(keys(&doc), original);
}

#[test]
fn direct_clipboard_and_group_removal_restore_the_authored_keys() {
    let mut doc = load(SOURCE);
    let owner = FIRST;
    let keys = |d: &ProjectDocument| d.blue_live_piano_note_keys(&owner, "one").unwrap();
    let source = doc.blue_live_piano_roll(&owner, "one").unwrap();
    let phrase = doc.copy_blue_live_piano_notes(&owner, "one", &[0]).unwrap();
    let op = phrase.paste_at(&source, 0., 8, 0).unwrap();
    let paste = doc.submit(edit(&doc, &owner, "one", op)).unwrap().unwrap();
    let pair = keys(&doc);
    assert_ne!(pair[0], pair[1]);
    let removed = doc
        .submit(edit(
            &doc,
            &owner,
            "one",
            PianoRollEdit::RemoveNotes {
                indices: vec![0, 1],
            },
        ))
        .unwrap()
        .unwrap();
    assert!(keys(&doc).is_empty());
    let redo = doc.replay(&removed.inverse).unwrap();
    assert_eq!(keys(&doc), pair);
    let removed_again = doc.replay(&redo.inverse).unwrap();
    assert!(keys(&doc).is_empty());
    doc.replay(&removed_again.inverse).unwrap();
    doc.replay(&paste.inverse).unwrap();
    assert_eq!(keys(&doc), pair[..1]);
}

#[test]
fn same_id_live_and_clips_paste_positionally_across_owners() {
    let clips = include_str!("../../../../fixtures/clip-source-piano-roll.blue");
    let live = SOURCE.split_once("<liveData>").unwrap().1;
    let input = clips
        .replace("</blueData>", &format!("<liveData>{live}"))
        .replace(
            "<pianoNote>",
            r#"<fieldDef name="EXTRA" fieldType="CONTINUOUS" min="0" max="1" default="0.75"/><pianoNote>"#,
        );
    let mut doc = load(&input);
    let slot = blue_data::project::ClipsSlot {
        scene_id: "first".into(),
        group_id: "group".into(),
        track_id: "music".into(),
    };
    let from_live = doc.copy_blue_live_piano_notes(&FIRST, "one", &[0]).unwrap();
    let from_clips = doc.copy_clips_piano_notes(&slot, "one", &[0]).unwrap();
    doc.submit(edit(
        &doc,
        &FIRST,
        "one",
        PianoRollEdit::MoveField { index: 0, to: 1 },
    ))
    .unwrap()
    .unwrap();
    let reopened = load(&xml(&doc));
    let live = doc.blue_live_piano_roll(&FIRST, "one").unwrap();
    let clip = doc.clips_piano_roll(&slot, "one").unwrap();
    assert_eq!(reopened.blue_live_piano_roll(&FIRST, "one").unwrap(), live);
    assert_eq!(reopened.clips_piano_roll(&slot, "one").unwrap(), clip);
    for roll in [&live, &clip] {
        let wire = json!(roll);
        assert_eq!(wire["id"], "one");
        assert!(wire.get("owner").is_none());
    }
    let reversed = doc.copy_blue_live_piano_notes(&FIRST, "one", &[0]).unwrap();
    for (phrase, destination, expected) in [
        (from_live, &live, [0.75, 0.25]),
        (from_clips, &live, [0.25, 0.75]),
        (reversed, &clip, [0.75, 0.25]),
    ] {
        let PianoRollEdit::PasteNotes { notes } = phrase.paste_at(destination, 1., 8, 0).unwrap()
        else {
            unreachable!()
        };
        assert_eq!(notes[0].field_values, expected);
    }
}

#[test]
fn band_edits_moves_copies_and_cut_replay_follow_the_owner() {
    use BlueLiveEdit::*;
    let mut doc = load(SOURCE);
    let keys =
        |d: &ProjectDocument, owner, id: &str| d.blue_live_piano_note_keys(&owner, id).unwrap();
    let before = xml(&doc);
    let original = keys(&doc, FIRST, "one");
    let added = doc
        .submit(edit(&doc, &FIRST, "one", add_note(1., 0.25, 8, 2)))
        .unwrap()
        .unwrap();
    let pair = keys(&doc, FIRST, "one");
    assert_eq!(pair[0], original[0]);
    let stale = edit(&doc, &FIRST, "one", resize_note(0, 0., 1.));
    let moved = doc
        .submit(live(
            &doc,
            Move {
                id: "one".into(),
                slot: FREE,
            },
        ))
        .unwrap()
        .unwrap();
    assert_eq!(keys(&doc, FREE, "one"), pair);
    let band = doc
        .submit(live(&doc, InsertColumn { index: 0 }))
        .unwrap()
        .unwrap();
    let shifted = BlueLiveSlot { column: 2, row: 1 };
    assert_eq!(keys(&doc, shifted, "one"), pair);
    let removed = doc
        .submit(live(&doc, RemoveRow { index: 1 }))
        .unwrap()
        .unwrap();
    assert!(doc.blue_live_piano_roll(&shifted, "one").is_err());
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(keys(&doc, shifted, "one"), pair);
    doc.replay(&band.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(keys(&doc, FIRST, "one"), pair);
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let copied = doc
        .submit(live(
            &doc,
            Copy {
                id: "one".into(),
                slot: FREE,
            },
        ))
        .unwrap()
        .unwrap();
    let copy = doc
        .blue_live()
        .unwrap()
        .cells
        .into_iter()
        .find(|cell| cell.slot == FREE)
        .unwrap()
        .id;
    let duplicates = keys(&doc, FREE, &copy);
    assert_eq!(duplicates.len(), 2);
    assert!(duplicates.iter().all(|key| !pair.contains(key)));
    doc.replay(&copied.inverse).unwrap();
    let xml_copy = doc.blue_live_object_xml("one").unwrap();
    let cut = doc
        .submit(live(&doc, Cut { id: "one".into() }))
        .unwrap()
        .unwrap();
    let paste = doc
        .submit(live(
            &doc,
            Paste {
                xml: xml_copy,
                slot: FIRST,
            },
        ))
        .unwrap()
        .unwrap();
    let fresh = doc
        .blue_live()
        .unwrap()
        .cells
        .into_iter()
        .find(|cell| cell.slot == FIRST)
        .unwrap()
        .id;
    assert_ne!(fresh, copy);
    assert_eq!(
        doc.blue_live_piano_roll(&FIRST, "one").unwrap_err(),
        EditError::MissingBlueLiveObject
    );
    let pasted = keys(&doc, FIRST, &fresh);
    assert_eq!(pasted.len(), 2);
    assert!(
        pasted
            .iter()
            .all(|key| !pair.contains(key) && !duplicates.contains(key))
    );
    doc.replay(&paste.inverse).unwrap();
    doc.replay(&cut.inverse).unwrap();
    assert_eq!(keys(&doc, FIRST, "one"), pair);
    doc.replay(&added.inverse).unwrap();
    assert_eq!(keys(&doc, FIRST, "one"), original);
    assert_eq!(xml(&doc), before);
    doc.submit(edit(&doc, &FIRST, "one", add_note(1., 0.25, 8, 2)))
        .unwrap()
        .unwrap();
    assert_ne!(keys(&doc, FIRST, "one")[1], pair[1]);
}

#[test]
fn stale_coordinates_invalid_owners_and_malformed_patches_are_atomic() {
    let mut doc = load(SOURCE);
    let before = (xml(&doc), doc.revision(), doc.history_state());
    for (slot, id) in [
        (FIRST, "two"),
        (SECOND, "one"),
        (FREE, "one"),
        (BlueLiveSlot { column: 1, row: 0 }, "text"),
        (
            BlueLiveSlot {
                column: usize::MAX,
                row: 0,
            },
            "one",
        ),
    ] {
        assert!(doc.blue_live_piano_roll(&slot, id).is_err());
        assert!(doc.blue_live_piano_note_keys(&slot, id).is_err());
        assert!(doc.copy_blue_live_piano_notes(&slot, id, &[0]).is_err());
        assert!(
            doc.submit(edit(&doc, &slot, id, move_note(0, 1., 8, 0)))
                .is_err()
        );
    }
    assert!(doc.piano_roll("one").is_err());
    let mut patch = doc.blue_live_piano_roll_patch(FIRST, "one".into(), move_note(0, 1., 8, 0));
    let wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<BlueLivePianoRollPatch>(wire.clone()).unwrap(),
        patch
    );
    assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    for (field, value) in [
        ("slot", json!([0, 0])),
        ("slot", json!({"column":0,"row":0,"name":"one"})),
        ("op", json!({"kind":"restoreNotes"})),
        ("op", json!(["resetScale"])),
        ("inverse", json!(true)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert!(serde_json::from_value::<BlueLivePianoRollPatch>(invalid).is_err());
    }
    patch.document.push('x');
    assert_eq!(
        doc.submit(ProjectOperation::BlueLivePianoRoll(patch))
            .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!((xml(&doc), doc.revision(), doc.history_state()), before);
}
