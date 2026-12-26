use blue_data::{
    project::{
        ChangeKind, EditError, ObjectTimeBase, ProjectDocument, ProjectOperation,
        ProjectPropertiesEdit, ScoreTimingEdit, ScoreTimingPatch,
    },
    time::{Curve, MeterChange, TempoPoint},
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "timing.blue", "timing-authoring");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn attach_phrase(start: &str, duration: &str, repeat: &str) -> String {
    let object = format!(
        r#"<soundObject type="blue.soundObject.GenericScore">
             <name>Timing test phrase</name>{start}{duration}{repeat}
             <timeBehavior>2</timeBehavior><score>i1 0 1 220 0.1</score>
           </soundObject>"#,
    );
    XML.replacen("</soundLayer>", &format!("{object}</soundLayer>"), 1)
}

fn placement(doc: &ProjectDocument) -> blue_data::project::ObjectProperties {
    doc.object_properties_targets()
        .into_iter()
        .find(|object| object.name == "Timing test phrase")
        .unwrap()
}

fn meter(bar: u32, numerator: u32, denominator: u32) -> MeterChange {
    MeterChange {
        bar,
        numerator,
        denominator,
    }
}

fn tempo(beat: f64, bpm: f64, curve: Curve) -> TempoPoint {
    TempoPoint { beat, bpm, curve }
}

