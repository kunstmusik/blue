use blue_data::project::{
    MARKER_SNAP_VALUES, MarkerEdit, MarkerPatch, MarkerState, ProjectDocument, ProjectOperation,
};

const MARKERS: &str = r#"<markersList>
    <marker name="Later" time="8"/>
    <marker name="Same"><time type="SECONDS"><totalSeconds>1.25</totalSeconds></time></marker>
    <marker name="Same"><time type="BBT"><bar>1</bar><beat>1</beat><ticks>1920</ticks></time></marker>
    <marker name="Retained"><time type="BBT"><bar>1</bar><beat>8</beat><ticks>0</ticks></time></marker>
</markersList>"#;

fn load(xml: &str, namespace: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "markers.blue", namespace);
    assert!(report.ok, "{report:?}");
    doc
}

fn fixture(display: &str) -> ProjectDocument {
    let xml = include_str!("../../../fixtures/targets.blue").replacen(
        "<score>",
        &format!(
            r#"{MARKERS}<score>
                <timeContext><tempoMap><enabled>true</enabled>
                    <tempoPoint beat="0" tempo="120"/>
                </tempoMap></timeContext>
                <timeState version="2"><timeDisplay>{display}</timeDisplay>
                    <markersRowVisible>false</markersRowVisible>
                </timeState>"#
        ),
        1,
    );
    load(&xml, "fixture")
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn edit(state: &MarkerState, op: MarkerEdit) -> ProjectOperation {
    ProjectOperation::Marker(MarkerPatch {
        document: state.document.clone(),
        revision: state.revision,
        op,
    })
}

#[test]
fn move_retains_the_authored_time_base_and_replays_the_exact_coordinate() {
    let mut doc = fixture("BEATS");
    let original = save(&doc);
    let runtime = doc.to_csd().unwrap();
    let start = doc.marker_state().unwrap();
    assert_eq!(start.markers.len(), 4);
    assert_eq!(start.markers[0].beat, Some(8.));
    assert_eq!(start.markers[1].beat, Some(2.5));
    assert_eq!(start.markers[2].beat, Some(2.));
    assert_eq!(start.markers[3].beat, None);

    let moved_seconds = doc
        .submit(edit(
            &start,
            MarkerEdit::Move {
                source_index: 1,
                beat: 3.5,
            },
        ))
        .unwrap()
        .unwrap();
    let seconds_xml = save(&doc);
    assert!(seconds_xml.contains("<totalSeconds>1.75</totalSeconds>"));
    let projection = doc.marker_state().unwrap();
    assert_eq!(projection.markers[1].beat, Some(3.5));
    assert_eq!(projection.markers[0], start.markers[0]);
    assert_eq!(projection.markers[2..], start.markers[2..]);

    // This equivalent beat must not normalize the original authored tick tuple.
    assert!(
        doc.submit(edit(
            &projection,
            MarkerEdit::Move {
                source_index: 2,
                beat: 2.,
            },
        ))
        .unwrap()
        .is_none()
    );
    assert_eq!(save(&doc), seconds_xml);
    let moved_ticks = doc
        .submit(edit(
            &projection,
            MarkerEdit::Move {
                source_index: 2,
                beat: 1.125,
            },
        ))
        .unwrap()
        .unwrap();
    let after = save(&doc);
    assert!(after.contains("<ticks>120</ticks>"));
    assert_eq!(doc.marker_state().unwrap().markers[2].beat, Some(1.125));

    let redo_ticks = doc.replay(&moved_ticks.inverse).unwrap();
    assert_eq!(save(&doc), seconds_xml);
    assert!(save(&doc).contains("<ticks>1920</ticks>"));
    let redo_seconds = doc.replay(&moved_seconds.inverse).unwrap();
    assert_eq!(save(&doc), original);
    doc.replay(&redo_seconds.inverse).unwrap();
    doc.replay(&redo_ticks.inverse).unwrap();
    assert_eq!(save(&doc), after);
    assert_eq!(doc.to_csd().unwrap(), runtime);
    assert_eq!(save(&load(&after, "reopen")), after);
}

#[test]
fn add_rename_remove_and_replay_preserve_list_order() {
    let mut doc = fixture("SMPTE");
    let before = save(&doc);
    let start = doc.marker_state().unwrap();
    let add = doc
        .submit(edit(
            &start,
            MarkerEdit::Add {
                beat: 1.125,
                name: None,
            },
        ))
        .unwrap()
        .unwrap();
    let after_add = save(&doc);
    assert!(after_add.contains("<time type=\"TIME\">"));
    assert!(after_add.contains("<milliseconds>563</milliseconds>"));
    let added = doc.marker_state().unwrap();
    assert_eq!(added.markers[..4], start.markers);
    assert_eq!(added.markers[4].name, "Marker 5");
    assert_eq!(added.markers[4].source_index, 4);

    let name = "A<&\"\t\nphrase";
    let rename = doc
        .submit(edit(
            &added,
            MarkerEdit::Rename {
                source_index: 2,
                name: name.into(),
            },
        ))
        .unwrap()
        .unwrap();
    let renamed = doc.marker_state().unwrap();
    assert_eq!(renamed.markers[1], added.markers[1]);
    assert_eq!(renamed.markers[2].name, name);
    assert_eq!(renamed.markers[2].beat, added.markers[2].beat);
    let before_remove = save(&doc);
    assert!(before_remove.contains("A&lt;&amp;&quot;&#9;&#10;phrase"));
    let remove = doc
        .submit(edit(&renamed, MarkerEdit::Remove { source_index: 2 }))
        .unwrap()
        .unwrap();
    let removed = doc.marker_state().unwrap();
    assert_eq!(removed.markers[2].name, "Retained");
    assert_eq!(removed.markers[2].beat, None);
    assert_eq!(removed.markers[2].source_index, 2);
    assert_eq!(removed.markers[3].name, "Marker 5");
    let after_remove = save(&doc);

    let restore_remove = doc.replay(&remove.inverse).unwrap();
    assert_eq!(save(&doc), before_remove);
    let restore_rename = doc.replay(&rename.inverse).unwrap();
    assert_eq!(save(&doc), after_add);
    let restore_add = doc.replay(&add.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&restore_add.inverse).unwrap();
    doc.replay(&restore_rename.inverse).unwrap();
    doc.replay(&restore_remove.inverse).unwrap();
    assert_eq!(save(&doc), after_remove);
    let reopened = load(&before_remove, "escaped");
    assert_eq!(reopened.marker_state().unwrap().markers[2].name, name);
    assert_eq!(save(&load(&after_remove, "edited")), after_remove);
}

#[test]
fn every_snap_value_and_marker_visibility_round_trip_as_project_state() {
    let mut doc = fixture("BEATS");
    let original = save(&doc);
    let initial = doc.marker_state().unwrap();
    assert!(!initial.snap_enabled);
    assert_eq!(initial.snap_value, "BEAT");
    assert!(!initial.markers_visible);
    for &value in MARKER_SNAP_VALUES {
        let state = doc.marker_state().unwrap();
        let change = doc
            .submit(edit(
                &state,
                MarkerEdit::SetSnapValue {
                    value: value.into(),
                },
            ))
            .unwrap();
        if value == "BEAT" {
            assert!(change.is_none());
            assert_eq!(doc.marker_state().unwrap(), state);
            continue;
        }
        let change = change.unwrap();
        let saved = save(&doc);
        let reopened = load(&saved, "snap").marker_state().unwrap();
        assert_eq!(reopened.snap_value, value);
        assert!(!reopened.snap_enabled);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(save(&doc), original);
        let undo = doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), saved);
        doc.replay(&undo.inverse).unwrap();
    }
    let enable = doc
        .submit(edit(
            &doc.marker_state().unwrap(),
            MarkerEdit::SetSnapEnabled { enabled: true },
        ))
        .unwrap()
        .unwrap();
    assert_eq!(doc.transport().unwrap().snap_beat(1.7), 2.);
    let visible = doc
        .submit(edit(
            &doc.marker_state().unwrap(),
            MarkerEdit::SetMarkersVisible { visible: true },
        ))
        .unwrap()
        .unwrap();
    let saved = save(&doc);
    let reopened = load(&saved, "visible").marker_state().unwrap();
    assert!(reopened.snap_enabled);
    assert!(reopened.markers_visible);
    assert_eq!(reopened.markers, initial.markers);
    let redo_visible = doc.replay(&visible.inverse).unwrap();
    let redo_enable = doc.replay(&enable.inverse).unwrap();
    assert_eq!(save(&doc), original);
    assert_eq!(doc.transport().unwrap().snap_beat(1.7), 1.7);
    doc.replay(&redo_enable.inverse).unwrap();
    doc.replay(&redo_visible.inverse).unwrap();
    assert_eq!(save(&doc), saved);
}

