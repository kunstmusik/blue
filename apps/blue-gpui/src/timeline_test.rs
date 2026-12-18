use super::{Axis, MAX_ZOOM, Preview};
use crate::{
    Input,
    workbench::{
        Playback, Workbench,
        zoom_test::{init, open},
    },
    zoom,
};
use gpui_kit::{
    self as gpui, App, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext,
    component::dock::DockPlacement, px, size,
};

const TARGETS: &str = include_str!("../../../rust/crates/blue-data/tests/targets.blue");
const FIRST: &str = "timeline-block-0-0-0";
const SECOND: &str = "timeline-block-0-0-1";

fn setup(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<Preview>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("score.blue");
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(Preview::open(path, true)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let p = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert_eq!(shell.read(cx).groups[0].1[0].read(cx).title, "Score");
        p.clone()
    });
    (dir, shell, p, view)
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn edit(view: &mut VisualTestContext, p: &Entity<Preview>, text: &'static str) {
    view.update(|window, cx| {
        let score = p.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |e, cx| {
            e.set_value(text, window, cx);
            e.focus(window, cx);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn nested_selection_guards_drafts_and_edits_only_the_clicked_target(cx: &mut TestAppContext) {
    let (dir, shell, p, mut view) = setup(cx, TARGETS);
    let targets = cx.read(|cx| {
        p.read(cx)
            .history
            .as_ref()
            .unwrap()
            .document()
            .score_targets()
    });
    let selected = |cx: &App| p.read(cx).selected_score().unwrap().to_string();
    let first = view
        .debug_bounds(FIRST)
        .expect("Score should be visible on open");
    let second = view.debug_bounds(SECOND).unwrap();
    assert_eq!(first.right(), second.left());
    edit(&mut view, &p, "i1 0 2 330 0.2");
    click(&mut view, SECOND);
    let inner = view.debug_bounds(FIRST).unwrap();
    assert_eq!(first.left(), inner.left());
    click(&mut view, FIRST);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(selected(cx), targets[0].id);
        let p = p.read(cx);
        assert!(p.pending(cx));
        assert!(p.history.as_ref().unwrap().undo_label().is_none());
        assert!(
            p.draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .contains("330")
        );
    });
    click(&mut view, FIRST);
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert_eq!(cx.read(selected), targets[1].id);
    edit(&mut view, &p, "i1 0 2 660 0.2");
    click(&mut view, "timeline-back");
    click(&mut view, FIRST);
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(selected(cx), targets[0].id);
        let p = p.read(cx);
        let history = p.history.as_ref().unwrap();
        let after = history.document().score_targets();
        assert_eq!(after[0], targets[0]);
        assert_eq!(after[1].id, targets[1].id);
        assert!(after[1].text.contains("660"));
        assert_eq!(history.undo_label(), Some("Edit GenericScore text"));
        assert!(p.csd.as_ref().unwrap().contains("660"));
        assert!(!shell.read(cx).player.read(cx).active());
    });
    view.dispatch_action(crate::UndoProject);
    cx.read(|cx| {
        assert_eq!(
            p.read(cx)
                .history
                .as_ref()
                .unwrap()
                .document()
                .score_targets(),
            targets
        )
    });
    view.dispatch_action(crate::RedoProject);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = Preview::open(dir.path().join("score.blue"), true);
    let after = saved.history.unwrap().document().score_targets();
    assert_eq!(after[0].text, targets[0].text);
    assert!(after[1].text.contains("660"));
    assert!(view.debug_bounds(FIRST).is_some());
}

#[gpui::test]
fn independent_zoom_and_revealed_inspector_use_the_painted_block(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| {
        p.read(cx)
            .history
            .as_ref()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml()
    });
    let width = |v: &mut VisualTestContext| v.debug_bounds(FIRST).unwrap().size.width;
    let initial = width(&mut view);
    click(&mut view, "timeline-in");
    assert_eq!(width(&mut view), initial * 2.);
    assert_eq!(cx.read(zoom::percent), 100);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!((f32::from(width(&mut view)) - f32::from(initial) * 2.2).abs() <= 1.);
    click(&mut view, "timeline-out");
    assert_eq!(cx.read(zoom::percent), 110);
    click(&mut view, SECOND);
    let area = cx.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Right, window, cx)
        })
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Right)));
    click(&mut view, FIRST);
    cx.read(|cx| {
        assert!(area.read(cx).is_dock_open(DockPlacement::Right));
        let p = p.read(cx);
        assert!(
            p.draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .contains("550")
        );
        let h = p.history.as_ref().unwrap();
        assert!(!h.dirty());
        assert_eq!(h.document().project().unwrap().save_xml(), original);
    });
    view.update(|window, cx| shell.update(cx, |s, cx| s.layout(window, cx)));
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-back").is_some());
}

