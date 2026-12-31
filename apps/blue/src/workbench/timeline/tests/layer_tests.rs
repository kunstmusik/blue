use super::*;
use blue_data::project::KeyedTimelineLayer;
use gpui::{MouseButton::Left, Pixels, Point};

const ROW: &str = "timeline-layer-0-0";
const NAME: &str = "timeline-layer-name-0-0";
const RESIZE: &str = "timeline-layer-resize-0-0";
const COLOR: &str = "timeline-color-0-0";

fn row(project: &Entity<ProjectEditor>, cx: &App) -> KeyedTimelineLayer {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()
        .remove(0)
        .layers
        .remove(0)
}

fn begin_resize(view: &mut VisualTestContext, distance: f32) -> Point<Pixels> {
    let from = view.debug_bounds(RESIZE).unwrap().center();
    let to = from + point(px(0.), px(distance));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    to
}

fn paired_rows() -> String {
    TARGETS.replace(
        "<soundLayer name=\"Layer 1\">",
        r#"<soundLayer name="First"/><soundLayer name="Layer 1" heightIndex="2">"#,
    )
}

fn heights(project: &Entity<ProjectEditor>, cx: &App) -> Vec<u64> {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()[0]
        .layers
        .iter()
        .map(|layer| layer.height)
        .collect()
}

fn wheel(view: &mut VisualTestContext, point: Point<Pixels>, delta: f32) {
    view.simulate_event(gpui::ScrollEvent {
        position: point,
        modifiers: Modifiers {
            platform: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
        delta: gpui::ScrollDelta::Lines(gpui::point(0., delta)),
        ..Default::default()
    });
    view.run_until_parked();
}

#[gpui::test]
fn selected_resize_reverses_clamps_and_commits_one_batch(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &paired_rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let read = |cx: &App| heights(&project, cx);
    click(&mut view, NAME);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    assert_eq!(cx.read(read), [22, 66]);
    let start = view.debug_bounds(RESIZE).unwrap().center();
    let mut to = begin_resize(&mut view, 20.);
    let second = "timeline-layer-0-1";
    assert_eq!(view.debug_bounds(second).unwrap().size.height, px(86.));
    assert_eq!(
        view.debug_bounds("timeline-lane-0-1").unwrap().size.height,
        px(85.)
    );
    wheel(&mut view, to, -1.);
    view.simulate_event(gpui::ScrollEvent {
        position: to,
        modifiers: Modifiers {
            alt: true,
            ..Default::default()
        },
        delta: gpui::ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    view.run_until_parked();
    assert_eq!(cx.read(|cx| timeline.read(cx).zoom), 0);
    assert_eq!(cx.read(read), [22, 66]);
    to = start - point(px(0.), px(12.));
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(view.debug_bounds(ROW).unwrap().size.height, px(22.));
    assert_eq!(view.debug_bounds(second).unwrap().size.height, px(54.));
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(read), [22, 54]);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read), [22, 66]);
    let to = begin_resize(&mut view, 20.);
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(read), [42, 86]);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read), [22, 66]);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn blur_restores_selected_rows_and_late_release_cannot_commit(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &paired_rows());
    click(&mut view, NAME);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    let header = view.debug_bounds("timeline-layer-0-1").unwrap();
    let lane = view.debug_bounds("timeline-lane-0-1").unwrap();
    let to = begin_resize(&mut view, 20.);
    assert_ne!(view.debug_bounds("timeline-layer-0-1").unwrap(), header);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(view.debug_bounds("timeline-layer-0-1").unwrap(), header);
    assert_eq!(view.debug_bounds("timeline-lane-0-1").unwrap(), lane);
    assert_eq!(cx.read(|cx| heights(&project, cx)), [22, 66]);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn focused_height_handle_keys_and_wheel_only_change_the_hit_row(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &paired_rows());
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, NAME);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    click(&mut view, RESIZE);
    let read = |cx: &App| heights(&project, cx);
    for (key, expected) in [
        ("down", 23),
        ("shift-down", 33),
        ("up", 32),
        ("shift-up", 22),
        ("end", 660),
        ("home", 22),
        ("down", 23),
    ] {
        view.simulate_keystrokes(key);
        view.run_until_parked();
        assert_eq!(cx.read(read), [expected, 66], "{key}");
    }
    let header = view.debug_bounds(NAME).unwrap().center();
    wheel(&mut view, header, -1.);
    assert_eq!(cx.read(read), [44, 66]);
    let lane = view.debug_bounds("timeline-lane-0-1").unwrap();
    let hit = point(lane.left() + px(30.), lane.center().y);
    assert!(cx.read(|cx| timeline.read(cx).scroll.bounds().contains(&hit)));
    view.simulate_mouse_move(hit, None, Modifiers::default());
    wheel(&mut view, hit, 1.);
    assert_eq!(cx.read(read), [44, 44]);
    assert_eq!(cx.read(|cx| timeline.read(cx).zoom), 0);
    for (key, menu, expected) in [
        ("enter", "up up right right up enter", 22),
        ("space", "up up right right down enter", 44),
    ] {
        click(&mut view, RESIZE);
        view.simulate_keystrokes(key);
        view.run_until_parked();
        view.simulate_keystrokes(menu);
        view.run_until_parked();
        assert_eq!(cx.read(read), [expected, 44], "{key}");
    }
}

