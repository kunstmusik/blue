use super::{add_note, csd, load, move_note, resize_note, xml};
use blue_data::project::{
    EditError, PianoNoteMove, PianoRollEdit, ProjectDocument, ProjectOperation, Resource,
    ResourceFieldKey as Key, ResourceKind, ResourceOrigin, ResourcePianoRoll, ResourceSource,
    SelectionEdit, read_resource_xml,
};

const SOURCE: &str = include_str!("../../../../fixtures/resource-piano-roll.blue");
const TARGET: &str = "definition:two:mount-1";

fn standalone(xml: &str) -> Resource {
    let result = read_resource_xml(
        xml,
        &ResourceSource {
            kind: ResourceKind::SoundObject,
            origin: ResourceOrigin::Library,
            label: "library item".into(),
            id_prefix: "resource".into(),
        },
    );
    result
        .value
        .unwrap_or_else(|| panic!("{:?}", result.report))
}

fn draft(doc: &ProjectDocument) -> ResourcePianoRoll {
    doc.project_sound_object_resource("two")
        .unwrap()
        .piano_roll_draft(TARGET.into())
        .unwrap()
}

#[test]
fn only_direct_rolls_accept_edits_and_publication_is_one_guarded_project_action() {
    let mut doc = load(SOURCE);
    let before = (xml(&doc), csd(&doc), doc.history_state());
    let definitions = doc.project_sound_objects();
    assert_eq!(definitions[0].name, definitions[1].name);
    assert_eq!(definitions[1].linked_instance_count, 2);
    let other = doc.project_sound_object_xml("one");
    let copy_id = &doc.piano_roll_targets()[0].id;
    let copy = doc.piano_roll(copy_id).unwrap();
    let mut roll = draft(&doc);
    assert_eq!(roll.projection().notes[0].start, 0.5);
    assert_eq!(
        doc.project_sound_object_resource("text")
            .unwrap()
            .piano_roll_draft("text".into())
            .unwrap_err(),
        EditError::UnsupportedPianoRollTarget
    );
    assert_eq!(
        roll.apply("definition:one:mount-1", 0, move_note(0, 1., 8, 2)),
        Err(EditError::InvalidPianoRollTarget)
    );
    assert!(roll.apply(TARGET, 0, move_note(0, 1., 8, 2)).unwrap());
    assert!(roll.dirty());
    assert_eq!(
        roll.apply(TARGET, 0, move_note(0, 2., 8, 2)),
        Err(EditError::StaleRevision)
    );
    let changed = roll.projection();
    assert_eq!(changed.note_details, copy.note_details);
    assert!(changed.note_details[0].note_template.is_some());
    assert_eq!(changed.note_details[0].field_values, [0.125]);
    let rename = (Key::Name, "Edited".to_string());
    assert!(
        roll.edited_xml(&[rename.clone(), (Key::SoundDuration, "NaN".into())])
            .is_err()
    );
    assert!(roll.edited_xml(&[rename.clone(), rename.clone()]).is_err());
    assert_eq!(roll.projection(), changed);
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), before);
    let replacement = roll.edited_xml(&[rename]).unwrap();
    let op = ProjectOperation::Selection(doc.selection_patch(SelectionEdit::ReplaceShared {
        id: "two".into(),
        xml: replacement,
    }));
    let saved = doc.submit(op.clone()).unwrap().unwrap();
    assert_eq!(doc.submit(op).unwrap_err(), EditError::StaleRevision);
    assert_eq!(doc.project_sound_objects()[1].name, "Edited");
    assert_eq!(doc.project_sound_objects()[1].linked_instance_count, 2);
    assert_eq!(doc.project_sound_object_xml("one"), other);
    assert_eq!(doc.piano_roll(copy_id).unwrap(), copy);
    let after = (xml(&doc), csd(&doc), doc.history_state());
    // Each Instance normalizes the first sounding event to its own origin.
    // The unlinked roll keeps its local half-beat offset and original pitch.
    for (rendered, linked_hz) in [(&before.1, 261.625565), (&after.1, 293.66476758)] {
        for profile in rendered {
            let score = profile
                .split_once("<CsScore>")
                .unwrap()
                .1
                .split_once("</CsScore>")
                .unwrap()
                .0;
            let events = score
                .lines()
                .filter_map(|line| line.strip_prefix("i1\t"))
                .map(|fields| {
                    fields
                        .split_whitespace()
                        .map(|value| value.parse::<f64>().unwrap())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(events.len(), 3, "{score}");
            for (event, (start, hz)) in
                events
                    .iter()
                    .zip([(0., linked_hz), (4., linked_hz), (8.5, 261.625565)])
            {
                assert_eq!((event[0], event[1]), (start, 0.5));
                assert!((event[2] - hz).abs() < 1e-6, "{event:?}");
                assert_eq!(event[3..], [0.125, 7.]);
            }
        }
    }
    let reopened = load(&after.0);
    assert_eq!(draft(&reopened).projection(), changed);
    assert_eq!(csd(&reopened), after.1);
    let redo = doc.replay(&saved.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!((xml(&doc), csd(&doc), doc.history_state()), after);
}

#[test]
fn library_clipboard_keys_and_atomic_group_edits_stay_in_their_draft() {
    let doc = load(SOURCE);
    let source = draft(&doc);
    let payload = source.edited_xml(&[]).unwrap();
    let resource = standalone(&payload);
    let target = "library:two:mount-1";
    let mut roll = resource.piano_roll_draft(target.into()).unwrap();
    let original = roll.note_keys();
    assert_ne!(original, source.note_keys());
    let paste = source
        .copy_piano_notes(&[0])
        .unwrap()
        .paste_at(&roll.projection(), 1., 8, 0)
        .unwrap();
    assert!(roll.apply(target, 0, paste).unwrap());
    let pair = roll.note_keys();
    assert_eq!(pair[0], original[0]);
    assert_ne!(pair[0], pair[1]);
    let info = roll.projection().note_details;
    assert_eq!(info[0], info[1]);
    let group = |index| PianoRollEdit::MoveNotes {
        notes: vec![
            PianoNoteMove {
                index: 0,
                start: 1.,
                octave: 8,
                scale_degree: 1,
            },
            PianoNoteMove {
                index,
                start: 1.5,
                octave: 8,
                scale_degree: 3,
            },
        ],
    };
    let before = roll.projection();
    assert_eq!(
        roll.apply(target, 1, group(2)),
        Err(EditError::PianoNoteIndex)
    );
    assert_eq!(roll.projection(), before);
    assert!(roll.apply(target, 1, group(1)).unwrap());
    assert!(roll.apply(target, 2, resize_note(1, 1.5, 0.75)).unwrap());
    assert_eq!(roll.note_keys(), pair);
    assert!(
        roll.apply(target, 3, PianoRollEdit::RemoveNote { index: 0 })
            .unwrap()
    );
    assert_eq!(roll.note_keys(), pair[1..]);
    let submitted = roll.edited_xml(&[]).unwrap();
    let reopened = standalone(&submitted);
    assert_eq!(reopened.edited_xml(&[]).unwrap(), submitted);
    assert_eq!(
        reopened
            .piano_roll_draft(target.into())
            .unwrap()
            .projection(),
        roll.projection()
    );
    assert_eq!(resource.edited_xml(&[]).unwrap(), payload);
    assert!(!source.dirty());
    assert!(roll.undo(target, 4).unwrap());
    assert_eq!(roll.note_keys(), pair);
    assert!(roll.redo(target, 5).unwrap());
    assert_eq!(roll.note_keys(), pair[1..]);
}

#[test]
fn no_op_rejection_branch_and_abandoned_clones_preserve_local_identity() {
    let doc = load(SOURCE);
    let mut roll = draft(&doc);
    let add = add_note(2., 0.25, 8, 0);
    let mut parked = roll.clone();
    assert!(roll.apply(TARGET, 0, add.clone()).unwrap());
    let added = roll.note_keys();
    assert!(roll.undo(TARGET, 1).unwrap());
    assert!(!roll.dirty());
    assert!(!roll.apply(TARGET, 2, move_note(0, 0.5, 8, 0)).unwrap());
    assert_eq!(
        roll.apply(TARGET, 2, resize_note(9, 1., 0.5)),
        Err(EditError::PianoNoteIndex)
    );
    assert_eq!(roll.generation(), 2);
    assert!(roll.can_redo());
    assert!(roll.apply(TARGET, 2, add.clone()).unwrap());
    assert_ne!(roll.note_keys()[1], added[1]);
    assert!(!roll.can_redo());
    assert!(parked.apply(TARGET, 0, add).unwrap());
    assert_ne!(parked.generation(), roll.generation());
    assert_ne!(parked.note_keys()[1], roll.note_keys()[1]);
    assert_eq!(
        roll.undo(TARGET, parked.generation()),
        Err(EditError::StaleRevision)
    );
    assert!(
        roll.apply(
            TARGET,
            roll.generation(),
            PianoRollEdit::RemoveNote { index: 1 }
        )
        .unwrap()
    );
    assert!(!roll.dirty());
    assert!(roll.can_undo());
    assert_eq!(
        roll.edited_xml(&[]).unwrap(),
        draft(&doc).edited_xml(&[]).unwrap()
    );
}

#[test]
fn bounded_history_keeps_the_newest_actions_and_the_original_dirty_comparison() {
    let mut roll = draft(&load(SOURCE));
    for n in 1..=201 {
        assert!(
            roll.apply(TARGET, roll.generation(), move_note(0, f64::from(n), 8, 0))
                .unwrap()
        );
    }
    for _ in 0..200 {
        assert!(roll.undo(TARGET, roll.generation()).unwrap());
    }
    assert!(!roll.can_undo());
    assert!(roll.dirty());
    assert_eq!(roll.projection().notes[0].start, 1.);
    assert!(roll.redo(TARGET, roll.generation()).unwrap());
    assert_eq!(roll.projection().notes[0].start, 2.);
}

#[test]
fn an_empty_roll_can_be_edited_but_a_link_cannot_redirect_to_its_definition() {
    let linked = SOURCE.replace("</soundObjectLibrary>",r#"<soundObject type="blue.soundObject.Instance" objRefId="alias"><soundObjectReference soundObjectLibraryID="two"/></soundObject></soundObjectLibrary>"#);
    let doc = load(&linked);
    assert_eq!(
        doc.project_sound_object_resource("alias")
            .unwrap()
            .piano_roll_draft("alias".into())
            .unwrap_err(),
        EditError::UnsupportedPianoRollTarget
    );
    let mut roll = draft(&doc);
    let original = roll.note_keys();
    assert!(
        roll.apply(TARGET, 0, PianoRollEdit::RemoveNote { index: 0 })
            .unwrap()
    );
    let empty = standalone(&roll.edited_xml(&[]).unwrap());
    let mut fresh = empty.piano_roll_draft("empty".into()).unwrap();
    assert!(fresh.note_keys().is_empty());
    assert!(fresh.apply("empty", 0, add_note(0., 1., 8, 0)).unwrap());
    assert_eq!(fresh.projection().note_details[0].field_values, [0.25]);
    assert!(roll.undo(TARGET, 1).unwrap());
    assert_eq!(roll.note_keys(), original);
    assert!(!roll.dirty());
}
