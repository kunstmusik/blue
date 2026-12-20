use super::{EditorKind, Playback, Request};
use crate::test_support::{TARGETS, open_score};
use gpui_kit::{self as gpui, Modifiers, TestAppContext, VisualTestContext, component::WindowExt};
use std::sync::atomic::Ordering;

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn testing_pending_generic_score_leaves_history_and_player_alone(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    let (project, run) = view.update(|_, cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected a project");
        };
        (
            project.clone(),
            shell
                .player
                .clone()
                .update(cx, |player, _| player.prepare()),
        )
    });
    let before = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .history_state()
    });
    let text = "i1 0 2 777 0.2";
    view.update(|window, cx| {
        let input = project.read(cx).draft.as_ref().unwrap().score.clone();
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    view.run_until_parked();
    click(&mut view, "generic-score-test");
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        let state = &shell.read(cx).score_panel().unwrap().score_test;
        let preview = state.editor.borrow().as_ref().unwrap().upgrade().unwrap();
        assert_eq!(preview.read(cx).value().as_ref(), "i1\t0.0\t2\t777\t0.2");
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        let project = project.read(cx);
        assert_eq!(
            project.history().unwrap().document().history_state(),
            before
        );
        assert_eq!(
            project
                .draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .as_ref(),
            text
        );
        assert!(project.pending(cx));
    });
    assert!(!run.load(Ordering::Acquire));
}

#[gpui::test]
fn delayed_preview_is_discarded_after_the_panel_is_hidden(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    view.update(|window, cx| {
        let request = {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected a project");
            };
            let project = project.read(cx);
            Request {
                kind: EditorKind::Generic,
                target: project.selected_score().unwrap().to_owned(),
                revision: project.history().unwrap().document().revision(),
                host: window.window_handle(),
                root: crate::window_content_id(window, cx),
            }
        };
        shell.update(cx, |shell, cx| {
            shell.test_score_object(&request, window, cx);
            shell.activate_panel(crate::workbench::PanelKey::Output, window, cx);
        });
    });
    view.run_until_parked();
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}
#[gpui::test]
fn preview_opens_only_in_the_detached_editors_window(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().id);
    main.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, "generic-score-test");
    assert!(child.update(|window, cx| window.has_active_dialog(cx)));
    assert!(!main.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui::test]
fn stopping_selection_audition_during_preparation_prevents_late_start(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    click(&mut view, "timeline-block-0-0-0");
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.can_audition(cx));
            owner.audition_score(window, cx);
            assert!(owner.player.read(cx).active());
            owner.stop_playback(cx);
        })
    });
    view.run_until_parked();
    cx.read(|cx| assert!(!shell.read(cx).player.read(cx).active()));
}
