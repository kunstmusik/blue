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
    view.simulate_keystrokes("up up right down enter");
    view.run_until_parked();
    assert_eq!(cx.read(height), 44);
    open(&mut view);
    view.simulate_keystrokes("up up right up enter");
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
