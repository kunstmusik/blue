//! History commands observe the same Mixer draft in both window hosts.
use super::{ProjectEditor, assert_history, key, mixer, project_key, setup, windows::double_click};
use crate::{RedoProject, UndoProject, workbench::PanelKey};
use gpui_kit::{
    self as gpui, Entity, TestAppContext, VisualTestContext,
    component::{WindowExt as _, input},
    px, size,
};

fn assert_actions(view: &mut VisualTestContext, undo: bool, redo: bool) {
    view.update(|window, cx| {
        assert_eq!(window.is_action_available(&UndoProject, cx), undo);
        assert_eq!(window.is_action_available(&RedoProject, cx), redo);
    });
}

fn assert_draft(view: &mut VisualTestContext, value: &str) {
    assert!(view.debug_bounds("mixer-level-input-1").is_some());
    view.update(|window, cx| {
        let focused = window.focused_input(cx).expect("focused level field");
        assert_eq!(focused.as_input().unwrap().read(cx).value().as_ref(), value);
    });
}

fn enter_level(view: &mut VisualTestContext, text: &str) {
    double_click(view, "mixer-level-value-1");
    view.simulate_input(text);
    view.run_until_parked();
    assert_draft(view, text);
}

fn exercise_history(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    view: &mut VisualTestContext,
) {
    let initial = mixer(cx, project);
    assert_actions(view, false, false);

    enter_level(view, "7");
    assert_actions(view, true, false);
    view.dispatch_action(input::Undo);
    view.run_until_parked();
    assert_draft(view, "0");
    assert_eq!(mixer(cx, project), initial);
    assert_history(cx, project, false, None);

    view.dispatch_action(input::Redo);
    view.run_until_parked();
    assert_draft(view, "7");
    // Exhausting the local stack must never settle or undo a project edit.
    for _ in 0..2 {
        project_key(view, "z");
        assert_draft(view, "0");
        assert_eq!(mixer(cx, project), initial);
        assert_history(cx, project, false, None);
    }
    project_key(view, "shift-z");
    assert_draft(view, "7");
    key(view, "enter");
    assert_history(cx, project, true, Some("Set Channel Level"));
    project_key(view, "z");
    assert!(view.debug_bounds("mixer-level-input-1").is_none());
    assert_eq!(mixer(cx, project), initial);
    assert_history(cx, project, false, None);
    assert_actions(view, false, true);

    enter_level(view, "-7");
    assert_actions(view, true, false);
    project_key(view, "shift-z");
    assert_draft(view, "-7");
    assert_eq!(mixer(cx, project), initial);
    assert_history(cx, project, false, None);

    key(view, "escape");
    assert_actions(view, false, true);
    project_key(view, "shift-z");
    let mut expected = initial;
    expected.channels[1].level = 7.;
    assert_eq!(mixer(cx, project), expected);
    assert_history(cx, project, true, Some("Set Channel Level"));
    assert_actions(view, true, false);
}

#[gpui::test]
fn docked_level_field_distinguishes_text_undo_from_project_history(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    exercise_history(cx, &project, &mut view);
}

#[gpui::test]
fn detached_level_field_distinguishes_text_undo_from_project_history(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, window, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    exercise_history(cx, &project, &mut child);
}
