//! Companion to GPUI's retired_search_drains_once_and_releases_its_native_client.
//! Hold a real row inside search_items' SQLite transaction on this thread only.
use crate::libraries::{Client, Error, LibraryType, Profile, RecoveryAction};
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    thread,
    time::Duration,
};

thread_local! {
    static ON_ROW: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
}

pub(super) fn reading_row() {
    if let Some(pause) = ON_ROW.take() {
        pause();
    }
}

struct Workspace(PathBuf);

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cancelled_search_keeps_its_lease_until_the_sqlite_cursor_drains() {
    let path = std::env::temp_dir().join(format!("blue-read-{}", super::uuid_v4().unwrap()));
    fs::create_dir(&path).unwrap();
    let dir = Workspace(path);
    let profile = Profile::at(&dir.0.join("data"), &dir.0.join("legacy")).unwrap();
    let cancelled = Arc::default();
    let (mut old, _) = Client::open(&profile, Arc::clone(&cancelled)).unwrap();
    let kind = LibraryType::Instrument;
    let root = old.get_root(kind).unwrap();
    for name in ["obsolete", "current"] {
        old.create_item(kind, &root.id, name,
            &format!(r#"<instrument type="blue.orchestra.GenericInstrument"><name>{name}</name><instrumentText>out 0</instrumentText></instrument>"#),
        ).unwrap();
    }
    let (entered, active) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let timeout = Duration::from_secs(10);
    let reader = thread::spawn(move || {
        ON_ROW.set(Some(Box::new(move || {
            entered.send(()).unwrap();
            resume.recv_timeout(timeout).unwrap();
        })));
        // Cancellation invalidates subsequent operations; the already-stepped
        // query can finish and must be discarded by the retired panel.
        let stale = old.search_items("obsolete", None, 0, 50).unwrap();
        assert_eq!(stale.items[0].node.display_name, "obsolete");
        assert!(matches!(old.get_snapshot(), Err(Error::Cancelled)));
        old.close().unwrap();
    });
    active.recv_timeout(timeout).unwrap();
    cancelled.store(true, Ordering::Release);
    let recovery = Client::recover(&profile, Arc::default(), RecoveryAction::Fresh);
    assert!(
        matches!(recovery, Err(Error::Rejected(reason)) if reason.contains("recovery is locked"))
    );
    let (mut new, _) = Client::open(&profile, Arc::default()).unwrap();
    let page = new.search_items("current", None, 0, 50).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].node.display_name, "current");
    new.close().unwrap();
    assert!(!reader.is_finished());
    release.send(()).unwrap();
    reader.join().unwrap();
    assert_eq!(Arc::strong_count(&cancelled), 1);
    let recovery = Client::recover(&profile, Arc::default(), RecoveryAction::Fresh);
    assert!(
        matches!(recovery, Err(Error::Rejected(reason)) if reason.contains("Unified Library can be opened"))
    );
}
