use super::*;
use blue_data::project::PianoRollZoom;

fn shortcut(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

#[gpui::test]
fn piano_roll_zoom_shortcuts_change_hit_geometry_and_round_trip_through_project_history(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let editor = view.read(|cx| editor(&shell, cx));
    let initial = view.read(|cx| binding(&project, cx));
    let hit = |cx: &App| editor.read(cx).note_hit_bounds(0).unwrap();
    let initial_hit = view.read(hit);
    let note = initial_hit.center();
    view.simulate_click(note, Modifiers::default());
    view.run_until_parked();
    let app_zoom = view.read(zoom::percent);

    shortcut(&mut view, "=");
    let horizontal = view.read(|cx| binding(&project, cx));
    assert_eq!(horizontal.roll.pixel_second, initial.roll.pixel_second + 8);
    assert_eq!(horizontal.roll.note_height, initial.roll.note_height);
    assert!(view.read(hit).size.width > initial_hit.size.width);
    assert_eq!(view.read(hit).size.height, initial_hit.size.height);

    shortcut(&mut view, "down");
    let zoomed = view.read(|cx| binding(&project, cx));
    assert_eq!(zoomed.roll.pixel_second, horizontal.roll.pixel_second);
    assert_eq!(zoomed.roll.note_height, initial.roll.note_height + 1);
    assert!(view.read(hit).size.height > initial_hit.size.height);
    assert_eq!(zoomed.revision, initial.revision + 2);
    assert_eq!(zoomed.keys, initial.keys);
    assert_eq!(zoomed.roll.notes, initial.roll.notes);
    assert_eq!(view.read(|cx| editor.read(cx).selected_note()), Some(0));
    assert_eq!(view.read(zoom::percent), app_zoom);
    view.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Zoom Piano Roll"));
    });

    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, initial.roll);
    assert_eq!(view.read(hit).size, initial_hit.size);
    assert!(!view.read(|cx| project.read(cx).history().unwrap().dirty()));
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, zoomed.roll);

    focus_roll(&mut view, &editor);
    shortcut(&mut view, "-");
    shortcut(&mut view, "up");
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, initial.roll);
    assert_eq!(view.read(zoom::percent), app_zoom);
}

#[gpui::test]
fn focused_text_and_active_note_gestures_do_not_commit_local_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let initial = view.read(|cx| binding(&project, cx));
    click(&mut view, "piano-roll-tab-properties");
    shortcut(&mut view, "down");
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));

    click(&mut view, "piano-roll-tab-notes");
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "piano-roll-override");
    click(&mut view, "piano-roll-note-template");
    shortcut(&mut view, "down");
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));

    let to = drag(&mut view, &roll);
    let preview = view.read(|cx| roll.read(cx).preview_note(0)).unwrap();
    let app_zoom = view.read(zoom::percent);
    shortcut(&mut view, "-");
    assert_eq!(view.read(|cx| roll.read(cx).preview_note(0)), Some(preview));
    assert_eq!(view.read(zoom::percent), app_zoom);
    view.simulate_keystrokes("escape");
    release(&mut view, to);
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));
}

#[gpui::test]
fn detached_piano_roll_owns_zoom_and_rejects_old_host_requests(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, &fixture());
    click(&mut main, FIRST);
    let (roll, panel) = cx.read(|cx| {
        let panel = shell.read(cx).score_panel().unwrap();
        (panel.piano_roll.clone(), panel.id)
    });
    focus_roll(&mut main, &roll);
    let original = cx.read(|cx| binding(&project, cx));
    let queued = main.update(|window, cx| {
        roll.read(cx)
            .zoom_request_for_test(PianoRollZoom::HorizontalIn, window, cx)
            .unwrap()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    focus_roll(&mut child, &roll);
    child.update(|_, cx| roll.update(cx, |_, cx| cx.emit(queued)));
    child.run_until_parked();
    assert!(Rc::ptr_eq(&original, &cx.read(|cx| binding(&project, cx))));

    shortcut(&mut child, "shift-=");
    let changed = cx.read(|cx| binding(&project, cx));
    assert_eq!(changed.roll.pixel_second, original.roll.pixel_second + 8);
    assert_eq!(changed.revision, original.revision + 1);
    assert_eq!(changed.keys, original.keys);
}
