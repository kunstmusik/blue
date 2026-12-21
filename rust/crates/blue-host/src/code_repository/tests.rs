use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

struct Disposable {
    directory: PathBuf,
    profile: Profile,
}

impl Disposable {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let directory = loop {
            let candidate = std::env::temp_dir().join(format!(
                "blue-code-repository-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("Could not create a disposable Blue profile: {error}"),
            }
        };
        let profile = Profile::at(&directory, &directory.join("codeRepository.xml")).unwrap();
        Self { directory, profile }
    }
}

impl Drop for Disposable {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn snippet(id: &str, code: &str) -> Node {
    Node {
        id: id.into(),
        name: "Duplicate name".into(),
        content: Content::Snippet(code.into()),
    }
}

#[test]
fn save_reopens_in_order_with_exact_text_and_rejects_stale_editors() {
    let disposable = Disposable::new();
    let profile = &disposable.profile;
    let empty = profile.load().unwrap();
    assert!(!profile.database.exists());
    let mut draft = empty.root.clone();
    let first = snippet("first", "; α\t😀 \r\naL = 0\n");
    let second = snippet("second", " ");
    draft
        .children_mut()
        .unwrap()
        .extend([first.clone(), second.clone()]);
    let saved = profile.save(&empty, &draft).unwrap();
    assert_eq!(saved.root, draft);
    assert_eq!(saved.revision, 1);
    assert!(saved.initialized);
    assert_eq!(profile.save(&saved, &saved.root).unwrap(), saved);
    assert!(matches!(profile.save(&empty, &draft), Err(Error::Conflict)));
    let mut reordered = saved.root.clone();
    reordered.children_mut().unwrap().swap(0, 1);
    profile.save(&saved, &reordered).unwrap();
    assert!(matches!(
        profile.save(&saved, &saved.root),
        Err(Error::Conflict)
    ));
    let reopened = profile.load().unwrap();
    assert_eq!(reopened.root.children(), &[second, first]);
    assert_eq!(reopened.revision, 2);
}

#[test]
fn reads_electron_schema_and_retains_import_history_and_metadata_on_move() {
    let disposable = Disposable::new();
    let profile = &disposable.profile;
    let db = Connection::open(&profile.database).unwrap();
    schema::initialize(&db, 1_234).unwrap();
    db.execute_batch(
        "INSERT INTO code_repository_nodes VALUES
           ('group', '00000000-0000-4000-8000-000000000001', 'group', 'Group', NULL, 0, 2345, 2345),
           ('child', 'group', 'snippet', 'Child', 'text', 0, 3456, 3456);
         INSERT INTO code_repository_imports VALUES
           ('import', 'path', 'hash', 'automatic', 'succeeded', 2, NULL, 1234);
         UPDATE code_repository_state SET initialized = 1, content_revision = 9;",
    )
    .unwrap();
    drop(db);

    let snapshot = profile.load().unwrap();
    let mut draft = snapshot.root.clone();
    let mut group = draft.children_mut().unwrap().remove(0);
    let child = group.children_mut().unwrap().remove(0);
    draft.children_mut().unwrap().push(child);
    assert_eq!(profile.save(&snapshot, &draft).unwrap().revision, 10);
    let db = Connection::open(&profile.database).unwrap();
    let change: (i64, String) = db
        .query_row(
            "SELECT created_at, parent_id FROM code_repository_nodes WHERE id = 'child'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(change, (3456, ROOT_ID.into()));
    assert_eq!(
        db.query_row("SELECT source_hash FROM code_repository_imports", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "hash"
    );
    assert_eq!(schema::version(&db).unwrap(), 1);
}

#[test]
fn invalid_and_partially_failed_saves_leave_contents_unchanged() {
    let disposable = Disposable::new();
    let profile = &disposable.profile;
    let empty = profile.load().unwrap();
    let mut draft = empty.root.clone();
    draft
        .children_mut()
        .unwrap()
        .push(snippet("first", "original"));
    let saved = profile.save(&empty, &draft).unwrap();
    let mut wrong_root = draft.clone();
    wrong_root.name = "Other".into();
    assert!(matches!(
        profile.save(&saved, &wrong_root),
        Err(Error::Invalid(_))
    ));
    let db = Connection::open(&profile.database).unwrap();
    db.execute_batch(
        "CREATE TRIGGER reject_second BEFORE INSERT ON code_repository_nodes
         WHEN NEW.id = 'second' BEGIN SELECT RAISE(ABORT, 'Injected failure'); END;",
    )
    .unwrap();
    let Content::Snippet(code) = &mut draft.children_mut().unwrap()[0].content else {
        panic!("Expected snippet")
    };
    *code = "pending".into();
    draft.children_mut().unwrap().push(snippet("second", "new"));
    assert!(matches!(
        profile.save(&saved, &draft),
        Err(Error::Storage(_))
    ));
    assert_eq!(profile.load().unwrap(), saved);
}

#[test]
fn unknown_and_legacy_profiles_are_refused_without_replacing_data() {
    let disposable = Disposable::new();
    let profile = &disposable.profile;
    fs::write(&profile.legacy_source, b"legacy").unwrap();
    assert!(matches!(profile.load(), Err(Error::LegacySource)));
    assert!(!profile.database.exists());
    fs::remove_file(&profile.legacy_source).unwrap();
    let db = Connection::open(&profile.database).unwrap();
    db.execute_batch("PRAGMA user_version = 2; CREATE TABLE future_data (name TEXT);")
        .unwrap();
    assert!(matches!(profile.load(), Err(Error::Schema(2))));
    let empty = Snapshot::empty();
    let mut draft = empty.root.clone();
    draft
        .children_mut()
        .unwrap()
        .push(snippet("first", "pending"));
    assert!(matches!(
        profile.save(&empty, &draft),
        Err(Error::Schema(2))
    ));
    assert_eq!(schema::version(&db).unwrap(), 2);
}

#[test]
fn untrusted_rows_with_bad_order_or_unreachable_children_are_rejected() {
    let disposable = Disposable::new();
    let profile = &disposable.profile;
    let db = Connection::open(&profile.database).unwrap();
    schema::initialize(&db, 1_234).unwrap();
    db.execute_batch(
        "INSERT INTO code_repository_nodes VALUES
         ('first', '00000000-0000-4000-8000-000000000001', 'snippet', 'Name', 'code', 3, 1234, 1234);",
    ).unwrap();
    assert!(matches!(profile.load(), Err(Error::Invalid(_))));
    db.execute_batch(
        "UPDATE code_repository_nodes SET sort_order = 0 WHERE id = 'first';
         INSERT INTO code_repository_nodes VALUES ('hidden', 'first', 'snippet', 'Hidden', 'code', 0, 1234, 1234);",
    ).unwrap();
    assert!(matches!(profile.load(), Err(Error::Invalid(_))));
}
