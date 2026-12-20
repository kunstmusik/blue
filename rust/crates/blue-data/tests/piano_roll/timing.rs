use super::{EXAMPLE, csd, load, operation, xml};
use blue_data::project::{ChangeKind, EditError, PianoRollEdit, PianoRollPatch};
use serde_json::json;

fn set_snap(enabled: bool, value: &str) -> PianoRollEdit {
    PianoRollEdit::SetSnap {
        enabled,
        value: value.into(),
    }
}

fn set_ruler(
    use_global_ruler: bool,
    primary_time_display: &str,
    secondary_ruler_enabled: bool,
    secondary_time_display: &str,
) -> PianoRollEdit {
    PianoRollEdit::SetRuler {
        use_global_ruler,
        primary_time_display: primary_time_display.into(),
        secondary_ruler_enabled,
        secondary_time_display: secondary_time_display.into(),
    }
}

#[test]
fn roll_timing_edits_replay_and_reload_without_changing_other_rolls_or_score_timing() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let sibling = &targets[1].id;
    let original = doc.piano_roll(target).unwrap();
    let sibling_roll = doc.piano_roll(sibling).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let initial_xml = xml(&doc);
    let initial_csd = csd(&doc);
    let saved = doc.history_state();
    let revision = doc.revision();

    assert_eq!(original.snap_value, "BEAT");
    assert_eq!(original.primary_time_display, "BEATS");
    assert_eq!(original.effective_primary_time_display, "BEATS");
    assert_eq!(original.effective_secondary_time_display, None);
    assert_eq!(original.secondary_time_display, "TIME");
    assert!(!original.use_global_ruler);
    assert!(!original.secondary_ruler_enabled);

    let snap = set_snap(false, &original.snap_value);
    assert_eq!(snap.label(), "Change Piano Roll Snap");
    let snap_change = doc.submit(operation(&doc, target, snap)).unwrap().unwrap();
    assert_eq!(snap_change.kind, ChangeKind::PianoRoll);
    let snap_state = doc.history_state();
    assert_ne!(snap_state, saved);

    let ruler = set_ruler(false, "BBST", true, "SMPTE");
    assert_eq!(ruler.label(), "Configure Piano Roll Ruler");
    let ruler_change = doc.submit(operation(&doc, target, ruler)).unwrap().unwrap();
    assert_eq!(ruler_change.kind, ChangeKind::PianoRoll);

    let global = doc
        .submit(operation(
            &doc,
            target,
            set_ruler(true, "BBST", true, "SMPTE"),
        ))
        .unwrap()
        .unwrap();
    assert_eq!(doc.revision(), revision + 3);
    let mut expected = original.clone();
    expected.snap_enabled = false;
    expected.snap_beats = None;
    expected.use_global_ruler = true;
    expected.primary_time_display = "BBST".into();
    expected.secondary_ruler_enabled = true;
    expected.secondary_time_display = "SMPTE".into();
    expected.effective_primary_time_display = "TIME".into();
    expected.effective_secondary_time_display = None;
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    assert_eq!(doc.piano_roll(sibling).unwrap(), sibling_roll);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);

    let edited_xml = xml(&doc);
    let scope = initial_xml
        .find(&format!("<name>{}</name>", targets[0].name))
        .unwrap();
    let expected_roll = initial_xml[scope..]
        .replacen(
            "<snapEnabled>true</snapEnabled>",
            "<snapEnabled>false</snapEnabled>",
            1,
        )
        .replacen(
            "<useGlobalRuler>false</useGlobalRuler>",
            "<useGlobalRuler>true</useGlobalRuler>",
            1,
        )
        .replacen(
            "<primaryTimeDisplay>BEATS</primaryTimeDisplay>",
            "<primaryTimeDisplay>BBST</primaryTimeDisplay>",
            1,
        )
        .replacen(
            "<secondaryTimeDisplay>TIME</secondaryTimeDisplay>",
            "<secondaryTimeDisplay>SMPTE</secondaryTimeDisplay>",
            1,
        )
        .replacen(
            "<secondaryRulerEnabled>false</secondaryRulerEnabled>",
            "<secondaryRulerEnabled>true</secondaryRulerEnabled>",
            1,
        );
    assert_eq!(
        edited_xml,
        format!("{}{expected_roll}", &initial_xml[..scope])
    );
    assert!(edited_xml[scope..].contains("<timeUnit>4</timeUnit>"));
    assert_eq!(csd(&doc), initial_csd);

    let reopened = load(&edited_xml);
    let reopened_id = reopened.piano_roll_targets().remove(0).id;
    let mut reopened_expected = expected.clone();
    reopened_expected.id = reopened_id.clone();
    assert_eq!(
        reopened.piano_roll(&reopened_id).unwrap(),
        reopened_expected
    );
    assert_eq!(xml(&reopened), edited_xml);
    assert_eq!(csd(&reopened), initial_csd);

    let edited_state = doc.history_state();
    let redo_global = doc.replay(&global.inverse).unwrap();
    let local = doc.piano_roll(target).unwrap();
    assert!(!local.use_global_ruler);
    assert_eq!(local.primary_time_display, "BBST");
    assert!(local.secondary_ruler_enabled);
    assert_eq!(local.secondary_time_display, "SMPTE");
    assert_eq!(local.effective_primary_time_display, "BBST");
    assert_eq!(
        local.effective_secondary_time_display.as_deref(),
        Some("SMPTE")
    );

    let redo_ruler = doc.replay(&ruler_change.inverse).unwrap();
    assert_eq!(doc.history_state(), snap_state);
    let redo_snap = doc.replay(&snap_change.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.piano_roll(target).unwrap(), original);
    assert_eq!(xml(&doc), initial_xml);
    assert_eq!(csd(&doc), initial_csd);

    for inverse in [
        &redo_snap.inverse,
        &redo_ruler.inverse,
        &redo_global.inverse,
    ] {
        assert_eq!(doc.replay(inverse).unwrap().kind, ChangeKind::PianoRoll);
    }
    assert_eq!(doc.history_state(), edited_state);
    assert_eq!(doc.piano_roll_targets(), targets);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), edited_xml);
    assert_eq!(csd(&doc), initial_csd);
}

