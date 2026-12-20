use super::{Pick, ProjectSounds};
use crate::{project::ProjectEditor, test_support};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::Root, px, size,
};
use std::{cell::RefCell, path::Path, rc::Rc};

fn open(
    path: &Path,
    cx: &mut TestAppContext,
) -> (
    Entity<ProjectEditor>,
    Entity<ProjectSounds>,
    VisualTestContext,
) {
    test_support::init(cx);
    let mut entities = None;
    let window = cx.open_window(size(px(280.), px(240.)), |window, cx| {
        let project = cx.new(|_| ProjectEditor::open(path.to_owned(), true));
        let panel = cx.new(|cx| ProjectSounds::new(project.clone(), cx));
        entities = Some((project, panel.clone()));
        Root::new(panel, window, cx)
    });
    let (project, panel) = entities.unwrap();
    let view = VisualTestContext::from_window(window.into(), cx);
    view.run_until_parked();
    (project, panel, view)
}

fn fixture(first: &str, second: &str) -> String {
    test_support::SINE.replacen(
        "<score>",
        &format!(
            r#"<soundObjectLibrary>
                <soundObject type="GenericScore" objRefId="{first}"><name>Same</name><score>i1 0 1 220 0.1</score></soundObject>
                <soundObject type="GenericScore" objRefId="{second}"><name>Same</name><score>i1 0 1 440 0.1</score></soundObject>
            </soundObjectLibrary><score>"#
        ),
        1,
    )
}

#[gpui::test]
fn project_sounds_uses_persisted_ids_for_mouse_and_keyboard_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("definitions.blue");
    let xml = fixture("first", "second");
    std::fs::write(&path, &xml).unwrap();
    let (project, panel, mut view) = open(&path, cx);
    let picks = Rc::new(RefCell::new(Vec::new()));
    let picked = picks.clone();
    let subscription = view.update(|_, cx| {
        cx.subscribe(&panel, move |_, event: &Pick, _| {
            picked.borrow_mut().push((event.id.clone(), event.revision));
        })
    });
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());

    let second = view.debug_bounds("project-sound-object-1").unwrap();
    view.simulate_click(second.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(picks.borrow().as_slice(), [("second".to_owned(), revision)]);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(picks.borrow().len(), 1);
    assert_eq!(
        cx.read(|cx| panel.read(cx).selected.clone()).as_deref(),
        Some("first")
    );
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        picks.borrow().as_slice(),
        [
            ("second".to_owned(), revision),
            ("first".to_owned(), revision)
        ]
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        revision
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), xml);
    drop(subscription);
}

#[gpui::test]
fn project_sounds_ignores_old_picks_and_resets_selection_for_a_replaced_document(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let initial = dir.path().join("first.blue");
    std::fs::write(&initial, fixture("first", "second")).unwrap();
    let (project, panel, mut view) = open(&initial, cx);
    let first = view.debug_bounds("project-sound-object-0").unwrap();
    view.simulate_click(first.center(), Modifiers::default());
    view.run_until_parked();
    let stamp = cx.read(|cx| panel.read(cx).definitions.as_ref().unwrap().stamp.clone());

    view.update(|_, cx| project.update(cx, |_, cx| cx.notify()));
    view.run_until_parked();
    cx.read(|cx| {
        let panel = panel.read(cx);
        assert!(Rc::ptr_eq(
            &panel.definitions.as_ref().unwrap().stamp,
            &stamp
        ));
        assert_eq!(panel.selected.as_deref(), Some("first"));
    });

    let replacement = dir.path().join("second.blue");
    std::fs::write(&replacement, fixture("second", "first")).unwrap();
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            *project = ProjectEditor::open(replacement, true);
            cx.notify();
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            assert!(!panel.current(&stamp, cx));
            panel.pick(&stamp, "first", window, cx);
            assert!(panel.selected.is_none());
        })
    });
}

#[gpui::test]
fn project_sounds_displays_an_empty_loaded_project(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty-library.blue");
    std::fs::write(&path, test_support::SINE).unwrap();
    let (_project, _panel, mut view) = open(&path, cx);
    assert!(view.debug_bounds("project-sound-objects-empty").is_some());
    assert!(view.debug_bounds("project-sound-object-0").is_none());
}
