use super::*;
use std::{
    sync::atomic::AtomicUsize,
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "blue-file-manager-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn child(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lazy_visible_children_have_stable_order_and_native_paths() {
    let fixture = Fixture::new();
    let folder = fixture.child("a folder É");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("nested"), b"").unwrap();
    for name in [".private", "z.wav", "B.wav", "a.sf2"] {
        fs::write(fixture.child(name), b"").unwrap();
    }
    let root = Entry::inspect(fixture.0.clone()).unwrap();
    let cancelled = AtomicBool::default();
    for _ in 0..2 {
        let listing = list(&root, &cancelled).unwrap();
        assert_eq!(listing.omitted, 0);
        assert_eq!(
            listing.entries.iter().map(Entry::name).collect::<Vec<_>>(),
            ["a folder É", "a.sf2", "B.wav", "z.wav"]
        );
        assert_eq!(listing.entries[0].kind, Kind::Directory);
        assert_eq!(listing.entries[0].path, folder);
        assert_eq!(
            list(&listing.entries[0], &cancelled).unwrap().entries.len(),
            1
        );
    }
    assert!(list_bounded(&root, &cancelled, 2).is_err());
    cancelled.store(true, Ordering::Relaxed);
    assert_eq!(
        list(&root, &cancelled).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
}

#[test]
fn roots_deduplicate_home_and_keep_only_available_directories() {
    let fixture = Fixture::new();
    let favorite = fixture.child("favorite");
    fs::create_dir(&favorite).unwrap();
    let favorites = [
        fixture.child("missing"),
        fixture.0.clone(),
        favorite.clone(),
        favorite.clone(),
    ];
    let roots = roots(Some(&fixture.0), &favorites, &AtomicBool::default()).unwrap();
    assert_eq!(
        roots
            .iter()
            .filter(|root| root.kind == RootKind::Home)
            .count(),
        1
    );
    let favorites = roots
        .iter()
        .filter(|root| root.kind == RootKind::Favorite)
        .collect::<Vec<_>>();
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].entry.path, favorite);
}

#[cfg(unix)]
#[test]
fn symlink_directories_expand_and_changed_file_targets_are_rejected() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let one = fixture.child("one");
    let two = fixture.child("two");
    fs::write(&one, b"one").unwrap();
    fs::write(&two, b"two").unwrap();
    let alias = fixture.child("test.wav");
    symlink(&one, &alias).unwrap();
    symlink(&fixture.0, fixture.child("cycle")).unwrap();
    symlink(fixture.child("missing"), fixture.child("dangling")).unwrap();

    let root = Entry::inspect(fixture.0.clone()).unwrap();
    let listing = list(&root, &AtomicBool::default()).unwrap();
    assert_eq!(listing.omitted, 1);
    let cycle = listing
        .entries
        .iter()
        .find(|entry| entry.name() == "cycle")
        .unwrap();
    assert_eq!(cycle.kind, Kind::Directory);
    assert!(same_identity(&cycle.canonical, &root.canonical));
    let file = listing
        .entries
        .iter()
        .find(|entry| entry.path == alias)
        .unwrap();
    assert_eq!(file.revalidate().unwrap(), one.canonicalize().unwrap());
    fs::remove_file(&alias).unwrap();
    symlink(&two, &alias).unwrap();
    assert!(file.revalidate().is_err());
}
