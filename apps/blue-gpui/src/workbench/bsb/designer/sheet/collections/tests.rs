use crate::test_support::open_score;
use crate::workbench::{PanelKey, bsb::BsbSurface};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::dock::DockPlacement,
};

const STUDY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../rust/fixtures/bsb-controls.blue"
));

fn picker_open(surface: &Entity<BsbSurface>, view: &mut VisualTestContext) -> bool {
    view.update(|_, cx| surface.read(cx).designer.line_color.is_some())
}

/// A canvas press closes the picker, but keys change the selection without one.
#[gpui::test]
fn a_keyboard_selection_change_closes_the_line_color_picker(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    let surface = view.update(|window, cx| {
        window.activate_window();
        let workbench = shell.read(cx);
        let pane = workbench.pane_for(PanelKey::Orchestra, cx).unwrap();
        let orchestra = workbench.orchestra.as_ref().unwrap();
        let surface = orchestra.read(cx).surface.clone();
        workbench.area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
        shell.update(cx, |s, cx| {
            s.show_panel(pane.entity_id().into(), window, cx)
        });
        surface
    });
    view.simulate_resize(gpui::size(gpui::px(1300.), gpui::px(1500.)));
    view.run_until_parked();
    let edit_mode = view.debug_bounds("bsb-edit-mode").unwrap().center();
    view.simulate_click(edit_mode, Modifiers::none());
    view.run_until_parked();
    view.update(|window, cx| {
        surface.update(cx, |s, cx| {
            s.designer.selection = vec!["envelope".into()];
            window.focus(&s.focus, cx);
            cx.notify();
        });
    });
    view.run_until_parked();
    let color = view.debug_bounds("bsb-line-0-color").unwrap().center();
    view.simulate_click(color, Modifiers::none());
    view.run_until_parked();
    assert!(picker_open(&surface, &mut view));

    // The open picker holds focus. Keys reach the canvas once it returns.
    view.update(|window, cx| window.focus(&surface.read(cx).focus.clone(), cx));
    view.run_until_parked();
    assert!(
        picker_open(&surface, &mut view),
        "focus alone keeps the picker"
    );
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.run_until_parked();
    view.update(|_, cx| assert!(surface.read(cx).designer.selection.len() > 1));
    assert!(!picker_open(&surface, &mut view));
}
