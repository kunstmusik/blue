use super::SoundFontViewer;
use crate::test_support;
use gpui_kit::{
    self as gpui, AppContext as _, Entity, ExternalPaths, FileDropEvent, TestAppContext,
    VisualTestContext, component::Root, px, size,
};
use std::{fs, path::PathBuf};

fn viewer(cx: &mut TestAppContext) -> (Entity<SoundFontViewer>, VisualTestContext) {
    test_support::init(cx);
    let mut viewer = None;
    let window = cx.open_window(size(px(460.), px(560.)), |window, cx| {
        let panel = cx.new(SoundFontViewer::new);
        viewer = Some(panel.clone());
        Root::new(panel, window, cx)
    });
    let view = VisualTestContext::from_window(window.into(), cx);
    view.run_until_parked();
    (viewer.unwrap(), view)
}

pub(in crate::workbench) fn metadata_file(dir: &std::path::Path, filename: &str) -> PathBuf {
    fn block(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [kind, &(body.len() as u32).to_le_bytes(), body].concat()
    }
    let mut instrument = [0; 44];
    instrument[..5].copy_from_slice(b"Piano");
    let mut preset = [0; 76];
    preset[..11].copy_from_slice(b"Grand Piano");
    preset[20] = 17;
    preset[22] = 3;
    let mut data = b"pdta".to_vec();
    data.extend(block(b"phdr", &preset));
    data.extend(block(b"inst", &instrument));

    let mut riff = b"sfbk".to_vec();
    riff.extend(block(b"LIST", b"INFO"));
    riff.extend(block(b"LIST", b"sdta"));
    riff.extend(block(b"LIST", &data));
    let path = dir.join(filename);
    fs::write(&path, block(b"RIFF", &riff)).unwrap();
    path
}

pub(in crate::workbench) fn check_piano(panel: &SoundFontViewer) {
    assert!(!panel.reading);
    assert!(panel.error.is_none());
    let info = panel.info.as_ref().unwrap();
    assert_eq!(info.instruments[0].name, "Piano");
    assert_eq!(info.presets[0].name, "Grand Piano");
    assert_eq!(info.presets[0].bank, 3);
    assert_eq!(info.presets[0].program, 17);
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let position = view.debug_bounds(id).unwrap().center();
    view.simulate_click(position, Default::default());
    view.run_until_parked();
}

fn native_drop(view: &mut VisualTestContext, paths: impl IntoIterator<Item = PathBuf>) {
    let position = view.debug_bounds("soundfont-drop-target").unwrap().center();
    view.simulate_event(FileDropEvent::Entered {
        position,
        paths: ExternalPaths(paths.into_iter().collect()),
    });
    view.simulate_event(FileDropEvent::Submit { position });
    view.run_until_parked();
}

#[gpui::test]
fn picker_copy_and_cancel_keep_the_read_only_result(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = metadata_file(dir.path(), "Piano $Bank.SF2");
    let (viewer, mut view) = viewer(cx);

    click(&mut view, "soundfont-choose");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files);
        assert!(!options.directories);
        assert!(!options.multiple);
        Some(vec![path.clone()])
    });
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(path.as_path()));
        check_piano(panel);
    });
    click(&mut view, "soundfont-copy-path");
    let copied = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert_eq!(copied, path.to_string_lossy());

    click(&mut view, "soundfont-choose");
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(path.as_path()));
        assert!(panel.info.is_some());
        assert!(!panel.choosing);
    });
}

#[gpui::test]
fn native_drop_reads_first_path_and_reports_wrong_type_and_damaged_bank(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let good = metadata_file(dir.path(), "Good.sf2");
    let bad = dir.path().join("Broken.sf2");
    fs::write(&bad, b"bad").unwrap();
    let (viewer, mut view) = viewer(cx);

    native_drop(&mut view, [good.clone(), bad.clone()]);
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(good.as_path()));
        assert!(panel.info.is_some());
    });
    native_drop(&mut view, [dir.path().join("Wrong.wav")]);
    assert!(view.debug_bounds("soundfont-error").is_some());
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(good.as_path()));
        assert!(panel.info.is_some());
    });

    native_drop(&mut view, [bad.clone()]);
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(bad.as_path()));
        assert!(panel.info.is_none());
        assert!(
            panel
                .error
                .as_deref()
                .unwrap()
                .contains("Invalid SoundFont")
        );
    });
}

