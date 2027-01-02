use super::{PanelKey, Playback};
use crate::{
    Input,
    project::{ProjectEditor, ProjectSession},
    test_support::{SINE, init, open, open_score},
};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext, px, size};

fn migrated() -> String {
    SINE.replacen(
        "<score>",
        "<timeContext><ppq>960</ppq></timeContext><score>",
        1,
    )
}

fn click(view: &mut VisualTestContext, button: &'static str) {
    let point = view
        .debug_bounds(button)
        .unwrap_or_else(|| panic!("{button}"))
        .center();
    view.simulate_click(point, Default::default());
    view.run_until_parked();
}

fn warning_action(view: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    // Wait for Kit's slide-in before hit testing the button.
    view.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    view.run_until_parked();
    let action = view.debug_bounds("view-project-messages").unwrap();
    let viewport = view.update(|w, _| w.viewport_size());
    assert!(
        action.left() >= px(0.)
            && action.top() >= px(0.)
            && action.right() <= viewport.width
            && action.bottom() <= viewport.height,
        "{action:?} outside {viewport:?}"
    );
    action
}

fn clipboard(cx: &TestAppContext) -> String {
    cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

#[gpui::test]
fn warning_toast_leaves_score_in_place_and_output_available_after_expiry(cx: &mut TestAppContext) {
    use gpui::component::WindowExt;
    let (_clean, _, mut clean) = open_score(cx, SINE, true);
    let (_with_warning, _, mut view) =
        crate::test_support::open_score_in_app(cx, &migrated(), true);
    let layout = |view: &mut VisualTestContext| {
        [
            "score-toolbar",
            "timeline-block-0-0-0",
            "timeline-header-scroll",
        ]
        .map(|selector| {
            view.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector}"))
        })
    };
    assert!(clean.debug_bounds("project-load-warning").is_none());
    assert_eq!(layout(&mut clean), layout(&mut view));
    let before = layout(&mut view);
    let action = warning_action(&mut view);
    assert!(
        action.left() > px(650.) && action.top() > px(460.),
        "{action:?}"
    );
    assert!(view.debug_bounds("project-messages").is_none());
    view.update(|w, cx| assert_eq!(w.notifications(cx).len(), 1));
    view.executor()
        .advance_clock(std::time::Duration::from_secs(7));
    view.run_until_parked();
    assert!(view.debug_bounds("project-load-warning").is_none());
    assert_eq!(layout(&mut view), before);
    view.dispatch_action(crate::AddMarker);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    view.update(|w, cx| assert!(w.notifications(cx).is_empty()));
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    click(&mut view, "Project Messages");
    click(&mut view, "copy-project-messages");
    assert!(clipboard(cx).contains("P-PPQ"));
}

#[gpui::test]
fn warning_fits_at_maximum_zoom_in_a_minimum_window(cx: &mut TestAppContext) {
    let (_dir, _, mut view) = open_score(cx, &migrated(), true);
    view.simulate_resize(size(px(480.), px(360.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 300);
    warning_action(&mut view);
    let content = view.debug_bounds("project-load-warning").unwrap();
    assert!(content.top() >= px(0.), "{content:?}");
    click(&mut view, "view-project-messages");
    assert!(view.debug_bounds("project-messages").is_some());
}

#[gpui::test]
fn duplicate_bsb_identity_repair_is_visible_in_project_messages(cx: &mut TestAppContext) {
    let xml = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/bsb-controls.blue"
    ))
    .replacen(r#"uniqueId="tone""#, r#"uniqueId="amount""#, 1);
    let (_dir, _shell, mut view) = open_score(cx, &xml, true);
    assert!(cx.pending_prompt().is_none());
    warning_action(&mut view);
    click(&mut view, "view-project-messages");
    click(&mut view, "copy-project-messages");
    let text = clipboard(cx);
    assert!(text.contains("R-BSB-IDENTITY"), "{text}");
    assert!(text.contains("Duplicate widget identity"), "{text}");
}

#[gpui::test]
fn project_messages_keep_compatibility_warnings_separate_at_zoom(cx: &mut TestAppContext) {
    let invalid_score = migrated().replace("i1 0 2 440 0.2", "i1 0 invalid");
    let (_dir, shell, mut view) = open_score(cx, &invalid_score, true);
    let (player, warnings, focus) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        assert!(
            editor
                .diagnostics()
                .join("\n")
                .contains("Cannot generate CSD")
        );
        let warnings = editor.load_warnings().join("\n\n");
        assert!(warnings.contains("P-PPQ"));
        assert!(!warnings.contains("Cannot generate CSD"));
        let pane = shell.pane_for(PanelKey::Output, cx).unwrap();
        (shell.player.clone(), warnings, pane.read(cx).focus.clone())
    });
    assert!(cx.pending_prompt().is_none());
    assert!(view.debug_bounds("project-messages").is_none());
    view.update(|window, _| assert!(!focus.is_focused(window)));
    view.simulate_resize(size(px(900.), px(650.)));
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    warning_action(&mut view);
    click(&mut view, "view-project-messages");
    assert!(view.debug_bounds("project-messages").is_some());
    assert!(view.debug_bounds("output-clear").is_none());
    view.update(|window, cx| {
        assert!(focus.is_focused(window));
        player.update(cx, |p, cx| p.report_input("Engine notice".into(), cx));
    });
    view.run_until_parked();
    let (copy, clear) = if cfg!(target_os = "macos") {
        ("cmd-a cmd-c", "cmd-l")
    } else {
        ("ctrl-a ctrl-c", "ctrl-l")
    };
    view.simulate_keystrokes(clear);
    view.simulate_keystrokes(copy);
    assert_eq!(clipboard(cx), warnings);
    click(&mut view, "Engine");
    view.simulate_keystrokes(copy);
    assert_eq!(
        clipboard(cx),
        cx.read(|cx| player.read(cx).messages().to_string())
    );
    assert!(clipboard(cx).contains("Engine notice"));
    view.simulate_keystrokes(clear);
    view.run_until_parked();
    click(&mut view, "Project Messages");
    click(&mut view, "copy-project-messages");
    assert_eq!(clipboard(cx), warnings);
    view.update(|window, cx| shell.update(cx, |s, cx| s.show_output(window, cx)));
    view.run_until_parked();
    assert!(view.debug_bounds("output-clear").is_some());
    assert!(view.debug_bounds("project-messages").is_none());
}

