use super::*;
use gpui::{MouseButton::Left, ScrollDelta};

fn tall_score_xml() -> String {
    let end = TARGETS.rfind("</soundLayer>").unwrap() + "</soundLayer>".len();
    format!(
        "{}{}{}",
        &TARGETS[..end],
        "<soundLayer name=\"Tall\" heightIndex=\"4\" />".repeat(12),
        &TARGETS[end..]
    )
}

#[gpui::test]
fn horizontal_scroll_keeps_left_headers_fixed_and_syncs_ruler_with_lanes(cx: &mut TestAppContext) {
    let (_dir, shell, _project, mut view) = setup(cx, &tall_score_xml());
    let timeline = magnified(&shell, &mut view);
    view.run_until_parked();

    let manage_before = view.debug_bounds("score-manager-open").unwrap();
    let layer_before = view.debug_bounds("timeline-layer-0-0").unwrap();
    let tick_before = view.debug_bounds("timeline-tick-0").unwrap();
    let block_before = view.debug_bounds(FIRST).unwrap();

    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.follow_playhead = false;
            t.scroll.set_offset(point(px(-240.), px(0.)));
            cx.notify();
        });
    });
    view.run_until_parked();

    cx.read(|cx| {
        let t = timeline.read(cx);
        assert_eq!(t.header_scroll.offset().x, t.scroll.offset().x);
        assert!(t.scroll.offset().x < px(0.));
    });
    assert_eq!(
        view.debug_bounds("score-manager-open").unwrap(),
        manage_before
    );
    assert_eq!(
        view.debug_bounds("timeline-layer-0-0").unwrap(),
        layer_before
    );
    let dx_tick = view.debug_bounds("timeline-tick-0").unwrap().left() - tick_before.left();
    let dx_block = view.debug_bounds(FIRST).unwrap().left() - block_before.left();
    assert!((dx_tick - dx_block).abs() <= px(1.));
    assert!(dx_tick < px(0.));
}

#[gpui::test]
fn vertical_scroll_keeps_top_headers_fixed_and_syncs_left_headers_with_lanes(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, _project, mut view) = setup(cx, &tall_score_xml());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.run_until_parked();

    let ruler_before = view.debug_bounds("timeline-ruler").unwrap();
    let manage_before = view.debug_bounds("score-manager-open").unwrap();
    let header_before = view.debug_bounds("timeline-layer-0-0").unwrap();
    let lane_before = view.debug_bounds("timeline-lane-0-0").unwrap();
    assert_eq!(header_before.top(), lane_before.top());

    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.scroll.set_offset(point(px(0.), px(-120.)));
            cx.notify();
        });
    });
    view.run_until_parked();

    cx.read(|cx| {
        let t = timeline.read(cx);
        assert_eq!(t.left_scroll.offset().y, t.scroll.offset().y);
        assert!(t.scroll.offset().y < px(0.));
    });
    assert_eq!(view.debug_bounds("timeline-ruler").unwrap(), ruler_before);
    assert_eq!(
        view.debug_bounds("score-manager-open").unwrap(),
        manage_before
    );
    let header_after = view.debug_bounds("timeline-layer-0-0").unwrap();
    let lane_after = view.debug_bounds("timeline-lane-0-0").unwrap();
    assert_eq!(header_after.top(), lane_after.top());
    assert!(header_after.top() < header_before.top());
}

#[gpui::test]
fn header_horizontal_and_left_vertical_scroll_sync_back_to_main_body(cx: &mut TestAppContext) {
    let (_dir, shell, _project, mut view) = setup(cx, &tall_score_xml());
    let timeline = magnified(&shell, &mut view);
    view.run_until_parked();

    // Horizontal wheel on the top ruler propagates into the score body.
    let ruler_y = view.debug_bounds("timeline-ruler").unwrap().center().y;
    let header_bounds = cx.read(|cx| timeline.read(cx).header_scroll.bounds());
    let ruler = point(header_bounds.left() + px(40.), ruler_y);
    view.simulate_event(gpui::ScrollEvent {
        position: ruler,
        delta: ScrollDelta::Pixels(point(px(-150.), px(0.))),
        ..Default::default()
    });
    view.run_until_parked();
    cx.read(|cx| {
        let t = timeline.read(cx);
        assert!(t.header_scroll.offset().x < px(0.));
        assert_eq!(t.scroll.offset().x, t.header_scroll.offset().x);
    });

    // Vertical wheel on the left layer headers propagates into the score body.
    let left_layer = view.debug_bounds("timeline-layer-0-0").unwrap().center();
    view.simulate_event(gpui::ScrollEvent {
        position: left_layer,
        delta: ScrollDelta::Pixels(point(px(0.), px(-100.))),
        ..Default::default()
    });
    view.run_until_parked();
    cx.read(|cx| {
        let t = timeline.read(cx);
        assert!(t.left_scroll.offset().y < px(0.));
        assert_eq!(t.scroll.offset().y, t.left_scroll.offset().y);
    });
}