#[gpui::test]
fn generation_failure_leaves_the_score_available_for_repair(cx: &mut TestAppContext) {
    let broken = TARGETS.replace("i1 0 2 550 0.2", "i1 0 invalid");
    let (_dir, _, p, mut view) = setup(cx, &broken);
    assert!(cx.read(|cx| p.read(cx).csd.is_none()));
    click(&mut view, SECOND);
    click(&mut view, FIRST);
    edit(&mut view, &p, "i1 0 2 550 0.2");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    assert!(cx.read(|cx| p.read(cx).csd.is_some()));
    assert!(view.debug_bounds("timeline-back").is_some());
}

#[test]
fn ruler_is_bounded_for_negative_and_large_authored_positions() {
    let mut p = Preview::untitled();
    let mut groups = p.history.take().unwrap().document().score_timeline();
    let layer = &mut groups[0].layers[0];
    for (start, duration) in [
        (-2.5, 4.),
        (131072., 0.),
        (-1e95, 0.),
        (1e80, 1.),
        (1e200, 1e200),
        (f64::MAX, f64::MAX),
    ] {
        let item = &mut layer.objects[0];
        item.start_beat = start;
        item.duration_beats = duration;
        let item = &layer.objects[0];
        for zoom in 0..=MAX_ZOOM {
            let axis = Axis::new(std::iter::once(&*layer), zoom, None);
            let (left, width) = axis.bounds(item);
            assert!(axis.ticks <= 258);
            let labels: std::collections::HashSet<_> =
                (0..=axis.ticks).map(|i| axis.label(i)).collect();
            assert_eq!(labels.len(), axis.ticks + 1);
            assert!(!axis.label(axis.ticks).contains("inf"));
            assert!(left >= 0. && width > 0. && left + width <= axis.width());
        }
    }
}

#[gpui::test]
fn overlapping_poly_objects_open_one_level_per_click(cx: &mut TestAppContext) {
    let poly =
        r#"<soundObject type="blue.soundObject.PolyObject"><name>Overlay</name></soundObject>"#;
    let xml = TARGETS.replacen(
        "<soundLayer name=\"Layer 1\">",
        &format!("<soundLayer name=\"Layer 1\">{poly}{poly}"),
        1,
    );
    let (_dir, _, p, mut view) = setup(cx, &xml);
    let first = view.debug_bounds(FIRST).unwrap();
    let second = view.debug_bounds(SECOND).unwrap();
    assert!(first.bottom() <= second.top());
    for clip in [FIRST, SECOND] {
        click(&mut view, clip);
        assert!(view.debug_bounds(FIRST).is_none());
        click(&mut view, "timeline-back");
        assert!(view.debug_bounds(SECOND).is_some());
        assert!(view.debug_bounds("timeline-back").is_none());
    }
    assert!(!cx.read(|cx| p.read(cx).history.as_ref().unwrap().dirty()));
}

#[gpui::test]
fn cancelling_a_pick_keeps_the_inspector_hidden(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    edit(&mut view, &p, "i1 0 2 660 0.2");
    let area = cx.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Right, window, cx)
        })
    });
    view.run_until_parked();
    click(&mut view, SECOND);
    click(&mut view, FIRST);
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Right)));
    assert!(cx.read(|cx| p.read(cx).pending(cx)));
    assert!(view.debug_bounds("timeline-back").is_some());
}

