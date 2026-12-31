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

const LEGACY_XML: &str = "<customAccelerators><customGroup name=\"Legacy\"><customAccelerator><name>A</name><signature> α\t\n</signature></customAccelerator></customGroup></customAccelerators>";
const EMPTY_XML: &str = "<customAccelerators/>";
const IMPORT_XML: &str = "<customAccelerators><customAccelerator><name>New</name><signature> x &amp; y </signature></customAccelerator></customAccelerators>";

#[test]
fn legacy_migration_is_once_only_and_retains_source_and_v1_audit() {
    let d = Disposable::new();
    let profile = &d.profile;
    fs::write(&profile.legacy_source, LEGACY_XML).unwrap();
    assert!(matches!(profile.load(), Err(Error::LegacySource)));
    let migrated = profile.migrate_legacy().unwrap();
    assert_eq!(migrated.revision, 1);
    assert!(migrated.initialized);
    let [group] = migrated.root.children() else {
        panic!("missing group")
    };
    let [item] = group.children() else {
        panic!("missing legacy snippet")
    };
    assert_eq!(item.content, Content::Snippet(" α\t\n".into()));
    assert_eq!(profile.load().unwrap(), migrated);
    assert_eq!(profile.migrate_legacy().unwrap(), migrated);
    assert_eq!(profile.retry_legacy_migration().unwrap(), migrated);
    assert_eq!(
        fs::read(&profile.legacy_source).unwrap(),
        LEGACY_XML.as_bytes()
    );
    let db = Connection::open(&profile.database).unwrap();
    assert_eq!(schema::version(&db).unwrap(), 1);
    let mut rows = db.prepare(
        "SELECT source_kind, status, source_hash, node_count, source_path FROM code_repository_imports",
    ).unwrap();
    let audit: Vec<(String, String, String, i64, String)> = rows
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        audit,
        [(
            "automatic".into(),
            "succeeded".into(),
            "c1d117302948ef082466d1f751a3f1010c3e8ff5a051fc94739a40dce4cbba9c".into(),
            2,
            profile.legacy_source.to_str().unwrap().into()
        )]
    );
}

const IDLE: &str = r#"{"version":1,"migrationState":"not-started","attemptStatus":"idle","lastAttemptAt":null,"sourcePath":null,"sourceHash":null,"sourceKind":null,"lastError":null,"seededDefault":false}"#;

#[test]
fn legacy_failure_requires_retry_even_after_the_xml_is_repaired() {
    let d = Disposable::new();
    let state = d.directory.join("blue-code-repository-state.json");
    fs::write(&state, IDLE).unwrap();
    fs::write(&d.profile.legacy_source, "<bad/>").unwrap();
    assert!(d.profile.migrate_legacy().is_err());
    fs::write(&d.profile.legacy_source, LEGACY_XML).unwrap();
    let fresh = Profile::at(&d.directory, &d.profile.legacy_source).unwrap();
    assert!(matches!(
        fresh.migrate_legacy(),
        Err(Error::MigrationReview(_))
    ));
    assert!(fresh.retry_legacy_migration().unwrap().initialized);
}

#[test]
fn interrupted_failed_and_unknown_sidecars_only_allow_explicit_retry() {
    for sidecar in [
        r#"{"version":1,"migrationState":"not-started","attemptStatus":"idle"}"#.to_owned(),
        IDLE.replace("idle", "inProgress"),
        IDLE.replace("not-started", "failed"),
        IDLE.replace("not-started", "skipped"),
        IDLE.replace(":1,", ":2,"),
        "invalid JSON".to_owned(),
    ] {
        let d = Disposable::new();
        let state = d.directory.join("blue-code-repository-state.json");
        fs::write(&state, &sidecar).unwrap();
        fs::write(&d.profile.legacy_source, EMPTY_XML).unwrap();
        assert!(matches!(
            d.profile.migrate_legacy(),
            Err(Error::MigrationReview(_))
        ));
        assert!(!d.profile.database.exists());
        let migrated = d.profile.retry_legacy_migration().unwrap();
        assert!(migrated.initialized && migrated.root.children().is_empty());
        assert_eq!(migrated.revision, 1);
        assert_eq!(d.profile.migrate_legacy().unwrap(), migrated);
        assert_eq!(fs::read_to_string(state).unwrap(), sidecar);
    }
}

