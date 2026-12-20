use blue_data::project::{
    ClipKey, KeyedTimelineLayer, ProjectChange, ProjectDocument, ProjectOperation, SelectionEdit,
    StructureEdit, TimelineLayer,
};

const XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "interleaved.blue", "interleaved");
    assert!(report.ok, "{report:?}");
    document
}

fn keyed(document: &ProjectDocument) -> KeyedTimelineLayer {
    document.keyed_score_timeline().remove(0).layers.remove(0)
}

fn legacy(document: &ProjectDocument) -> TimelineLayer {
    document.score_timeline().remove(0).layers.remove(0)
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn apply_structure(document: &mut ProjectDocument, edit: StructureEdit) -> ProjectChange {
    document
        .submit(ProjectOperation::Structure(document.structure_patch(edit)))
        .unwrap()
        .unwrap()
}

fn clip_keys(layer: &KeyedTimelineLayer) -> Vec<&ClipKey> {
    layer.clips.iter().map(|clip| &clip.key).collect()
}

#[test]
fn mixed_track_survivors_and_legacy_object_slots_survive_edits_and_history() {
    let mut document = load(XML);
    let original = keyed(&document);
    let original_xml = save(&document);
    assert_eq!(original.clips.len(), 2);
    assert_ne!(original.clips[0].key, original.clips[1].key);
    assert_eq!(
        original
            .clips
            .iter()
            .map(|clip| clip.slot)
            .collect::<Vec<_>>(),
        [0, 2]
    );
    assert_eq!(
        (
            original.clips[0].start_beat,
            original.clips[0].duration_beats
        ),
        (Some(2.0), Some(1.0))
    );
    let legacy_layer = legacy(&document);
    assert_eq!(legacy_layer.audio_clip_count, 2);
    assert_eq!(legacy_layer.objects[0].name, "First");
    assert_eq!(legacy_layer.objects[1].name, "Second");

    let layer = original.key.to_opaque_id();
    let target = original.objects[0].target.clone().unwrap();
    let clipboard = document
        .copy_score_selection(std::slice::from_ref(&target))
        .unwrap();
    let created = apply_structure(
        &mut document,
        StructureEdit::Create {
            layer: layer.clone(),
            start: 3.0,
        },
    );
    let after_create = keyed(&document);
    assert_eq!(after_create.clips, original.clips);
    assert_eq!(after_create.objects[..2], original.objects);
    let duplicated = apply_structure(
        &mut document,
        StructureEdit::Duplicate {
            target: target.clone(),
        },
    );
    let after_duplicate = keyed(&document);
    assert_eq!(after_duplicate.clips, original.clips);
    assert_eq!(after_duplicate.objects[..3], after_create.objects);
    assert_ne!(after_duplicate.objects[3].key, original.objects[0].key);
    assert_eq!(after_duplicate.objects[3].name, "First");
    let deleted = apply_structure(&mut document, StructureEdit::Delete { target });
    let after_delete = keyed(&document);
    assert_eq!(clip_keys(&after_delete), clip_keys(&original));
    assert_eq!(after_delete.clips[1].slot, 1);
    assert_eq!(after_delete.objects, after_duplicate.objects[1..]);
    assert_eq!(legacy(&document).objects[0].name, "Second");
    let patch = document.selection_patch(SelectionEdit::Paste {
        clipboard,
        layer,
        start: 5.0,
    });
    let pasted = document
        .submit(ProjectOperation::Selection(patch))
        .unwrap()
        .unwrap();
    let after_paste = keyed(&document);
    let pasted_xml = save(&document);
    assert_eq!(after_paste.clips, after_delete.clips);
    assert_eq!(after_paste.objects[..3], after_delete.objects);
    assert!(
        !after_duplicate
            .objects
            .iter()
            .any(|object| object.key == after_paste.objects[3].key)
    );
    assert_eq!(legacy(&document).objects[3].name, "First");

    let mut redo = Vec::new();
    for (change, expected) in [
        (pasted, &after_delete),
        (deleted, &after_duplicate),
        (duplicated, &after_create),
        (created, &original),
    ] {
        redo.push(document.replay(&change.inverse).unwrap());
        assert_eq!(&keyed(&document), expected);
    }
    assert_eq!(save(&document), original_xml);
    for (change, expected) in
        redo.into_iter()
            .rev()
            .zip([&after_create, &after_duplicate, &after_delete, &after_paste])
    {
        document.replay(&change.inverse).unwrap();
        assert_eq!(&keyed(&document), expected);
    }
    assert_eq!(save(&document), pasted_xml);

    let reloaded = load(&pasted_xml);
    assert_eq!(save(&reloaded), pasted_xml);
    let after_reload = keyed(&reloaded);
    assert_ne!(clip_keys(&after_reload), clip_keys(&after_paste));
    for (reloaded, expected) in after_reload.clips.iter().zip(&after_paste.clips) {
        assert_eq!(
            (
                &reloaded.name,
                reloaded.slot,
                reloaded.start_beat,
                reloaded.duration_beats
            ),
            (
                &expected.name,
                expected.slot,
                expected.start_beat,
                expected.duration_beats
            )
        );
        assert!(!pasted_xml.contains(&expected.key.to_opaque_id()));
    }
}

#[test]
fn accepted_unresolvable_geometry_retains_the_clip_key_and_authored_slot() {
    let xml = XML.replace("<startTime>6</startTime>", "<startTime>1e308</startTime>");
    let document = load(&xml);
    let track = keyed(&document);
    assert_eq!(track.clips.len(), 2);
    assert_eq!(track.clips[1].slot, 2);
    assert_eq!(track.clips[1].start_beat, None);
    assert_eq!(track.clips[1].duration_beats, None);
    assert_eq!(legacy(&document).audio_clip_count, 2);
}