#[test]
fn rejected_marker_edits_leave_the_revision_and_xml_unchanged() {
    let mut doc = fixture("BEATS");
    let stale = doc.marker_state().unwrap();
    let foreign = fixture("BEATS").marker_state().unwrap();
    doc.submit(edit(
        &stale,
        MarkerEdit::SetMarkersVisible { visible: true },
    ))
    .unwrap()
    .unwrap();
    let current = doc.marker_state().unwrap();
    let before = save(&doc);
    let invalid = [
        edit(&stale, MarkerEdit::Remove { source_index: 0 }),
        edit(&foreign, MarkerEdit::Remove { source_index: 0 }),
        edit(&current, MarkerEdit::Remove { source_index: 4 }),
        edit(
            &current,
            MarkerEdit::Rename {
                source_index: 2,
                name: "invalid\0".into(),
            },
        ),
        edit(
            &current,
            MarkerEdit::Add {
                beat: 1.,
                name: Some("invalid\0".into()),
            },
        ),
        edit(
            &current,
            MarkerEdit::SetSnapValue {
                value: "<snap>".into(),
            },
        ),
    ];
    for patch in
        invalid
            .into_iter()
            .chain(
                [f64::NAN, f64::INFINITY, -1., f64::MAX]
                    .into_iter()
                    .map(|beat| {
                        edit(
                            &current,
                            MarkerEdit::Move {
                                source_index: 0,
                                beat,
                            },
                        )
                    }),
            )
    {
        assert!(doc.submit(patch).is_err());
        assert_eq!(doc.marker_state().unwrap(), current);
        assert_eq!(save(&doc), before);
    }
}

