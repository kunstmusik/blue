use blue_data::project::{
    ChangeKind, EditError, ObjectPropertiesKind, ObjectPropertiesPatch, ObjectPropertyEdit as Edit,
    ObjectTime, ObjectTimeBase as Base, ProjectChange, ProjectDocument, ProjectOperation,
    SelectionEdit, SelectionMove, TimeBehavior,
};
use serde_json::json;

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "object-properties.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn submit(
    document: &mut ProjectDocument,
    id: &str,
    edit: Edit,
) -> Result<Option<ProjectChange>, EditError> {
    let patch = document.object_properties_patch(id.into(), edit);
    document.submit(ProjectOperation::ObjectProperties(patch))
}

fn commit(document: &mut ProjectDocument, id: &str, edit: Edit) -> ProjectChange {
    let change = submit(document, id, edit).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::ObjectProperties);
    change
}

#[test]
fn edits_nested_properties_across_structure_history_and_canonical_reload() {
    let xml = XML.replace(
        "          </soundLayer>\n        </soundObject>",
        "          </soundLayer>\n          <soundLayer name=\"Other\"/>\n        </soundObject>",
    );
    let mut document = load(&xml);
    let initial_state = document.history_state();
    let initial_xml = save(&document);
    let initial_csd = document.to_csd().unwrap();
    let properties = document.object_properties_targets();
    let [outer, group, child] = properties.as_slice() else {
        panic!("expected a phrase, a group and a nested phrase");
    };
    assert_eq!(group.kind, ObjectPropertiesKind::PolyObject);
    assert_eq!(outer.name, child.name);
    assert_ne!(outer.id, child.id);
    let timeline = document.keyed_score_timeline();
    let nested = &timeline[0].layers[0].objects[1];
    let inner_target = nested.layers[0].objects[0].target.as_ref().unwrap();
    assert_eq!(group.id, nested.key.to_opaque_id());
    assert_eq!(
        child.id,
        document
            .score_placement_key(inner_target)
            .unwrap()
            .to_opaque_id()
    );

    let rename = commit(
        &mut document,
        &group.id,
        Edit::Rename {
            name: "Group & <Blue>".into(),
        },
    );
    let movement = document.selection_patch(SelectionEdit::Move {
        moves: vec![SelectionMove {
            target: inner_target.clone(),
            layer: nested.layers[1].key.to_opaque_id(),
        }],
        delta: 0.,
    });
    let moved = document
        .submit(ProjectOperation::Selection(movement))
        .unwrap()
        .unwrap();
    let start = commit(
        &mut document,
        &child.id,
        Edit::SetStart {
            beats: 0.5,
            time_base: Base::Frame,
        },
    );
    let edited = document.object_properties_targets();
    assert_eq!(edited[0], *outer);
    assert_eq!(edited[1].id, group.id);
    assert_eq!(edited[1].name, "Group & <Blue>");
    assert_eq!(edited[2].id, child.id);
    assert_eq!(
        edited[2].start,
        ObjectTime {
            beats: 0.5,
            time_base: Base::Frame
        }
    );
    assert_eq!(
        document.keyed_score_timeline()[0].layers[0].objects[1].layers[1].objects[0]
            .key
            .to_opaque_id(),
        child.id,
    );
    let edited_xml = save(&document);
    let edited_csd = document.to_csd().unwrap();
    assert!(edited_xml.contains("<frameNumber>22050</frameNumber>"));
    assert!(edited_xml.contains("Group &amp; &lt;Blue&gt;"));
    assert!(!edited_xml.contains(&group.id));
    assert_ne!(edited_csd, initial_csd);

    let snapshot = document.history_state();
    let redo_start = document.replay(&start.inverse).unwrap();
    let redo_move = document.replay(&moved.inverse).unwrap();
    let redo_rename = document.replay(&rename.inverse).unwrap();
    assert_eq!(document.history_state(), initial_state);
    assert_eq!(document.object_properties_targets(), properties);
    assert_eq!(save(&document), initial_xml);
    assert_eq!(document.to_csd().unwrap(), initial_csd);
    for redo in [redo_rename, redo_move, redo_start] {
        document.replay(&redo.inverse).unwrap();
    }
    assert_eq!(document.history_state(), snapshot);
    assert_eq!(document.object_properties_targets(), edited);
    assert_eq!(save(&document), edited_xml);
    assert_eq!(document.to_csd().unwrap(), edited_csd);

    let reloaded = load(&edited_xml);
    assert_eq!(save(&reloaded), edited_xml);
    assert_eq!(reloaded.to_csd().unwrap(), edited_csd);
    let reloaded_properties = reloaded.object_properties_targets();
    assert_ne!(reloaded_properties[2].id, child.id);
    assert_eq!(reloaded_properties[2].start, edited[2].start);
}

