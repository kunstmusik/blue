use super::tests::automation_xml;
use crate::{
    project::{Command, ProjectEditor},
    workbench::{
        PanelKey, Workbench,
        timeline::{
            Timeline,
            tests::{click, setup},
        },
    },
};
use gpui_kit::{
    self as gpui, App, Entity, Modifiers,
    MouseButton::{Left, Right},
    Pixels, Point, TestAppContext, VisualTestContext,
};

fn point(timeline: &Entity<Timeline>, value: (f64, f64), cx: &App) -> Point<Pixels> {
    let cache = timeline.read(cx).curves.cache.borrow();
    let row = cache.rows.values().next().expect("visible automation row");
    row.origin + row.space.point(&row.lines[0].parameter, value)
}

fn points(project: &Entity<ProjectEditor>, cx: &App) -> Vec<(f64, f64)> {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == "master-pre-gain")
        .unwrap()
        .points
}

fn revision(project: &Entity<ProjectEditor>, cx: &App) -> u32 {
    project.read(cx).history().unwrap().document().revision()
}

fn history(shell: &Entity<Workbench>, view: &mut VisualTestContext, cmd: Command<'_>) {
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(cmd, window, cx))
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn automation_curve_insert_uses_release_snap_once_and_replays_exactly(cx: &mut TestAppContext) {
    let xml = automation_xml("LINEAR", "0.25").replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>",
        1,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    click(&mut view, "score-mode-single-line");
    let original = cx.read(|cx| points(&project, cx));
    let before = cx.read(|cx| revision(&project, cx));
    assert_eq!(original.len(), 4);
    let press = cx.read(|cx| point(&timeline, (1.15, 0.19), cx));
    let motion = cx.read(|cx| point(&timeline, (1.2, 0.45), cx));
    let release = cx.read(|cx| point(&timeline, (1.7, 0.77), cx));
    let mods = Modifiers::default();
    view.simulate_mouse_move(press, None, mods);
    view.simulate_mouse_down(press, Left, mods);
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).curves.editor.active()));
    let preview = |cx: &App| {
        let cache = timeline.read(cx).curves.cache.borrow();
        cache
            .rows
            .values()
            .next()
            .unwrap()
            .preview
            .points
            .as_ref()
            .unwrap()[1]
    };
    assert_eq!(cx.read(preview), (1., 0.25));
    view.simulate_mouse_move(motion, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(preview), (1., 0.5));
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
    assert_eq!(cx.read(|cx| revision(&project, cx)), before);
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(0.5));
            cx.notify();
        })
    });
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    let committed = cx.read(|cx| points(&project, cx));
    assert_eq!(committed[1], (2., 0.75));
    assert_eq!(&committed[2..], &original[1..]);
    assert_eq!(cx.read(|cx| revision(&project, cx)), before + 1);
    // The pass plays on.
    assert_eq!(cx.read(|cx| player.read(cx).elapsed()), Some(0.5));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Add Automation Point")
    );
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(|cx| points(&project, cx)), committed);

    let first = cx.read(|cx| point(&timeline, original[0], cx));
    let added = cx.read(|cx| point(&timeline, committed[1], cx));
    for (position, accepted) in [(first, false), (added, true)] {
        let before = cx.read(|cx| revision(&project, cx));
        view.simulate_mouse_move(position, None, mods);
        view.simulate_mouse_down(position, Right, mods);
        view.simulate_mouse_up(position, Right, mods);
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| revision(&project, cx)),
            before + u32::from(accepted)
        );
    }
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
}