#[test]
fn roll_timing_accepts_all_editable_steps_and_formats() {
    let mut doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (value, beats) in [
        ("BAR", 4.),
        ("HALF", 2.),
        ("BEAT", 1.),
        ("EIGHTH", 0.5),
        ("SIXTEENTH", 0.25),
        ("THIRTY_SECOND", 0.125),
        ("SIXTY_FOURTH", 0.0625),
        ("QUARTER_TRIPLET", 1. / 3.),
        ("EIGHTH_TRIPLET", 1. / 6.),
        ("SIXTEENTH_TRIPLET", 1. / 12.),
        ("ONE_SECOND", 1.),
        ("HUNDRED_MS", 0.1),
        ("TEN_MS", 0.01),
        ("ONE_MS", 0.001),
        ("FRAME", 1. / 24.),
        ("SAMPLE", 1. / 44_100.),
        ("AUTO", 0.5),
    ] {
        for enabled in [false, true] {
            doc.submit(operation(&doc, &target, set_snap(enabled, value)))
                .unwrap()
                .unwrap();
            let roll = doc.piano_roll(&target).unwrap();
            assert_eq!(roll.snap_value, value);
            assert_eq!(roll.snap_enabled, enabled);
            assert_eq!(roll.snap_beats, enabled.then_some(beats), "{value}");
        }
    }
    let formats = [
        "BBT", "BBST", "BBF", "TIME", "SMPTE", "SECONDS", "FRAME", "BEATS",
    ];
    for (primary, secondary) in formats.iter().zip(formats.iter().cycle().skip(1)) {
        doc.submit(operation(
            &doc,
            &target,
            set_ruler(false, primary, true, secondary),
        ))
        .unwrap()
        .unwrap();
        let roll = doc.piano_roll(&target).unwrap();
        assert_eq!(
            (
                roll.primary_time_display.as_str(),
                roll.secondary_time_display.as_str()
            ),
            (*primary, *secondary)
        );
    }
}

