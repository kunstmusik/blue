use super::*;
use crate::{project::ProjectSession, test_support::SINE};
#[test]
fn recovered_projects_require_a_new_save_and_start_without_grants() {
    let session = ProjectSession::recovered(SINE.into()).unwrap();
    let editor = ProjectEditor::new(session);
    assert!(editor.history().unwrap().dirty());
    assert!(editor.path().is_none() && editor.directory().is_none());
    assert!(editor.canonical_path().is_none());
    assert!(ProjectSession::recovered("<bad>".into()).is_err());
}
#[test]
fn stale_publication_cannot_restore_retired_work() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("owned.blue");
    std::fs::write(&path, "original").unwrap();
    let writer = Mutex::new(Current::default());
    let snapshot = || Snapshot {
        ticket: writer.lock().unwrap().ticket.clone(),
        root: temp.path().join("private"),
        saved: Some(path.clone()),
        expected: Some(Arc::from("original")),
        original: Some(path.clone()),
    };
    snapshot().write(&writer, SINE).unwrap();
    let late = snapshot();
    assert!(temp.path().join("owned.blue~").exists());
    writer.lock().unwrap().retire();
    late.write(&writer, SINE).unwrap();
    assert!(
        store::scan(&temp.path().join("private"))
            .unwrap()
            .records
            .is_empty()
    );
    assert!(!temp.path().join("owned.blue~").exists());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original");
}
#[test]
fn panic_marker_is_bounded_and_has_no_project_content() {
    let temp = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        panic_marker(temp.path()).unwrap();
    }
    let bytes = std::fs::read_to_string(temp.path().join("last-panic.txt")).unwrap();
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    assert!(bytes.len() < 100 && bytes.starts_with("Blue ") && bytes.ends_with('\n'));
    assert!(!bytes.contains(temp.path().to_str().unwrap()));
}

use gpui_kit as gpui;
#[gpui::test]
fn restart_offers_an_abandoned_untitled_copy_and_later_preserves_it(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{AppContext as _, VisualTestContext, component::Root};
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("private");
    let mut lease = Lease::create(&root).unwrap();
    let stage = lease.prepare(None, SINE).unwrap();
    lease.publish(stage).unwrap();
    drop(lease);
    cx.update(|cx| install_test(root.clone(), cx));
    let handle = cx.open_window(gpui::size(gpui::px(900.), gpui::px(600.)), |window, cx| {
        let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
        discover(None, welcome.entity_id(), window, cx);
        Root::new(crate::document_content(welcome, cx), window, cx)
    });
    let view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    assert!(view.pending_prompt().unwrap().1.contains("Untitled"));
    assert!(store::scan(&root).unwrap().records.is_empty());
    view.simulate_prompt_answer("Later");
    view.run_until_parked();
    assert_eq!(store::scan(&root).unwrap().records.len(), 1);
}
