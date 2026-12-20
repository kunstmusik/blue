//! Shared GPUI test fixtures. Each test owns its window and temporary project.
use crate::{Input, project::ProjectEditor, workbench::Workbench, zoom};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
};

pub(crate) const SINE: &str = include_str!("../../../rust/fixtures/sine.blue");
pub(crate) const TARGETS: &str = include_str!("../../../rust/fixtures/targets.blue");
pub(crate) const UNTITLED: &str = include_str!("../samples/Untitled.blue");
pub(crate) const TRACK_MEDIA: &str =
    include_str!("../../../rust/fixtures/scheduled-track-media.blue");

pub(crate) fn write_track_wave(path: &std::path::Path, left: i16, right: i16) {
    const RATE: u32 = 48_000;
    const DATA_BYTES: u32 = RATE * 4;
    let mut bytes = Vec::from(b"RIFF".as_slice());
    bytes.extend_from_slice(&(36 + DATA_BYTES).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&DATA_BYTES.to_le_bytes());
    for _ in 0..RATE {
        bytes.extend_from_slice(&left.to_le_bytes());
        bytes.extend_from_slice(&right.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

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
        Root::new(crate::document_content(view, cx), window, cx)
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