fn apply(doc: &mut ProjectDocument, edit: ScoreTimingEdit) -> blue_data::project::ProjectChange {
    // Showing or hiding a row makes no sound. The rest is unclassified.
    let expected = matches!(
        edit,
        ScoreTimingEdit::SetRuler { .. }
            | ScoreTimingEdit::SetSmpteFormat { .. }
            | ScoreTimingEdit::SetTempoVisible { .. }
            | ScoreTimingEdit::SetTempoRowVisible { .. }
            | ScoreTimingEdit::SetMeterVisible { .. }
    )
    .then_some(blue_data::project::LiveEdit::Stored);
    let patch = doc.score_timing_patch(edit);
    doc.validate_score_timing(&patch).unwrap();
    let change = doc
        .submit(ProjectOperation::ScoreTiming(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::ScoreTiming);
    assert_eq!(change.inverse.live_edit(), expected);
    change
}

fn reject(doc: &mut ProjectDocument, patch: ScoreTimingPatch, expected: EditError) {
    let original = save(doc);
    let revision = doc.revision();
    let state = doc.history_state();
    assert_eq!(doc.validate_score_timing(&patch), Err(expected));
    assert_eq!(
        doc.submit(ProjectOperation::ScoreTiming(patch))
            .unwrap_err(),
        expected
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(save(doc), original);
}

#[test]
fn tempo_curves_change_performed_time_and_replay_the_exact_map() {
    let mut doc = load(XML);
    let original = doc.score_timing().unwrap();
    let points = vec![
        tempo(0., 60., Curve::Linear),
        tempo(4., 120., Curve::Constant),
        tempo(8., 90., Curve::Constant),
    ];
    apply(
        &mut doc,
        ScoreTimingEdit::ReplaceTempo {
            points: points.clone(),
        },
    );
    assert!(!doc.score_timing().unwrap().tempo_enabled);
    assert_eq!(doc.transport().unwrap().project_seconds_at(4.), 4.);
    let saved_before_enable = save(&doc);
    let before_enable = doc.history_state();
    let change = apply(&mut doc, ScoreTimingEdit::SetTempoEnabled { enabled: true });
    let transport = doc.transport().unwrap();
    assert_eq!(transport.project_seconds_at(4.), 3.);
    assert_eq!(transport.project_seconds_at(8.), 5.);
    assert_eq!(transport.project_beat_at(3.), 4.);
    let csd = doc.to_disk_csd().unwrap();
    assert!(
        csd.contains("t 0 60.0 4.0 120.0 8.0 120.0 8.0 90.0"),
        "{csd}"
    );
    let authored = save(&doc);
    let reopened = load(&authored);
    assert_eq!(reopened.score_timing().unwrap().tempo_points, points);
    assert_eq!(reopened.to_disk_csd().unwrap(), csd);
    assert_eq!(reopened.transport().unwrap().project_seconds_at(4.), 3.);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), before_enable);
    assert_eq!(save(&doc), saved_before_enable);
    assert_eq!(
        doc.score_timing().unwrap().tempo_enabled,
        original.tempo_enabled
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
}

#[test]
fn meter_change_canonicalizes_three_beats_as_one_bar_in_three_four() {
    let input = attach_phrase(
        "<startTime>0</startTime>",
        r#"<subjectiveDuration type="BBT"><bars>0</bars><beats>3</beats><ticks>0</ticks></subjectiveDuration>"#,
        r#"<repeatPoint type="BBT"><bars>0</bars><beats>3</beats><ticks>0</ticks></repeatPoint>"#,
    );
    let mut doc = load(&input);
    let original = save(&doc);
    let change = apply(
        &mut doc,
        ScoreTimingEdit::ReplaceMeters {
            entries: vec![meter(1, 3, 4)],
        },
    );
    let saved = save(&doc);
    assert_eq!(saved.matches("<bars>1</bars>").count(), 2, "{saved}");
    let reopened = load(&saved);
    assert_eq!(placement(&reopened).duration.beats, 3.);
    assert_eq!(placement(&reopened).repeat_point.unwrap().beats, 3.);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
}

#[test]
fn meter_reencodes_nested_musical_placements_without_changing_beats_or_keys() {
    let input = attach_phrase(
        r#"<startTime type="BBT"><bar>2</bar><beat>2</beat><ticks>0</ticks></startTime>"#,
        r#"<subjectiveDuration type="BBST"><bars>1</bars><beats>0</beats><sixteenth>0</sixteenth><ticks>0</ticks></subjectiveDuration>"#,
        r#"<repeatPoint type="BBF"><bars>1</bars><beats>1</beats><fraction>0</fraction></repeatPoint>"#,
    );
    let mut doc = load(&input);
    let original = save(&doc);
    let before = placement(&doc);
    assert_eq!(before.start.beats, 5.);
    assert_eq!(before.duration.beats, 4.);
    assert_eq!(before.repeat_point.unwrap().beats, 5.);
    let before_state = doc.history_state();
    let timeline = doc.keyed_score_timeline();
    let change = apply(
        &mut doc,
        ScoreTimingEdit::ReplaceMeters {
            entries: vec![meter(1, 3, 4), meter(3, 5, 8)],
        },
    );
    let after = placement(&doc);
    assert_eq!(after, before);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    let transport = doc.transport().unwrap();
    assert_eq!(transport.ruler_meters()[1].1, 6.);
    assert_eq!(transport.musical_position(5.).unwrap().bbt, (2, 3, 0));
    let authored = save(&doc);
    assert!(
        authored.contains("<bar>2</bar>\n                <beat>3</beat>")
            || authored.contains("<beat>3</beat>")
    );
    assert_ne!(authored, original);
    let reopened = load(&authored);
    let resolved = placement(&reopened);
    assert_eq!(resolved.start, before.start);
    assert_eq!(resolved.duration, before.duration);
    assert_eq!(resolved.repeat_point, before.repeat_point);
    assert_eq!(save(&reopened), authored);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), before_state);
    assert_eq!(save(&doc), original);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
}

#[test]
fn invalid_meter_and_stale_commands_leave_existing_redo_available() {
    let input = attach_phrase(
        r#"<startTime type="BBF"><bar>1</bar><beat>1</beat><fraction>1</fraction></startTime>"#,
        "<subjectiveDuration>1</subjectiveDuration>",
        "",
    );
    let mut doc = load(&input);
    let stale = doc.score_timing_patch(ScoreTimingEdit::SetMeterVisible { visible: false });
    let changed = apply(&mut doc, ScoreTimingEdit::SetTempoVisible { visible: true });
    let redo = doc.replay(&changed.inverse).unwrap();
    reject(&mut doc, stale, EditError::StaleRevision);
    for (edit, error) in [
        (
            ScoreTimingEdit::ReplaceMeters {
                entries: vec![meter(2, 3, 4)],
            },
            EditError::InvalidMeterMap,
        ),
        (
            ScoreTimingEdit::ReplaceMeters {
                entries: vec![meter(1, 3, 3)],
            },
            EditError::TimingCoordinate,
        ),
        (
            ScoreTimingEdit::ReplaceTempo {
                points: vec![tempo(1., 60., Curve::Linear)],
            },
            EditError::InvalidTempoMap,
        ),
    ] {
        let patch = doc.score_timing_patch(edit);
        reject(&mut doc, patch, error);
    }
    let view = doc.score_timing().unwrap();
    let no_op = doc.score_timing_patch(ScoreTimingEdit::ReplaceMeters {
        entries: view.meters,
    });
    assert!(
        doc.submit(ProjectOperation::ScoreTiming(no_op))
            .unwrap()
            .is_none()
    );
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.score_timing().unwrap().tempo_visible);
}

