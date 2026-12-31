use blue_data::project::{
    ChangeKind, ClipLaunchMode, ClipLaunchQuantization, ClipMode, ClipSoundType, ClipsCellContent,
    ClipsEdit, ClipsExpected, ClipsSlot, EditError, LiveEdit, ProjectChange, ProjectDocument,
    ProjectOperation, StructureEdit,
};

const SCORE: &str = r#"<blueData><score>
<trackLayerGroup name="A" uniqueId="group-a"><tracks><track name="Same" uniqueId="track-a"/></tracks></trackLayerGroup>
<trackLayerGroup name="B" uniqueId="group-b"><tracks><track name="Same" uniqueId="track-b"/></tracks></trackLayerGroup>
</score></blueData>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "clips.blue", "clips");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn apply(document: &mut ProjectDocument, op: ClipsEdit) -> ProjectChange {
    // Scene names, colours and order, clip names, and what a later launch
    // does, make no sound.
    let expected = match op {
        ClipsEdit::CreateScene {}
        | ClipsEdit::UpdateScene { .. }
        | ClipsEdit::MoveScene { .. }
        | ClipsEdit::RemoveScene { .. }
        | ClipsEdit::SetLaunchMode { .. }
        | ClipsEdit::SetLaunchQuantization { .. }
        | ClipsEdit::SetStop { .. }
        | ClipsEdit::ClearCell { .. }
        | ClipsEdit::UpdateClip { mode: None, .. } => LiveEdit::Stored,
        _ => LiveEdit::Clips,
    };
    let patch = document.clips_patch(op);
    let result = document
        .submit(ProjectOperation::Clips(patch))
        .unwrap()
        .unwrap();
    assert_eq!(result.kind, ChangeKind::Clips);
    assert_eq!(result.inverse.live_edit(), Some(expected));
    result
}

fn scene(document: &mut ProjectDocument) -> String {
    apply(document, ClipsEdit::CreateScene {});
    document
        .clips_snapshot()
        .unwrap()
        .scenes
        .last()
        .unwrap()
        .id
        .clone()
}

fn slot(scene_id: &str, track: char) -> ClipsSlot {
    ClipsSlot {
        scene_id: scene_id.into(),
        group_id: format!("group-{track}"),
        track_id: format!("track-{track}"),
    }
}

fn clip_id(document: &ProjectDocument, slot: &ClipsSlot) -> String {
    let view = document.clips_snapshot().unwrap();
    let cell = view
        .scenes
        .iter()
        .find(|scene| scene.id == slot.scene_id)
        .unwrap()
        .cells
        .iter()
        .find(|cell| cell.track_id == slot.track_id)
        .unwrap();
    match &cell.content {
        ClipsCellContent::Clip { id, .. } => id.clone(),
        ClipsCellContent::Stop => panic!("expected a clip"),
    }
}

#[test]
fn dormant_scenes_follow_track_addresses_and_restore_order_and_markers() {
    let mut document = load(SCORE);
    let clean = document.history_state();
    let initial_csd = document.to_csd().unwrap();
    let initial = document.clips_snapshot().unwrap();
    assert_eq!(initial.tracks[0].track_name, initial.tracks[1].track_name);
    assert_ne!(initial.tracks[0].group_id, initial.tracks[1].group_id);
    assert!(initial.scenes.is_empty());
    assert_eq!(document.history_state(), clean);

    let scene_a = scene(&mut document);
    let scene_b = scene(&mut document);
    apply(
        &mut document,
        ClipsEdit::UpdateScene {
            scene_id: scene_a.clone(),
            name: Some("Verse".into()),
            color: Some("#AAbbCC".into()),
        },
    );
    apply(
        &mut document,
        ClipsEdit::SetStop {
            slot: slot(&scene_a, 'b'),
            expected: ClipsExpected::Keep,
        },
    );
    apply(
        &mut document,
        ClipsEdit::SetLaunchQuantization {
            value: ClipLaunchQuantization::Eighth,
        },
    );
    apply(
        &mut document,
        ClipsEdit::SetLaunchMode {
            value: ClipLaunchMode::LegatoFromClip,
        },
    );
    let moved = apply(
        &mut document,
        ClipsEdit::MoveScene {
            scene_id: scene_b.clone(),
            before_scene_id: Some(scene_a.clone()),
        },
    );
    let after = xml(&document);
    let reopened = load(&after).clips_snapshot().unwrap();
    assert_eq!(reopened.scenes[0].id, scene_b);
    assert_eq!(reopened.scenes[1].id, scene_a);
    assert_eq!(reopened.scenes[1].name, "Verse");
    assert_eq!(reopened.scenes[1].color, "#aabbcc");
    assert_eq!(reopened.scenes[1].cells[0].track_id, "track-b");
    assert!(matches!(
        reopened.scenes[1].cells[0].content,
        ClipsCellContent::Stop
    ));
    assert_eq!(reopened.launch_quantization, ClipLaunchQuantization::Eighth);
    assert_eq!(reopened.launch_mode, ClipLaunchMode::LegatoFromClip);
    assert_eq!(document.to_csd().unwrap(), initial_csd);
    let redo = document.replay(&moved.inverse).unwrap();
    // Only the scene order moved.
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Stored));
    assert_eq!(document.clips_snapshot().unwrap().scenes[0].id, scene_a);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), after);
}

