use super::{click, double_click, edit, setup};
use crate::test_support::TARGETS;
use gpui_kit::{self as gpui, App, Modifiers, MouseButton, TestAppContext, point, px, size};

const FIRST: &str = "timeline-layer-name-0-0";
const SECOND: &str = "timeline-layer-name-0-1";

fn rows() -> String {
    TARGETS
        .replace(
            "<soundLayer name=\"Layer 1\">",
            r#"<soundLayer name="Above"/><soundLayer name="Layer 1">"#,
        )
        .replace(
            "\n  </score>",
            r#"<soundObject type="blue.soundObject.PolyObject">
            <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
            <subjectiveDuration type="BEATS"><csoundBeats>4</csoundBeats></subjectiveDuration>
            <name>Other group</name><timeBehavior>2</timeBehavior>
            <soundLayer name="Other"/>
          </soundObject></score>"#,
        )
        .replace(
            "      </soundLayer>\n    </soundObject>",
            "      </soundLayer><soundLayer name=\"Below\"/>\n    </soundObject>",
        )
}

#[gpui::test]
fn push_moves_one_block_and_follows_keys_through_history(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history.document().keyed_score_timeline(),
            history.undo_label(),
            history.dirty(),
        )
    };
    let before = cx.read(state);
    click(&mut view, SECOND);
    view.simulate_keystrokes("shift-down alt-up");
    view.run_until_parked();
    let after = cx.read(state);
    let mut expected = before.0.clone();
    expected[0].layers.rotate_left(1);
    assert_eq!(after, (expected, Some("Move Layer"), true));
    let selected = |cx: &App| timeline.read(cx).layer_selection.keys.clone();
    let keys = cx.read(selected);
    assert_eq!(keys.len(), 2);
    view.simulate_keystrokes("alt-up");
    view.run_until_parked();
    assert_eq!(cx.read(state), after);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    assert_eq!(cx.read(selected), keys);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), after);
    assert_eq!(cx.read(selected), keys);
    click(&mut view, FIRST);
    let second = view.debug_bounds(SECOND).unwrap().center();
    view.simulate_click(
        second,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert_eq!(cx.read(selected), keys);
    view.simulate_keystrokes("alt-down");
    view.run_until_parked();
    assert_eq!(cx.read(state).0, before.0);
}

#[gpui::test]
fn header_focus_skips_controls_and_rejects_cross_group_pushes(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let selected = |cx: &App| timeline.read(cx).layer_selection.keys.clone();
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let original = cx.read(revision);
    click(&mut view, FIRST);
    view.simulate_keystrokes("down down shift-down alt-up alt-down");
    view.run_until_parked();
    assert_eq!(cx.read(revision), original);
    let keys = cx.read(selected);
    assert_eq!(keys.len(), 2);
    click(&mut view, "timeline-mute-0-0");
    assert_eq!(cx.read(selected), keys);
    let nested = cx.read(|cx| timeline.read(cx).groups[0].layers[1].objects[1].key.clone());
    timeline.update(cx, |s, cx| {
        s.navigate(&super::super::Navigate::Enter(nested), cx)
    });
    assert!(cx.read(selected).is_empty());
}

#[gpui::test]
fn header_press_settles_text_and_rename_before_reordering(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let layers = |cx: &App| timeline.read(cx).groups[0].layers.clone();
    let originals = cx.read(layers);
    edit(&mut view, &project, "i1 0 2 660 0.2");
    click(&mut view, SECOND);
    assert!(cx.read(|cx| timeline.read(cx).layer_selection.focused(&originals[1].key)));
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    double_click(&mut view, FIRST);
    view.simulate_input("Lead");
    view.simulate_keystrokes("alt-up");
    view.run_until_parked();
    assert_eq!(cx.read(layers), originals);
    click(&mut view, SECOND);
    assert_eq!(cx.read(layers)[0].name, "Lead");
    view.simulate_keystrokes("alt-up");
    view.run_until_parked();
    assert_eq!(cx.read(layers)[0].key, originals[1].key);
    assert_eq!(cx.read(layers)[1].name, "Lead");
}

#[gpui::test]
fn header_press_keeps_invalid_height_then_applies_correction(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, &rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let at = view.debug_bounds(FIRST).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
    view.simulate_keystrokes("up up right right up up enter");
    view.run_until_parked();
    view.simulate_input("9999");
    let other = view.debug_bounds(SECOND).unwrap().center();
    view.simulate_mouse_move(other, None, mods);
    view.simulate_mouse_down(other, MouseButton::Right, mods);
    view.simulate_mouse_up(other, MouseButton::Right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("score-header-remove").is_none());
    assert!(cx.read(|cx| timeline.read(cx).layer_renaming()));
    click(&mut view, SECOND);
    assert!(cx.read(|cx| timeline.read(cx).layer_renaming()));
    assert!(cx.read(|cx| timeline.read(cx).layer_selection.keys.is_empty()));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("88");
    let spacer = view.debug_bounds("timeline-add-layer-0").unwrap().center();
    view.simulate_mouse_move(spacer, None, mods);
    view.simulate_mouse_down(spacer, MouseButton::Right, mods);
    view.simulate_mouse_up(spacer, MouseButton::Right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("score-header-Add Layer").is_none());
    assert!(cx.read(|cx| timeline.read(cx).layer_renaming()));
    click(&mut view, SECOND);
    cx.read(|cx| {
        let score = timeline.read(cx);
        assert_eq!(score.groups[0].layers[0].height, 88);
        assert!(
            score
                .layer_selection
                .focused(&score.groups[0].layers[1].key)
        );
    });
}

#[gpui::test]
fn keyboard_reveals_the_reordered_row_in_both_columns(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        "<soundLayer name=\"Layer 1\">",
        &format!(
            "{}<soundLayer name=\"Layer 1\">",
            "<soundLayer name=\"Row\" heightIndex=\"2\"/>".repeat(12)
        ),
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.simulate_resize(size(px(900.), px(540.)));
    view.run_until_parked();
    click(&mut view, FIRST);
    for (keys, header, lane) in [
        (
            "down down down down down down down down down down",
            "timeline-layer-0-10",
            "timeline-lane-0-10",
        ),
        ("alt-down", "timeline-layer-0-11", "timeline-lane-0-11"),
        (
            "up up up up up up up up up up up",
            "timeline-layer-0-0",
            "timeline-lane-0-0",
        ),
    ] {
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        let row = view.debug_bounds(header).unwrap();
        assert_eq!(row.top(), view.debug_bounds(lane).unwrap().top());
        cx.read(|cx| {
            let s = timeline.read(cx);
            let viewport = s.left_scroll.bounds();
            assert!(
                row.top() >= viewport.top() && row.bottom() <= viewport.bottom(),
                "{row:?} {viewport:?}"
            );
            assert_eq!(s.left_scroll.offset().y, s.scroll.offset().y);
        });
    }
}

#[gpui::test]
fn only_a_completed_plain_canvas_gesture_resets_the_anchor(cx: &mut TestAppContext) {
    let (_dir, shell, _, mut view) = setup(cx, &rows());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let selected = |cx: &App| timeline.read(cx).layer_selection.keys.len();
    click(&mut view, SECOND);
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    let at = point(lane.left() + px(30.), lane.center().y);
    let mods = Modifiers::default();
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..mods
        },
    );
    view.run_until_parked();
    assert_eq!(cx.read(selected), 1);
    view.simulate_mouse_down(at, MouseButton::Left, mods);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(at, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(selected), 1);
    view.simulate_click(at, mods);
    view.run_until_parked();
    assert_eq!(cx.read(selected), 0);
}
