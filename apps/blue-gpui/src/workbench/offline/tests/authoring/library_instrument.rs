use super::super::{two_tone_disk_score, verify_two_tone_disk_wave};
use super::{click, drive, render, wait_for_render_worker, wait_until, welcome, workbench};
use crate::{test_support, workbench::library_transfer};
use blue_host::libraries::{Client, LibraryType, Profile, Runtime, SupportStatus};
use gpui_kit::{
    self as gpui, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

const LIBRARY_LABEL: &str = "Transfer test item";
const INSTRUMENT_NAME: &str = "Library Test Tone";
const BODY: &str = "aLibraryTone poscil 0.12, p4\nouts aLibraryTone, aLibraryTone";

fn library_row_center(view: &mut VisualTestContext, id: &str) -> Point<Pixels> {
    // VisualTestContext's debug selector accepts a process-lifetime string.
    let selector: &'static str = format!("library-row-{id}").leak();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(row) = view.debug_bounds(selector) {
            return row.center();
        }
        assert!(view.debug_bounds("library-browse-failure").is_none());
        assert!(Instant::now() < deadline, "Waiting for {selector}");
        drive(view);
    }
}

fn context_menu(view: &mut VisualTestContext, point: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_down(point, MouseButton::Right, mods);
    view.simulate_mouse_up(point, MouseButton::Right, mods);
    view.run_until_parked();
}

#[gpui::test]
#[ignore = "requires the built library helper, BLUE_ENGINE_PATH and Csound 7 on a disposable profile and project"]
fn library_generic_instrument_save_reopen_and_render(cx: &mut TestAppContext) {
    // The existing instrument remains in the project. The notes target only
    // assignment 2, which is created by the actual library paste.
    // Keep assignment 1 audible but at a different pitch, so a routing
    // regression cannot satisfy the transferred instrument's PCM checks.
    let xml = two_tone_disk_score()
        .replace("ifreq = p4", "ifreq = 220")
        .replace("i1 ", "i2 ");
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let path = dir.path().join("score.blue");
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));

    let runtime = Runtime::discover().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut library, _) =
        Client::open(&runtime, &profile, Duration::from_secs(15), Arc::default()).unwrap();
    let root = library.get_root(LibraryType::Instrument).unwrap();
    let payload = format!(
        r#"<instrument type="blue.orchestra.GenericInstrument"><name>{INSTRUMENT_NAME}</name><instrumentText>{BODY}</instrumentText></instrument>"#
    );
    let node = library
        .create_item(LibraryType::Instrument, &root.id, LIBRARY_LABEL, &payload)
        .unwrap();
    let original = library.get_item_payload(&node.id).unwrap();
    assert_eq!(original.support_status, SupportStatus::Supported);

    let (_, project) = workbench(&mut view);
    let before = cx.read(|cx| project.read(cx).instruments().to_vec());
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].arrangement_id, "1");
    assert!(before[0].text.as_deref().unwrap().contains("ifreq = 220"));
    view.update(|_, cx| {
        let panel = shell.read(cx).library_panels().unwrap().user.clone();
        panel.update(cx, |panel, _| {
            panel.use_disposable(runtime.clone(), profile.clone())
        });
    });

    // Copy reads the saved payload via the real Libraries worker.
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let root_point = library_row_center(&mut view, &root.id);
    view.simulate_click(root_point, Modifiers::default());
    view.run_until_parked();
    let item_point = library_row_center(&mut view, &node.id);
    context_menu(&mut view, item_point);
    click(&mut view, "library-copy");
    wait_until(&mut view, "SQLite library copy did not settle", || {
        cx.read(|cx| library_transfer::current(cx).is_some())
    });
    cx.read(|cx| {
        let copied = library_transfer::current(cx).unwrap();
        assert_eq!(copied.name, LIBRARY_LABEL);
        assert_eq!(copied.kind, LibraryType::Instrument);
        assert_eq!(copied.xml, original.payload_xml);
    });

    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let row = view.debug_bounds("instrument-0").unwrap();
    context_menu(
        &mut view,
        gpui::point(row.left() + gpui::px(4.), row.center().y),
    );
    click(&mut view, "orchestra-paste");
    let inserted = cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Paste Instrument"));
        let [original, inserted] = project.instruments() else {
            panic!("expected the original and the transferred instrument");
        };
        assert_eq!(original, &before[0]);
        assert_eq!(inserted.arrangement_id, "2");
        assert_eq!(inserted.name, INSTRUMENT_NAME);
        assert_eq!(inserted.text.as_deref(), Some(BODY));
        assert!(inserted.enabled);
        inserted.clone()
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments(), before.as_slice());
        assert!(!project.history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[1], inserted));

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = fs::read_to_string(&path).unwrap();
    let before_reopen = cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.history().unwrap().dirty());
        project.csd().expect("transferred instrument must generate")
    });
    assert!(before_reopen.contains(&format!("instr 2\t;{INSTRUMENT_NAME}")));
    assert!(before_reopen.contains("aLibraryTone poscil 0.12, p4"));

    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((shell, project));
    cx.update(library_transfer::clear);

    // Reopen through the normal command with no library clipboard or worker.
    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (_shell, project) = workbench(&mut view);
    cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        let row = &project.instruments()[1];
        assert_eq!(row.arrangement_id, inserted.arrangement_id);
        assert_eq!(row.name, inserted.name);
        assert_eq!(row.kind, inserted.kind);
        assert_eq!(row.text, inserted.text);
        assert_eq!(row.enabled, inserted.enabled);
        assert_eq!(project.csd().unwrap(), before_reopen);
    });

    let wave = dir.path().join("Transferred instrument.wav");
    render(cx, &mut view, &wave);
    wait_until(
        &mut view,
        "Transferred instrument WAV was not published",
        || wave.is_file(),
    );
    verify_two_tone_disk_wave(&fs::read(&wave).unwrap());
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    assert_eq!(library.get_node(&node.id).unwrap().revision, node.revision);
    assert_eq!(
        library.get_item_payload(&node.id).unwrap().payload_xml,
        original.payload_xml
    );
    library.close().unwrap();
    crate::recents::flush(cx);
}