#[test]
fn invalid_stale_foreign_and_unchanged_roll_timing_keep_redo_available() {
    let mut doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    let stale = operation(&doc, &target, set_ruler(true, "TIME", true, "FRAME"));
    let initial = doc.piano_roll(&target).unwrap();
    let change = doc
        .submit(operation(
            &doc,
            &target,
            set_snap(initial.snap_enabled, "EIGHTH"),
        ))
        .unwrap()
        .unwrap();
    let edited = xml(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let state = doc.history_state();
    let revision = doc.revision();
    let snapshot = xml(&doc);
    let foreign = load(EXAMPLE);
    let foreign_target = foreign.piano_roll_targets().remove(0).id;
    for (command, error) in [
        (stale, EditError::StaleRevision),
        (
            operation(&foreign, &foreign_target, set_snap(true, "AUTO")),
            EditError::WrongDocument,
        ),
        (
            operation(&doc, &target, set_snap(false, "QUARTER")),
            EditError::UnknownPianoRollSnapValue,
        ),
        (
            operation(&doc, &target, set_snap(false, "unknown")),
            EditError::UnknownPianoRollSnapValue,
        ),
        (
            operation(&doc, &target, set_ruler(false, "time", true, "FRAME")),
            EditError::UnknownPianoRollTimeDisplay,
        ),
        (
            operation(&doc, &target, set_ruler(true, "TIME", false, "UNKNOWN")),
            EditError::UnknownPianoRollTimeDisplay,
        ),
    ] {
        assert_eq!(doc.submit(command).unwrap_err(), error);
    }

    for edit in [
        set_snap(initial.snap_enabled, &initial.snap_value),
        set_ruler(
            initial.use_global_ruler,
            &initial.primary_time_display,
            initial.secondary_ruler_enabled,
            &initial.secondary_time_display,
        ),
    ] {
        assert!(
            doc.submit(operation(&doc, &target, edit))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(doc.piano_roll(&target).unwrap(), initial);
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), snapshot);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), edited);
}

#[test]
fn timing_wire_requires_camel_case_named_fields_and_booleans() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (edit, expected) in [
        (
            set_snap(false, "FRAME"),
            json!({"type":"setSnap", "enabled":false, "value":"FRAME"}),
        ),
        (
            set_ruler(true, "SMPTE", false, "BBST"),
            json!({
                "type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE",
                "secondaryRulerEnabled":false, "secondaryTimeDisplay":"BBST",
            }),
        ),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), edit);
        let wire = serde_json::to_value(&patch).unwrap();
        assert_eq!(wire["op"], expected);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(wire).unwrap(),
            patch
        );
    }

    let mut wire =
        serde_json::to_value(doc.piano_roll_patch(target.clone(), set_snap(true, "BEAT"))).unwrap();
    for op in [
        json!(["setSnap", true, "BEAT"]),
        json!({"type":"setSnap", "enabled":"true", "value":"BEAT"}),
        json!({"type":"setSnap", "enabled":true, "value":1}),
        json!({"type":"setSnap", "value":"BEAT"}),
        json!({"type":"setSnap", "enabled":true, "value":"BEAT", "snapBeats":1}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primary_time_display":"SMPTE", "secondaryRulerEnabled":false, "secondaryTimeDisplay":"BBST"}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE", "secondaryRulerEnabled":0, "secondaryTimeDisplay":"BBST"}),
        json!({"type":"setRuler", "useGlobalRuler":true, "primaryTimeDisplay":"SMPTE", "secondaryRulerEnabled":false}),
    ] {
        wire["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(wire.clone()).is_err());
    }

    let roll = serde_json::to_value(doc.piano_roll(&target).unwrap()).unwrap();
    assert_eq!(roll["useGlobalRuler"], false);
    assert_eq!(roll["primaryTimeDisplay"], "BEATS");
    assert_eq!(roll["secondaryRulerEnabled"], false);
    assert_eq!(roll["secondaryTimeDisplay"], "TIME");
}