#[gpui::test]
fn automation_curve_floating_escape_cancels_preview_without_stopping_playback(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup(cx, &automation_xml("LINEAR", "-1"));
    let (panel, timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        let panel = shell
            .pane_for(PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into();
        (panel, shell.timeline.clone().unwrap(), shell.player.clone())
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let child = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut view = VisualTestContext::from_window(child, cx);
    view.run_until_parked();
    click(&mut view, "score-mode-single-line");
    let original = cx.read(|cx| points(&project, cx));
    let before = cx.read(|cx| revision(&project, cx));
    let at = cx.read(|cx| point(&timeline, (1., 0.3), cx));
    let toward = cx.read(|cx| point(&timeline, (1.5, 0.65), cx));
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, Left, mods);
    view.simulate_mouse_move(toward, Left, mods);
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).curves.editor.active()));
    main.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_elapsed(Some(0.3));
            cx.notify();
        })
    });
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(toward, Left, mods);
    view.run_until_parked();
    assert!(!cx.read(|cx| timeline.read(cx).curves.editor.active()));
    assert_eq!(cx.read(|cx| player.read(cx).elapsed()), Some(0.3));
    assert_eq!(cx.read(|cx| revision(&project, cx)), before);
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
}

#[gpui::test]
fn automation_curve_single_line_range_moves_scales_and_shifts_values(cx: &mut TestAppContext) {
    let xml = automation_xml("LINEAR", "-1")
        .replace("0,0.25 2,1 2,0.25 4,0.5", "0,0.5 2,0.5 4,0.5 6,0.5");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-single-line");
    let before = cx.read(|cx| revision(&project, cx));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let primary = Modifiers {
        platform: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Modifiers::default()
    };
    let drag = |view: &mut VisualTestContext, from, to, mods| {
        let from = cx.read(|cx| point(&timeline, from, cx));
        let to = cx.read(|cx| point(&timeline, to, cx));
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, Left, mods);
        view.simulate_mouse_move(to, Left, mods);
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
    };
    drag(&mut view, (1., 0.2), (4.5, 0.2), shift);
    assert_eq!(cx.read(|cx| revision(&project, cx)), before);
    drag(&mut view, (2.5, 0.2), (3.5, 0.2), Modifiers::default());
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Move Automation Range")
    );
    drag(&mut view, (2., 0.2), (5.5, 0.2), shift);
    drag(&mut view, (5.5, 0.2), (6.5, 0.2), Modifiers::default());
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Scale Automation Range")
    );
    drag(&mut view, (2., 0.2), (6.5, 0.2), shift);
    drag(&mut view, (3.5, 0.2), (3.5, 0.45), primary);
    assert_eq!(cx.read(|cx| revision(&project, cx)), before + 3);
    let after = cx.read(|cx| points(&project, cx));
    assert!(
        after
            .iter()
            .any(|&(beat, value)| (2. ..=6.5).contains(&beat) && value > 0.7)
    );
    assert_eq!(after.first(), Some(&(0., 0.5)));
}

#[gpui::test]
fn automation_curve_save_and_undo_never_settle_a_pointer_preview(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &automation_xml("LINEAR", "-1"));
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-single-line");
    let original = cx.read(|cx| points(&project, cx));
    let mods = Modifiers::default();
    let press = cx.read(|cx| point(&timeline, (1., 0.42), cx));
    let other = cx.read(|cx| point(&timeline, (1.6, 0.7), cx));
    view.simulate_mouse_move(press, None, mods);
    view.simulate_click(press, mods);
    view.run_until_parked();
    let committed = cx.read(|cx| points(&project, cx));
    assert_eq!(committed.len(), original.len() + 1);

    for command in [Command::Save, Command::Undo] {
        view.simulate_mouse_move(other, None, mods);
        view.simulate_mouse_down(other, Left, mods);
        view.run_until_parked();
        assert!(cx.read(|cx| timeline.read(cx).curves.editor.active()));
        history(&shell, &mut view, command);
        view.simulate_mouse_up(other, Left, mods);
        view.run_until_parked();
        assert!(!cx.read(|cx| timeline.read(cx).curves.editor.active()));
    }
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let on_disk = saved
        .history()
        .unwrap()
        .document()
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == "master-pre-gain")
        .unwrap()
        .points;
    assert_eq!(on_disk, committed);
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Add Automation Point")
    );
}