#[gpui::test]
fn recovery_messages_are_local_and_failed_loads_do_not_advertise_warnings(cx: &mut TestAppContext) {
    init(cx);
    let editor = ProjectEditor::new(ProjectSession::recovered(migrated()).unwrap());
    let warnings = editor.load_warnings().join("\n\n");
    assert!(warnings.contains("P-PPQ"));
    let (_, mut recovered) = open(cx, Input::from(editor));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("broken.blue");
    std::fs::write(&file, "<broken>").unwrap();
    let failed = ProjectEditor::open(file, true);
    assert!(!failed.diagnostics().is_empty());
    assert!(failed.load_warnings().is_empty());
    let (_, mut failed) = open(cx, Input::from(failed));
    assert!(failed.debug_bounds("project-error").is_some());
    assert!(failed.debug_bounds("view-project-messages").is_none());
    warning_action(&mut recovered);
    click(&mut recovered, "view-project-messages");
    click(&mut recovered, "copy-project-messages");
    assert_eq!(clipboard(cx), warnings);
    assert!(failed.debug_bounds("project-messages").is_none());
}

#[gpui::test]
fn revert_replaces_messages_only_on_success_and_rejects_late_reveal(cx: &mut TestAppContext) {
    let (dir, old, mut view) = open_score(cx, &migrated(), true);
    let file = dir.path().join("score.blue");
    assert!(view.debug_bounds("view-project-messages").is_some());
    view.dispatch_action(crate::ToggleLoop);
    view.run_until_parked();
    std::fs::write(&file, "<broken>").unwrap();
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, true);
    assert!(cx.pending_prompt().unwrap().1.contains("Could not revert"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    // Leave the toast active so replacement must remove it, even when
    // the old Workbench remains alive through another reference.
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    click(&mut view, "Project Messages");
    assert!(view.debug_bounds("project-messages").is_some());
    assert!(view.debug_bounds("view-project-messages").is_some());
    std::fs::write(file, SINE).unwrap();
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, true);
    view.update(|window, cx| assert!(!old.update(cx, |s, cx| s.view_project_messages(window, cx))));
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(view.debug_bounds("view-project-messages").is_none());
    assert!(view.debug_bounds("project-messages").is_none());
}

#[gpui::test]
fn rejected_mixer_edit_does_not_switch_the_output_view(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue").replacen(
        "<score>",
        "<timeContext><ppq>960</ppq></timeContext><score>",
        1,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("-2");
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            assert!(!s.view_project_messages(window, cx));
            let pane = s.pane_for(PanelKey::Output, cx).unwrap();
            let output = pane
                .read(cx)
                .content
                .clone()
                .downcast::<super::Output>()
                .ok()
                .unwrap();
            assert!(!output.read(cx).viewing_project_messages());
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-status").is_some());
}
