use super::*;
use bounds::{DisplayState, WindowEntry};
use gpui_kit::{self as gpui, TestAppContext};

#[test]
fn parse_snapshot_drops_invalid_entries_and_preserves_valid_siblings() {
    let raw = serde_json::json!({
        "version": 1,
        "windows": {
            "main": {
                "bounds": [100., 80., 1100., 700.],
                "inset": [0., 28.],
                "display": "main-display",
                "display_state": "maximized"
            },
            "settings": {
                "bounds": [0., 0., -50., 600.],
                "inset": [0., 0.],
                "display_state": "normal"
            }
        },
        "splits": {
            "score.main": 240.,
            "orchestra.outer": { "horizontal": 320., "vertical": 999999. },
            "udo.workspace.outer": 0.,
            "bsb.interface.properties": 290.,
            "piano-roll.field-editor": 72.,
            "soundfont-viewer.tables": { "horizontal": 220., "vertical": 180. },
            "pattern-object.layers": 150.,
            "pattern-object.score": 140.,
            "line-object.lines": 260.,
            "zak-line-object.lines": 280.
        }
    });
    let parsed = parse_snapshot(&serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(
        parsed.windows.main,
        Some(WindowEntry {
            bounds: [100., 80., 1100., 700.],
            inset: [0., 28.],
            display: Some("main-display".into()),
            display_state: DisplayState::Maximized,
        })
    );
    assert!(parsed.windows.settings.is_none());
    assert_eq!(parsed.splits.score_main, Some(240.));
    assert_eq!(parsed.splits.orchestra_outer.horizontal, Some(320.));
    assert!(parsed.splits.orchestra_outer.vertical.is_none());
    assert!(parsed.splits.udo_workspace_outer.is_none());
    assert_eq!(parsed.splits.bsb_interface_properties, Some(290.));
    assert_eq!(parsed.splits.piano_roll_field_editor, Some(72.));
    assert_eq!(parsed.splits.soundfont_viewer_tables.horizontal, Some(220.));
    assert_eq!(parsed.splits.soundfont_viewer_tables.vertical, Some(180.));
    assert_eq!(parsed.splits.pattern_object_layers, Some(150.));
    assert_eq!(parsed.splits.pattern_object_score, Some(140.));
    assert_eq!(parsed.splits.line_object_lines, Some(260.));
    assert_eq!(parsed.splits.zak_line_object_lines, Some(280.));

    // Unsupported version or unknown top-level field rejected atomically.
    assert!(parse_snapshot(br#"{"version":2}"#).is_none());
    assert!(parse_snapshot(br#"{"version":1,"extra":true}"#).is_none());
    assert!(parse_snapshot(br#"not json"#).is_none());

    // Minimized display_state rejected while valid sibling survives.
    let minimized = serde_json::json!({
        "version": 1,
        "windows": {
            "main": {
                "bounds": [0., 0., 1200., 800.],
                "inset": [0., 0.],
                "display_state": "minimized"
            },
            "settings": {
                "bounds": [40., 40., 800., 600.],
                "inset": [0., 28.],
                "display_state": "fullscreen"
            }
        }
    });
    let parsed = parse_snapshot(&serde_json::to_vec(&minimized).unwrap()).unwrap();
    assert!(parsed.windows.main.is_none());
    assert_eq!(
        parsed.windows.settings.unwrap().display_state,
        DisplayState::Fullscreen
    );
}

#[gpui::test]
fn revision_guard_blocks_stale_window_writes_after_reset(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        let before = storage_revision(cx);
        let settings = storage::window_revision(WindowKey::Settings, cx);
        let entry = WindowEntry {
            bounds: [10., 20., 1000., 700.],
            inset: [0., 0.],
            display: None,
            display_state: DisplayState::Normal,
        };
        let rev = save_window_entry(WindowKey::Main, entry.clone(), Some(before), cx).unwrap();
        assert!(rev > before);
        save_split(SplitKey::OrchestraOuterH, Some(340.), cx);

        assert_eq!(storage::window_revision(WindowKey::Settings, cx), settings);
        assert_eq!(storage::window_revision(WindowKey::Main, cx), rev);
        let stale_rev = storage_revision(cx);
        reset_all(cx);
        assert!(storage_revision(cx) > stale_rev);
        assert!(reset_revision(cx) > 0);
        assert!(window_entry(WindowKey::Main, cx).is_none());
        assert!(split(SplitKey::OrchestraOuterH, cx).is_none());

        // Stale write referencing pre-reset revision must be ignored.
        assert!(save_window_entry(WindowKey::Main, entry, Some(stale_rev), cx).is_none());
        assert!(window_entry(WindowKey::Main, cx).is_none());
        storage::flush(cx);
    });

    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        assert!(window_entry(WindowKey::Main, cx).is_none());
        assert!(split(SplitKey::OrchestraOuterH, cx).is_none());
    });
}

#[gpui::test]
fn legacy_score_header_width_seeds_score_main_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        seed_score_main_from_legacy(248., cx);
        assert_eq!(split(SplitKey::ScoreMain, cx), Some(248.));

        // Existing window-layout.json score.main must never be overwritten by legacy fallback.
        seed_score_main_from_legacy(312., cx);
        assert_eq!(split(SplitKey::ScoreMain, cx), Some(248.));
        storage::flush(cx);
    });
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        assert_eq!(split(SplitKey::ScoreMain, cx), Some(248.));
        reset_all(cx);
        storage::flush(cx);
        storage::install(cx, Some(dir.path().to_owned()));
        seed_score_main_from_legacy(248., cx);
        assert_eq!(split(SplitKey::ScoreMain, cx), None);
    });
}

