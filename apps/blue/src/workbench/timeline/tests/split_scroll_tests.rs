use super::*;
use gpui::{MouseButton::Left, ScrollDelta};

#[test]
fn wheel_gestures_belong_to_the_same_command_over_rows_and_empty_space() {
    use super::super::{
        ScoreWheel::{Height, Scroll, Zoom},
        score_wheel,
    };

    let mut event = gpui::ScrollEvent {
        modifiers: Modifiers {
            control: true,
            ..Default::default()
        },
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    };
    assert_eq!(score_wheel(&event, false), Height);
    assert_eq!(score_wheel(&event, true), Zoom);
    event.delta = ScrollDelta::Pixels(point(px(0.), px(-49.)));
    assert_eq!(score_wheel(&event, false), Zoom);
    event.delta = ScrollDelta::Pixels(point(px(0.), px(-50.)));
    assert_eq!(score_wheel(&event, false), Height);
    for pixels in [-61., -60., -51., 50., 51., 60., 61.] {
        event.delta = ScrollDelta::Pixels(point(px(0.), px(pixels)));
        assert_eq!(score_wheel(&event, false), Height);
        assert_eq!(score_wheel(&event, true), Zoom);
    }
    event.modifiers.platform = true;
    assert_eq!(score_wheel(&event, true), Height);
    event.modifiers.shift = true;
    assert_eq!(score_wheel(&event, false), Scroll);
    assert_eq!(score_wheel(&event, true), Scroll);
    event.modifiers.alt = true;
    assert_eq!(score_wheel(&event, true), Zoom);
    assert_eq!(score_wheel(&event, false), Zoom);
}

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
    let grip = view.debug_bounds("score-split-divider-grip").unwrap();
    assert_eq!(divider.size.width, px(12.));
    assert_eq!(grip.size, gpui::size(px(1.), px(40.)));
    let start = divider.center();
    assert!((grip.center().x - start.x).abs() <= px(1.));
    assert!((grip.center().y - start.y).abs() <= px(1.));
    let width = |view: &mut VisualTestContext| {
        view.update(|window, cx| timeline.read(cx).split.width_px(window))
    };
    let baseline = width(&mut view);
    assert!((baseline - 200.).abs() <= 1.);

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
    assert!((ruler_left - layer_right - px(12.)).abs() <= px(1.));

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
    assert!(max_width > 200.);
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

    zoom_score(&mut view, true);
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

#[gpui::test]
fn divider_settles_layer_name_without_starting_a_resize(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let layer_name = |cx: &gpui::App| {
        project.read(cx).document().unwrap().keyed_score_timeline()[0].layers[0]
            .name
            .clone()
    };
    let original = cx.read(layer_name);
    double_click(&mut view, "timeline-layer-name-0-0");
    view.simulate_input("Bass");
    let start = view.debug_bounds("score-split-divider").unwrap().center();
    let end = start + point(px(50.), px(0.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(layer_name), "Bass");
    assert_eq!(cx.read(|cx| timeline.read(cx).split_width()), 200.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer_name), original);
}

fn check_timing_header(view: &mut VisualTestContext, editable: bool) -> bool {
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        let checkbox =
            gpui::base::test_support::find(window, &[], &"timeline-use-tempo".into()).unwrap();
        assert_eq!(checkbox.label(), Some("Use Tempo"));
        assert_eq!(checkbox.disabled().unwrap_or(false), !editable);
        checkbox.checked().unwrap()
    })
}

#[gpui::test]
fn rendered_transport_and_score_labels_use_regular_role_metrics(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};

    let probe = Probe::start();
    let (_dir, _shell, _project, _view) = setup(cx, crate::test_support::SINE);
    for (label, role, color) in [
        ("PLAYHEAD", TextRole::Subheadline, palette::CONTROL_MUTED),
        ("SELECTION", TextRole::Subheadline, palette::CONTROL_MUTED),
        ("All Notes Off", TextRole::Callout, palette::BRIGHT),
        ("0", TextRole::Subheadline, palette::MUTED),
        ("Sine Phrase", TextRole::Subheadline, palette::BRIGHT),
        ("Layer 1", TextRole::Body, palette::LAYER_TEXT),
        ("M", TextRole::Callout, palette::LAYER_DETAIL),
        ("S", TextRole::Callout, palette::LAYER_DETAIL),
        ("A", TextRole::Callout, palette::LAYER_DETAIL),
    ] {
        probe.assert_label(label, role, gpui::rgb(color).into());
    }
}