#[gpui::test]
fn accepted_picks_focus_the_editor_and_scroll_the_score_list(cx: &mut TestAppContext) {
    let extra = (0..5).map(|n| format!(r#"<soundObject type="blue.soundObject.GenericScore"><startTime>{}</startTime><subjectiveDuration>0.5</subjectiveDuration><score>i1 0 1 770 0.2</score></soundObject>"#, 4. + n as f64/2.)).collect::<String>();
    let xml = TARGETS.replace(
        "      </soundLayer>\n    </soundObject>",
        &format!("{extra}</soundLayer>\n    </soundObject>"),
    );
    let (_dir, _, p, mut view) = setup(cx, &xml);
    for id in [FIRST, "timeline-block-0-0-6"] {
        click(&mut view, id);
        view.update(|window, cx| {
            let editor = &p.read(cx).draft.as_ref().unwrap().score;
            assert!(editor.focus_handle(cx).is_focused(window));
        });
    }
    let list = view.debug_bounds("score-list").unwrap();
    let row = view.debug_bounds("score-6").unwrap();
    assert!(
        row.top() >= list.top() && row.bottom() <= list.bottom(),
        "{row:?} outside {list:?}"
    );
}

#[gpui::test]
fn distant_beat_stays_aligned_at_fractional_app_zoom(cx: &mut TestAppContext) {
    let phrase = r#"<soundObject type="blue.soundObject.GenericScore"><startTime>7.5</startTime><subjectiveDuration>0.25</subjectiveDuration><score>i1 0 1 660 0.2</score></soundObject>"#;
    let xml = TARGETS.replacen(
        "<soundLayer name=\"Layer 1\">",
        &format!("<soundLayer name=\"Layer 1\">{phrase}"),
        1,
    );
    let (_dir, shell, _, mut view) = setup(cx, &xml);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    for _ in 0..MAX_ZOOM {
        click(&mut view, "timeline-in");
    }
    view.update(|_, cx| {
        let timeline = shell.read(cx).groups[0].1[0]
            .read(cx)
            .content
            .clone()
            .downcast::<super::Timeline>()
            .ok()
            .unwrap();
        timeline.update(cx, |timeline, cx| {
            timeline
                .scroll
                .set_offset(gpui::point(px(-16_850.), px(0.)));
            cx.notify();
        });
    });
    view.run_until_parked();
    let marker = view
        .debug_bounds("timeline-tick-240")
        .expect("tick on screen");
    let clip = view.debug_bounds(FIRST).unwrap();
    assert!(
        marker.left() > px(0.) && marker.left() < px(900.),
        "{marker:?}"
    );
    view.simulate_click(
        marker.center(),
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert!(
        (view.debug_bounds("timeline-start").unwrap().left() - marker.center().x).abs() <= px(1.)
    );
    assert!((f32::from(marker.left()) - f32::from(clip.left())).abs() <= 1.);
}

#[gpui::test]
fn ruler_previews_then_commits_once_or_cancels(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let patch = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.clone();
    let preview = |cx: &App| shell.read(cx).preview_range(cx);
    let before = cx.read(patch);
    let a = view.debug_bounds("timeline-tick-1").unwrap().center();
    let b = view.debug_bounds("timeline-tick-3").unwrap().center();
    let mods = Modifiers {
        shift: true,
        ..Default::default()
    };
    for cancel in [true, false] {
        view.simulate_mouse_move(b, None, mods);
        view.simulate_mouse_down(b, Left, mods);
        let anchor = cx.read(preview).unwrap();
        assert!((anchor.start - 3.5).abs() < 0.02);
        assert_eq!(anchor.end, -1.);
        view.simulate_mouse_move(a, Left, mods);
        view.run_until_parked();
        let range = cx.read(preview).unwrap();
        assert!((range.start - 1.5).abs() < 0.02);
        assert_eq!(range.end, anchor.start);
        assert_eq!(cx.read(patch), before);
        assert!((view.debug_bounds("timeline-end").unwrap().left() - b.x).abs() <= px(1.));
        if cancel {
            view.simulate_keystrokes("escape");
            assert_eq!(cx.read(preview), None);
        }
        view.simulate_mouse_up(a, Left, mods);
        assert_eq!(cx.read(preview), None);
        view.run_until_parked();
        if cancel {
            assert_eq!(cx.read(patch), before);
        }
    }
    let after = cx.read(patch);
    assert_eq!(after.revision, before.revision + 1);
    assert!((after.range.start - 1.5).abs() < 0.02);
    assert!((after.range.end - 3.5).abs() < 0.02);
    view.simulate_click(b, mods);
    view.run_until_parked();
    let click = cx.read(patch);
    assert_eq!(click.range.end, -1.);
    assert_eq!(click.range.start, after.range.end);
    assert_eq!(click.revision, after.revision + 1);
}

#[gpui::test]
fn root_snap_uses_project_tempo_and_shift_bypasses_it(cx: &mut TestAppContext) {
    let xml=TARGETS.replacen("<score>",r#"<score><timeState><snapEnabled>true</snapEnabled><snapValue>ONE_SECOND</snapValue></timeState><timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="0" tempo="120"/></tempoMap></timeContext>"#,1);
    let (_dir, _shell, p, mut view) = setup(cx, &xml);
    let pos = view.debug_bounds("timeline-tick-1").unwrap().center();
    let start = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.range.start;
    view.simulate_click(pos, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(start), 2.);
    view.simulate_click(
        pos,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert!((cx.read(start) - 1.5).abs() < 0.02);
    click(&mut view, SECOND);
    assert!(view.debug_bounds("timeline-ruler").is_none());
    assert!(view.debug_bounds("timeline-start").is_none());
}

fn magnified(shell: &Entity<Workbench>, view: &mut VisualTestContext) -> Entity<super::Timeline> {
    for _ in 0..MAX_ZOOM {
        click(view, "timeline-in");
    }
    view.update(|_, cx| shell.read(cx).timeline.clone().unwrap())
}

#[gpui::test]
fn rewind_clears_a_range_at_zero_and_reveals_it_in_a_narrow_score(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen("<score>", "<renderEndTime>3</renderEndTime><score>", 1);
    let (_dir, shell, p, mut view) = setup(cx, &xml);
    let timeline = magnified(&shell, &mut view);
    let (area, scroll) = cx.read(|cx| {
        (
            shell.read(cx).area.clone(),
            timeline.read(cx).scroll.clone(),
        )
    });
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Right, px(1180.), window, cx);
        });
    });
    view.run_until_parked();
    assert!(scroll.bounds().size.width < px(144.));

    let patch = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.clone();
    let before = cx.read(patch);
    assert_eq!((before.range.start, before.range.end), (0., 3.));
    view.update(|_, cx| {
        timeline.update(cx, |_, cx| {
            scroll.set_offset(gpui::point(px(-400.), px(0.)));
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-start").unwrap().right() < scroll.bounds().left());

    click(&mut view, "blue-rewind");
    let after = cx.read(patch);
    assert_eq!((after.range.start, after.range.end), (0., -1.));
    assert_eq!(after.revision, before.revision + 1);
    assert!(
        scroll
            .bounds()
            .contains(&view.debug_bounds("timeline-start").unwrap().center())
    );
    cx.read(|cx| {
        let history = p.read(cx).history.as_ref().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Rewind to start"));
    });
    view.dispatch_action(crate::UndoProject);
    assert_eq!(cx.read(patch).range, before.range);
    assert!(!cx.read(|cx| p.read(cx).history.as_ref().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    assert_eq!(cx.read(patch).range, after.range);
    assert!(cx.read(|cx| p.read(cx).history.as_ref().unwrap().dirty()));
}

#[gpui::test]
fn rewind_and_previous_reveal_zero_without_a_range_edit(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let timeline = magnified(&shell, &mut view);
    let (player, scroll) = cx.read(|cx| {
        let t = timeline.read(cx);
        (t.player.clone(), t.scroll.clone())
    });
    let patch = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.clone();
    let before = cx.read(patch);
    assert_eq!((before.range.start, before.range.end), (0., -1.));
    view.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.follow = false;
            cx.notify();
        });
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(1.));
            cx.notify();
        });
    });
    for button in ["blue-rewind", "blue-previous"] {
        scroll.set_offset(gpui::point(px(-400.), px(0.)));
        click(&mut view, button);
        assert!(
            scroll
                .bounds()
                .contains(&view.debug_bounds("timeline-start").unwrap().center())
        );
        assert_eq!(cx.read(patch), before);
        assert!(!cx.read(|cx| p.read(cx).history.as_ref().unwrap().dirty()));
        assert_eq!(cx.read(|cx| player.read(cx).elapsed()), Some(1.));
    }
}