#[gpui::test]
fn score_press_inserts_on_the_current_curve_after_shared_text(cx: &mut TestAppContext) {
    let xml = automation_xml("LINEAR", "-1");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-single-line");
    let original = cx.read(|cx| points(&project, cx));
    let before = cx.read(|cx| revision(&project, cx));
    crate::workbench::timeline::tests::edit(&mut view, &project, "i1 0 2 660 0.2");
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    let press = cx.read(|cx| point(&timeline, (1., 0.42), cx));
    view.simulate_mouse_move(press, None, Modifiers::default());
    view.simulate_click(press, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| revision(&project, cx)), before + 2);
    assert_eq!(cx.read(|cx| points(&project, cx)).len(), original.len() + 1);
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(|cx| points(&project, cx)), original);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn automation_curve_leaves_an_invalid_competing_draft_and_redo_recoverable(
    cx: &mut TestAppContext,
) {
    use crate::workbench::timeline::tests::replace_field;
    let xml = automation_xml("LINEAR", "-1").replace(
        "</soundObject>
      </soundLayer>",
        r#"</soundObject>
        <soundObject type="blue.soundObject.PolyObject">
            <startTime type="BEATS"><csoundBeats>3</csoundBeats></startTime>
            <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
            <name>Nested</name><timeBehavior>2</timeBehavior>
            <soundLayer name="Nested layer"/>
        </soundObject>
        </soundLayer>"#,
    );
    let (dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let file = dir.path().join("score.blue");
    let original_xml = std::fs::read(&file).unwrap();
    click(&mut view, "score-mode-single-line");
    let mods = Modifiers::default();
    let press = cx.read(|cx| point(&timeline, (1., 0.42), cx));
    view.simulate_mouse_move(press, None, mods);
    view.simulate_click(press, mods);
    view.run_until_parked();
    history(&shell, &mut view, Command::Undo);
    let before = cx.read(|cx| revision(&project, cx));

    click(&mut view, "score-mode-score");
    click(&mut view, "timeline-block-0-0-1");
    replace_field(&mut view, "score-properties-duration", "0");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    click(&mut view, "score-mode-single-line");
    view.simulate_mouse_move(press, None, mods);
    view.simulate_click(press, mods);
    view.run_until_parked();
    assert!(!cx.read(|cx| timeline.read(cx).curves.editor.active()));
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    for command in [Command::Save, Command::Undo] {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(!shell.apply_project_command(command, window, cx))
            });
        });
        view.run_until_parked();
        assert_eq!(cx.read(|cx| revision(&project, cx)), before);
        assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
            Some("Add Automation Point")
        );
    }
    assert_eq!(std::fs::read(file).unwrap(), original_xml);
}

#[gpui::test]
fn automation_curve_cancelled_insert_cannot_route_clicks_from_the_preview_frame(
    cx: &mut TestAppContext,
) {
    use gpui::{MouseDownEvent, PlatformInput};
    let (_dir, shell, project, mut view) = setup(cx, &automation_xml("LINEAR", "-1"));
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-single-line");
    let mods = Modifiers::default();
    for (candidate, button) in [((1., 0.45), Right), ((5., 0.65), Left)] {
        let before = cx.read(|cx| revision(&project, cx));
        let position = cx.read(|cx| point(&timeline, candidate, cx));
        view.simulate_mouse_move(position, None, mods);
        view.simulate_mouse_down(position, Left, mods);
        view.run_until_parked();
        assert!(cx.read(|cx| timeline.read(cx).curves.editor.active()));
        view.update(|window, cx| {
            timeline.update(cx, |timeline, cx| timeline.cancel_curve_gesture(cx));
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers: mods,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
        });
        view.run_until_parked();
        assert_eq!(cx.read(|cx| revision(&project, cx)), before);
        assert!(!cx.read(|cx| timeline.read(cx).curves.editor.active()));
    }
}