#[test]
fn sample_rate_and_tempo_updates_recompute_frame_coordinates_without_rewriting_them() {
    let input = attach_phrase(
        r#"<startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>"#,
        r#"<subjectiveDuration type="FRAME"><frameCount>88200</frameCount></subjectiveDuration>"#,
        "",
    );
    let mut doc = load(&input);
    let before = placement(&doc);
    assert_eq!((before.start.beats, before.duration.beats), (1., 2.));
    apply(
        &mut doc,
        ScoreTimingEdit::ReplaceTempo {
            points: vec![tempo(0., 120., Curve::Constant)],
        },
    );
    apply(&mut doc, ScoreTimingEdit::SetTempoEnabled { enabled: true });
    let doubled = placement(&doc);
    assert_eq!((doubled.start.beats, doubled.duration.beats), (2., 4.));
    let original = save(&doc);
    let properties = doc.project_properties_patch(ProjectPropertiesEdit {
        sample_rate: Some("88200.0".into()),
        ..Default::default()
    });
    doc.validate_project_properties(&properties).unwrap();
    let rate = doc
        .submit(ProjectOperation::ProjectProperties(properties))
        .unwrap()
        .unwrap();
    let after_rate = placement(&doc);
    assert_eq!(after_rate.id, doubled.id);
    assert_eq!(
        (after_rate.start.beats, after_rate.duration.beats),
        (1., 2.)
    );
    assert_eq!(after_rate.start.time_base, ObjectTimeBase::Frame);
    assert_eq!(after_rate.duration.time_base, ObjectTimeBase::Frame);
    let authored = save(&doc);
    assert!(authored.contains("<frameNumber>44100</frameNumber>"));
    assert!(authored.contains("<frameCount>88200</frameCount>"));
    let reopened = load(&authored);
    let resolved = placement(&reopened);
    assert_eq!(resolved.start, after_rate.start);
    assert_eq!(resolved.duration, after_rate.duration);
    assert_eq!(doc.to_csd().unwrap(), reopened.to_csd().unwrap());
    let redo = doc.replay(&rate.inverse).unwrap();
    assert_eq!(save(&doc), original);
    assert_eq!(placement(&doc), doubled);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(placement(&doc), after_rate);
}

#[test]
fn timing_wire_commands_use_only_named_maps_and_entries() {
    let mut doc = load(XML);
    let patch = doc.score_timing_patch(ScoreTimingEdit::ReplaceMeters {
        entries: vec![meter(1, 7, 8), meter(3, 4, 4)],
    });
    let mut wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(wire["edit"]["type"], "replaceMeters");
    assert_eq!(
        serde_json::from_value::<ScoreTimingPatch>(wire.clone()).unwrap(),
        patch
    );
    wire["edit"]["entries"] = serde_json::json!([[1, 7, 8]]);
    assert!(serde_json::from_value::<ScoreTimingPatch>(wire).is_err());
    apply(
        &mut doc,
        ScoreTimingEdit::SetTempoRowVisible { visible: false },
    );
    assert!(!load(&save(&doc)).score_timing().unwrap().tempo_row_visible);
}

#[test]
fn meter_visibility_replays_without_changing_the_maps_or_placements() {
    let mut doc = load(XML);
    let timeline = doc.keyed_score_timeline();
    let mut expected = doc.score_timing().unwrap();
    expected.meter_visible = !expected.meter_visible;
    let original = save(&doc);
    let saved = doc.history_state();
    let change = apply(
        &mut doc,
        ScoreTimingEdit::SetMeterVisible {
            visible: expected.meter_visible,
        },
    );
    let edited = save(&doc);
    let changed = doc.history_state();
    assert_ne!(changed, saved);
    assert_eq!(doc.score_timing().unwrap(), expected);
    assert_eq!(load(&edited).score_timing().unwrap(), expected);
    assert_eq!(doc.keyed_score_timeline(), timeline);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(save(&doc), original);
    assert_eq!(doc.keyed_score_timeline(), timeline);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), changed);
    assert_eq!(save(&doc), edited);
    assert_eq!(doc.keyed_score_timeline(), timeline);
}