#[test]
fn repeat_settings_preserve_authored_units_and_dormant_points() {
    let mut document = load(XML);
    let properties = document.object_properties_targets();
    let child = &properties[2].id;
    let start_xml = save(&document);
    let initial_csd = document.to_csd().unwrap();
    let duration = commit(
        &mut document,
        child,
        Edit::SetDuration {
            beats: 2.,
            time_base: Base::Seconds,
        },
    );
    assert_eq!(document.to_csd().unwrap(), initial_csd);
    assert_eq!(
        document
            .object_properties(child)
            .unwrap()
            .duration
            .time_base,
        Base::Seconds
    );
    let repeat = commit(
        &mut document,
        child,
        Edit::SetTimeBehavior {
            behavior: TimeBehavior::Repeat,
        },
    );
    let enable = commit(&mut document, child, Edit::EnableRepeatPoint);
    let properties = document.object_properties(child).unwrap();
    assert_eq!(properties.repeat_point, Some(properties.duration));
    assert!(
        submit(&mut document, child, Edit::EnableRepeatPoint)
            .unwrap()
            .is_none()
    );
    let point = commit(
        &mut document,
        child,
        Edit::SetRepeatPoint {
            beats: 0.5,
            time_base: Base::Bbst,
        },
    );
    let point_time = Some(ObjectTime {
        beats: 0.5,
        time_base: Base::Bbst,
    });
    assert_eq!(
        document.object_properties(child).unwrap().repeat_point,
        point_time
    );
    assert_ne!(document.to_csd().unwrap(), initial_csd);

    let none = commit(
        &mut document,
        child,
        Edit::SetTimeBehavior {
            behavior: TimeBehavior::None,
        },
    );
    assert_eq!(
        document.object_properties(child).unwrap().repeat_point,
        point_time
    );
    assert_eq!(
        submit(&mut document, child, Edit::DisableRepeatPoint).unwrap_err(),
        EditError::RepeatPointUnavailable,
    );
    let reloaded = load(&save(&document));
    let reloaded_child = &reloaded.object_properties_targets()[2];
    assert_eq!(reloaded_child.repeat_point, point_time);
    assert_eq!(reloaded_child.time_behavior, TimeBehavior::None);
    document.replay(&none.inverse).unwrap();
    let disable = commit(&mut document, child, Edit::DisableRepeatPoint);
    assert_eq!(
        document.object_properties(child).unwrap().repeat_point,
        None
    );
    document.replay(&disable.inverse).unwrap();
    for change in [point, enable, repeat, duration] {
        document.replay(&change.inverse).unwrap();
    }
    assert_eq!(save(&document), start_xml);
    assert_eq!(document.to_csd().unwrap(), initial_csd);
}