#[test]
fn marker_wire_requires_named_fields_and_rejects_history_only_operations() {
    let valid = r#"{"document":"a","revision":1,"op":{"type":"move","sourceIndex":2,"beat":3}}"#;
    let patch: MarkerPatch = serde_json::from_str(valid).unwrap();
    assert_eq!(
        patch.op,
        MarkerEdit::Move {
            source_index: 2,
            beat: 3.,
        }
    );
    assert_eq!(
        serde_json::from_str::<MarkerPatch>(&serde_json::to_string(&patch).unwrap()).unwrap(),
        patch
    );
    for invalid in [
        r#"["a",1,{"type":"remove","sourceIndex":2}]"#,
        r#"{"document":"a","revision":1,"op":["remove",2]}"#,
        r#"{"document":"a","revision":1,"op":{"type":"restore","sourceIndex":2}}"#,
        r#"{"document":"a","revision":1,"op":{"type":"remove","source_index":2}}"#,
        r#"{"document":"a","revision":1,"op":{"type":"remove","sourceIndex":2,"name":"x"}}"#,
        r#"{"document":"a","revision":1,"op":{"type":"remove","sourceIndex":-1}}"#,
        r#"{"document":"a","revision":1,"op":{"type":"move","sourceIndex":2}}"#,
        r#"{"document":"a","revision":1,"op":{"type":"remove","sourceIndex":2},"extra":true}"#,
    ] {
        assert!(
            serde_json::from_str::<MarkerPatch>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn explicit_marker_time_base_keeps_history_and_round_trips() {
    use blue_data::project::ObjectTimeBase;

    let mut doc = fixture("BEATS");
    let before = save(&doc);
    let start = doc.marker_state().unwrap();
    assert_eq!(start.markers[1].time_base, ObjectTimeBase::Seconds);
    let change = doc
        .submit(edit(
            &start,
            MarkerEdit::SetTime {
                source_index: 1,
                beat: 2.5,
                time_base: ObjectTimeBase::Bbst,
            },
        ))
        .unwrap()
        .unwrap();
    let after = save(&doc);
    let state = doc.marker_state().unwrap();
    assert_eq!(state.markers[1].beat, Some(2.5));
    assert_eq!(state.markers[1].time_base, ObjectTimeBase::Bbst);
    assert_eq!(state.markers[2..], start.markers[2..]);
    assert_eq!(save(&load(&after, "formatted-marker")), after);
    assert!(
        doc.submit(edit(
            &state,
            MarkerEdit::SetTime {
                source_index: 1,
                beat: 2.5,
                time_base: ObjectTimeBase::Bbst,
            }
        ))
        .unwrap()
        .is_none()
    );
    for beat in [-1., f64::INFINITY, f64::NAN] {
        assert!(
            doc.submit(edit(
                &state,
                MarkerEdit::SetTime {
                    source_index: 1,
                    beat,
                    time_base: ObjectTimeBase::Bbst,
                }
            ))
            .is_err()
        );
    }
    assert_eq!(doc.marker_state().unwrap(), state);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn smpte_marker_text_stays_in_the_typed_frame_on_reload() {
    use blue_data::project::ObjectTimeBase;

    let mut doc = fixture("BEATS");
    let state = doc.marker_state().unwrap();
    let beat = doc
        .transport()
        .unwrap()
        .parse_marker_time("00:00:00:02", ObjectTimeBase::Smpte)
        .unwrap();
    doc.submit(edit(
        &state,
        MarkerEdit::SetTime {
            source_index: 0,
            beat,
            time_base: ObjectTimeBase::Smpte,
        },
    ))
    .unwrap()
    .unwrap();
    let marker = &doc.marker_state().unwrap().markers[0];
    assert_eq!(marker.time_base, ObjectTimeBase::Time);
    assert_eq!(marker.beat, Some(0.168));
    assert!(save(&doc).contains("<milliseconds>84</milliseconds>"));
    let reopened = load(&save(&doc), "reopened");
    let beat = reopened.marker_state().unwrap().markers[0].beat.unwrap();
    assert_eq!(beat, 0.168);
    let transport = reopened.transport().unwrap();
    assert_eq!(
        transport
            .smpte_at(transport.project_seconds_at(beat))
            .unwrap(),
        "00:00:00:02"
    );
}

#[test]
fn smpte_marker_exact_milliseconds_survive_delayed_tempo_map_round_trip() {
    use blue_data::project::ObjectTimeBase::Smpte;
    for (rate, label, ms, curve) in [
        (25, "00:00:00:01", 40, "LINEAR"),
        (60, "00:00:00:03", 50, "CONSTANT"),
    ] {
        let xml=include_str!("../../../fixtures/targets.blue").replacen("<score>",&format!(r#"
          <markersList><marker name="Opening" time="2"/></markersList>
          <score><timeContext><tempoMap><enabled>true</enabled>
          <tempoPoint beat="2" tempo="60" curve="{curve}"/>
          <tempoPoint beat="6" tempo="120" curve="CONSTANT"/>
          </tempoMap></timeContext><timeState version="2"><smpteFrameRate>{rate}</smpteFrameRate></timeState>"#),1);
        let mut doc = load(&xml, "delayed");
        let t = doc.transport().unwrap();
        let beat = t.parse_marker_time(label, Smpte).unwrap();
        let patch = edit(
            &doc.marker_state().unwrap(),
            MarkerEdit::SetTime {
                source_index: 0,
                beat,
                time_base: Smpte,
            },
        );
        doc.submit(patch).unwrap().unwrap();
        let xml = save(&doc);
        assert!(xml.contains(&format!("<milliseconds>{ms}</milliseconds>")));
        let restored = load(&xml, "restored");
        let t = restored.transport().unwrap();
        let beat = restored.marker_state().unwrap().markers[0].beat.unwrap();
        assert_eq!(t.format_object_time(beat, Smpte, false).unwrap(), label);
        assert_ne!(
            t.format_object_time(beat - 1e-7, Smpte, false).unwrap(),
            label
        );
    }
}