#[gpui::test]
fn row_resize_previews_in_both_columns_and_commits_once_at_app_zoom(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let original = cx.read(|cx| row(&project, cx));
    let row_height = |view: &mut VisualTestContext| view.debug_bounds(ROW).unwrap().size.height;
    let block_height = |view: &mut VisualTestContext| view.debug_bounds(FIRST).unwrap().size.height;
    let (before, block_before) = (row_height(&mut view), block_height(&mut view));
    let to = begin_resize(&mut view, 36.3);
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
    let preview = row_height(&mut view);
    assert!((preview - before - px(36.3)).abs() <= px(1.));
    assert!((block_height(&mut view) - block_before - px(36.3)).abs() <= px(1.));

    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    let resized = cx.read(|cx| row(&project, cx));
    assert_eq!(resized.height, original.height + 33);
    assert_eq!(resized.key, original.key);
    assert_eq!(row_height(&mut view), preview);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
    assert_eq!(row_height(&mut view), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), resized);
}

#[gpui::test]
fn escape_and_history_changes_cancel_pending_resize(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| row(&project, cx));
    click(&mut view, "timeline-mute-0-0");
    assert!(cx.read(|cx| row(&project, cx).muted));
    let initial = view.debug_bounds(ROW).unwrap();
    for key in [Some("escape"), None] {
        let to = begin_resize(&mut view, 26.);
        assert!(view.debug_bounds(ROW).unwrap().size.height > initial.size.height);
        if let Some(key) = key {
            view.simulate_keystrokes(key);
        } else {
            view.dispatch_action(crate::UndoProject);
        }
        view.run_until_parked();
        view.simulate_mouse_up(to, Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(view.debug_bounds(ROW).unwrap(), initial);
        let actual = cx.read(|cx| row(&project, cx));
        assert_eq!(original.height, actual.height);
        assert_eq!(actual.muted, key.is_some());
    }
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
}

#[gpui::test]
fn rename_is_transient_until_enter_and_color_drafts_apply_only_on_confirmation(
    cx: &mut TestAppContext,
) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| row(&project, cx));
    for (text, key) in [("discard this", "escape"), ("  Bass  ", "enter")] {
        double_click(&mut view, NAME);
        view.simulate_input(text);
        assert_eq!(cx.read(|cx| row(&project, cx)), original);
        view.simulate_keystrokes(key);
        view.run_until_parked();
    }
    let renamed = cx.read(|cx| row(&project, cx));
    assert_eq!(renamed.name, "Bass");
    assert_eq!(renamed.key, original.key);

    click(&mut view, COLOR);
    click(&mut view, "color-picker-hex");
    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    view.simulate_keystrokes(select_all);
    view.simulate_input("#446688");
    assert_eq!(cx.read(|cx| row(&project, cx)), renamed);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("color-picker-hex").is_none());
    assert_eq!(cx.read(|cx| row(&project, cx)), renamed);

    click(&mut view, COLOR);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!(view.debug_bounds("color-picker-hex").is_none());
    assert_eq!(cx.read(|cx| row(&project, cx)), renamed);

    click(&mut view, COLOR);
    click(&mut view, "color-picker-preset-0");
    let changed = cx.read(|cx| row(&project, cx));
    assert_eq!(changed.background_color as u32, 0xffef4444);
    assert_eq!(changed.objects, original.objects);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), renamed);

    click(&mut view, COLOR);
    click(&mut view, "color-picker-hex");
    view.simulate_keystrokes(select_all);
    view.simulate_input("#446688");
    click(&mut view, NAME);
    assert!(view.debug_bounds("color-picker-hex").is_none());
    assert_eq!(
        cx.read(|cx| row(&project, cx)).background_color as u32,
        0xff446688
    );
}