#[gpui::test]
fn all_ten_split_keys_round_trip_and_reset_cleanly(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let keys = [
        (SplitKey::ScoreMain, 224.),
        (SplitKey::OrchestraOuterH, 320.),
        (SplitKey::OrchestraOuterV, 175.),
        (SplitKey::UdoWorkspaceOuter, 260.),
        (SplitKey::BsbInterfaceProperties, 310.),
        (SplitKey::PianoRollFieldEditor, 92.),
        (SplitKey::SoundFontViewerTablesH, 230.),
        (SplitKey::SoundFontViewerTablesV, 190.),
        (SplitKey::PatternObjectLayers, 160.),
        (SplitKey::PatternObjectScore, 140.),
        (SplitKey::LineObjectLines, 265.),
        (SplitKey::ZakLineObjectLines, 285.),
    ];
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        for (key, value) in keys {
            save_split(key, Some(value), cx);
        }
        storage::flush(cx);
    });
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        for (key, value) in keys {
            assert_eq!(split(key, cx), Some(value), "{key:?}");
        }
        reset_all(cx);
        storage::flush(cx);
    });
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        for (key, _) in keys {
            assert_eq!(split(key, cx), None, "{key:?}");
        }
    });
}

#[gpui::test]
fn session_editor_bounds_lifecycle_and_reset(cx: &mut TestAppContext) {
    let b1 = SessionEditorBounds {
        outer: [10., 20., 500., 400.],
        inset: [0., 28.],
        display: Some("d1".into()),
    };
    let b2 = SessionEditorBounds {
        outer: [30., 40., 600., 500.],
        inset: [0., 28.],
        display: None,
    };
    cx.update(|cx| {
        set_session_editor_bounds(
            1,
            SessionEditorKind::EffectInterface,
            "fx-a".into(),
            b1.clone(),
            cx,
        );
        set_session_editor_bounds(
            1,
            SessionEditorKind::EffectInterface,
            "fx-b".into(),
            b2.clone(),
            cx,
        );
        set_session_editor_bounds(
            1,
            SessionEditorKind::TrackInstrument,
            "tr-1".into(),
            b2.clone(),
            cx,
        );
        set_session_editor_bounds(
            2,
            SessionEditorKind::EffectInterface,
            "fx-a".into(),
            b2.clone(),
            cx,
        );

        assert_eq!(
            session_editor_bounds(1, SessionEditorKind::EffectInterface, "fx-a", cx),
            Some(b1.clone())
        );
        assert_eq!(
            session_editor_targets(1, SessionEditorKind::TrackInstrument, cx),
            vec!["tr-1".to_owned()]
        );

        retain_session_editor_targets(1, SessionEditorKind::EffectInterface, |t| t == "fx-a", cx);
        assert!(session_editor_bounds(1, SessionEditorKind::EffectInterface, "fx-a", cx).is_some());
        assert!(session_editor_bounds(1, SessionEditorKind::EffectInterface, "fx-b", cx).is_none());

        clear_session_editor_target(1, SessionEditorKind::TrackInstrument, "tr-1", cx);
        assert!(session_editor_bounds(1, SessionEditorKind::TrackInstrument, "tr-1", cx).is_none());

        clear_session_editor_bounds(1, cx);
        assert!(session_editor_bounds(1, SessionEditorKind::EffectInterface, "fx-a", cx).is_none());
        assert!(session_editor_bounds(2, SessionEditorKind::EffectInterface, "fx-a", cx).is_some());

        reset_all(cx);
        assert!(session_editor_bounds(2, SessionEditorKind::EffectInterface, "fx-a", cx).is_none());
    });
}

