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

#[gpui::test]
fn track_header_controls_leave_selection_and_midi_focus_independent(cx: &mut TestAppContext) {
    use crate::engine::input::routing::FocusedTarget::Track;
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let (first, second) = cx.read(|cx| {
        let rows = &timeline.read(cx).groups[0].layers;
        (rows[0].key.clone(), rows[1].key.clone())
    });
    let routing = cx.read(|cx| project.read(cx).midi_routing.clone());
    let selected = |cx: &App| timeline.read(cx).layer_selection.keys.clone();
    click(&mut view, FIRST);
    let one = cx.read(selected);
    assert_eq!(one, std::collections::HashSet::from([first.clone()]));
    let unchanged = |cx: &App| {
        assert_eq!(routing.target(), Some(Track(first.clone())));
        assert_eq!(selected(cx), one);
    };
    click(&mut view, "timeline-mute-0-1");
    assert!(cx.read(|cx| timeline.read(cx).groups[0].layers[1].muted));
    cx.read(unchanged);
    click(&mut view, "timeline-solo-0-1");
    assert!(cx.read(|cx| timeline.read(cx).groups[0].layers[1].solo));
    cx.read(unchanged);
    let mods = Modifiers::default();
    let from = view
        .debug_bounds("timeline-layer-resize-0-1")
        .unwrap()
        .center();
    let to = from + point(px(0.), px(12.));
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.run_until_parked();
    cx.read(unchanged);
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        let rows = &timeline.read(cx).groups[0].layers;
        assert_eq!((rows[0].height, rows[1].height), (66, 78));
        unchanged(cx);
    });
    click(&mut view, "timeline-automation-0-1");
    cx.read(unchanged);
    assert!(view.debug_bounds("timeline-automation-popup").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    let revision = |cx: &App| project.read(cx).document().unwrap().revision();
    let before = cx.read(revision);
    let instrument = view
        .debug_bounds("timeline-instrument-0-1")
        .unwrap()
        .center();
    view.simulate_mouse_down(instrument, MouseButton::Left, mods);
    assert_eq!(routing.target(), Some(Track(first.clone())));
    view.simulate_mouse_up(instrument, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(Track(second.clone())));
    assert_eq!(cx.read(selected), one);

    let free = view.debug_bounds("timeline-layer-0-0").unwrap();
    view.simulate_click(point(free.center().x, free.bottom() - px(10.)), mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(Track(first.clone())));
    let at = view.debug_bounds(SECOND).unwrap().center();
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..mods
        },
    );
    view.run_until_parked();
    assert_eq!(routing.target(), Some(Track(second.clone())));
    assert_eq!(cx.read(selected).len(), 2);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(selected), one);
    assert_eq!(routing.target(), Some(Track(second)));
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    view.simulate_click(point(lane.left() + px(30.), lane.center().y), mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(Track(first)));
    assert_eq!(cx.read(revision), before);
}

#[gpui::test]
fn track_name_right_double_and_inline_presses_keep_their_own_behavior(cx: &mut TestAppContext) {
    use crate::engine::input::routing::FocusedTarget::Track;
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let routing = cx.read(|cx| project.read(cx).midi_routing.clone());
    let key = |cx: &App, i: usize| Track(timeline.read(cx).groups[0].layers[i].key.clone());
    click(&mut view, FIRST);
    let at = view.debug_bounds(SECOND).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(cx.read(|cx| key(cx, 0))));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    double_click(&mut view, SECOND);
    let second = cx.read(|cx| key(cx, 1));
    assert_eq!(routing.target(), Some(second.clone()));
    let selected = cx.read(|cx| timeline.read(cx).layer_selection.keys.clone());
    routing.focus(cx.read(|cx| key(cx, 0)));
    click(&mut view, SECOND);
    assert_eq!(routing.target(), Some(second));
    assert!(cx.read(|cx| timeline.read(cx).layer_renaming()));
    assert_eq!(
        cx.read(|cx| timeline.read(cx).layer_selection.keys.clone()),
        selected
    );
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn stale_track_press_cannot_restore_focus_after_removal_undo_or_float(cx: &mut TestAppContext) {
    use blue_data::project::{ProjectOperation, StructureEdit};
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let routing = cx.read(|cx| project.read(cx).midi_routing.clone());
    let capture = |w: &mut gpui::Window, cx: &mut App| {
        let s = timeline.read(cx);
        s.track_press(
            &s.groups[0].layers[0],
            w.window_handle(),
            crate::window_content_id(w, cx),
            cx,
        )
        .unwrap()
    };
    click(&mut view, FIRST);
    assert!(routing.target().is_some());
    let stale = view.update(capture);
    view.update(|w, cx| {
        let layer = timeline.read(cx).groups[0].layers[0].key.to_opaque_id();
        let patch = project
            .read(cx)
            .document()
            .unwrap()
            .structure_patch(StructureEdit::RemoveLayer { layer });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(ProjectOperation::Structure(patch).into(), w, cx))
        });
    });
    view.run_until_parked();
    assert_eq!(routing.target(), None);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.update(|w, cx| timeline.update(cx, |s, cx| assert!(!stale.focus(s, w, cx))));
    assert_eq!(routing.target(), None);
    let docked = view.update(capture);
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            let pane = s.pane_for(crate::workbench::PanelKey::Score, cx).unwrap();
            s.float_panels(pane.entity_id().into(), false, w, cx);
        })
    });
    view.run_until_parked();
    view.update(|w, cx| timeline.update(cx, |s, cx| assert!(!docked.focus(s, w, cx))));
    assert_eq!(routing.target(), None);
    let host = cx.read(|cx| shell.read(cx).timeline_host(cx).unwrap());
    let mut child = gpui::VisualTestContext::from_window(host, cx);
    child.update(|w, _| w.refresh());
    child.run_until_parked();
    click(&mut child, SECOND);
    assert!(routing.target().is_some());
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_some()));
}