#[gpui::test]
fn rendered_timing_headers_share_muted_callout_and_keep_the_tempo_toggle(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    let probe = Probe::start();
    let (_dir, shell, project, mut view) = setup(cx, crate::test_support::SINE);
    let muted = gpui::rgb(palette::MUTED).into();
    for label in ["Use Tempo", "Time Signature", "Markers"] {
        probe.assert_label(label, TextRole::Callout, muted);
    }
    let before = check_timing_header(&mut view, true);
    click(&mut view, "timeline-use-tempo");
    assert_ne!(check_timing_header(&mut view, true), before);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|_, cx| timeline.update(cx, |t, cx| t.set_split_width(80., cx)));
    view.run_until_parked();
    for label in ["BPM", "Meter"] {
        probe.assert_label(label, TextRole::Callout, muted);
    }
    assert_ne!(check_timing_header(&mut view, true), before);
    click(&mut view, "timeline-use-tempo");
    assert_eq!(check_timing_header(&mut view, true), before);
    view.dispatch_action(crate::UndoProject);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn rendered_read_only_tempo_header_keeps_the_accessible_disabled_checkbox(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    // Read-only files have no Score pane. A pending draft locks the visible controls.
    let (_dir, _shell, project, mut view) = setup(cx, crate::test_support::SINE);
    let probe = Probe::start();
    // Stage an edit from a different input without moving local focus.
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |e, cx| {
            e.set_value("Pending title", window, cx);
            cx.emit(gpui_kit::component::input::InputEvent::Change);
        });
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).can_set_range(cx)));
    let before = check_timing_header(&mut view, false);
    click(&mut view, "timeline-use-tempo");
    assert_eq!(check_timing_header(&mut view, false), before);
    probe.assert_label(
        "Use Tempo",
        TextRole::Callout,
        gpui::rgb(palette::MUTED).into(),
    );
}

#[gpui::test]
fn narrow_track_header_exposes_both_pages_inside_the_row(cx: &mut TestAppContext) {
    let start = TARGETS.find("<score").unwrap();
    let end = TARGETS.rfind("</score>").unwrap() + "</score>".len();
    let xml = format!(
        r#"{}<score><trackLayerGroup uniqueId="tracks"><tracks>
        <track name="One" uniqueId="one"></track>
        </tracks></trackLayerGroup></score>{}"#,
        &TARGETS[..start],
        &TARGETS[end..]
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|_, cx| timeline.update(cx, |t, cx| t.set_split_width(80., cx)));
    view.run_until_parked();
    let row = view.debug_bounds("timeline-layer-0-0").unwrap();
    let check = |view: &mut VisualTestContext, id: &'static str| {
        let control = view
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert!(
            control.left() >= row.left() && control.right() <= row.right(),
            "{id}"
        );
        assert!(control.size.width >= px(12.), "{id}");
    };
    for id in [
        "timeline-use-tempo",
        "timeline-tempo-expand",
        "timeline-layer-name-0-0",
        "timeline-mute-0-0",
        "timeline-solo-0-0",
        "timeline-more-0-0",
    ] {
        check(&mut view, id);
    }
    click(&mut view, "timeline-more-0-0");
    for id in [
        "timeline-instrument-0-0",
        "timeline-color-0-0",
        "timeline-automation-0-0",
        "timeline-more-0-0",
    ] {
        check(&mut view, id);
    }
    click(&mut view, "timeline-color-0-0");
    assert!(view.debug_bounds("color-picker-hex").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    click(&mut view, "timeline-more-0-0");
    check(&mut view, "timeline-layer-name-0-0");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn manual_horizontal_scroll_suspends_only_the_active_score_run(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &tall_score_xml());
    let timeline = magnified(&shell, &mut view);
    let player = cx.read(|cx| timeline.read(cx).player.clone());
    let saved = cx.read(crate::settings::follow_preferences);
    let follows = |cx: &gpui::App| timeline.read(cx).follow_playhead;
    for ruler in [false, true] {
        view.update(|_, cx| {
            let seconds = project.read(cx).transport().unwrap().seconds_at(10.);
            player.update(cx, |p, cx| {
                p.set_test_pass(seconds);
                cx.notify();
            });
        });
        view.run_until_parked();
        assert!(cx.read(follows));
        let bounds = cx.read(|cx| timeline.read(cx).scroll.bounds());
        assert!(cx.read(|cx| timeline.read(cx).scroll.offset().x < px(0.)));
        view.simulate_event(gpui::ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
            ..Default::default()
        });
        view.run_until_parked();
        assert!(cx.read(follows));
        let position = if ruler {
            point(
                bounds.center().x,
                view.debug_bounds("timeline-ruler").unwrap().center().y,
            )
        } else {
            bounds.center()
        };
        view.simulate_event(gpui::ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(200.), px(0.))),
            ..Default::default()
        });
        view.run_until_parked();
        assert!(!cx.read(follows));
        assert_eq!(cx.read(crate::settings::follow_preferences), saved);
    }
}

