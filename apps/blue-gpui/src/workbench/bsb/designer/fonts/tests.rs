use super::{BsbSurface, widget_font};
use crate::test_support::open_score;
use crate::workbench::{PanelKey, Playback};
use blue_data::project::BsbFont;
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::{WindowExt, dock::DockPlacement},
};

const STUDY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../rust/crates/blue-data/tests/bsb-controls.blue"
));
const FONT_BUTTON: &str = "bsb-choose-font";
const FONT_DIALOG: &str = "bsb-font-dialog";

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::none());
    view.run_until_parked();
}

fn size_draft(view: &mut VisualTestContext) {
    click(view, "bsb-font-size");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("28");
    view.run_until_parked();
}

fn selection(surface: &Entity<BsbSurface>, view: &mut VisualTestContext, id: &str) {
    view.update(|_, cx| {
        surface.update(cx, |s, cx| {
            s.designer.selection = vec![id.into()];
            cx.notify();
        });
    });
    view.run_until_parked();
}

fn displayed_font(surface: &Entity<BsbSurface>, cx: &gpui::App) -> (BsbFont, f32) {
    let selected = surface.read(cx).designer.selected().unwrap();
    (
        widget_font(&selected.widget).unwrap().clone(),
        selected.outer.h,
    )
}

#[gpui::test]
fn only_a_current_confirmed_font_draft_changes_history_and_widget_geometry(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    let (surface, project) = view.update(|window, cx| {
        window.activate_window();
        let workbench = shell.read(cx);
        let pane = workbench.pane_for(PanelKey::Orchestra, cx).unwrap();
        let surface = workbench
            .orchestra
            .as_ref()
            .unwrap()
            .read(cx)
            .surface
            .clone();
        let Playback::Project(project) = &workbench.playback else {
            panic!("expected an editable project");
        };
        let project = project.clone();
        let area = workbench.area.clone();
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
        shell.update(cx, |s, cx| {
            s.show_panel(pane.entity_id().into(), window, cx)
        });
        (surface, project)
    });
    view.run_until_parked();
    click(&mut view, "bsb-edit-mode");
    view.update(|_, cx| {
        surface.update(cx, |s, cx| {
            s.designer.path = vec!["section".into()];
            s.designer.refresh(s.interface.as_ref().unwrap(), cx);
        });
    });
    selection(&surface, &mut view, "head");
    let (before, height) = cx.read(|cx| displayed_font(&surface, cx));
    assert_eq!(
        (&*before.name, before.size, before.style),
        ("Missing Blue Font", 14., 3)
    );

    for dismissal in ["bsb-font-cancel", "escape", "selection"] {
        click(&mut view, FONT_BUTTON);
        assert!(view.debug_bounds(FONT_DIALOG).is_some());
        size_draft(&mut view);
        match dismissal {
            "escape" => view.simulate_keystrokes("escape"),
            "selection" => selection(&surface, &mut view, "gain-control"),
            _ => click(&mut view, dismissal),
        }
        view.run_until_parked();
        assert!(
            !view.update(|window, cx| window.has_active_dialog(cx)),
            "{dismissal}"
        );
        selection(&surface, &mut view, "head");
        cx.read(|cx| {
            assert!(!project.read(cx).history().unwrap().dirty(), "{dismissal}");
            assert_eq!(displayed_font(&surface, cx), (before.clone(), height));
        });
    }

    click(&mut view, FONT_BUTTON);
    size_draft(&mut view);
    click(&mut view, "bsb-font-ok");
    let mut after = before.clone();
    after.size = 28.;
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Edit BlueSynthBuilder property"));
        assert!(history.dirty());
        let (font, new_height) = displayed_font(&surface, cx);
        assert_eq!(font, after);
        assert!(new_height > height);
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!project.read(cx).history().unwrap().dirty());
        assert_eq!(displayed_font(&surface, cx), (before, height));
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).history().unwrap().dirty());
        assert_eq!(displayed_font(&surface, cx).0, after);
    });
}
