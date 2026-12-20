use blue_data::project::{
    ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOperation, ScoreGroupType,
    StructureChange, StructureEdit,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const TRACK_XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-layout.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn operation(document: &ProjectDocument, edit: StructureEdit) -> ProjectOperation {
    ProjectOperation::Structure(document.structure_patch(edit))
}

fn submit(document: &mut ProjectDocument, edit: StructureEdit) -> ProjectChange {
    document.submit(operation(document, edit)).unwrap().unwrap()
}

fn kind(change: &ProjectChange) -> &StructureChange {
    let ChangeKind::Structure(change) = &change.kind else {
        panic!("Not a structure change: {change:?}");
    };
    change
}

fn group_added(change: &ProjectChange) -> String {
    let StructureChange::GroupAdded { target } = kind(change) else {
        panic!("Expected added group: {change:?}");
    };
    target.clone()
}

#[test]
fn absent_and_empty_project_sections_follow_electron_and_stay_editable() {
    let source = XML.split_once("  <arrangement>").unwrap().0.to_owned();
    let missing = load(&format!("{source}</blueData>"));
    assert!(missing.instrument_targets().is_empty());
    let groups = missing.keyed_score_timeline();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "SoundObject Layer Group");
    assert_eq!(groups[0].layers.len(), 1);
    assert_eq!(groups[0].layers[0].name, "");
    let canonical = xml(&missing);
    assert!(canonical.contains("<arrangement/>"));
    assert!(canonical.contains(r#"trackLayerMuteSoloMode="event"#));
    assert_eq!(xml(&load(&canonical)), canonical);

    let mut empty = load(&format!("{source}<arrangement/><score/></blueData>"));
    assert!(empty.instrument_targets().is_empty());
    assert!(empty.keyed_score_timeline().is_empty());
    let initial = xml(&empty);
    assert!(load(&initial).keyed_score_timeline().is_empty());

    let created = submit(
        &mut empty,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::PolyObject,
            index: 0,
        },
    );
    let new_group = group_added(&created);
    assert_eq!(
        empty.keyed_score_timeline()[0].key.to_opaque_id(),
        new_group
    );
    let undo = empty.replay(&created.inverse).unwrap();
    assert_eq!(xml(&empty), initial);
    let redo = empty.replay(&undo.inverse).unwrap();
    assert_eq!(group_added(&redo), new_group);

    submit(&mut empty, StructureEdit::RemoveGroup { group: new_group });
    assert_eq!(xml(&empty), initial);
    assert!(load(&xml(&empty)).keyed_score_timeline().is_empty());
}

#[test]
fn group_and_layer_order_and_detached_nested_keys_round_trip() {
    let mut document = load(XML);
    let initial = document.keyed_score_timeline();
    let initial_xml = xml(&document);
    let initial_csd = document.to_csd().unwrap();
    let saved = document.history_state();
    let original_group = initial[0].key.to_opaque_id();
    let original_layer = initial[0].layers[0].key.to_opaque_id();

    let add_group = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::PolyObject,
            index: 1,
        },
    );
    let new_group = group_added(&add_group);
    let move_group = submit(
        &mut document,
        StructureEdit::MoveGroup {
            group: new_group.clone(),
            index: 0,
        },
    );
    assert_eq!(
        kind(&move_group),
        &StructureChange::GroupMoved {
            target: new_group.clone()
        }
    );
    assert_eq!(document.keyed_score_timeline()[1], initial[0]);

    let add_row = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: original_group,
            index: 0,
        },
    );
    let view = document.keyed_score_timeline();
    let added = view[1].layers[0].key.to_opaque_id();
    assert_eq!(
        kind(&add_row),
        &StructureChange::LayerAdded { target: added }
    );
    assert_eq!(view[1].layers[1], initial[0].layers[0]);

    let move_row = submit(
        &mut document,
        StructureEdit::MoveLayer {
            layer: original_layer.clone(),
            index: 0,
        },
    );
    assert_eq!(
        kind(&move_row),
        &StructureChange::LayerMoved {
            target: original_layer.clone()
        }
    );
    let before_removal = document.keyed_score_timeline();
    assert_eq!(before_removal[1].layers[0], initial[0].layers[0]);
    let removal = submit(
        &mut document,
        StructureEdit::RemoveLayer {
            layer: original_layer,
        },
    );
    assert!(document.score_targets().is_empty());
    let removed = document.replay(&removal.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before_removal);

    let reordered = document.replay(&move_row.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), view);
    let added_row = document.replay(&add_row.inverse).unwrap();
    let reordered_group = document.replay(&move_group.inverse).unwrap();
    let added_group = document.replay(&add_group.inverse).unwrap();
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.keyed_score_timeline(), initial);
    assert_eq!(xml(&document), initial_xml);
    assert_eq!(document.to_csd().unwrap(), initial_csd);

    document.replay(&added_group.inverse).unwrap();
    document.replay(&reordered_group.inverse).unwrap();
    document.replay(&added_row.inverse).unwrap();
    document.replay(&reordered.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before_removal);
    document.replay(&removed.inverse).unwrap();
    assert!(document.score_targets().is_empty());
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
}