#[gpui::test]
fn file_manager_open_supersedes_picker_and_queued_reads_and_close_retires_results(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let first = metadata_file(dir.path(), "First.sf2");
    let latest = metadata_file(dir.path(), "Latest.sf2");
    let (viewer, mut view) = viewer(cx);

    click(&mut view, "soundfont-choose");
    assert!(cx.did_prompt_for_paths());
    view.update(|_, cx| {
        viewer.update(cx, |panel, cx| {
            panel.open_file(dir.path().join("Missing.sf2"), cx);
            panel.open_file(first.clone(), cx);
            panel.open_file(latest.clone(), cx);
        });
    });
    cx.simulate_path_prompt_response(|_| Some(vec![first.clone()]));
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_deref(), Some(latest.as_path()));
        assert!(panel.info.is_some());
        assert!(panel.error.is_none());
        assert!(!panel.choosing && !panel.worker_busy);
    });

    view.update(|_, cx| {
        viewer.update(cx, |panel, cx| {
            panel.open_file(first.clone(), cx);
            panel.reset(cx);
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert!(panel.path.is_none());
        assert!(panel.info.is_none());
        assert!(panel.error.is_none());
        assert!(!panel.reading && !panel.worker_busy);
    });
}

#[gpui::test]
fn stacked_empty_hints_fit_the_constrained_dock_at_120_percent(cx: &mut TestAppContext) {
    let (_, mut view) = viewer(cx);
    view.update(|_, cx| {
        gpui::component::Theme::global_mut(cx).font_size = px(19.2);
    });
    // Right dock content in the 900 × 650 workbench, below the wrapped transport.
    view.simulate_resize(size(px(371.), px(433.)));
    view.run_until_parked();
    let panel = view.debug_bounds("soundfont-viewer").unwrap();
    for (id, hint_id) in [
        ("soundfont-instruments", "soundfont-instruments-empty"),
        ("soundfont-presets", "soundfont-presets-empty"),
    ] {
        let table = view.debug_bounds(id).unwrap();
        let hint = view.debug_bounds(hint_id).unwrap();
        assert!(
            hint.bottom() <= table.bottom(),
            "{id}: {hint:?} in {table:?}"
        );
        assert!(hint.size.height >= px(17.), "{id}: {hint:?}");
        assert!(
            hint.bottom() <= panel.bottom(),
            "{id}: {hint:?} in {panel:?}"
        );
    }
}

#[gpui::test]
fn split_orientation_follows_panel_width(cx: &mut TestAppContext) {
    let (_, mut view) = viewer(cx);
    let tables = |view: &mut VisualTestContext| {
        (
            view.debug_bounds("soundfont-instruments").unwrap(),
            view.debug_bounds("soundfont-presets").unwrap(),
        )
    };
    view.simulate_resize(size(px(280.), px(560.)));
    view.run_until_parked();
    let hint = view.debug_bounds("soundfont-path-or-hint").unwrap();
    assert!(
        hint.size.height > px(16.),
        "wrap the empty hint at narrow widths: {hint:?}"
    );
    let (instruments, presets) = tables(&mut view);
    assert_eq!(instruments.left(), presets.left());
    assert!(instruments.top() < presets.top());
    view.simulate_resize(size(px(820.), px(560.)));
    view.run_until_parked();
    let (instruments, presets) = tables(&mut view);
    assert_eq!(instruments.top(), presets.top());
    assert!(instruments.left() < presets.left());
}

#[gpui::test]
fn listed_drop_revalidates_and_newer_open_supersedes_it(cx: &mut TestAppContext) {
    use blue_host::file_manager::{Entry, Kind};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let first = metadata_file(&root, "First.sf2");
    let latest = metadata_file(&root, "Latest.sf2");
    let entry = Entry {
        path: first.clone(),
        canonical: first.canonicalize().unwrap(),
        kind: Kind::File,
    };
    let (viewer, view) = viewer(cx);
    cx.update(|cx| viewer.update(cx, |panel, cx| panel.drop_listed(entry.clone(), cx)));
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_ref(), Some(&first));
        check_piano(panel);
    });

    fs::remove_file(&first).unwrap();
    cx.update(|cx| viewer.update(cx, |panel, cx| panel.drop_listed(entry.clone(), cx)));
    view.run_until_parked();
    cx.read(|cx| assert!(viewer.read(cx).error.is_some()));

    cx.update(|cx| {
        viewer.update(cx, |panel, cx| {
            panel.drop_listed(entry, cx);
            panel.open_file(latest.clone(), cx);
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        let panel = viewer.read(cx);
        assert_eq!(panel.path.as_ref(), Some(&latest));
        assert!(panel.error.is_none());
        assert!(panel.info.is_some());
    });
}