#[test]
fn properties_reject_stale_wrong_or_unsupported_edits_and_preserve_redo() {
    let xml = XML
        .replace(
            "<name>Sine Phrase</name>",
            "<backgroundColor>66051</backgroundColor><name>Sine Phrase</name>",
        )
        .replace(
            "      </soundLayer>\n    </soundObject>",
            r#"        <soundObject type="blue.soundObject.FrozenSoundObject"><name>Frozen</name></soundObject>
      </soundLayer>
    </soundObject>"#,
        );
    let mut document = load(&xml);
    let targets = document.object_properties_targets();
    assert_eq!(targets.len(), 3);
    let id = &targets[0].id;
    let original_xml = save(&document);
    let original_state = document.history_state();
    let stale = document.object_properties_patch(
        id.clone(),
        Edit::Rename {
            name: targets[0].name.clone(),
        },
    );
    let foreign = load(XML).object_properties_patch(
        id.clone(),
        Edit::Rename {
            name: "Foreign".into(),
        },
    );

    let change = commit(&mut document, id, Edit::SetColor { color: 0xff12_3456 });
    assert_eq!(
        document.object_properties(id).unwrap().background_color,
        0xff12_3456_u32 as i32
    );
    let redo = document.replay(&change.inverse).unwrap();
    let frozen = document.keyed_score_timeline()[0].layers[0].objects[2]
        .key
        .to_opaque_id();
    assert_eq!(
        document.object_properties(&frozen).unwrap_err(),
        EditError::UnsupportedObjectProperties
    );

    let revision = document.revision();
    for (patch, expected) in [
        (stale, EditError::StaleRevision),
        (foreign, EditError::WrongDocument),
    ] {
        assert_eq!(
            document
                .submit(ProjectOperation::ObjectProperties(patch))
                .unwrap_err(),
            expected
        );
    }
    for (target, edit, expected) in [
        (
            id,
            Edit::SetColor { color: i64::MAX },
            EditError::InvalidObjectColor,
        ),
        (
            id,
            Edit::Rename {
                name: "\u{0}".into(),
            },
            EditError::InvalidProjectText,
        ),
        (
            id,
            Edit::SetStart {
                beats: -1.,
                time_base: Base::Beats,
            },
            EditError::InvalidObjectTime,
        ),
        (
            id,
            Edit::SetDuration {
                beats: 1e-8,
                time_base: Base::Frame,
            },
            EditError::InvalidObjectTime,
        ),
        (
            &frozen,
            Edit::Rename {
                name: "unsupported".into(),
            },
            EditError::UnsupportedObjectProperties,
        ),
    ] {
        assert_eq!(submit(&mut document, target, edit).unwrap_err(), expected);
    }
    assert!(
        submit(&mut document, id, Edit::SetColor { color: 0xff01_0203 })
            .unwrap()
            .is_none()
    );
    assert_eq!(document.revision(), revision);
    assert_eq!(document.history_state(), original_state);
    assert_eq!(save(&document), original_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(
        document.object_properties(id).unwrap().background_color,
        0xff12_3456_u32 as i32
    );
}

#[test]
fn inspector_parses_and_formats_local_timing_in_each_base() {
    let xml = XML.replacen("<score>", r#"<score>
        <timeContext><meterMap>
          <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>3</numBeats><beatLength>8</beatLength></meter></measureMeterPair>
          <measureMeterPair><measureNumber>2</measureNumber><meter><numBeats>4</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
        </meterMap></timeContext>
        <timeState version="2"><smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>"#, 1);
    let document = load(&xml);
    let transport = document.transport().unwrap();
    for (base, value, duration, label) in [
        (Base::Beats, 2.5, false, "2.5"),
        (Base::Bbt, 2.5, false, "2.2.0"),
        (Base::Bbt, 2.5, true, "1.2.0"),
        (Base::Bbst, 2.75, false, "2.2.2.0"),
        (Base::Bbst, 2.75, true, "1.2.2.0"),
        (Base::Bbf, 2.75, false, "2.2.25"),
        (Base::Bbf, 2.75, true, "1.2.50"),
        (Base::Time, 2.5, false, "0:00:02.500"),
        (Base::Seconds, 2.5, true, "2.5"),
        (Base::Frame, 2.5, false, "110250"),
        (Base::Smpte, 60.06, false, "00:01:00;02"),
    ] {
        assert_eq!(
            transport.format_object_time(value, base, duration).unwrap(),
            label
        );
        let beats = transport.parse_object_time(label, base, duration).unwrap();
        assert!((beats - value).abs() < 1e-12, "{label} resolved to {beats}");
    }
    assert_eq!(
        transport.format_object_time(0., Base::Bbt, true).unwrap(),
        "0.0.0"
    );
    for (base, text) in [
        (Base::Beats, "NaN"),
        (Base::Bbt, "0.1.0"),
        (Base::Bbst, "1.2.5.0"),
        (Base::Bbf, "1.4.25"),
        (Base::Time, "1:00:61.250"),
        (Base::Time, "1:.5"),
        (Base::Time, "1:03."),
        (Base::Time, "1:000"),
        (Base::Time, "1 : 02:03"),
        (Base::Smpte, "00:01:00;00"),
        (Base::Smpte, "00:01:00:02"),
        (Base::Frame, "0.5"),
    ] {
        assert_eq!(
            transport.parse_object_time(text, base, false).unwrap_err(),
            EditError::InvalidObjectTime
        );
    }
}

#[test]
fn properties_wire_rejects_positional_fields_and_private_restore() {
    let document = load(XML);
    let id = document.object_properties_targets().remove(0).id;
    let patch = document.object_properties_patch(
        id,
        Edit::SetStart {
            beats: 2.,
            time_base: Base::Bbt,
        },
    );
    let envelope = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        envelope["op"],
        json!({ "type": "setStart", "beats": 2., "timeBase": "BBT" })
    );
    assert_eq!(
        serde_json::from_value::<ObjectPropertiesPatch>(envelope.clone()).unwrap(),
        patch
    );
    for op in [
        json!(["setStart", 2., "BBT"]),
        json!({ "type": "setStart", "beats": 2., "timeBase": "UNKNOWN" }),
        json!({ "type": "enableRepeatPoint", "unexpected": 1 }),
        json!({ "type": "setTimeBehavior", "behavior": {"REPEAT": null} }),
        json!({ "type": "setDuration", "beats": 1, "timeBase": {"BBT": null} }),
        json!({ "type": "restore" }),
    ] {
        let mut invalid = envelope.clone();
        invalid["op"] = op;
        assert!(serde_json::from_value::<ObjectPropertiesPatch>(invalid).is_err());
    }
    assert!(
        serde_json::from_value::<ObjectPropertiesPatch>(json!([
            envelope["document"],
            envelope["revision"],
            envelope["target"],
            envelope["op"],
        ]))
        .is_err()
    );
}

#[test]
fn a_typed_smpte_frame_survives_the_millisecond_xml_coordinate() {
    let mut doc = load(XML);
    let id = doc.object_properties_targets()[0].id.clone();
    let label = "00:00:00:02";
    let transport = doc.transport().unwrap();
    let beats = transport
        .parse_object_time(label, Base::Smpte, false)
        .unwrap();
    commit(
        &mut doc,
        &id,
        Edit::SetStart {
            beats,
            time_base: Base::Smpte,
        },
    );
    let restored = load(&save(&doc));
    let start = restored.object_properties_targets()[0].start;
    assert_eq!(start.time_base, Base::Time);
    assert_eq!(
        restored
            .transport()
            .unwrap()
            .format_object_time(start.beats, Base::Smpte, false)
            .unwrap(),
        label
    );
}