#[gpui::test]
fn header_height_menu_applies_presets_and_group_default(cx: &mut TestAppContext) {
    use gpui::MouseButton::Right;
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let height = |cx: &App| row(&project, cx).height;
    let default = cx.read(|cx| row(&project, cx).default_height.unwrap());
    let open = |view: &mut VisualTestContext| {
        let at = view.debug_bounds(NAME).unwrap().center();
        let mods = Modifiers::default();
        view.simulate_mouse_move(at, None, mods);
        view.simulate_mouse_down(at, Right, mods);
        view.simulate_mouse_up(at, Right, mods);
        view.run_until_parked();
    };

    open(&mut view);
    view.simulate_keystrokes("up up right right down enter");
    view.run_until_parked();
    assert_eq!(cx.read(height), 44);
    open(&mut view);
    view.simulate_keystrokes("up up right right up enter");
    view.run_until_parked();
    assert_eq!(cx.read(height), default);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(height), 44);
}

#[gpui::test]
fn bottom_scrolled_layer_can_shrink_at_fractional_app_zoom(cx: &mut TestAppContext) {
    let end = TARGETS.rfind("</soundLayer>").unwrap() + "</soundLayer>".len();
    let xml = format!(
        "{}{}{}",
        &TARGETS[..end],
        "<soundLayer name=\"Tall\" heightIndex=\"8\" />".repeat(8),
        &TARGETS[end..]
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let layer = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
            .remove(0)
            .layers
            .pop()
            .unwrap()
    };
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.as_ref().unwrap().clone());
    view.update(|_, cx| {
        timeline.update(cx, |timeline, cx| {
            timeline.scroll.set_offset(point(px(0.), px(-10000.)));
            cx.notify();
        })
    });
    view.run_until_parked();

    let last = "timeline-layer-0-8";
    let from = view
        .debug_bounds("timeline-layer-resize-0-8")
        .unwrap()
        .center();
    let to = from - point(px(0.), px(48.4));
    let before = view.debug_bounds(last).unwrap();
    let mods = Modifiers::default();
    assert!(cx.read(|cx| timeline.read(cx).left_scroll.bounds().contains(&from)));
    let lane = view.debug_bounds("timeline-lane-0-8").unwrap();
    assert_eq!(lane.top(), before.top());
    // `timeline-lane-*` sits inside its row's 1px bottom border; `timeline-layer-*` includes it.
    assert_eq!(lane.size.height + px(1.), before.size.height);
    let original = cx.read(layer);
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    let preview = view.debug_bounds(last).unwrap();
    assert!((before.size.height - preview.size.height - px(48.4)).abs() <= px(1.));
    assert_eq!(preview.top(), before.top());
    assert_eq!(cx.read(layer), original);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(layer).height, original.height - 44);
}

#[gpui::test]
fn save_settles_inline_layer_name_and_undo_leaves_saved_state_dirty(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| row(&project, cx));
    double_click(&mut view, NAME);
    view.simulate_input("Saved Name");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let mut saved_groups = saved.history().unwrap().document().keyed_score_timeline();
    assert_eq!(saved_groups.remove(0).layers.remove(0).name, "Saved Name");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx).name), "Saved Name");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn first_inline_rename_can_be_undone_and_an_unreleased_slider_keeps_redo(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let before = cx.read(|cx| row(&project, cx));
    double_click(&mut view, NAME);
    view.simulate_input("New name");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), before);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Rename Layer")
    );
    click(&mut view, COLOR);
    let hue = view.debug_bounds("color-picker-Hue").unwrap();
    let sat = view.debug_bounds("color-picker-Saturation").unwrap();
    let light = view.debug_bounds("color-picker-Lightness").unwrap();
    assert!(sat.top() >= hue.bottom() && light.top() >= sat.bottom());
    let from = light.center();
    let to = from + point(px(30.), px(0.));
    view.simulate_mouse_down(from, Left, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    let after = cx.read(|cx| row(&project, cx));
    assert_eq!(after.name, "New name");
    assert_eq!(after.background_color, before.background_color);
}