#[gpui::test]
fn split_divider_drags_clamps_cancels_and_responds_to_keyboard(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.run_until_parked();

    let dirty_before = cx.read(|cx| project.read(cx).history().unwrap().dirty());
    let divider = view.debug_bounds("score-split-divider").unwrap();
    let start = divider.center();
    let width = |view: &mut VisualTestContext| {
        view.update(|window, cx| timeline.read(cx).split.width_px(window))
    };
    let baseline = width(&mut view);
    assert!((baseline - 206.).abs() <= 1.);

    // Drag right and press Escape to cancel back to baseline.
    let mods = Modifiers::default();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(start + point(px(60.), px(0.)), Left, mods);
    view.run_until_parked();
    assert!((width(&mut view) - (baseline + 60.)).abs() <= 1.);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(start + point(px(60.), px(0.)), Left, mods);
    view.run_until_parked();
    assert!((width(&mut view) - baseline).abs() <= 1.);

    // Drag right and release to commit.
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(start + point(px(40.), px(0.)), Left, mods);
    view.simulate_mouse_up(start + point(px(40.), px(0.)), Left, mods);
    view.run_until_parked();
    let after_drag = width(&mut view);
    assert!((after_drag - (baseline + 40.)).abs() <= 1.);
    let ruler_left = view.debug_bounds("timeline-ruler").unwrap().left();
    let layer_right = view.debug_bounds("timeline-layer-0-0").unwrap().right();
    assert!((ruler_left - layer_right - px(6.)).abs() <= px(1.));

    // Keyboard resizing on the focused divider.
    view.simulate_keystrokes("right");
    view.run_until_parked();
    assert!((width(&mut view) - (after_drag + 24.)).abs() <= 1.);
    view.simulate_keystrokes("shift-left");
    view.run_until_parked();
    assert!((width(&mut view) - (after_drag - 72.)).abs() <= 1.);
    view.simulate_keystrokes("home");
    view.run_until_parked();
    assert!((width(&mut view) - 80.).abs() <= 1.);
    view.simulate_keystrokes("end");
    view.run_until_parked();
    let max_width = width(&mut view);
    let scroll_width = cx.read(|cx| timeline.read(cx).scroll.bounds().size.width);
    assert!(max_width > 206.);
    assert!(scroll_width >= px(199.));

    // Split resizing is view-only and never dirties project history.
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().dirty()),
        dirty_before
    );
}

#[gpui::test]
fn timeline_zoom_while_scrolled_preserves_left_header_position(cx: &mut TestAppContext) {
    let (_dir, shell, _project, mut view) = setup(cx, &tall_score_xml());
    let timeline = magnified(&shell, &mut view);
    view.run_until_parked();

    let manage_before = view.debug_bounds("score-manager-open").unwrap();
    view.update(|_, cx| {
        timeline.update(cx, |t, cx| {
            t.follow_playhead = false;
            t.scroll.set_offset(point(px(-200.), px(0.)));
            cx.notify();
        });
    });
    view.run_until_parked();

    let (beat_before, left_before) = view.update(|window, cx| {
        let t = timeline.read(cx);
        let rem = window.rem_size();
        let axis = t.axis(
            t.sections().iter().flat_map(|s| s.layers),
            t.project.read(cx).transport(),
            None,
            t.scroll.bounds().size.width / rem,
            t.header_width(window),
        );
        (axis.beat(-t.scroll.offset().x / rem), t.scroll.offset().x)
    });
    assert!(left_before < px(0.));

    click(&mut view, "timeline-in");
    view.run_until_parked();

    assert_eq!(
        view.debug_bounds("score-manager-open").unwrap(),
        manage_before
    );
    let beat_after = view.update(|window, cx| {
        let t = timeline.read(cx);
        let rem = window.rem_size();
        assert_eq!(t.header_scroll.offset().x, t.scroll.offset().x);
        let axis = t.axis(
            t.sections().iter().flat_map(|s| s.layers),
            t.project.read(cx).transport(),
            None,
            t.scroll.bounds().size.width / rem,
            t.header_width(window),
        );
        axis.beat(-t.scroll.offset().x / rem)
    });
    assert!(
        (beat_after - beat_before).abs() <= 0.1,
        "beat_before={beat_before}, beat_after={beat_after}"
    );
}