#[gpui::test]
fn drag_scrolls_both_edges_without_moving_anchor(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point};
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let timeline = magnified(&shell, &mut view);
    let scroll = cx.read(|cx| timeline.read(cx).scroll.clone());
    let bounds = scroll.bounds();
    let mods = Modifiers {
        shift: true,
        ..Default::default()
    };
    let patch = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.clone();
    for forward in [true, false] {
        view.update(|_, cx| {
            timeline.update(cx, |_, cx| {
                scroll.set_offset(point(px(-4000.), px(0.)));
                cx.notify();
            })
        });
        view.run_until_parked();
        let ruler = view.debug_bounds("timeline-ruler").unwrap();
        let anchor = point(bounds.center().x, ruler.center().y);
        let edge = point(
            if forward {
                bounds.right() - px(4.)
            } else {
                bounds.left() + px(4.)
            },
            anchor.y,
        );
        let before = cx.read(patch);
        view.simulate_mouse_move(anchor, None, mods);
        view.simulate_mouse_down(anchor, Left, mods);
        view.simulate_mouse_move(edge, Left, mods);
        view.run_until_parked();
        for _ in 0..65 {
            view.executor()
                .advance_clock(std::time::Duration::from_millis(16));
            view.run_until_parked();
        }
        let moved = scroll.offset().x + px(4000.);
        assert!(moved.abs() > bounds.size.width, "{moved:?} {bounds:?}");
        assert_eq!(cx.read(patch), before);
        view.simulate_mouse_up(edge, Left, mods);
        view.run_until_parked();
        let after = cx.read(patch);
        assert_eq!(after.revision, before.revision + 1);
        let fixed = if forward {
            after.range.start
        } else {
            after.range.end
        };
        assert!((fixed - f64::from((anchor.x - ruler.left()) / px(2048.))).abs() < 0.001);
        assert!(after.range.end - after.range.start > f64::from(bounds.size.width / px(2048.)));
    }
}

