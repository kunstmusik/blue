use blue_data::project::ProjectDocument;

const PROJECT: &str = include_str!("../../blue-host/tests/fixtures/clips-launcher.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let result = doc.load_xml(xml, "launcher.blue", "launcher");
    assert!(result.ok, "{result:?}");
    doc
}

#[test]
fn launch_compilation_uses_track_order_and_retains_source_keys() {
    let score = PROJECT.replace(
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second">
  <soundObject type="blue.soundObject.GenericScore">
  <startTime>2</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
  <score>i1 0 1 330 0.2</score></soundObject></track>"#,
    );
    let doc = load(&score);
    let plan = doc.prepare_clip_score().unwrap();
    assert_eq!(plan.revision, doc.revision());
    assert_eq!(plan.tracks, [1, 2]);
    assert_eq!(plan.grid, [(0., 4.)]);
    assert_eq!(plan.score_track_keys, [2]);
    assert_eq!(plan.events[0].pfields, [1., 2., 1., 330., 0.2]);
    assert_eq!(plan.clips.len(), 3);
    assert_eq!(plan.clips[0].events[0].pfields[3], 220.);
    assert!(plan.clips[0].looping);
    assert!(!plan.clips[2].looping);
    assert_eq!(plan.clips[1].track_key, plan.clips[2].track_key);
    assert_ne!(plan.clips[1].instance_id, plan.clips[2].instance_id);
    assert_eq!(
        serde_json::to_string(&plan).unwrap(),
        serde_json::to_string(&doc.prepare_clip_score().unwrap()).unwrap()
    );
}

#[test]
fn empty_score_loop_does_not_disable_clip_launch() {
    let doc = load(&PROJECT.replace(
        "</blueData>",
        "<loopRendering>true</loopRendering></blueData>",
    ));
    let plan = doc.prepare_clip_score().unwrap();
    assert!(plan.events.is_empty());
    assert_eq!(plan.saved_loop(&doc).unwrap(), None);
}

#[test]
fn saved_shared_loop_projects_qualified_bounds_for_its_document_revision() {
    let xml = PROJECT
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
  <soundObject type="blue.soundObject.GenericScore">
  <startTime>2</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
  <score>i1 0 1 330 0.2</score></soundObject></track>"#,
        )
        .replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime><renderEndTime>4</renderEndTime><loopRendering>true</loopRendering></blueData>",
        );
    let mut doc = load(&xml);
    let plan = doc.prepare_clip_score().unwrap();
    assert_eq!(plan.saved_loop(&doc).unwrap(), Some((1., 4.)));
    let mut other = ProjectDocument::default();
    assert!(other.load_xml(&xml, "other.blue", "other").ok);
    assert!(plan.saved_loop(&other).is_err());

    let mut transport = doc.transport().unwrap().patch;
    transport.range.looping = false;
    doc.apply_transport(transport).unwrap();
    assert!(plan.saved_loop(&doc).is_err());
    assert_eq!(
        doc.prepare_clip_score().unwrap().saved_loop(&doc).unwrap(),
        None
    );
}

#[test]
fn unsupported_notes_or_tracks_reject_the_entire_shared_session() {
    for (from, to, reason) in [
        ("i1 0 3.9 220", "i2 0 3.9 220", "p1 2 is not an enabled"),
        ("i1 0 3.9 440", "i1 0 4.1 440", "end within the clip"),
        (
            "i1 0 3.9 220 0.12",
            "i1 0 3.9 \"a\" 0.12",
            "supported p-fields",
        ),
        ("i1 0 3.9 220", "i1 0 -3.9 220", "tied notes"),
    ] {
        assert!(PROJECT.contains(from));
        let doc = load(&PROJECT.replace(from, to));
        let error = doc.prepare_clip_score().unwrap_err();
        assert!(error.message.contains(reason), "{to}: {error}");
        assert!(doc.to_runtime_score_csd(true).is_ok());
    }
}

// Electron plays clips through unmuted copies of their Tracks and leaves a
// missing p-field to Csound.
#[test]
fn muted_tracks_and_short_notes_keep_their_clips() {
    for (from, to) in [
        ("i1 0 3.9 220 0.12", "i1 0 3.9 220"),
        ("name=\"First\"", "name=\"First\" muted=\"true\""),
    ] {
        let doc = load(&PROJECT.replace(from, to));
        assert_eq!(doc.prepare_clip_score().unwrap().clips.len(), 3, "{to}");
    }
}

