use super::{add_note, load, move_note, resize_note, xml};
use blue_data::project::{
    ChangeKind, ClipsCellContent, ClipsEdit, ClipsExpected, ClipsPianoRollPatch, ClipsSlot,
    EditError, LiveEdit, PianoRollEdit, PianoRollPatch, ProjectDocument, ProjectOperation,
    StructureEdit,
};
use serde_json::json;

const SOURCE: &str = include_str!("../../../../fixtures/clip-source-piano-roll.blue");

fn slot(scene: &str) -> ClipsSlot {
    ClipsSlot {
        scene_id: scene.into(),
        group_id: "group".into(),
        track_id: "music".into(),
    }
}

fn edit(
    doc: &ProjectDocument,
    owner: &ClipsSlot,
    target: &str,
    op: PianoRollEdit,
) -> ProjectOperation {
    ProjectOperation::ClipsPianoRoll(doc.clips_piano_roll_patch(owner.clone(), target.into(), op))
}

fn clips(doc: &ProjectDocument, op: ClipsEdit) -> ProjectOperation {
    ProjectOperation::Clips(doc.clips_patch(op))
}

#[test]
fn direct_roll_changes_only_its_cell_and_survives_replay_and_reload() {
    let mut doc = load(SOURCE);
    let owner = slot("second");
    let projection = |d: &ProjectDocument| d.clips_piano_roll(&owner, "two").unwrap();
    let keys = |d: &ProjectDocument| d.clips_piano_note_keys(&owner, "two").unwrap();
    let sibling = doc.clips_piano_roll(&slot("first"), "one").unwrap();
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
        doc.clips_piano_note_keys(&slot("first"), "one").unwrap()
    );
    let change = doc
        .submit(edit(&doc, &owner, "two", move_note(0, 1., 8, 4)))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::Clips);
    assert!(change.inverse.retained_bytes() < before.0.len());
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Clips));
    expected.notes[0].start = 1.;
    expected.notes[0].scale_degree = 4;
    assert_eq!(projection(&doc), expected);
    assert_eq!(doc.piano_roll(&placed).unwrap(), score);
    assert_eq!(
        doc.clips_piano_roll(&slot("first"), "one").unwrap(),
        sibling
    );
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
fn moves_and_structural_inverses_keep_exact_keys_but_copies_never_alias() {
    let mut doc = load(SOURCE);
    let src = slot("first");
    let dest = slot("empty");
    let keys =
        |d: &ProjectDocument, owner: &ClipsSlot| d.clips_piano_note_keys(owner, "one").unwrap();
    let before = xml(&doc);
    let original = keys(&doc, &src);
    let inserted = doc
        .submit(edit(&doc, &src, "one", add_note(1., 0.25, 8, 2)))
        .unwrap()
        .unwrap();
    let pair = keys(&doc, &src);
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0], original[0]);
    let stale = edit(&doc, &src, "one", move_note(1, 2., 8, 4));
    let moved = doc
        .submit(clips(
            &doc,
            ClipsEdit::MoveClip {
                source: src.clone(),
                clip_id: "one".into(),
                destination: dest.clone(),
                expected: ClipsExpected::Keep,
            },
        ))
        .unwrap()
        .unwrap();
    assert_eq!(keys(&doc, &dest), pair);
    let copy = doc
        .submit(clips(
            &doc,
            ClipsEdit::CopyClip {
                source: dest.clone(),
                clip_id: "one".into(),
                destination: src.clone(),
                expected: ClipsExpected::Keep,
            },
        ))
        .unwrap()
        .unwrap();
    let view = doc.clips_snapshot().unwrap();
    let cell = view.scenes[0]
        .cells
        .iter()
        .find(|c| c.track_id == src.track_id)
        .unwrap();
    let ClipsCellContent::Clip { id, .. } = &cell.content else {
        panic!("independent copy")
    };
    assert_ne!(id, "one");
    let copied = doc.clips_piano_note_keys(&src, id).unwrap();
    assert_eq!(copied.len(), pair.len());
    assert!(copied.iter().all(|key| !pair.contains(key)));
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert_eq!(
        doc.submit(edit(&doc, &src, "one", move_note(1, 2., 8, 4)))
            .unwrap_err(),
        EditError::ClipsCellChanged
    );
    let resized = doc
        .submit(edit(&doc, &src, id, resize_note(0, 0., 1.)))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.clips_piano_roll(&dest, "one").unwrap().notes[0].duration,
        0.5
    );
    assert_eq!(doc.clips_piano_note_keys(&src, id).unwrap(), copied);
    doc.replay(&resized.inverse).unwrap();
    let redo = doc.replay(&copy.inverse).unwrap();
    let copied_again = doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.clips_piano_note_keys(&src, id).unwrap(), copied);
    doc.replay(&copied_again.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(keys(&doc, &src), pair);

    let scene_copy = doc
        .submit(clips(
            &doc,
            ClipsEdit::DuplicateScene {
                scene_id: "first".into(),
            },
        ))
        .unwrap()
        .unwrap();
    let copy_snapshot = doc.clips_snapshot().unwrap();
    let duplicate = &copy_snapshot.scenes[1];
    let cell = duplicate
        .cells
        .iter()
        .find(|cell| cell.track_id == src.track_id)
        .unwrap();
    let ClipsCellContent::Clip { id, .. } = &cell.content else {
        panic!("duplicate scene")
    };
    let duplicate_keys = doc.clips_piano_note_keys(&slot(&duplicate.id), id).unwrap();
    assert_eq!(duplicate_keys.len(), pair.len());
    assert!(duplicate_keys.iter().all(|key| !pair.contains(key)));
    doc.replay(&scene_copy.inverse).unwrap();

    let timeline = doc.keyed_score_timeline();
    let group = timeline
        .iter()
        .find(|group| group.layers.iter().any(|layer| layer.name == "Music"))
        .unwrap();
    let track = group.layers[0].key.to_opaque_id();
    for removal in [
        Some(StructureEdit::RemoveLayer { layer: track }),
        Some(StructureEdit::RemoveGroup {
            group: group.key.to_opaque_id(),
        }),
        None,
    ] {
        let remove = match removal {
            Some(op) => ProjectOperation::Structure(doc.structure_patch(op)),
            None => clips(
                &doc,
                ClipsEdit::RemoveScene {
                    scene_id: "first".into(),
                },
            ),
        };
        let removed = doc.submit(remove).unwrap().unwrap();
        assert!(doc.clips_piano_roll(&src, "one").is_err());
        doc.replay(&removed.inverse).unwrap();
        assert_eq!(keys(&doc, &src), pair);
    }
    doc.replay(&inserted.inverse).unwrap();
    assert_eq!(xml(&doc), before);
    assert_eq!(keys(&doc, &src), original);
    doc.submit(edit(&doc, &src, "one", add_note(1., 0.25, 8, 2)))
        .unwrap()
        .unwrap();
    assert_ne!(keys(&doc, &src)[1], pair[1]);
}

