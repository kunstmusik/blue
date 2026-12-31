use super::*;

#[gpui::test]
fn library_score_test_preserves_focused_pattern_draft_and_redo(cx: &mut TestAppContext) {
    let xml = test_support::SINE.replace("GenericScore", "PatternObject").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<patterns><pattern><patternName>Pulse</patternName><patternScore>i1 0 0.25 196 0.1</patternScore><values>1000100010001000</values></pattern></patterns>",
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "pattern-row-mute-0");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();

    let mut node = super::super::super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    let phrase = fixture_content(node, ResourceKind::SoundObject, XML);
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase, window, cx));
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    let buffer = |cx: &gpui::App| {
        shell
            .read(cx)
            .score_panel()
            .unwrap()
            .pattern
            .read(cx)
            .row_score_buffer()
    };
    let (original, playback) = view.update(|_, cx| {
        let project = item.read(cx).project.read(cx);
        assert_eq!(
            project.history().unwrap().redo_label(),
            Some("Mute Pattern Row")
        );
        let original = project.inspected_pattern().unwrap();
        let player = shell.read(cx).player.clone();
        (
            original,
            player.update(cx, |player, _| player.watch_edits()),
        )
    });

    click(&mut view, "pattern-row-score");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    let pending = "i1 0 0.25 330 0.1";
    view.simulate_input(pending);
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(
            window.focused(cx),
            Some(gpui::Focusable::focus_handle(&buffer(cx), cx))
        );
        assert!(shell.read(cx).pattern_draft(cx));
    });

    click(&mut view, "library-score-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
    cx.read(|cx| assert!(result(&item, cx).contains("440")));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(shell.read(cx).pattern_draft(cx));
        assert_eq!(buffer(cx).read(cx).value().as_ref(), pending);
        let project = item.read(cx).project.read(cx);
        assert_eq!(project.inspected_pattern().unwrap(), original);
        let history = project.history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.undo_label(), None);
        assert_eq!(history.redo_label(), Some("Mute Pattern Row"));
    });
    assert!(!playback.load(Ordering::Acquire));
}

#[gpui::test]
fn library_score_test_preserves_mixer_field_focus_until_explicit_resolution(
    cx: &mut TestAppContext,
) {
    use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, px, size};
    let study = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/mixer-insert-study.blue"
    ));
    let (_dir, shell, mut view) = test_support::open_score(cx, study, true);
    view.simulate_resize(size(px(1400.), px(1080.)));
    let mut node = super::super::super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    let phrase = fixture_content(node, ResourceKind::SoundObject, XML);
    let item = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase, window, cx));
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    view.update(|window, cx| {
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(
                gpui::component::dock::DockPlacement::Bottom,
                px(620.),
                window,
                cx,
            )
        });
    });
    view.run_until_parked();
    let (history, playback) = view.update(|_, cx| {
        let history = item
            .read(cx)
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .history_state();
        let player = shell.read(cx).player.clone();
        (history, player.update(cx, |player, _| player.watch_edits()))
    });
    for text in ["-12", "invalid"] {
        let position = view.debug_bounds("mixer-level-value-1").unwrap().center();
        let button = MouseButton::Left;
        let modifiers = Modifiers::default();
        view.simulate_event(MouseDownEvent {
            position,
            button,
            modifiers,
            click_count: 2,
            first_mouse: false,
        });
        view.simulate_event(MouseUpEvent {
            position,
            button,
            modifiers,
            click_count: 2,
        });
        view.run_until_parked();
        assert!(
            view.debug_bounds("mixer-level-input-1").is_some(),
            "{text} at {position:?}, panel {:?}",
            view.debug_bounds("mixer-panel")
        );
        view.simulate_input(text);
        view.run_until_parked();
        let focus = view.update(|window, cx| window.focused(cx).unwrap());
        click(&mut view, "library-score-test");
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert_eq!(window.focused(cx), Some(focus));
            assert!(shell.read(cx).mixer_editing(cx));
            assert_eq!(
                history,
                item.read(cx)
                    .project
                    .read(cx)
                    .history()
                    .unwrap()
                    .document()
                    .history_state()
            );
        });
        assert!(!playback.load(Ordering::Acquire));
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
    click(&mut view, "library-score-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
}
