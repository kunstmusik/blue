use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, ObjectPropertyEdit, ProjectDocument,
    ProjectOperation, SoundObjectContent as Content, SoundObjectEdit as Edit, SoundObjectPatch,
    StructureChange, StructureEdit, TimeBehavior,
};
use serde_json::json;

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "sound-objects.blue", "sound-objects");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn structure(document: &ProjectDocument, op: StructureEdit) -> ProjectOperation {
    ProjectOperation::Structure(document.structure_patch(op))
}

fn edit(document: &ProjectDocument, target: &str, op: Edit) -> ProjectOperation {
    ProjectOperation::SoundObject(document.sound_object_patch(target.into(), op))
}

fn create(document: &mut ProjectDocument, op: StructureEdit) -> String {
    let change = document.submit(structure(document, op)).unwrap().unwrap();
    let ChangeKind::Structure(StructureChange::Added { target }) = change.kind else {
        panic!("expected added placement");
    };
    assert_eq!(
        document
            .structure_placement_key(&target)
            .unwrap()
            .to_opaque_id(),
        target
    );
    target
}

#[test]
fn direct_creation_and_content_edits_round_trip_and_keep_placement_keys() {
    let mut document = load(XML);
    let csd = document.to_csd().unwrap();
    let layer = document.editable_score_layers()[1].id.clone();
    let comment = create(
        &mut document,
        StructureEdit::CreateComment {
            layer: layer.clone(),
            start: 0.25,
        },
    );
    let audio = create(
        &mut document,
        StructureEdit::CreateAudioFile {
            layer: layer.clone(),
            start: 1.25,
        },
    );
    let external = create(
        &mut document,
        StructureEdit::CreateExternal { layer, start: 2.25 },
    );

    let cases = [
        (&comment, ObjectPropertiesKind::Comment, "Comment", 0.25),
        (&audio, ObjectPropertiesKind::AudioFile, "AudioFile", 1.25),
        (&external, ObjectPropertiesKind::External, "External", 2.25),
    ];
    for (id, kind, name, start) in cases {
        let property = document.object_properties(id).unwrap();
        assert_eq!((property.kind, property.name.as_str()), (kind, name));
        assert_eq!((property.start.beats, property.duration.beats), (start, 4.));
    }
    assert_eq!(document.to_csd().unwrap(), csd);
    assert!(document.project().unwrap().stored_audio_paths().is_empty());
    assert_eq!(
        document.sound_object_content(&audio).unwrap(),
        Content::AudioFile {
            file_path: String::new(),
            csound_post_code: "\touts\taChannel1, aChannel1".into(),
        }
    );
    assert_eq!(
        document.sound_object_content(&external).unwrap(),
        Content::External {
            command_line: String::new(),
            score_text: String::new(),
            syntax_type: "Python".into(),
        }
    );

    let original = xml(&document);
    let savepoint = document.history_state();
    let multiline = Content::Comment {
        text: "    & <entry>\n\t音符\n".into(),
    };
    let change = document
        .submit(edit(
            &document,
            &comment,
            Edit::SetContent {
                content: multiline.clone(),
            },
        ))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::SoundObject);
    assert_eq!(document.to_csd().unwrap(), csd);
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(document.history_state(), savepoint);
    assert_eq!(xml(&document), original);
    let abandoned = document.revision();
    assert_eq!(
        document
            .submit(edit(
                &document,
                &comment,
                Edit::SetContent {
                    content: Content::Comment {
                        text: "invalid\0".into()
                    },
                }
            ))
            .unwrap_err(),
        EditError::InvalidProjectText
    );
    assert!(
        document
            .submit(edit(
                &document,
                &comment,
                Edit::SetContent {
                    content: Content::Comment {
                        text: String::new()
                    },
                }
            ))
            .unwrap()
            .is_none()
    );
    assert_eq!(document.revision(), abandoned);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.sound_object_content(&comment).unwrap(), multiline);
    assert!(document.revision() > abandoned);

    let source = Edit::ReplaceAudioFileSource {
        file_path: "audio/Take & 2.wav".into(),
        name: "Take 2".into(),
    };
    let changed = document
        .submit(edit(&document, &audio, source))
        .unwrap()
        .unwrap();
    assert_eq!(document.object_properties(&audio).unwrap().name, "Take 2");
    assert_eq!(
        document.object_properties(&audio).unwrap().duration.beats,
        4.
    );
    let redo = document.replay(&changed.inverse).unwrap();
    assert_eq!(
        document.object_properties(&audio).unwrap().name,
        "AudioFile"
    );
    assert!(document.project().unwrap().stored_audio_paths().is_empty());
    document.replay(&redo.inverse).unwrap();
    assert!(
        document
            .project()
            .unwrap()
            .stored_audio_paths()
            .contains("audio/Take & 2.wav")
    );

    let body = Content::External {
        command_line: "generator --input".into(),
        score_text: "\t# input\n".into(),
        syntax_type: "text".into(),
    };
    document
        .submit(edit(
            &document,
            &external,
            Edit::SetContent {
                content: body.clone(),
            },
        ))
        .unwrap()
        .unwrap();
    let saved = xml(&document);
    assert!(!saved.contains(&comment) && !saved.contains(&audio) && !saved.contains(&external));
    let mut reopened = load(&saved);
    for (id, kind, _, _) in cases {
        let found = reopened
            .object_properties_targets()
            .into_iter()
            .find(|p| p.kind == kind)
            .unwrap();
        assert_ne!(found.id, *id);
        assert_eq!(
            reopened.sound_object_content(&found.id).unwrap(),
            document.sound_object_content(id).unwrap()
        );
    }
    assert_eq!(xml(&reopened), saved);
    let restored_audio = reopened
        .object_properties_targets()
        .into_iter()
        .find(|p| p.kind == ObjectPropertiesKind::AudioFile)
        .unwrap()
        .id;
    reopened
        .submit(structure(
            &reopened,
            StructureEdit::Delete {
                target: restored_audio,
            },
        ))
        .unwrap();
    assert!(
        reopened
            .to_csd()
            .unwrap_err()
            .message
            .contains("External requires an external score runtime")
    );
}