#[test]
fn import_preserves_previous_rows_on_failure_and_keeps_exact_committed_export() {
    let d = Disposable::new();
    let profile = &d.profile;
    fs::write(&profile.legacy_source, LEGACY_XML).unwrap();
    let old = profile.migrate_legacy().unwrap();
    let selected = d.directory.join("selected.xml");
    fs::write(&selected, "<malformed>").unwrap();
    assert!(matches!(
        profile.import_xml(&old, &selected),
        Err(Error::Xml(_))
    ));
    assert_eq!(profile.load().unwrap(), old);

    fs::write(&selected, IMPORT_XML).unwrap();
    let db = Connection::open(&profile.database).unwrap();
    let count = || {
        db.query_row("SELECT count(*) FROM code_repository_imports", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    };
    db.execute_batch(
        "CREATE TRIGGER reject_publish BEFORE UPDATE ON code_repository_state
         BEGIN SELECT RAISE(ABORT, 'Injected publication failure'); END;",
    )
    .unwrap();
    assert!(matches!(
        profile.import_xml(&old, &selected),
        Err(Error::Storage(_))
    ));
    assert_eq!(profile.load().unwrap(), old);
    assert_eq!(count(), 1);
    db.execute("DROP TRIGGER reject_publish", []).unwrap();

    let imported = profile.import_xml(&old, &selected).unwrap();
    assert_eq!(imported.imported_nodes, 1);
    assert_eq!(
        imported.source_hash,
        "c869ba31086871591241327d36f76bc67c114fcbf6ba9dfd7d351a0e1b9bdf29"
    );
    assert_eq!(imported.snapshot.revision, 2);
    assert_eq!(count(), 2);
    assert_eq!(profile.load().unwrap(), imported.snapshot);
    let written = imported.snapshot.export_xml().unwrap();
    assert_eq!(xml::decode(&written).unwrap().0, imported.snapshot.root);
    assert_eq!(fs::read_to_string(&selected).unwrap(), IMPORT_XML);
    assert!(matches!(
        profile.import_xml(&old, &selected),
        Err(Error::Conflict)
    ));
    assert!(matches!(
        profile.save(&old, &old.root),
        Err(Error::Conflict)
    ));
    assert_eq!(count(), 2);

    // A repeated explicit import is an intentional replacement and revision.
    let again = profile.import_xml(&imported.snapshot, &selected).unwrap();
    assert_eq!(again.snapshot.revision, 3);
    assert_eq!(again.source_hash, imported.source_hash);
    assert_eq!(count(), 3);
}

#[test]
fn concurrent_imports_from_one_revision_do_not_overwrite_the_winner() {
    let d = Disposable::new();
    let profile = &d.profile;
    let original = profile.load().unwrap();
    let mut draft = original.root.clone();
    draft
        .children_mut()
        .unwrap()
        .push(snippet("original", "still available"));
    let expected = profile.save(&original, &draft).unwrap();
    let a = d.directory.join("a.xml");
    let b = d.directory.join("b.xml");
    fs::write(&a, IMPORT_XML).unwrap();
    fs::write(&b, LEGACY_XML).unwrap();

    let mut imported = std::thread::scope(|scope| {
        let one = scope.spawn(|| profile.import_xml(&expected, &a));
        let two = scope.spawn(|| profile.import_xml(&expected, &b));
        [one.join().unwrap(), two.join().unwrap()]
    });
    imported.sort_by_key(Result::is_err);
    let [Ok(winner), Err(Error::Conflict)] = imported else {
        panic!("expected one import winner")
    };
    assert_eq!(winner.snapshot, profile.load().unwrap());
    assert_eq!(winner.snapshot.revision, expected.revision + 1);
    let db = Connection::open(&profile.database).unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM code_repository_imports", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn corrupt_and_future_databases_are_never_replaced_by_import_or_retry() {
    let d = Disposable::new();
    let profile = &d.profile;
    fs::write(&profile.legacy_source, LEGACY_XML).unwrap();
    fs::write(&profile.database, b"not SQLite").unwrap();
    let before = fs::read(&profile.database).unwrap();
    assert!(profile.load_for_import().is_err());
    assert!(profile.retry_legacy_migration().is_err());
    assert!(
        profile
            .import_xml(&Snapshot::empty(), &profile.legacy_source)
            .is_err()
    );
    assert_eq!(fs::read(&profile.database).unwrap(), before);

    fs::remove_file(&profile.database).unwrap();
    let db = Connection::open(&profile.database).unwrap();
    db.execute_batch("PRAGMA user_version = 2; CREATE TABLE future_data (name TEXT); INSERT INTO future_data VALUES ('retained');").unwrap();
    drop(db);
    let before = fs::read(&profile.database).unwrap();
    assert!(matches!(
        profile.import_xml(&Snapshot::empty(), &profile.legacy_source),
        Err(Error::Schema(2))
    ));
    assert!(matches!(profile.migrate_legacy(), Err(Error::Schema(2))));
    assert_eq!(fs::read(&profile.database).unwrap(), before);
}

#[test]
fn bad_utf8_and_large_exchange_inputs_do_not_create_storage() {
    let d = Disposable::new();
    let profile = &d.profile;
    let path = d.directory.join("bad.xml");
    fs::write(&path, b"<customAccelerators>\xff</customAccelerators>").unwrap();
    assert!(matches!(
        profile.import_xml(&Snapshot::empty(), &path),
        Err(Error::Xml(_))
    ));
    let file = fs::File::create(&path).unwrap();
    file.set_len(xml::MAX_BYTES as u64 + 1).unwrap();
    assert!(matches!(
        profile.import_xml(&Snapshot::empty(), &path),
        Err(Error::Io(_))
    ));
    assert!(!profile.database.exists());
}
