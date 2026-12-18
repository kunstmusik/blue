//! Shared GPUI test fixtures. Each test owns its window and temporary project.
use crate::{Input, project::ProjectEditor, workbench::Workbench, zoom};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
};

pub(crate) const SINE: &str = include_str!("../../../skills/blue-projects/assets/example.blue");
pub(crate) const TARGETS: &str = include_str!("../../../rust/crates/blue-data/tests/targets.blue");
pub(crate) const UNTITLED: &str = include_str!("../samples/Untitled.blue");

pub(crate) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::configure(cx);
        zoom::install(cx, None);
    });
}

pub(crate) fn open(
    cx: &mut TestAppContext,
    input: Input,
) -> (Entity<Workbench>, VisualTestContext) {
    let mut shell = None;
    let handle = cx.open_window(size(px(1100.), px(800.)), |window, cx| {
        let view = cx.new(|cx| Workbench::new(input, window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    (shell.unwrap(), view)
}

pub(crate) fn open_score(
    cx: &mut TestAppContext,
    xml: &str,
    editable: bool,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("score.blue");
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(ProjectEditor::open(path, editable)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    (dir, shell, view)
}