#[gpui::test]
fn overlapping_phrases_retain_a_readable_lane_without_writing_extra_height(
    cx: &mut TestAppContext,
) {
    let xml = crate::test_support::UNTITLED;
    let (prefix, tail) = xml
        .split_once("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let (body, suffix) = tail.split_once("</soundObject>").unwrap();
    let object =
        format!("<soundObject type=\"blue.soundObject.GenericScore\">{body}</soundObject>");
    let score = format!("{prefix}{}{suffix}", object.repeat(3));
    let (_dir, _, project, mut view) = setup(cx, &score);
    let first = view.debug_bounds(FIRST).unwrap();
    let second = view.debug_bounds("timeline-block-0-0-1").unwrap();
    let third = view.debug_bounds("timeline-block-0-0-2").unwrap();
    assert!(first.size.height >= px(16.));
    assert!(first.bottom() <= second.top() && second.bottom() <= third.top());
    assert_eq!(cx.read(|cx| row(&project, cx).height), 22);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    let initial = view.debug_bounds(ROW).unwrap().size.height;
    click(&mut view, RESIZE);
    for (key, expected) in [("down", 23), ("home", 22)] {
        view.simulate_keystrokes(key);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| row(&project, cx).height), expected);
        assert_eq!(view.debug_bounds(ROW).unwrap().size.height, initial);
    }
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    for delta in [-10., 10.] {
        let to = begin_resize(&mut view, delta);
        let displayed = view.debug_bounds(ROW).unwrap().size.height;
        assert_eq!(displayed, initial + px(delta.max(0.)));
        view.simulate_mouse_up(to, Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| row(&project, cx).height),
            if delta < 0. { 22 } else { 64 }
        );
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().dirty()),
            delta > 0.
        );
    }
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx).height), 22);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn one_mute_click_commits_score_text_then_mutes(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    edit(&mut view, &project, "i1 0 2 660 0.2");
    click(&mut view, "timeline-mute-0-0");
    assert!(!cx.has_pending_prompt());
    assert!(cx.read(|cx| row(&project, cx).muted));
    assert!(cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml()
            .contains("660 0.2")
    }));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| row(&project, cx).muted));
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn mute_click_applies_an_inline_name_and_targets_the_same_layer(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| row(&project, cx));
    double_click(&mut view, NAME);
    view.simulate_input("Lead");
    click(&mut view, "timeline-mute-0-0");
    let changed = cx.read(|cx| row(&project, cx));
    assert_eq!(changed.key, original.key);
    assert_eq!(changed.name, "Lead");
    assert!(changed.muted);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| row(&project, cx).muted));
    assert_eq!(cx.read(|cx| row(&project, cx).name), "Lead");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
}

#[gpui::test]
fn height_host_round_trip_before_redraw_revokes_release(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &paired_rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let to = begin_resize(&mut view, 20.);
    view.update(|w, cx| {
        timeline.update(cx, |s, cx| {
            assert!(s.layer_resizing());
            s.structure_host_changed(None, cx);
            s.structure_host_changed(Some(w.window_handle()), cx);
            assert!(!s.layer_resizing());
        })
    });
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| heights(&project, cx)), [22, 66]);
}