#[gpui::test]
fn track_instrument_click_cannot_span_an_edit_to_the_same_track(cx: &mut TestAppContext) {
    use crate::engine::input::routing::FocusedTarget::Track;
    use blue_data::project::{LayerEdit, ProjectOperation};
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let second = |cx: &App| timeline.read(cx).groups[0].layers[1].key.clone();
    let key = cx.read(second);
    let routing = cx.read(|cx| project.read(cx).midi_routing.clone());
    click(&mut view, FIRST);
    let before = routing.target().unwrap();
    let button = "timeline-instrument-0-1";
    let at = view.debug_bounds(button).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(before.clone()));
    view.update(|w, cx| {
        let patch = project
            .read(cx)
            .document()
            .unwrap()
            .layer_patch(key.to_opaque_id(), LayerEdit::SetMuted { muted: true });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(ProjectOperation::Layer(patch).into(), w, cx));
        });
        w.refresh();
    });
    view.run_until_parked();
    assert_eq!(cx.read(second), key);
    assert!(cx.read(|cx| timeline.read(cx).groups[0].layers[1].muted));
    assert_eq!(view.debug_bounds(button).unwrap().center(), at);
    view.simulate_mouse_up(at, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(routing.target(), Some(before));
    click(&mut view, button);
    assert_eq!(routing.target(), Some(Track(key)));
}

#[gpui::test]
fn track_header_routes_after_settling_text_on_plain_and_shift_presses(cx: &mut TestAppContext) {
    use crate::engine::input::routing::FocusedTarget::Track;
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, FIRST);
    for (index, shift, text) in [(1, false, "i1 0 2 660 0.2"), (0, true, "i1 0 2 880 0.2")] {
        let revision = cx.read(|cx| project.read(cx).document().unwrap().revision());
        edit(&mut view, &project, text);
        assert!(cx.read(|cx| project.read(cx).pending(cx)));
        let at = if shift {
            let free = view.debug_bounds("timeline-layer-0-0").unwrap();
            point(free.center().x, free.bottom() - px(10.))
        } else {
            view.debug_bounds(SECOND).unwrap().center()
        };
        view.simulate_click(
            at,
            Modifiers {
                shift,
                ..Default::default()
            },
        );
        view.run_until_parked();
        cx.read(|cx| {
            let p = project.read(cx);
            let t = timeline.read(cx);
            let key = &t.groups[0].layers[index].key;
            assert!(!p.pending(cx));
            assert_eq!(p.document().unwrap().revision(), revision + 1);
            assert!(t.layer_selection.focused(key));
            assert_eq!(t.layer_selection.keys.len(), if shift { 2 } else { 1 });
            assert_eq!(p.midi_routing.target(), Some(Track(key.clone())));
        });
    }
}

#[gpui::test]
fn track_focus_follows_selection_immediately_after_mixer_settlement(cx: &mut TestAppContext) {
    use crate::engine::input::routing::FocusedTarget::Track;
    let (_dir, shell, project, mut view) = setup(cx, &crate::test_support::midi_tracks());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, FIRST);
    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("2");
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).mixer_draft));
    let at = view.debug_bounds(SECOND).unwrap().center();
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    cx.read(|cx| {
        let timeline = timeline.read(cx);
        let key = &timeline.groups[0].layers[1].key;
        assert!(!timeline.mixer_draft);
        assert_eq!(timeline.layer_selection.keys.len(), 2);
        assert!(timeline.layer_selection.focused(key));
        assert_eq!(
            project.read(cx).midi_routing.target(),
            Some(Track(key.clone()))
        );
    });
}
