use super::Workbench;
use crate::{
    file_dialog,
    test_support::{SINE, open_score},
    workbench::{PanelKey, Playback, files},
};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::{WindowExt, dock::PanelId},
};

fn click(view: &mut VisualTestContext, key: &'static str) {
    let at = view
        .debug_bounds(key)
        .unwrap_or_else(|| panic!("missing {key}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn open_output(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(view, "blue-rail-Output");
    view.update(|window, cx| {
        let shell = shell.read(cx);
        assert_eq!(shell.slideout(cx).unwrap().0, shell.output);
        assert!(shell.preview_focus.scope.contains_focused(window, cx));
    });
}

fn leave(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|window, cx| window.focus(&shell.read(cx).focus.clone(), cx));
    view.run_until_parked();
    view.update(|window, cx| assert!(shell.read(cx).focus.is_focused(window)));
}

#[gpui::test]
fn keyboard_departure_and_same_pane_reopen_are_bound_to_the_opening(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    open_output(&shell, &mut view);
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let old = shell.preview_focus.scope.clone();
            shell.check_preview_focus(window, cx);
            shell.dismiss_slideout(window, cx);
            shell.toggle_slideout(shell.output, window, cx);
            assert_ne!(old, shell.preview_focus.scope);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("blue-slideout").is_some());
    leave(&shell, &mut view);
    assert!(view.debug_bounds("blue-slideout").is_none());
    cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
    });
}

#[gpui::test]
fn unrelated_popover_cannot_shield_the_preview(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let _unrelated = cx.update(gpui::base::GlobalState::register_deferred_popover);
    open_output(&shell, &mut view);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            assert!(!s.preview_interaction_active(window, cx));
        })
    });
    leave(&shell, &mut view);
    assert!(view.debug_bounds("blue-slideout").is_none());
}

#[gpui::test]
fn nested_dialog_return_and_native_picker_cancellation_retain_the_preview(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    open_output(&shell, &mut view);
    for title in ["Panel options", "Select a value"] {
        view.update(|window, cx| window.open_dialog(cx, move |dialog, _, _| dialog.title(title)));
        view.run_until_parked();
        assert!(view.debug_bounds("blue-slideout").is_some());
    }
    for _ in 0..2 {
        view.update(|window, cx| window.close_dialog(cx));
        view.run_until_parked();
        assert!(view.debug_bounds("blue-slideout").is_some());
    }
    view.update(|window, cx| {
        file_dialog::open_paths(file_dialog::specs::PROJECT_OPEN.request(), window, cx).detach();
    });
    view.deactivate_window();
    assert!(cx.did_prompt_for_paths());
    assert!(view.debug_bounds("blue-slideout").is_some());
    view.update(|window, _| window.activate_window());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(view.debug_bounds("blue-slideout").is_some());
    view.update(|window, cx| files::alert("Panel feedback", window, cx));
    view.deactivate_window();
    assert!(view.debug_bounds("blue-slideout").is_some());
    view.update(|window, _| window.activate_window());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(view.debug_bounds("blue-slideout").is_some());
    leave(&shell, &mut view);
    assert!(view.debug_bounds("blue-slideout").is_none());
}

#[gpui::test]
fn cancelled_picker_rechecks_the_settled_destination(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    open_output(&shell, &mut view);
    view.update(|window, cx| {
        file_dialog::open_paths(file_dialog::specs::PROJECT_OPEN.request(), window, cx).detach();
    });
    leave(&shell, &mut view);
    assert!(view.debug_bounds("blue-slideout").is_some());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    // The picker task drops its last handle outside the GPUI update.
    // Process entity release and the ensuing focus check before inspecting paint.
    view.update(|window, cx| assert!(file_dialog::active_dialog(window, cx).is_none()));
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).slideout(cx).is_none()));
    assert!(view.debug_bounds("blue-slideout").is_none());
    view.update(|window, cx| assert!(shell.read(cx).focus.is_focused(window)));
}

#[gpui::test]
fn detached_frame_and_second_project_dismiss_without_reopening(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    let id = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let id = PanelId::from(
                shell
                    .pane_for(PanelKey::Properties, cx)
                    .unwrap()
                    .entity_id(),
            );
            shell.float_panels(id, false, window, cx);
            id
        })
    });
    view.run_until_parked();
    let child = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    open_output(&shell, &mut view);
    cx.update(|cx| {
        child
            .update(cx, |_, window, _| window.activate_window())
            .unwrap()
    });
    view.run_until_parked();
    // Inactive windows can retain their previous painted frame.
    assert_eq!(cx.read(|cx| cx.active_window()), Some(child));
    view.update(|window, cx| {
        assert!(!window.is_window_active());
        assert!(shell.read(cx).slideout(cx).is_none());
    });
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    assert!(view.debug_bounds("blue-slideout").is_none());
    open_output(&shell, &mut view);
    let (_other, _, mut peer) = open_score(cx, SINE, true);
    peer.update(|window, _| window.activate_window());
    view.run_until_parked();
    peer.update(|window, _| assert!(window.is_window_active()));
    view.update(|window, cx| {
        assert!(!window.is_window_active());
        assert!(shell.read(cx).slideout(cx).is_none());
    });
}

#[gpui::test]
fn marker_menu_and_invalid_field_keep_input_until_cancel(cx: &mut TestAppContext) {
    let xml = SINE.replacen(
        "<score>",
        r#"<markersList><marker name="Cue" time="2"/></markersList><score>"#,
        1,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes(PanelKey::Markers.shortcut().unwrap());
    let id = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let id = PanelId::from(shell.pane_for(PanelKey::Markers, cx).unwrap().entity_id());
            shell.minimize(id, false, window, cx);
            shell.toggle_slideout(id, window, cx);
            id
        })
    });
    view.run_until_parked();
    click(&mut view, "markers-base-0");
    assert!(view.debug_bounds("blue-slideout").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    click(&mut view, "markers-time-0");
    view.simulate_input("bad");
    assert!(cx.read(|cx| shell.read(cx).markers_dirty(cx)));
    leave(&shell, &mut view);
    click(&mut view, "blue-rail-Output");
    assert!(view.debug_bounds("markers-error-0").is_some());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert_eq!(shell.slideout(cx).unwrap().0, id);
            assert!(shell.markers_dirty(cx));
            assert!(shell.discard_markers(window, cx));
        });
    });
    view.run_until_parked();
    open_output(&shell, &mut view);
}