#[test]
fn track_creation_and_fixed_timing_validate_before_changes() {
    let end = XML.rfind("</score>").unwrap();
    let mut track_xml = XML.to_owned();
    track_xml.insert_str(
        end,
        r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="mixed"/></tracks></trackLayerGroup>"#,
    );
    let mut document = load(&track_xml);
    let track = document
        .editable_score_layers()
        .into_iter()
        .find(|layer| layer.path == [1, 0])
        .unwrap()
        .id;
    let before = xml(&document);
    let op = structure(
        &document,
        StructureEdit::CreateAudioFile {
            layer: track.clone(),
            start: 0.,
        },
    );
    assert_eq!(document.submit(op).unwrap_err(), EditError::TrackAudioFile);
    assert_eq!(xml(&document), before);
    let comment = create(
        &mut document,
        StructureEdit::CreateComment {
            layer: track.clone(),
            start: 0.,
        },
    );
    let external = create(
        &mut document,
        StructureEdit::CreateExternal {
            layer: track,
            start: 0.,
        },
    );
    assert!(document.to_csd().is_ok());
    let patch = document.object_properties_patch(
        comment,
        ObjectPropertyEdit::SetTimeBehavior {
            behavior: TimeBehavior::Scale,
        },
    );
    assert_eq!(
        document
            .submit(ProjectOperation::ObjectProperties(patch))
            .unwrap_err(),
        EditError::ObjectTimeBehaviorUnavailable
    );
    let op = edit(
        &document,
        &external,
        Edit::SetContent {
            content: Content::Comment {
                text: "mismatch".into(),
            },
        },
    );
    assert_eq!(
        document.submit(op).unwrap_err(),
        EditError::UnsupportedSoundObjectContent
    );
    let delete = document
        .submit(structure(
            &document,
            StructureEdit::Delete {
                target: external.clone(),
            },
        ))
        .unwrap()
        .unwrap();
    assert_eq!(
        document.sound_object_content(&external).unwrap_err(),
        EditError::MissingSoundObjectTarget
    );
    document.replay(&delete.inverse).unwrap();
    assert!(matches!(
        document.sound_object_content(&external).unwrap(),
        Content::External { .. }
    ));
}

#[test]
fn wire_patches_reject_unknown_fields_and_positional_payloads() {
    let mut document = load(XML);
    let layer = document.editable_score_layers()[0].id.clone();
    let comment = create(
        &mut document,
        StructureEdit::CreateComment { layer, start: 0. },
    );
    let patch = document.sound_object_patch(
        comment,
        Edit::SetContent {
            content: Content::Comment {
                text: "hello".into(),
            },
        },
    );
    let wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<SoundObjectPatch>(wire.clone()).unwrap(),
        patch
    );
    for invalid in [
        json!({"type":"setContent","content":["comment","text"]}),
        json!({"type":"setContent","content":{"kind":"comment","text":"hello","extra":true}}),
        json!({"type":"restore","content":{"kind":"comment","text":"hello"}}),
        json!({"type":"replaceAudioFileSource","file_path":"a.wav","name":"a"}),
    ] {
        let mut candidate = wire.clone();
        candidate["op"] = invalid;
        assert!(serde_json::from_value::<SoundObjectPatch>(candidate).is_err());
    }
    let mut invalid = wire;
    invalid["revision"] = json!(document.revision() - 1);
    let op = ProjectOperation::SoundObject(serde_json::from_value(invalid).unwrap());
    assert!(document.submit(op).is_err());
}