#[gpui::test]
fn late_geometry_events_cannot_consume_or_reverse_reset(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    crate::test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_shell, mut view) = crate::test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::untitled()),
    );
    view.simulate_resize(size(px(900.), px(600.)));
    let mut tracker = view.update(|window, cx| {
        let mut tracker = TopLevelTracker::new(
            WindowKey::Main,
            bounds::DEFAULT_MAIN_SIZE,
            bounds::MIN_MAIN_SIZE,
            window,
            cx,
        );
        reset_all(cx);
        tracker.on_geometry_changed(window, cx);
        assert_ne!(tracker.reset_rev, reset_revision(cx));
        tracker.on_reset(window, cx);
        assert_eq!(tracker.reset_rev, reset_revision(cx));
        tracker
    });
    // The simulated platform delivers size changes under test control.
    for (w, h) in [(940., 720.), (1200., 800.)] {
        view.simulate_resize(size(px(w), px(h)));
        view.update(|window, cx| {
            tracker.on_geometry_changed(window, cx);
            assert!(window_entry(WindowKey::Main, cx).is_none());
        });
    }
    view.simulate_resize(size(px(1010.), px(660.)));
    view.update(|window, cx| {
        tracker.on_geometry_changed(window, cx);
        assert_eq!(window_entry(WindowKey::Main, cx).unwrap().bounds[2], 1010.);
    });
}

#[gpui::test]
fn settings_geometry_survives_a_score_split_change(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    crate::test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_shell, mut view) = crate::test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::untitled()),
    );
    let mut tracker = view.update(|window, cx| {
        let tracker = TopLevelTracker::new(
            WindowKey::Settings,
            bounds::DEFAULT_SETTINGS_SIZE,
            bounds::MIN_SETTINGS_SIZE,
            window,
            cx,
        );
        save_split(SplitKey::ScoreMain, Some(270.), cx);
        assert_eq!(
            tracker.revision,
            storage::window_revision(WindowKey::Settings, cx)
        );
        tracker
    });
    view.simulate_resize(size(px(931.), px(720.)));
    view.update(|window, cx| {
        tracker.on_geometry_changed(window, cx);
        assert_eq!(
            window_entry(WindowKey::Settings, cx).unwrap().bounds[2],
            931.
        );
        assert_eq!(split(SplitKey::ScoreMain, cx), Some(270.));
        crate::window_frame::set_title(window, cx, "Settings");
        let id = window.window_handle().window_id();
        crate::window_frame::forget_title(id, cx);
        assert_eq!(crate::window_frame::title(window, cx).as_ref(), "Blue");
    });
}

#[gpui::test]
fn blocked_layout_reports_once_and_recovers_on_the_next_write(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let reporter = cx.update(crate::preference_warnings::record_only);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILENAME);
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
    });
    cx.run_until_parked();
    let change = |cx: &mut TestAppContext, width| {
        cx.update(|cx| save_split(SplitKey::ScoreMain, Some(width), cx));
        cx.read(storage::flush);
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| split(SplitKey::ScoreMain, cx)), Some(width));
    };
    std::fs::create_dir(&path).unwrap();
    change(cx, 260.);
    let message = reporter.take_message().unwrap();
    assert!(message.contains("window layout"));
    assert!(message.contains("repeat the change"));
    assert!(!message.contains(&dir.path().display().to_string()));
    change(cx, 270.);
    assert!(reporter.take_message().is_none());

    std::fs::remove_dir(&path).unwrap();
    change(cx, 280.);
    assert!(reporter.take_message().is_none());
    cx.update(|cx| storage::install(cx, Some(dir.path().to_owned())));
    assert_eq!(cx.read(|cx| split(SplitKey::ScoreMain, cx)), Some(280.));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    change(cx, 290.);
    assert!(reporter.take_message().is_some());
}
