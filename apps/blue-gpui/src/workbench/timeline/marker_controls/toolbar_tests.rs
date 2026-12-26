use super::super::{
    curves::ScoreMode,
    tests::{click, setup},
};
use crate::test_support::TARGETS;
use gpui_kit::{self as gpui, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

fn activate(view: &mut VisualTestContext, key: &'static str) {
    view.simulate_keystrokes(key);
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    view.run_until_parked();
}

#[gpui::test]
fn score_toolbar_keyboard_order_and_activation(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let mode = || cx.read(|cx| timeline.read(cx).curves.mode);
    let state = || cx.read(|cx| project.read(cx).marker_state().unwrap().clone());
    click(&mut view, "score-mode-score");
    view.simulate_keystrokes("tab");
    activate(&mut view, "enter");
    assert_eq!(mode(), ScoreMode::SingleLine);
    view.simulate_keystrokes("tab");
    activate(&mut view, "space");
    assert_eq!(mode(), ScoreMode::MultiLine);
    view.simulate_keystrokes("shift-tab shift-tab");
    activate(&mut view, "enter");
    assert_eq!(mode(), ScoreMode::Score);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.simulate_keystrokes("tab tab tab");
    activate(&mut view, "enter");
    assert!(view.debug_bounds("score-edit-note-processors").is_some());
    view.simulate_keystrokes("escape tab");
    let before = state();
    activate(&mut view, "space");
    assert_ne!(before.snap_enabled, state().snap_enabled);
    view.simulate_keystrokes("tab");
    activate(&mut view, "enter");
    view.simulate_keystrokes("up enter");
    assert_eq!(state().snap_value, "AUTO");
    view.simulate_keystrokes("tab");
    activate(&mut view, "enter");
    view.simulate_keystrokes("down enter");
    assert_ne!(state().markers_visible, before.markers_visible);
}

#[gpui::test]
fn score_toolbar_alignment_and_mode_colors(cx: &mut TestAppContext) {
    check_toolbar(cx, 1200., 768., 100);
}

#[gpui::test]
fn score_toolbar_alignment_and_mode_colors_at_constrained_zoom(cx: &mut TestAppContext) {
    check_toolbar(cx, 900., 650., 120);
}

fn check_toolbar(cx: &mut TestAppContext, width: f32, height: f32, percent: u16) {
    use crate::{style::palette, zoom};
    use gpui_kit::{Hsla, Modifiers, point, px, rgb, rgba, size};
    let (_dir, _, _, mut view) = setup(cx, TARGETS);

    view.simulate_resize(size(px(width), px(height)));
    if percent == 120 {
        view.dispatch_action(zoom::ZoomIn);
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), percent);
    let toolbar = view.debug_bounds("score-toolbar").unwrap();
    let mut left = toolbar.left();
    for id in [
        "score-mode-score",
        "score-mode-single-line",
        "score-mode-multi-line",
        "score-root-processors",
        "timeline-snap-toggle",
        "timeline-snap-menu",
        "timeline-ruler-menu",
    ] {
        let bounds = view.debug_bounds(id).unwrap();
        assert!(
            bounds.left() >= left && bounds.right() <= toolbar.right(),
            "{id}: {bounds:?} in {toolbar:?}"
        );
        assert!(
            (bounds.center().y - toolbar.center().y).abs() <= px(1.),
            "{id}: {bounds:?} in {toolbar:?}"
        );
        left = bounds.right();
    }

    click(&mut view, "score-mode-score");
    let single = view.debug_bounds("score-mode-single-line").unwrap();
    view.simulate_mouse_move(toolbar.origin, None, Modifiers::default());
    view.run_until_parked();
    view.simulate_mouse_move(single.center(), None, Modifiers::default());
    view.run_until_parked();
    let has_fill = |view: &mut VisualTestContext, color| {
        view.update(|w, _| {
            w.painted_quads().iter().any(|q| {
                q.bounds.contains(&single.center().scale(w.scale_factor()))
                    && q.background.as_solid() == Some(color)
            })
        })
    };
    assert!(has_fill(&mut view, Hsla::from(rgb(palette::HOVER))));
    view.simulate_keystrokes("tab");
    activate(&mut view, "enter");
    assert!(has_fill(&mut view, Hsla::from(rgba(palette::SELECTION))));
    view.update(|w, _| {
        // Opaque rectangular borders may paint as four separately masked fills.
        let bounds = single.scale(w.scale_factor());
        let inset = px(1.5).scale(w.scale_factor());
        let center = bounds.center();
        let quads = w.painted_quads();
        for pixel in [
            point(center.x, bounds.top() + inset),
            point(center.x, bounds.bottom() - inset),
            point(bounds.left() + inset, center.y),
            point(bounds.right() - inset, center.y),
        ] {
            assert!(quads.iter().any(|q| {
                q.bounds.contains(&pixel)
                    && q.content_mask.bounds.contains(&pixel)
                    && q.border_color == Hsla::from(rgb(palette::FOCUS))
            }));
        }
    });
}

#[gpui::test]
fn score_toolbar_reveals_each_keyboard_target_in_a_narrow_dock(cx: &mut TestAppContext) {
    use gpui_kit::{component::dock::DockPlacement, px};
    let (_dir, shell, _, mut view) = setup(cx, TARGETS);
    let area = cx.read(|cx| shell.read(cx).area.clone());
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Right, px(1180.), window, cx);
        });
    });
    view.run_until_parked();
    let toolbar = view.debug_bounds("score-toolbar").unwrap();
    assert!(view.debug_bounds("timeline-ruler-menu").unwrap().right() > toolbar.right());
    let controls = [
        "score-mode-score",
        "score-mode-single-line",
        "score-mode-multi-line",
        "score-root-processors",
        "timeline-snap-toggle",
        "timeline-snap-menu",
        "timeline-ruler-menu",
    ];
    click(&mut view, controls[0]);
    for (key, id) in controls
        .iter()
        .skip(1)
        .map(|id| ("tab", *id))
        .chain(controls.iter().rev().skip(1).map(|id| ("shift-tab", *id)))
    {
        view.simulate_keystrokes(key);
        view.run_until_parked();
        let bounds = view.debug_bounds(id).unwrap();
        assert!(
            bounds.left() >= toolbar.left() && bounds.right() <= toolbar.right(),
            "{key} to {id}: {bounds:?} in {toolbar:?}"
        );
    }
}