#[gpui::test]
fn playback_extends_past_last_tick_and_follow_is_optional(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS);
    let timeline = magnified(&shell, &mut view);
    let (player, scroll, seconds) = cx.read(|cx| {
        let t = timeline.read(cx);
        (
            t.player.clone(),
            t.scroll.clone(),
            p.read(cx).transport.as_ref().unwrap().seconds_at(10.),
        )
    });
    view.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.follow = false;
            cx.notify();
        });
        player.update(cx, |p, cx| {
            p.set_test_elapsed(Some(seconds));
            cx.notify();
        });
    });
    view.run_until_parked();
    assert_eq!(scroll.offset().x, px(0.));
    view.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.follow = true;
            cx.notify();
        })
    });
    view.run_until_parked();
    let head = view.debug_bounds("timeline-playhead").unwrap();
    assert!(scroll.bounds().contains(&head.center()));
    assert!((head.left() - view.debug_bounds("timeline-tick-320").unwrap().left()).abs() <= px(1.));

    // A long Global Score note still has the correct cue past 1024
    // minimum-size ticks at 32×. Only the display interval changes.
    view.update(|_, cx| {
        let elapsed = p.read(cx).transport.as_ref().unwrap().seconds_at(60.);
        player.update(cx, |p, cx| {
            p.set_test_elapsed(Some(elapsed));
            cx.notify();
        });
    });
    view.run_until_parked();
    let head = view.debug_bounds("timeline-playhead").unwrap();
    assert!(
        scroll.bounds().contains(&head.center()),
        "{head:?} {:?}",
        scroll.bounds()
    );
    assert!((head.left() - view.debug_bounds("timeline-tick-960").unwrap().left()).abs() <= px(1.));
    assert!(view.debug_bounds("timeline-tick-1025").is_none());
}

#[gpui::test]
fn auto_snap_uses_local_magnification(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>AUTO</snapValue></timeState>",
        1,
    );
    let (_dir, shell, p, mut view) = setup(cx, &xml);
    let _timeline = magnified(&shell, &mut view);
    let pos = view.debug_bounds("timeline-tick-1").unwrap().center();
    let start = |cx: &App| p.read(cx).transport.as_ref().unwrap().patch.range.start;
    view.simulate_click(pos, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(start), 0.0625);
    view.simulate_click(
        pos,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert!((cx.read(start) - 1.5 / 32.).abs() < 0.001);
}

#[gpui::test]
fn first_layout_reveals_late_start(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen("<score>", "<renderStartTime>8</renderStartTime><score>", 1);
    let (_dir, shell, _p, mut view) = setup(cx, &xml);
    view.simulate_resize(size(px(880.), px(820.)));
    view.run_until_parked();
    let scroll = view.update(|_, cx| {
        let timeline = shell.read(cx).groups[0].1[0]
            .read(cx)
            .content
            .clone()
            .downcast::<super::Timeline>()
            .ok()
            .unwrap();
        timeline.update(cx, |t, cx| {
            t.scroll = gpui::ScrollHandle::new();
            t.last_start = None;
            cx.notify();
            t.scroll.clone()
        })
    });
    view.run_until_parked();
    assert!(scroll.offset().x < px(0.), "{:?}", scroll.bounds());
    assert!(
        scroll
            .bounds()
            .contains(&view.debug_bounds("timeline-start").unwrap().center())
    );
}