#[gpui::test]
fn height_drag_cannot_split_fixed_selection_in_automation_mode(cx: &mut TestAppContext) {
    let xml=TARGETS.replace("  </score>", r#"<patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength>
        <patternLayers><patternLayer name="Fixed"><soundObject type="GenericScore"/><patternData>11</patternData></patternLayer></patternLayers></patternsLayerGroup></score>"#);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, NAME);
    view.simulate_keystrokes("shift-down");
    view.run_until_parked();
    click(&mut view, "score-mode-single-line");
    assert_eq!(
        cx.read(|cx| timeline.read(cx).layer_selection.keys.len()),
        2
    );
    let to = begin_resize(&mut view, 22.);
    assert!(!cx.read(|cx| timeline.read(cx).layer_resizing()));
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

fn precise_ctrl(view: &mut VisualTestContext, position: Point<Pixels>, dy: f32) {
    view.simulate_event(gpui::ScrollEvent {
        position,
        modifiers: Modifiers {
            control: true,
            ..Default::default()
        },
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(dy))),
        ..Default::default()
    });
    view.run_until_parked();
}

#[gpui::test]
fn precise_ctrl_zoom_reverses_anchors_and_keeps_the_saved_project(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let snapshot = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        history.document().project().unwrap().save_xml()
    };
    let xml = cx.read(snapshot);
    let first = view.debug_bounds(FIRST).unwrap();
    let position = first.center();
    let player = cx.read(|cx| timeline.read(cx).player.clone());
    view.update(|_, cx| {
        let seconds = project.read(cx).transport().unwrap().seconds_at(1.);
        player.update(cx, |p, cx| {
            p.set_test_pass(seconds);
            cx.notify();
        });
    });
    view.run_until_parked();
    let follows = |cx: &App| {
        let timeline = timeline.read(cx);
        timeline.follow_session.is_some() && timeline.follow_playhead
    };
    assert!(cx.read(follows));
    // Each event stays below the non-Mac height shortcut. Check actual rendered
    // spacing, then beat 1 at the pointer (the first phrase covers beats 0..2).
    for (dy, step) in [
        (20., 0),
        (20., 0),
        (20., 1),
        (-40., 1),
        (30., 1),
        (29., 1),
        (2., 2),
        (-30., 2),
        (-30., 1),
    ] {
        precise_ctrl(&mut view, position, dy);
        let block = view.debug_bounds(FIRST).unwrap();
        assert_eq!(cx.read(|cx| timeline.read(cx).zoom), step);
        assert_eq!(block.size.width, first.size.width * f32::from(1u8 << step));
        assert!((block.center().x - position.x).abs() <= px(1.));
        assert!(cx.read(follows));
        assert_eq!(cx.read(|cx| heights(&project, cx)), [22]);
        assert_eq!(cx.read(zoom::percent), 100);
    }
    let after_zoom = cx.read(snapshot);
    assert_eq!(after_zoom, xml);
    let saved = dir.path().join("saved.blue");
    std::fs::write(&saved, after_zoom).unwrap();
    let (_shell, mut view2) =
        crate::test_support::open(cx, crate::Input::from(ProjectEditor::open(saved, true)));
    view2.run_until_parked();
    assert_eq!(
        view2.debug_bounds(FIRST).unwrap().size.width,
        first.size.width
    );
}

#[gpui::test]
fn canceled_layer_resize_discards_partial_ctrl_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let position = view.debug_bounds(FIRST).unwrap().center();
    precise_ctrl(&mut view, position, 40.);
    assert_eq!(cx.read(|cx| timeline.read(cx).wheel_zoom), px(40.));
    let end = begin_resize(&mut view, 24.);
    assert_eq!(view.debug_bounds(ROW).unwrap().size.height, px(46.));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.simulate_mouse_up(end, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(view.debug_bounds(ROW).unwrap().size.height, px(22.));
    precise_ctrl(&mut view, position, 20.);
    assert_eq!(cx.read(|cx| timeline.read(cx).zoom), 0);
    precise_ctrl(&mut view, position, 40.);
    assert_eq!(cx.read(|cx| timeline.read(cx).zoom), 1);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn keyboard_preset_traversal_keeps_color_until_activation(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| row(&project, cx));
    click(&mut view, COLOR);
    tab_to_button(&mut view, "Set color #f97316");
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
    crate::test_support::press_key(&mut view, "shift-tab");
    crate::test_support::press_key(&mut view, "space");
    assert_eq!(
        cx.read(|cx| row(&project, cx)).background_color as u32,
        0xffef4444
    );
    assert!(view.debug_bounds("color-picker-preset-0").is_none());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| row(&project, cx)), original);
}