#[gpui::test]
fn ruler_drag_and_marker_navigation_suspend_follow_until_next_run(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &marker_fixture());
    let timeline = magnified(&shell, &mut view);
    let (player, scroll) = cx.read(|cx| {
        let t = timeline.read(cx);
        (t.player.clone(), t.scroll.clone())
    });
    let saved = cx.read(crate::settings::follow_preferences);
    let follows = |cx: &gpui::App| timeline.read(cx).follow_playhead;
    for action in ["blue-next", "blue-previous", "blue-rewind", "drag"] {
        view.update(|_, cx| {
            let seconds = project.read(cx).transport().unwrap().seconds_at(10.);
            player.update(cx, |p, cx| {
                p.set_test_pass(seconds);
                cx.notify();
            });
        });
        view.run_until_parked();
        assert!(cx.read(follows));
        if action == "drag" {
            let mods = Modifiers::default();
            let bounds = scroll.bounds();
            let y = view.debug_bounds("timeline-ruler").unwrap().center().y;
            let anchor = point(bounds.center().x, y);
            let edge = point(bounds.left() + px(4.), y);
            let before = scroll.offset().x;
            view.simulate_mouse_move(anchor, None, mods);
            view.simulate_mouse_down(anchor, Left, mods);
            view.simulate_mouse_move(edge, Left, mods);
            view.run_until_parked();
            assert!(!cx.read(follows));
            view.executor()
                .advance_clock(std::time::Duration::from_millis(32));
            view.run_until_parked();
            assert!(scroll.offset().x > before);
            view.simulate_mouse_up(edge, Left, mods);
            view.run_until_parked();
        } else {
            click(&mut view, action);
            assert!(
                scroll
                    .bounds()
                    .contains(&view.debug_bounds("timeline-start").unwrap().center()),
                "{action}"
            );
        }
        assert!(!cx.read(follows), "{action}");
        let after = scroll.offset().x;
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.set_test_elapsed(Some(20.));
                cx.notify();
            })
        });
        view.run_until_parked();
        assert_eq!(scroll.offset().x, after, "{action}");
        assert_eq!(cx.read(crate::settings::follow_preferences), saved);
    }
}

#[gpui::test]
fn line_zoom_clamps_to_both_ends_without_enabling_follow(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen("<score>", "<renderEndTime>60</renderEndTime><score>", 1);
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let scroll = cx.read(|cx| timeline.read(cx).scroll.clone());
    let position = scroll.bounds().center();
    let anchor = position.x - scroll.bounds().left();
    let beat = || (anchor - scroll.offset().x) / px(100.);
    for right in [false, true] {
        view.update(|_, cx| {
            timeline.update(cx, |t, cx| {
                t.follow_playhead = false;
                cx.notify();
            })
        });
        for dy in [1., -1.] {
            if dy < 0. {
                view.update(|_, cx| {
                    timeline.update(cx, |_, cx| {
                        scroll.set_offset(point(
                            if right {
                                -scroll.max_offset().x
                            } else {
                                px(0.)
                            },
                            px(0.),
                        ));
                        cx.notify();
                    })
                });
                view.run_until_parked();
            }
            let before = beat() / if dy > 0. { 1. } else { 2. };
            view.simulate_event(gpui::ScrollEvent {
                position,
                modifiers: Modifiers {
                    alt: true,
                    shift: true,
                    ..Default::default()
                },
                delta: ScrollDelta::Lines(point(0., dy)),
                ..Default::default()
            });
            view.run_until_parked();
            assert_eq!(cx.read(|cx| timeline.read(cx).zoom), u8::from(dy > 0.));
            assert!(!cx.read(|cx| timeline.read(cx).follow_playhead));
            if dy < 0. {
                let limit = if right {
                    -scroll.max_offset().x
                } else {
                    px(0.)
                };
                assert!((scroll.offset().x - limit).abs() <= px(1.));
                if right {
                    assert!(beat() < before);
                } else {
                    assert!(beat() > before);
                }
            }
        }
    }
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