#[test]
fn author_copy_move_and_replay_clip_content_and_occupants() {
    let mut document = load(SCORE);
    let scene_a = scene(&mut document);
    let scene_b = scene(&mut document);
    let source = slot(&scene_a, 'a');
    let copy = slot(&scene_b, 'a');
    let destination = slot(&scene_b, 'b');
    apply(
        &mut document,
        ClipsEdit::SetStop {
            slot: source.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let before = xml(&document);
    let created = apply(
        &mut document,
        ClipsEdit::CreateClip {
            slot: source.clone(),
            expected: ClipsExpected::Stop,
            object_type: ClipSoundType::GenericScore,
        },
    );
    let id = clip_id(&document, &source);
    let created_xml = xml(&document);
    let redo = document.replay(&created.inverse).unwrap();
    assert_eq!(xml(&document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), created_xml);
    assert_eq!(clip_id(&document, &source), id);

    apply(
        &mut document,
        ClipsEdit::UpdateClip {
            slot: source.clone(),
            clip_id: id.clone(),
            name: Some("Lead".into()),
            color: Some("#91ADED".into()),
            mode: Some(ClipMode::Loop),
        },
    );
    let text = "i1 0 4 440\n; preserve <>& and trailing spaces  ";
    apply(
        &mut document,
        ClipsEdit::SetClipText {
            slot: source.clone(),
            clip_id: id.clone(),
            text: text.into(),
        },
    );
    apply(
        &mut document,
        ClipsEdit::DuplicateClip {
            slot: source.clone(),
            clip_id: id.clone(),
            destination_scene_id: scene_b.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let copied_id = clip_id(&document, &copy);
    assert_ne!(copied_id, id);
    assert_eq!(document.clips_clip_text(&copy, &copied_id).unwrap(), text);
    let duplicate = apply(
        &mut document,
        ClipsEdit::DuplicateScene {
            scene_id: scene_a.clone(),
        },
    );
    let duplicated_view = document.clips_snapshot().unwrap();
    assert_eq!(duplicated_view.scenes[1].name, "Scene 1 copy");
    assert_ne!(
        clip_id(&document, &slot(&duplicated_view.scenes[1].id, 'a')),
        id
    );
    document.replay(&duplicate.inverse).unwrap();

    apply(
        &mut document,
        ClipsEdit::SetStop {
            slot: destination.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let previous = xml(&document);
    let moved = apply(
        &mut document,
        ClipsEdit::MoveClip {
            source: copy.clone(),
            clip_id: copied_id.clone(),
            destination: destination.clone(),
            expected: ClipsExpected::Stop,
        },
    );
    let after = xml(&document);
    assert_eq!(clip_id(&document, &destination), copied_id);
    assert_eq!(document.clips_clip_text(&source, &id).unwrap(), text);
    let reopened = load(&after);
    assert_eq!(
        reopened.clips_clip_text(&destination, &copied_id).unwrap(),
        text
    );
    let redo = document.replay(&moved.inverse).unwrap();
    assert_eq!(xml(&document), previous);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), after);

    let cleared = apply(
        &mut document,
        ClipsEdit::ClearCell {
            slot: destination.clone(),
            expected: ClipsExpected::Clip { clip_id: copied_id },
        },
    );
    assert_eq!(document.clips_snapshot().unwrap().scenes[1].cells.len(), 0);
    // Clearing is silent, but the undo brings a clip back.
    let redo_clear = document.replay(&cleared.inverse).unwrap();
    assert_eq!(redo_clear.inverse.live_edit(), Some(LiveEdit::Clips));
    let undo_clear = document.replay(&redo_clear.inverse).unwrap();
    assert_eq!(undo_clear.inverse.live_edit(), Some(LiveEdit::Stored));
    document.replay(&undo_clear.inverse).unwrap();
    let removed = apply(&mut document, ClipsEdit::RemoveScene { scene_id: scene_b });
    assert_eq!(document.clips_snapshot().unwrap().scenes.len(), 1);
    let redo_remove = document.replay(&removed.inverse).unwrap();
    assert_eq!(redo_remove.inverse.live_edit(), Some(LiveEdit::Clips));
    let undo_remove = document.replay(&redo_remove.inverse).unwrap();
    assert_eq!(undo_remove.inverse.live_edit(), Some(LiveEdit::Stored));
    document.replay(&undo_remove.inverse).unwrap();
    assert_eq!(xml(&document), after);
}

#[test]
fn stale_and_invalid_clips_commands_preserve_redo_and_dormant_state() {
    let mut document = load(SCORE);
    let id = scene(&mut document);
    let target = slot(&id, 'a');
    let stale = document.clips_patch(ClipsEdit::SetStop {
        slot: target.clone(),
        expected: ClipsExpected::Keep,
    });
    let changed = apply(
        &mut document,
        ClipsEdit::SetStop {
            slot: target.clone(),
            expected: ClipsExpected::Keep,
        },
    );
    let redo = document.replay(&changed.inverse).unwrap();
    let state = document.history_state();
    let revision = document.revision();
    let xml_before = xml(&document);
    assert_eq!(
        document.submit(ProjectOperation::Clips(stale)).unwrap_err(),
        EditError::StaleRevision
    );
    for (op, error) in [
        (
            ClipsEdit::SetStop {
                slot: target.clone(),
                expected: ClipsExpected::Stop,
            },
            EditError::ClipsCellChanged,
        ),
        (
            ClipsEdit::SetStop {
                slot: slot(&id, 'x'),
                expected: ClipsExpected::Keep,
            },
            EditError::MissingClipsTrack,
        ),
        (
            ClipsEdit::UpdateScene {
                scene_id: id,
                name: Some(" ".into()),
                color: Some("#aabbcc".into()),
            },
            EditError::InvalidClipsName,
        ),
    ] {
        let patch = document.clips_patch(op);
        assert_eq!(
            document.submit(ProjectOperation::Clips(patch)).unwrap_err(),
            error
        );
    }
    let no_op = document.clips_patch(ClipsEdit::ClearCell {
        slot: target,
        expected: ClipsExpected::Keep,
    });
    assert!(
        document
            .submit(ProjectOperation::Clips(no_op))
            .unwrap()
            .is_none()
    );
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), state);
    assert_eq!(xml(&document), xml_before);
    // The redo puts the stop back.
    assert_eq!(
        document.replay(&redo.inverse).unwrap().inverse.live_edit(),
        Some(LiveEdit::Clips)
    );
}

#[test]
fn track_and_group_removal_keep_the_scene_and_restore_its_exact_cells() {
    let mut document = load(SCORE);
    let id = scene(&mut document);
    for (track, object_type) in [
        ('a', ClipSoundType::PianoRoll),
        ('b', ClipSoundType::PatternObject),
    ] {
        apply(
            &mut document,
            ClipsEdit::CreateClip {
                slot: slot(&id, track),
                expected: ClipsExpected::Keep,
                object_type,
            },
        );
    }
    let original = xml(&document);
    let first = document.keyed_score_timeline().remove(0);
    for op in [
        StructureEdit::RemoveLayer {
            layer: first.layers[0].key.to_opaque_id(),
        },
        StructureEdit::RemoveGroup {
            group: first.key.to_opaque_id(),
        },
    ] {
        let patch = document.structure_patch(op);
        let removed = document
            .submit(ProjectOperation::Structure(patch))
            .unwrap()
            .unwrap();
        let view = document.clips_snapshot().unwrap();
        assert_eq!(view.tracks.len(), 1);
        assert_eq!(view.scenes[0].id, id);
        assert_eq!(view.scenes[0].cells[0].track_id, "track-b");
        assert_eq!(xml(&load(&xml(&document))), xml(&document));
        let redo = document.replay(&removed.inverse).unwrap();
        assert_eq!(xml(&document), original);
        let undo = document.replay(&redo.inverse).unwrap();
        document.replay(&undo.inverse).unwrap();
        assert_eq!(xml(&document), original);
    }
}

#[test]
fn rejects_non_record_or_unknown_wire_fields() {
    use blue_data::project::ClipsPatch;
    for op in [
        r#"{"type":"createScene","extra":true}"#,
        r#"{"type":"setLaunchQuantization","value":"bar"}"#,
        r#"{"type":"setStop","slot":["s","g","t"],"expected":{"kind":"keep"}}"#,
        r#"{"type":"setStop","slot":{"sceneId":"s","groupId":"g","trackId":"t"},"expected":{"kind":"keep","clipId":"wrong"}}"#,
    ] {
        let input = format!(r#"{{"document":"doc","revision":0,"op":{op}}}"#);
        assert!(
            serde_json::from_str::<ClipsPatch>(&input).is_err(),
            "{input}"
        );
    }
}

#[test]
fn reopened_grid_reserves_deleted_ids_and_roundtrips_ecmascript_names() {
    let mut doc = load(SCORE);
    let id = scene(&mut doc);
    apply(
        &mut doc,
        ClipsEdit::UpdateScene {
            scene_id: id.clone(),
            name: Some("\u{85}".into()),
            color: None,
        },
    );
    let bin = slot(&id, 'a');
    let create = ClipsEdit::CreateClip {
        slot: bin.clone(),
        expected: ClipsExpected::Keep,
        object_type: ClipSoundType::GenericScore,
    };
    apply(&mut doc, create.clone());
    let clip = clip_id(&doc, &bin);
    let saved = xml(&doc);
    let mut reopened = load(&saved);
    assert_eq!(xml(&reopened), saved);
    apply(
        &mut reopened,
        ClipsEdit::RemoveScene {
            scene_id: id.clone(),
        },
    );
    assert_ne!(scene(&mut reopened), id);
    let mut reopened = load(&saved);
    apply(
        &mut reopened,
        ClipsEdit::ClearCell {
            slot: bin.clone(),
            expected: ClipsExpected::Clip {
                clip_id: clip.clone(),
            },
        },
    );
    apply(&mut reopened, create);
    assert_ne!(clip_id(&reopened, &bin), clip);
}

#[test]
fn a_recording_becomes_a_one_shot_audio_clip_that_one_undo_removes() {
    let mut document = load(SCORE);
    let scene = scene(&mut document);
    let bin = slot(&scene, 'a');
    let empty = xml(&document);
    let create = |expected| ClipsEdit::CreateAudioClip {
        slot: bin.clone(),
        expected,
        name: "kick".into(),
        path: "media/kick.wav".into(),
        channels: 2,
        duration_seconds: 1.5,
    };
    let change = apply(&mut document, create(ClipsExpected::Keep));
    let added = xml(&document);
    assert!(added.contains("<audioFile>media/kick.wav</audioFile>"));
    let view = document.clips_snapshot().unwrap();
    let ClipsCellContent::Clip {
        name,
        object_type,
        mode,
        ..
    } = &view.scenes[0].cells[0].content
    else {
        panic!("expected a clip");
    };
    assert_eq!(
        (name.as_str(), object_type.as_str(), *mode),
        ("kick", "AudioClip", ClipMode::OneShot)
    );
    // The bin changed since the request, so nothing is replaced.
    let patch = document.clips_patch(create(ClipsExpected::Keep));
    assert_eq!(
        document.submit(ProjectOperation::Clips(patch)).unwrap_err(),
        EditError::ClipsCellChanged
    );
    assert_eq!(xml(&document), added);
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(xml(&document), empty);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), added);
    assert_eq!(xml(&load(&added)), added);
}
