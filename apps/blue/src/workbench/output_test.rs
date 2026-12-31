use super::{PanelKey, Playback};
use crate::test_support::{SINE, open_score};
use gpui_kit::{self as gpui, ClipboardItem, TestAppContext, VisualTestContext};

fn check_buttons(view: &mut VisualTestContext, empty: bool) {
    view.run_until_parked();
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        for (id, label) in [
            ("output-copy", "Copy all engine output"),
            ("output-clear", "Clear engine output"),
        ] {
            let button = gpui::base::test_support::find(window, &[], &id.into()).unwrap();
            assert_eq!(button.label(), Some(label));
            assert_eq!(button.disabled().unwrap_or(false), empty);
        }
    });
}

#[gpui::test]
fn output_commands_follow_focus_and_leave_project_and_player_intact(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let (player, project, focus) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            unreachable!()
        };
        let pane = shell.pane_for(PanelKey::Output, cx).unwrap();
        (
            shell.player.clone(),
            project.clone(),
            pane.read(cx).focus.clone(),
        )
    });
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let (copy, clear) = if cfg!(target_os = "macos") {
        ("cmd-a cmd-c", "cmd-l")
    } else {
        ("ctrl-a ctrl-c", "ctrl-l")
    };
    view.simulate_keystrokes(PanelKey::Output.shortcut().unwrap());
    check_buttons(&mut view, true);
    view.update(|window, cx| {
        assert!(focus.is_focused(window));
        cx.write_to_clipboard(ClipboardItem::new_string("keep".into()));
    });
    view.simulate_keystrokes(copy);
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "keep"
    );

    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.message = "Project diagnostic".into();
            cx.notify();
        });
        player.update(cx, |p, cx| p.report_input("line 1\nline 2".into(), cx));
    });
    check_buttons(&mut view, false);
    view.simulate_keystrokes(copy);
    let original = cx.read(|cx| player.read(cx).messages());
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        original.as_ref()
    );
    view.simulate_keystrokes(clear);
    check_buttons(&mut view, true);
    assert!(view.debug_bounds("project-message").is_some());
    cx.read(|cx| assert_eq!(player.read(cx).messages(), original));

    // An unrelated player notification cannot bring cleared output back.
    view.update(|_, cx| player.update(cx, |_, cx| cx.notify()));
    check_buttons(&mut view, true);
    view.update(|_, cx| player.update(cx, |p, cx| p.report_input("new".into(), cx)));
    check_buttons(&mut view, false);
    for id in ["output-copy", "output-clear"] {
        let point = view.debug_bounds(id).unwrap().center();
        view.simulate_click(point, Default::default());
        view.run_until_parked();
    }
    check_buttons(&mut view, true);
    view.update(|window, cx| {
        assert!(focus.is_focused(window));
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "new\n\n");
        let project = project.read(cx);
        assert_eq!(project.message, "Project diagnostic");
        let history = project.history().unwrap();
        assert_eq!(history.document().revision(), revision);
        assert!(!history.dirty());
        assert!(history.undo_label().is_none() && history.redo_label().is_none());
    });
}

const OUTPUT_KEYS: (&str, &str) = if cfg!(target_os = "macos") {
    ("cmd-a", "cmd-c")
} else {
    ("ctrl-a", "ctrl-c")
};