#[test]
fn patterns_seed_a_source_and_removal_restores_its_key() {
    let mut document = load(XML);
    let addition = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Patterns,
            index: 0,
        },
    );
    let group = group_added(&addition);
    let pattern = document.keyed_score_timeline().remove(0);
    assert_eq!(pattern.kind, "patterns");
    assert_eq!(pattern.name, "Patterns Layer Group");
    let source = &pattern.layers[0].objects[0];
    assert_eq!(source.name, "GenericScore");
    assert_eq!((source.start_beat, source.duration_beats), (0., 4.));
    let canonical = xml(&document);
    assert!(canonical.contains("<patternBeatsLength>4</patternBeatsLength>"));
    assert!(canonical.contains("<patternData>0000000000000000</patternData>"));
    assert_eq!(xml(&load(&canonical)), canonical);

    let removal = submit(&mut document, StructureEdit::RemoveGroup { group });
    document.replay(&removal.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline()[0], pattern);

    let edit = StructureEdit::AddLayer {
        group: pattern.key.to_opaque_id(),
        index: 0,
    };
    let added = submit(&mut document, edit);
    let rows = &document.keyed_score_timeline()[0].layers;
    assert_ne!(rows[0].objects[0].key, rows[1].objects[0].key);
    assert_eq!(rows[1], pattern.layers[0]);
    let undo = document.replay(&added.inverse).unwrap();
    document.replay(&undo.inverse).unwrap();
    assert_eq!(&document.keyed_score_timeline()[0].layers, rows);
}