#[gpui::test]
fn automation_curve_off_center_point_drag_reaches_both_bounds_and_tracks_release(
    cx: &mut TestAppContext,
) {
    use gpui::{point as offset, px};
    let xml =
        automation_xml("LINEAR", "-1").replace("0,0.25 2,1 2,0.25 4,0.5", "0,0.25 1.74,0.5 4,0.5");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|window, _| window.activate_window());
    click(&mut view, "score-mode-single-line");
    let read = |cx: &App| points(&project, cx)[1];
    let mods = Modifiers::default();

    for (beat, value, y_offset) in [(2.23, 0.5, 0.), (2.23, 1., -40.), (2.23, 0., 25.)] {
        let (from, to) = cx.read(|cx| {
            (
                point(&timeline, read(cx), cx) + offset(px(2.), px(2.)),
                point(&timeline, (beat, value), cx) + offset(px(0.), px(y_offset)),
            )
        });
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, Left, mods);
        view.simulate_mouse_move(to, Left, mods);
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
        assert_eq!(super::readout::coordinate(cx.read(read).0), "2.23");
        assert!((cx.read(read).1 - value).abs() < 1e-6);
        if y_offset == 0. {
            assert_eq!(
                cx.read(|cx| timeline.read(cx).curves.hovered.get()),
                Some(1)
            );
        }
    }
}

#[gpui::test]
fn automation_curve_scale_preview_contains_rounded_endpoint_and_respects_five_px_at_both_zooms(
    cx: &mut TestAppContext,
) {
    use gpui::{point as offset, px};
    let xml = automation_xml("LINEAR", "-1")
        .replace("0,0.25 2,1 2,0.25 4,0.5", "0,0.5 2,0.5 8,0.5")
        .replacen("<score>", "<score><timeState><snapEnabled>true</snapEnabled><snapValue>QUARTER</snapValue></timeState>", 1);
    let (_dir, shell, _project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "score-mode-single-line");
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let mods = Modifiers::default();
    let select = |view: &mut VisualTestContext, start, end| {
        let from = cx.read(|cx| point(&timeline, (start, 0.2), cx));
        let to = cx.read(|cx| point(&timeline, (end, 0.2), cx));
        view.simulate_mouse_move(from, None, shift);
        view.simulate_mouse_down(from, Left, shift);
        view.simulate_mouse_move(to, Left, shift);
        view.simulate_mouse_up(to, Left, shift);
        view.run_until_parked();
    };
    // The larger expansion can scroll off a constrained view, so exercise it
    // using the captured horizontal transform before checking the minimum.
    select(&mut view, 0.25, 2.);
    let from = cx.read(|cx| point(&timeline, (2., 0.2), cx));
    let to = cx.read(|cx| point(&timeline, (7.5, 0.2), cx));
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        let timeline = timeline.read(cx);
        let cache = timeline.curves.cache.borrow();
        let row = cache.rows.values().next().unwrap();
        let span = timeline
            .curves
            .editor
            .visual(cache.rows.keys().next().unwrap(), &row.lines[0].parameter)
            .span
            .unwrap();
        let points = row.preview.points.as_ref().unwrap();
        let transformed = points
            .iter()
            .find(|point| point.0 > 7. && point.0 < 8.)
            .unwrap()
            .0;
        assert_eq!(span.end, transformed);
        assert!(span.contains(transformed));
    });
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();

    for zoom in [100, 120] {
        if zoom == 120 {
            view.dispatch_action(crate::zoom::ZoomIn);
            view.dispatch_action(crate::zoom::ZoomIn);
            view.run_until_parked();
        }
        assert_eq!(cx.read(crate::zoom::percent), zoom);
        select(&mut view, 0.25, 2.);
        let from = cx.read(|cx| point(&timeline, (2., 0.2), cx));
        view.simulate_mouse_move(from, None, mods);
        view.simulate_mouse_down(from, Left, mods);
        let to = cx.read(|cx| point(&timeline, (0.25, 0.2), cx)) - offset(px(1.), px(0.));
        view.simulate_mouse_move(to, Left, mods);
        view.run_until_parked();
        cx.read(|cx| {
            let timeline = timeline.read(cx);
            let cache = timeline.curves.cache.borrow();
            let (id, row) = cache.rows.iter().next().unwrap();
            let span = timeline
                .curves
                .editor
                .visual(id, &row.lines[0].parameter)
                .span
                .unwrap();
            let width = row.space.x(span.end) - row.space.x(span.start);
            assert!((f32::from(width) - 5. * zoom as f32 / 100.).abs() < 0.001);
        });
        view.simulate_keystrokes("escape");
        view.simulate_mouse_up(to, Left, mods);
        view.run_until_parked();
    }
}