#[test]
fn direct_clipboard_and_group_removal_restore_the_authored_keys() {
    let mut doc = load(SOURCE);
    let owner = slot("first");
    let keys = |d: &ProjectDocument| d.clips_piano_note_keys(&owner, "one").unwrap();
    let source = doc.clips_piano_roll(&owner, "one").unwrap();
    let phrase = doc.copy_clips_piano_notes(&owner, "one", &[0]).unwrap();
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
fn crossed_slots_non_rolls_foreign_patches_and_non_record_inputs_are_atomic() {
    let mut doc = load(SOURCE);
    let first = slot("first");
    let placed = doc.piano_roll_targets()[0].id.clone();
    let other = |scene| ClipsSlot {
        track_id: "other".into(),
        ..slot(scene)
    };
    let before = (xml(&doc), doc.revision(), doc.history_state());
    for (owner, target) in [
        (slot("second"), "one"),
        (slot("empty"), "one"),
        (slot("gone"), "one"),
        (
            ClipsSlot {
                group_id: "missing".into(),
                ..first.clone()
            },
            "one",
        ),
        (other("first"), "text"),
        (other("second"), "one"),
        (first.clone(), &placed),
    ] {
        assert!(doc.clips_piano_roll(&owner, target).is_err());
        assert!(doc.clips_piano_note_keys(&owner, target).is_err());
        assert!(doc.copy_clips_piano_notes(&owner, target, &[0]).is_err());
        assert!(
            doc.submit(edit(&doc, &owner, target, move_note(0, 1., 8, 0)))
                .is_err()
        );
    }
    assert!(doc.piano_roll("one").is_err());
    assert!(
        doc.submit(ProjectOperation::PianoRoll(
            doc.piano_roll_patch("one".into(), move_note(0, 1., 8, 0))
        ))
        .is_err()
    );
    let patch = doc.clips_piano_roll_patch(first, "one".into(), move_note(0, 1., 8, 0));
    let wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<ClipsPianoRollPatch>(wire.clone()).unwrap(),
        patch
    );
    assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    for (field, value) in [
        ("slot", json!(["first", "group", "music"])),
        (
            "slot",
            json!({"sceneId":"first","groupId":"group","trackId":"music","index":0}),
        ),
        ("op", json!({"type":"restoreNote"})),
        ("op", json!(["resetScale"])),
        ("extra", json!(true)),
    ] {
        let mut bad = wire.clone();
        bad[field] = value;
        assert!(serde_json::from_value::<ClipsPianoRollPatch>(bad).is_err());
    }
    let mut foreign = patch;
    foreign.document.push('x');
    assert_eq!(
        doc.submit(ProjectOperation::ClipsPianoRoll(foreign))
            .unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!((xml(&doc), doc.revision(), doc.history_state()), before);
}