fn replace_low_bin(duration: &str, score: &str) -> String {
    PROJECT
        .replacen(
            "<subjectiveDuration>4</subjectiveDuration>",
            &format!("<subjectiveDuration>{duration}</subjectiveDuration>"),
            1,
        )
        .replacen("i1 0 3.9 220 0.12", score, 1)
}

#[test]
fn launcher_clamps_a_note_within_floating_point_error_of_the_clip_end() {
    let doc = load(&replace_low_bin("0.3", "i1 0.1 0.2 220 0.12"));
    let plan = doc.prepare_clip_score().unwrap();
    let event = &plan.clips[0].events[0];
    assert_eq!(event.start_beat, 0.1);
    assert_eq!(event.end_beat, 0.3);
    assert_eq!(event.pfields[2], 0.3 - 0.1);
}

#[test]
fn launcher_preflights_short_loops_and_rolling_attack_budgets() {
    let repeated = "i1 0 1 220 0.12\n".repeat(65);
    let wrapped = format!(
        "{}{}",
        "i1 0 1 220 0.12\n".repeat(33),
        "i1 3.999 0.0005 220 0.12\n".repeat(32)
    );
    for (duration, notes, diagnostic) in [
        (
            "0.001",
            "i1 0 0.001 220 0.12",
            "at least one control period",
        ),
        ("4", repeated.as_str(), "64 starts per control period"),
        ("4", wrapped.as_str(), "64 starts per control period"),
    ] {
        let doc = load(&replace_low_bin(duration, notes));
        let error = doc.prepare_clip_score().unwrap_err();
        let check = doc.check_clip_playback("loop", Some("low")).unwrap();
        assert!(
            check.iter().any(|issue| issue.message.contains(diagnostic)),
            "{check:?}"
        );
        for expected in ["Launcher", "First", "Loop", "low", diagnostic] {
            assert!(error.message.contains(expected), "{error}");
        }
        assert!(doc.to_runtime_score_csd(true).is_ok());
    }
}

#[test]
fn launcher_checks_the_combined_score_attack_budget_before_publication() {
    let notes = "i1 0 1 220 0.12\n".repeat(33);
    let layer = |name, id| {
        format!(
            r#"<track name="{name}" uniqueId="{id}">
  <soundObject type="blue.soundObject.GenericScore">
  <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
  <score>{notes}</score></soundObject></track>"#
        )
    };
    let score = PROJECT
        .replace(
            r#"<track name="First" uniqueId="first"/>"#,
            &layer("First", "first"),
        )
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            &layer("Second", "second"),
        );
    let doc = load(&score);
    let error = doc.prepare_clip_score().unwrap_err();
    assert!(
        error.message.contains("64 starts per control period"),
        "{error}"
    );
    assert!(doc.to_runtime_score_csd(true).is_ok());
}

#[test]
fn playback_check_only_inspects_the_requested_bin_or_scene() {
    let doc = load(&PROJECT.replace("i1 0 3.9 440", "i2 0 3.9 440"));
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        doc.check_clip_playback("loop", Some("high")).unwrap().len(),
        1
    );
    assert_eq!(doc.check_clip_playback("loop", None).unwrap().len(), 1);
    assert!(doc.check_clip_playback("loop", Some("missing")).is_err());
    assert!(doc.check_clip_playback("missing", None).is_err());
}

#[test]
fn clip_check_limits_aggregate_selected_events() {
    let notes: String = (0..4097)
        .map(|i| format!("i1 {} 0.0005 220 0.12\n", i as f64 * 0.0009))
        .collect();
    let xml = PROJECT
        .replace("i1 0 3.9 220 0.12", &notes)
        .replace("i1 0 3.9 440 0.12", &notes);
    let doc = load(&xml);
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    let errors = doc.check_clip_playback("loop", None).unwrap();
    assert!(
        errors.iter().any(|e| e.message.contains("8192 events")),
        "{errors:?}"
    );
}