#[test]
fn smpte_ruler_edits_preserve_subframes_and_performance_across_reload_and_history() {
    let xml = XML
        .replacen(
            "<score>",
            r#"<markersList><marker name="Cut" time="0.012345"/></markersList><score>"#,
            1,
        )
        .replacen(
            "            <csoundBeats>0</csoundBeats>",
            "            <csoundBeats>0.012345</csoundBeats>",
            1,
        );
    let mut doc = load(&xml);
    apply(
        &mut doc,
        ScoreTimingEdit::ReplaceTempo {
            points: vec![
                tempo(0., 60., Curve::Linear),
                tempo(4., 120., Curve::Constant),
            ],
        },
    );
    apply(&mut doc, ScoreTimingEdit::SetTempoEnabled { enabled: true });
    let original = save(&doc);
    let objects = doc.object_properties_targets();
    let markers = doc.marker_state().unwrap().markers;
    let realtime = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    let edit = ScoreTimingEdit::SetRuler {
        primary: "SMPTE".into(),
        secondary: "BBT".into(),
        secondary_enabled: true,
        frame_rate: 59.94,
        drop_frame: true,
    };
    let change = apply(&mut doc, edit.clone());
    let authored = save(&doc);
    assert_eq!(objects, doc.object_properties_targets());
    assert_eq!(markers, doc.marker_state().unwrap().markers);
    let restored = load(&authored);
    assert_eq!(save(&restored), authored);
    assert_eq!(restored.to_csd().unwrap(), realtime);
    assert_eq!(restored.to_disk_csd().unwrap(), disk);
    let transport = restored.transport().unwrap();
    assert_eq!(transport.ruler_formats(), ["SMPTE", "BBT"]);
    assert!(transport.secondary_ruler_enabled());
    assert_eq!(transport.smpte_frame_rate(), 59.94);
    assert!(transport.smpte_drop_frame());
    for text in [
        "00:01:00;03",
        "00:01:00:04",
        "00:00:60;00",
        "-01:00:00;00",
        "00:00:00;60",
    ] {
        assert!(
            transport
                .parse_marker_time(text, ObjectTimeBase::Smpte)
                .is_err()
        );
        assert!(
            transport
                .parse_object_time(text, ObjectTimeBase::Smpte, false)
                .is_err()
        );
    }
    for text in ["00:01:00;04", "00:10:00;00", "123:45:10;18"] {
        let beat = transport
            .parse_object_time(text, ObjectTimeBase::Smpte, false)
            .unwrap();
        assert_eq!(
            transport
                .format_object_time(beat, ObjectTimeBase::Smpte, false)
                .unwrap(),
            text
        );
    }
    let patch = doc.score_timing_patch(edit);
    assert!(
        doc.submit(ProjectOperation::ScoreTiming(patch))
            .unwrap()
            .is_none()
    );
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
}

#[test]
fn reject_invalid_display_choices_atomically() {
    let mut doc = load(XML);
    for (frame_rate, drop_frame) in [(25., true), (29.9, false), (f64::NAN, false)] {
        let patch = doc.score_timing_patch(ScoreTimingEdit::SetSmpteFormat {
            frame_rate,
            drop_frame,
        });
        reject(&mut doc, patch, EditError::InvalidSmpteFormat);
    }
    let patch = doc.score_timing_patch(ScoreTimingEdit::SetRuler {
        primary: "SMPTE".into(),
        secondary: "FRAMES".into(),
        secondary_enabled: true,
        frame_rate: 29.97,
        drop_frame: true,
    });
    reject(&mut doc, patch, EditError::InvalidTimeDisplay);
}