#[test]
fn track_creation_uses_fresh_persistent_ids_and_preserves_exact_redo() {
    let mut document = load(XML);
    let initial_csd = document.to_csd().unwrap();
    let add_group = submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        },
    );
    let group = group_added(&add_group);
    assert_eq!(document.keyed_score_timeline()[1].kind, "tracks");
    let second = submit(&mut document, StructureEdit::AddLayer { group, index: 1 });
    let before = document.keyed_score_timeline();
    let canonical = xml(&document);
    assert!(canonical.contains(r#"uniqueId="blue-track-group-0""#));
    assert!(canonical.contains(r#"uniqueId="blue-track-0""#));
    assert!(canonical.contains(r#"uniqueId="blue-track-1""#));
    assert_eq!(xml(&load(&canonical)), canonical);
    assert_eq!(document.to_csd().unwrap(), initial_csd);

    let redo = document.replay(&second.inverse).unwrap();
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.keyed_score_timeline(), before);
    assert_eq!(xml(&document), canonical);
}

#[test]
fn linked_tracks_move_with_clips_and_cannot_be_deleted() {
    let source = TRACK_XML.replace(
        "</blueData>",
        r##"
      <clips version="1"><scene id="s" name="Scene" color="#abcdef">
        <stop groupId="track-audio" trackId="mono-track"/>
        <stop groupId="track-audio" trackId="stereo-track"/>
      </scene></clips></blueData>"##,
    );
    let mut scene_only = source.clone();
    let mixer_start = scene_only.find("<mixer ").unwrap();
    let mixer_end = scene_only.find("</mixer>").unwrap() + "</mixer>".len();
    scene_only.replace_range(mixer_start..mixer_end, "");
    let mut scenes_only = load(&scene_only);
    let scene_group = scenes_only.keyed_score_timeline().remove(0);
    for edit in [
        StructureEdit::RemoveGroup {
            group: scene_group.key.to_opaque_id(),
        },
        StructureEdit::RemoveLayer {
            layer: scene_group.layers[0].key.to_opaque_id(),
        },
    ] {
        let operation = operation(&scenes_only, edit);
        assert_eq!(
            scenes_only.submit(operation).unwrap_err(),
            EditError::LinkedScoreStructure
        );
    }

    let mut document = load(&source);
    let original = document.keyed_score_timeline();
    let original_xml = xml(&document);
    let track = original[0].layers[0].key.to_opaque_id();
    let group = original[0].key.to_opaque_id();
    for (edit, expected) in [
        (
            StructureEdit::RemoveGroup { group },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::RemoveLayer {
                layer: track.clone(),
            },
            EditError::LinkedScoreStructure,
        ),
    ] {
        assert_eq!(
            document.submit(operation(&document, edit)).unwrap_err(),
            expected
        );
        assert_eq!(xml(&document), original_xml);
    }
    let moved = submit(
        &mut document,
        StructureEdit::MoveLayer {
            layer: track,
            index: 1,
        },
    );
    let reordered = document.keyed_score_timeline();
    assert_eq!(reordered[0].layers[1], original[0].layers[0]);
    assert_eq!(reordered[0].layers[0], original[0].layers[1]);
    let canonical = xml(&document);
    assert_eq!(xml(&load(&canonical)), canonical);
    assert!(
        canonical.find(r#"trackId="stereo-track""#) < canonical.find(r#"trackId="mono-track""#)
    );
    let redo = document.replay(&moved.inverse).unwrap();
    assert_eq!(xml(&document), original_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), canonical);
}

#[test]
fn track_creation_requires_event_mode_even_with_the_mixer_bypassed() {
    for enabled in [true, false] {
        let audio = TRACK_XML.replacen(
            "<enabled>true</enabled>",
            &format!("<enabled>{enabled}</enabled>"),
            1,
        );
        let mut document = load(&audio);
        assert_eq!(document.project().unwrap().mixer_enabled(), enabled);
        let group = document.keyed_score_timeline()[0].key.to_opaque_id();
        let layout = document.keyed_score_timeline();
        let before = xml(&document);
        let revision = document.revision();
        let history = document.history_state();
        for edit in [
            StructureEdit::AddGroup {
                group_type: ScoreGroupType::Track,
                index: 1,
            },
            StructureEdit::AddLayer { group, index: 1 },
        ] {
            assert_eq!(
                document.submit(operation(&document, edit)).unwrap_err(),
                EditError::TrackCreationNeedsMixer
            );
            assert_eq!(document.keyed_score_timeline(), layout);
            assert_eq!(xml(&document), before);
            assert_eq!(document.revision(), revision);
            assert_eq!(document.history_state(), history);
        }
    }

    let event = TRACK_XML.replace(
        r#"trackLayerMuteSoloMode="audio""#,
        r#"trackLayerMuteSoloMode="event""#,
    );
    let mut document = load(&event);
    assert!(document.project().unwrap().mixer_enabled());
    let group = group_added(&submit(
        &mut document,
        StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        },
    ));
    submit(&mut document, StructureEdit::AddLayer { group, index: 1 });
    assert_eq!(document.keyed_score_timeline()[1].layers.len(), 2);
}

#[test]
fn stale_invalid_and_protected_operations_leave_redo_available() {
    let protected_xml = XML.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Inner"><parameterId>existing-id</parameterId>"#,
    );
    let mut document = load(&protected_xml);
    let current = document.keyed_score_timeline();
    let group = current[0].key.to_opaque_id();
    let layer = current[0].layers[0].key.to_opaque_id();
    let nested = current[0].layers[0].objects[1].layers[0].key.to_opaque_id();
    let other_document = load(XML);
    let foreign = other_document.keyed_score_timeline()[0].key.to_opaque_id();
    let stale = operation(
        &document,
        StructureEdit::MoveLayer {
            layer: layer.clone(),
            index: 0,
        },
    );
    let created = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: group.clone(),
            index: 1,
        },
    );
    let removed = document.replay(&created.inverse).unwrap();
    let canonical = xml(&document);
    let state = document.history_state();
    let revision = document.revision();
    assert_eq!(
        document.submit(stale).unwrap_err(),
        EditError::StaleRevision
    );

    for (edit, expected) in [
        (
            StructureEdit::AddLayer {
                group: foreign,
                index: 0,
            },
            EditError::InvalidGroupTarget,
        ),
        (
            StructureEdit::RemoveGroup {
                group: group.clone(),
            },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::RemoveLayer {
                layer: layer.clone(),
            },
            EditError::LinkedScoreStructure,
        ),
        (
            StructureEdit::RemoveLayer { layer: nested },
            EditError::MissingLayerTarget,
        ),
        (
            StructureEdit::AddLayer {
                group: group.clone(),
                index: 4,
            },
            EditError::InvalidScoreStructureIndex,
        ),
        (
            StructureEdit::MoveGroup { group, index: 1 },
            EditError::InvalidScoreStructureIndex,
        ),
    ] {
        assert_eq!(
            document.submit(operation(&document, edit)).unwrap_err(),
            expected
        );
    }
    let no_op = StructureEdit::MoveLayer { layer, index: 0 };
    assert!(
        document
            .submit(operation(&document, no_op))
            .unwrap()
            .is_none()
    );
    assert_eq!(xml(&document), canonical);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);
    let redone = document.replay(&removed.inverse).unwrap();
    let abandoned_redo = document.replay(&redone.inverse).unwrap();
    let replacement = submit(
        &mut document,
        StructureEdit::AddLayer {
            group: current[0].key.to_opaque_id(),
            index: 1,
        },
    );
    assert_ne!(kind(&replacement), kind(&created));
    assert_eq!(
        document.replay(&abandoned_redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}

#[test]
fn rename_linked_track_groups_preserves_the_two_authored_names_in_history() {
    let source = TRACK_XML.replace(r#"listName="Track audio""#, r#"listName="Old mixer label""#);
    let mut document = load(&source);
    let old_xml = xml(&document);
    let target = document.keyed_score_timeline()[0].key.to_opaque_id();
    let rename = submit(
        &mut document,
        StructureEdit::RenameGroup {
            group: target.clone(),
            name: "  New group  ".into(),
        },
    );
    assert_eq!(
        kind(&rename),
        &StructureChange::GroupRenamed {
            target,
            mixer: true
        }
    );
    assert_eq!(document.keyed_score_timeline()[0].name, "New group");
    let renamed = xml(&document);
    assert!(renamed.contains(r#"listName="New group""#));
    let redo = document.replay(&rename.inverse).unwrap();
    assert_eq!(xml(&document), old_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&document), renamed);
}
