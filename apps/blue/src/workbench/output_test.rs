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