#[test]
fn smpte_changes_only_display_xml_with_automation_and_audio_clips() {
    let automated = include_str!("../../../fixtures/automation-gain.blue")
        .replace(
            r#"automationEnabled="false""#,
            r#"automationEnabled="true""#,
        )
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1"><parameterId>study-gain</parameterId>"#,
        );
    for xml in [
        automated.as_str(),
        include_str!("../../../fixtures/scheduled-track-media.blue"),
    ] {
        let mut doc = load(xml);
        let original = save(&doc);
        let change = apply(
            &mut doc,
            ScoreTimingEdit::SetSmpteFormat {
                frame_rate: 29.97,
                drop_frame: true,
            },
        );
        let edited = save(&doc);
        // The Score clock owns the first pair. The nested layer group
        // has an independent timeState that must keep its original rate.
        let expected = original
            .replacen("<smpteFrameRate>24</smpteFrameRate>", "<smpteFrameRate>29.97</smpteFrameRate>", 1)
            .replacen("<smpteFrameRate>24.0</smpteFrameRate>", "<smpteFrameRate>29.97</smpteFrameRate>\n      <smpteDropFrame>true</smpteDropFrame>", 1);
        assert_ne!(expected, original);
        assert_eq!(edited, expected);
        assert_eq!(save(&load(&edited)), expected);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(save(&doc), original);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), expected);
    }
}

fn musical_map(point: &str) -> String {
    XML.replacen(
        "<score>",
        &format!(
            r#"<score><timeContext><tempoMap><enabled>true</enabled>
    <tempoPoint beat="0" tempo="60" curve="LINEAR"/>{point}
    </tempoMap></timeContext>"#
        ),
        1,
    )
}