#[gpui::test]
fn output_copies_only_surviving_selection_across_simulated_progress(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    view.simulate_keystrokes(PanelKey::Output.shortcut().unwrap());
    let (select, copy) = OUTPUT_KEYS;

    // Eight distinct 4 KiB batches fill the bounded stream. Keep publishing
    // progress and rows while the same selection is copied several times.
    let mut stream = String::new();
    for step in 0..=16 {
        let batch = format!("frame {step:02} played\n").repeat(256);
        assert_eq!(batch.len(), 4096);
        stream.push_str(&batch);
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(Some(f64::from(step) / 10.));
                player.append_test_output(batch.as_bytes());
                cx.notify();
            });
        });
        view.run_until_parked();
        if step == 7 {
            check_buttons(&mut view, false);
            view.simulate_keystrokes(select);
        }
        if matches!(step, 8 | 11 | 14 | 16) {
            let start = stream.len() - 32 * 1024;
            view.simulate_keystrokes(copy);
            // Once the original selection is entirely gone, Copy defaults
            // to the complete live tail again.
            let end = if step < 15 { 32 * 1024 } else { stream.len() };
            cx.read(|cx| {
                assert_eq!(player.read(cx).messages().as_ref(), &stream[start..]);
                assert_eq!(
                    cx.read_from_clipboard().unwrap().text().unwrap(),
                    &stream[start..end]
                );
            });
        }
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio only"]
fn output_copies_a_rolling_csound_log_during_score_playback(cx: &mut TestAppContext) {
    use super::docking_test::{
        click_transport,
        server_playback::{capture, drive, finish},
    };
    use std::time::{Duration, Instant};

    // Use actual Csound output with distinct block numbers. Leave room for
    // several full turns of the 32 KiB log before the note finishes.
    let xml = SINE
        .replace("i1 0 2 440", "i1 0 4 440")
        .replace(
            "<csoundBeats>2</csoundBeats>",
            "<csoundBeats>4</csoundBeats>",
        )
        .replace(
            "ifreq = p4",
            &format!(
                "kBlock timeinstk\nprintks \"Output block %d {}\\n\", 0.005, kBlock\nifreq = p4",
                "0123456789".repeat(10)
            ),
        );
    let (dir, shell, mut view) = open_score(cx, &xml, true);
    let player = capture(&shell, &mut view, &dir.path().join("output.pcm"));
    click_transport(&mut view, "blue-play");
    view.simulate_keystrokes(PanelKey::Output.shortcut().unwrap());
    let (select, copy) = OUTPUT_KEYS;
    let deadline = Instant::now() + Duration::from_secs(15);
    let wait_for_log = |view: &mut VisualTestContext, after: f64, previous: &str| loop {
        drive(view);
        let (elapsed, log) = view.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                player.active() && Instant::now() < deadline,
                "{}: {}",
                player.status(),
                player.messages()
            );
            (player.elapsed().unwrap_or_default(), player.messages())
        });
        if elapsed > after
            && log.as_str() != previous
            && log.len() >= 32 * 1024
            && log.contains("Output block ")
        {
            break (elapsed, log);
        }
    };
    // Only drive advances the test clock for Player polls. Dispatch each key
    // against the first matching publication, before advancing it again.
    let (at, selected) = wait_for_log(&mut view, 0., "");
    let position = cx.read(|cx| player.read(cx).output_position());
    view.simulate_keystrokes(select);
    let (now, current) = wait_for_log(&mut view, at, &selected);
    view.simulate_keystrokes(copy);
    let copied = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
    let appended = cx.read(|cx| player.read(cx).output_since(position));
    assert!(
        appended.len() < selected.len(),
        "selection exhausted between {at}s and {now}s ({} bytes arrived)",
        appended.len()
    );
    // The bounded stream can start partway through a line.
    assert_eq!(copied, &selected[appended.len()..]);
    assert_eq!(current.as_str(), format!("{copied}{appended}"));
    let (status, log, _) = finish(&player, &mut view, 4.1);
    assert_eq!(status, "Finished", "{log}");
    assert!(!log.contains(&copied));
}

#[gpui::test]
fn output_drag_copy_tracks_the_dock_preview_and_detached_host(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton::Left, component::input};
    let (_dir, shell, mut main) = open_score(cx, SINE, true);
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    let (output, id, project) = main.update(|_, cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            unreachable!()
        };
        let pane = owner.pane_for(PanelKey::Output, cx).unwrap();
        let output = pane
            .read(cx)
            .content
            .clone()
            .downcast::<crate::panels::Output>()
            .ok()
            .unwrap();
        let id = owner.output;
        let project = project.clone();
        owner.player.clone().update(cx, |p, cx| {
            p.report_input("some edits\nheld notes".into(), cx)
        });
        (output, id, project)
    });
    let check = |view: &mut VisualTestContext| {
        view.run_until_parked();
        let (start, end) = view.update(|window, cx| {
            window.draw(cx).clear(cx);
            let out = output.read(cx);
            (
                out.message_point(5).unwrap(),
                out.message_point(15).unwrap(),
            )
        });
        view.simulate_mouse_down(start, Left, Modifiers::default());
        view.simulate_mouse_move(end, Left, Modifiers::default());
        view.simulate_mouse_up(end, Left, Modifiers::default());
        for menu in [false, true] {
            view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("stale".into())));
            if menu {
                view.dispatch_action(input::Copy);
            } else {
                view.simulate_keystrokes(OUTPUT_KEYS.1);
            }
            view.run_until_parked();
            view.update(|_, cx| {
                assert_eq!(
                    cx.read_from_clipboard().unwrap().text().unwrap(),
                    "edits\nheld"
                )
            });
        }
    };
    check(&mut main);
    main.update(|window, cx| shell.update(cx, |owner, cx| owner.minimize(id, false, window, cx)));
    main.run_until_parked();
    let click = |view: &mut VisualTestContext, id: &'static str| {
        let center = view.debug_bounds(id).unwrap().center();
        view.simulate_click(center, Modifiers::default());
        view.run_until_parked();
    };
    click(&mut main, "blue-rail-Output");
    check(&mut main);
    click(&mut main, "blue-slideout-pin");
    main.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    check(&mut child);
    main.update(|window, _| window.activate_window());
    main.simulate_keystrokes(PanelKey::GlobalScore.shortcut().unwrap());
    main.run_until_parked();
    main.update(|window, cx| {
        let editor = project
            .read(cx)
            .project_code_editor(blue_data::project::ProjectCodeField::GlobalScore)
            .unwrap()
            .clone();
        editor.update(cx, |input, cx| {
            input.set_value("neighbor", window, cx);
            input.set_selected_range(0..5, cx);
            input.focus(window, cx);
        });
    });
    main.simulate_keystrokes(OUTPUT_KEYS.1);
    main.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "neigh");
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none() && history.redo_label().is_none());
    });
}