#[test]
fn musical_tempo_changes_follow_meter_edits_and_survive_beat_only_bpm_edits() {
    let phrase = attach_phrase(
        r#"<startTime type="FRAME"><frameNumber>132300</frameNumber></startTime>"#,
        r#"<subjectiveDuration type="FRAME"><frameCount>44100</frameCount></subjectiveDuration>"#,
        "",
    );
    let xml = phrase.replacen(
        "<score>",
        r#"<score><timeContext><tempoMap><enabled>true</enabled>
        <tempoPoint beat="0" tempo="60" curve="LINEAR"/>
        <tempoPoint tempo="120"><timePosition type="BBT"><bar>2</bar><beat>1</beat><ticks>0</ticks></timePosition></tempoPoint>
        </tempoMap></timeContext>"#,
        1,
    );
    let mut doc = load(&xml);
    let original = save(&doc);
    let before = placement(&doc);
    assert_eq!(before.start.time_base, ObjectTimeBase::Frame);
    assert_eq!(before.start.beats, 4.);
    assert_eq!(doc.score_timing().unwrap().tempo_points[1].beat, 4.);
    let change = apply(
        &mut doc,
        ScoreTimingEdit::ReplaceMeters {
            entries: vec![meter(1, 7, 8)],
        },
    );
    let authored = save(&doc);
    assert_eq!(doc.score_timing().unwrap().tempo_points[1].beat, 3.5);
    assert_eq!(doc.transport().unwrap().project_seconds_at(3.5), 2.625);
    let after = placement(&doc);
    assert_eq!(after.id, before.id);
    assert_eq!(after.start.time_base, ObjectTimeBase::Frame);
    assert_eq!(after.start.beats, 4.25);
    assert!(authored.contains("<frameNumber>132300</frameNumber>"));
    let reopened = load(&authored);
    assert_eq!(save(&reopened), authored);
    assert_eq!(placement(&reopened).start, after.start);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
    assert_eq!(placement(&doc), before);
    let removed = doc.score_timing_patch(ScoreTimingEdit::ReplaceTempo {
        points: vec![tempo(0., 60., Curve::Linear)],
    });
    reject(&mut doc, removed, EditError::TimingCoordinate);
    let unchanged = doc.score_timing_patch(ScoreTimingEdit::ReplaceTempo {
        points: doc.score_timing().unwrap().tempo_points,
    });
    assert!(
        doc.submit(ProjectOperation::ScoreTiming(unchanged))
            .unwrap()
            .is_none()
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
    assert_eq!(placement(&doc), after);
    let mut points = doc.score_timing().unwrap().tempo_points;
    points[1].bpm = 91.123456789;
    points.insert(1, tempo(2., 90., Curve::Constant));
    apply(
        &mut doc,
        ScoreTimingEdit::ReplaceTempo {
            points: points.clone(),
        },
    );
    let saved = save(&doc);
    assert!(saved.contains(r#"<timePosition type="BBT">"#));
    let reopened = load(&saved);
    assert_eq!(save(&reopened), saved);
    assert_eq!(reopened.score_timing().unwrap().tempo_points, points);
    points[2].beat = 4.;
    let moved = doc.score_timing_patch(ScoreTimingEdit::ReplaceTempo { points });
    reject(&mut doc, moved, EditError::TimingCoordinate);
    let collision = doc.score_timing_patch(ScoreTimingEdit::ReplaceMeters {
        entries: vec![meter(1, 2, 4)],
    });
    reject(&mut doc, collision, EditError::InvalidTempoMap);
}

#[test]
fn invalid_musical_tempo_positions_do_not_replace_the_project() {
    let mut doc = load(XML);
    let prior = save(&doc);
    for (attr, value, suffix) in [
        (
            "",
            r#"<timePosition type="BBT"><bar>1</bar><beat>1</beat><ticks>0</ticks></timePosition>"#,
            "tempoPoint[2]",
        ),
        (
            "",
            r#"<timePosition type="BBF"><bar>1</bar><beat>5</beat><fraction>30</fraction></timePosition>"#,
            "tempoPoint[2]",
        ),
        (
            r#"beat="4""#,
            r#"<timePosition type="BBT"><bar>2</bar><beat>1</beat><ticks>0</ticks></timePosition>"#,
            "@beat",
        ),
        (
            "",
            r#"<timePosition type="BBST"><bar>2</bar><beat>1</beat><sixteenth>5</sixteenth><ticks>0</ticks></timePosition>"#,
            "sixteenth[1]",
        ),
        (
            "",
            r#"<timePosition type="FRAME"><frameNumber>48000</frameNumber></timePosition>"#,
            "timePosition[1]",
        ),
    ] {
        let bad = musical_map(&format!(
            r#"<tempoPoint tempo="120" {attr}>{value}</tempoPoint>"#
        ));
        let report = doc.load_xml(&bad, "invalid", "invalid");
        assert!(!report.ok);
        let path = &report.diagnostics.last().unwrap().issue.path;
        assert!(path.ends_with(suffix), "{path}");
        assert_eq!(save(&doc), prior);
    }
}

#[test]
fn missing_tempo_position_discriminator_retains_the_typed_time_error() {
    let bad = musical_map(
        r#"<tempoPoint tempo="120"><timePosition><csoundBeats>4</csoundBeats></timePosition></tempoPoint>"#,
    );
    let mut doc = load(XML);
    let report = doc.load_xml(&bad, "invalid", "invalid");
    assert!(!report.ok);
    let issue = &report.diagnostics.last().unwrap().issue;
    assert_eq!(issue.code, "type");
    assert!(issue.path.ends_with("timePosition[1]/@type"));
    assert_eq!(issue.value.as_deref(), Some(""));
}

#[test]
fn musical_tempo_positions_do_not_require_conversion_to_audio_frames() {
    let input = musical_map(
        r#"<tempoPoint tempo="120"><timePosition type="BBT"><bar>3200000001</bar><beat>1</beat><ticks>0</ticks></timePosition></tempoPoint>"#,
    )
    .replace("<sampleRate>44100</sampleRate>", "<sampleRate>8000</sampleRate>")
    .replace("</timeContext>", "<meterMap><measureMeterPair>
        <measureNumber>1</measureNumber><meter><numBeats>64</numBeats><beatLength>4</beatLength></meter>
        </measureMeterPair></meterMap></timeContext>");
    let mut doc = load(&input);
    let beat = 204_800_000_000.;
    assert_eq!(doc.score_timing().unwrap().tempo_points[1].beat, beat);
    for numerator in [4, 64] {
        apply(
            &mut doc,
            ScoreTimingEdit::ReplaceMeters {
                entries: vec![meter(1, numerator, 4)],
            },
        );
    }
    assert_eq!(doc.score_timing().unwrap().tempo_points[1].beat, beat);
    assert_eq!(
        load(&save(&doc)).score_timing().unwrap().tempo_points[1].beat,
        beat
    );
}
