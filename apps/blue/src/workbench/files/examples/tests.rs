use super::*;
use gpui_kit as gpui;
use std::collections::BTreeSet;

fn write_bundle(root: &Path, files: &[(&str, &str)]) -> Vec<String> {
    let mut entries = Vec::new();
    for (rel, body) in files {
        let full = root.join(rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, body).unwrap();
        entries.push((*rel).to_owned());
    }
    entries
}

fn read_saved_record(record_path: &Path) -> LibraryRecord {
    serde_json::from_slice(&fs::read(record_path).unwrap()).unwrap()
}

#[test]
fn first_copy_writes_all_entries_and_record_and_second_use_is_ready() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let entries = write_bundle(
        &bundle,
        &[
            ("a.blue", "v1-a"),
            ("pieces/sub/b.blue", "v1-b"),
            (NOTICE_FILE, "notices-v1"),
        ],
    );

    let PrepareOutcome::Ready(path) =
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap()
    else {
        panic!("expected Ready on first copy");
    };
    assert_eq!(path, library);
    assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1-a");
    assert_eq!(
        fs::read_to_string(library.join("pieces/sub/b.blue")).unwrap(),
        "v1-b"
    );
    assert_eq!(
        fs::read_to_string(library.join(NOTICE_FILE)).unwrap(),
        "notices-v1"
    );
    let saved = read_saved_record(&record);
    assert_eq!(saved.version, 1);
    assert_eq!(saved.declined_bundle_hash, None);
    assert_eq!(saved.files.len(), 3);

    // Mutate timestamp or content? Simply re-run and verify Ready without rewriting.
    let before = fs::read(&record).unwrap();
    let PrepareOutcome::Ready(second) =
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap()
    else {
        panic!("expected Ready on unchanged second use");
    };
    assert_eq!(second, library);
    assert_eq!(fs::read(&record).unwrap(), before);
}

#[test]
fn interrupted_copy_preserves_unowned_staging_heals_missing_record_and_reports_unwritable_parent() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let parent = temp.path().join("user");
    let library = parent.join("examples");
    let record = parent.join("examples-record.json");
    let entries = write_bundle(&bundle, &[("a.blue", "v1-a"), (NOTICE_FILE, "notices")]);

    // A matching prefix does not establish ownership of a staging directory.
    let stale = parent.join(".examples.staging-stale123");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("partial"), "boom").unwrap();
    assert!(matches!(
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
        PrepareOutcome::Ready(_)
    ));
    assert_eq!(fs::read(stale.join("partial")).unwrap(), b"boom");

    // Crash after directory rename before record write heals cleanly.
    fs::remove_file(&record).unwrap();
    assert!(matches!(
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
        PrepareOutcome::Ready(_)
    ));
    assert!(record.is_file());
    assert_eq!(read_saved_record(&record).files.len(), 2);

    // Empty leftover library dir is replaced by a fresh copy.
    fs::remove_dir_all(&library).unwrap();
    fs::remove_file(&record).unwrap();
    fs::create_dir_all(&library).unwrap();
    assert!(matches!(
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
        PrepareOutcome::Ready(_)
    ));
    assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1-a");

    // Unwritable parent (a regular file standing in for parent) fails with path and no partial library.
    let blocked_parent = temp.path().join("blocked");
    fs::write(&blocked_parent, "not a dir").unwrap();
    let bad_lib = blocked_parent.join("examples");
    let bad_rec = blocked_parent.join("examples-record.json");
    let err = prepare_with_entries(Some(&bundle), &bad_lib, &bad_rec, &entries).unwrap_err();
    assert!(
        err.contains(&blocked_parent.to_string_lossy().into_owned()),
        "{err}"
    );
    assert!(!bad_lib.exists());
}

#[test]
fn update_preserves_edits_deletions_collisions_and_removed_files_across_versions() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");

    // v1
    let v1 = temp.path().join("v1");
    let v1_entries = write_bundle(
        &v1,
        &[
            ("unchanged.blue", "orig-unchanged"),
            ("edited.blue", "orig-edited"),
            ("deleted.blue", "orig-deleted"),
            ("removed.blue", "orig-removed"),
            (NOTICE_FILE, "notice-v1"),
        ],
    );
    assert!(matches!(
        prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap(),
        PrepareOutcome::Ready(_)
    ));

    // User changes
    fs::write(library.join("edited.blue"), "user-edit").unwrap();
    fs::remove_file(library.join("deleted.blue")).unwrap();
    fs::write(library.join("collision.blue"), "user-own").unwrap();
    fs::write(library.join("extra.blue"), "user-extra").unwrap();

    // v2
    let v2 = temp.path().join("v2");
    let v2_entries = write_bundle(
        &v2,
        &[
            ("unchanged.blue", "v2-unchanged"),
            ("edited.blue", "v2-edited"),
            ("deleted.blue", "v2-deleted"),
            ("new.blue", "v2-new"),
            ("collision.blue", "v2-collision"),
            (NOTICE_FILE, "notice-v2"),
        ],
    );
    let PrepareOutcome::UpdateAvailable(pending) =
        prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for v2");
    };

    // Keep Current remembers declined v2 hash.
    record_decline(&pending).unwrap();
    assert!(matches!(
        prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap(),
        PrepareOutcome::Ready(_)
    ));
    assert_eq!(
        fs::read_to_string(library.join("unchanged.blue")).unwrap(),
        "orig-unchanged"
    );

    // v3 prompts again even though v2 was declined.
    let v3 = temp.path().join("v3");
    let v3_entries = write_bundle(
        &v3,
        &[
            ("unchanged.blue", "v3-unchanged"),
            ("edited.blue", "v3-edited"),
            ("deleted.blue", "v3-deleted"),
            ("new.blue", "v3-new"),
            ("collision.blue", "v3-collision"),
            (NOTICE_FILE, "notice-v3"),
        ],
    );
    let PrepareOutcome::UpdateAvailable(pending_v3) =
        prepare_with_entries(Some(&v3), &library, &record, &v3_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for v3");
    };
    apply_update(&pending_v3).unwrap();

    assert_eq!(
        fs::read_to_string(library.join("unchanged.blue")).unwrap(),
        "v3-unchanged"
    );
    assert_eq!(
        fs::read_to_string(library.join("edited.blue")).unwrap(),
        "user-edit"
    );
    assert!(!library.join("deleted.blue").exists());
    assert_eq!(
        fs::read_to_string(library.join("new.blue")).unwrap(),
        "v3-new"
    );
    assert_eq!(
        fs::read_to_string(library.join("collision.blue")).unwrap(),
        "user-own"
    );
    assert_eq!(
        fs::read_to_string(library.join("removed.blue")).unwrap(),
        "orig-removed"
    );
    assert_eq!(
        fs::read_to_string(library.join("extra.blue")).unwrap(),
        "user-extra"
    );
    assert_eq!(
        fs::read_to_string(library.join(NOTICE_FILE)).unwrap(),
        "notice-v3"
    );

    let rec = read_saved_record(&record);
    assert_eq!(rec.bundle_hash, pending_v3.manifest.bundle_hash);
    assert_eq!(rec.declined_bundle_hash, None);
    assert!(!rec.files.contains_key("collision.blue"));
    assert!(!rec.files.contains_key("removed.blue"));
    assert_eq!(
        rec.files.get("deleted.blue").map(String::as_str),
        Some(sha256_hex(b"orig-deleted").as_str())
    );
    assert_eq!(
        rec.files.get("edited.blue").map(String::as_str),
        Some(sha256_hex(b"orig-edited").as_str())
    );

    // v4 still keeps deleted.blue deleted and edited.blue untouched.
    let v4 = temp.path().join("v4");
    let v4_entries = write_bundle(
        &v4,
        &[
            ("unchanged.blue", "v4-unchanged"),
            ("edited.blue", "v4-edited"),
            ("deleted.blue", "v4-deleted"),
            ("new.blue", "v4-new"),
            ("collision.blue", "v4-collision"),
            (NOTICE_FILE, "notice-v4"),
        ],
    );
    let PrepareOutcome::UpdateAvailable(pending_v4) =
        prepare_with_entries(Some(&v4), &library, &record, &v4_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for v4");
    };
    apply_update(&pending_v4).unwrap();
    assert!(!library.join("deleted.blue").exists());
    assert_eq!(
        fs::read_to_string(library.join("edited.blue")).unwrap(),
        "user-edit"
    );
    assert_eq!(
        fs::read_to_string(library.join("collision.blue")).unwrap(),
        "user-own"
    );
    assert_eq!(
        fs::read_to_string(library.join("unchanged.blue")).unwrap(),
        "v4-unchanged"
    );
}

#[test]
fn interrupted_update_finishes_cleanly_without_losing_user_changes() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let v1 = temp.path().join("v1");
    let v1_entries = write_bundle(
        &v1,
        &[("a.blue", "v1"), ("b.blue", "v1"), (NOTICE_FILE, "n1")],
    );
    prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap();

    // Simulate crash halfway through updating to v2: a.blue replaced, c.blue written, record still v1.
    fs::write(library.join("a.blue"), "v2").unwrap();
    fs::write(library.join("c.blue"), "v2-new").unwrap();
    // User edited b.blue and had a colliding d.blue.
    fs::write(library.join("b.blue"), "user-b").unwrap();
    fs::write(library.join("d.blue"), "user-d").unwrap();

    let v2 = temp.path().join("v2");
    let v2_entries = write_bundle(
        &v2,
        &[
            ("a.blue", "v2"),
            ("b.blue", "v2"),
            ("c.blue", "v2-new"),
            ("d.blue", "v2-d"),
            (NOTICE_FILE, "n2"),
        ],
    );
    let PrepareOutcome::UpdateAvailable(pending) =
        prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
    else {
        panic!("expected UpdateAvailable");
    };
    apply_update(&pending).unwrap();

    assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v2");
    assert_eq!(
        fs::read_to_string(library.join("b.blue")).unwrap(),
        "user-b"
    );
    assert_eq!(
        fs::read_to_string(library.join("c.blue")).unwrap(),
        "v2-new"
    );
    assert_eq!(
        fs::read_to_string(library.join("d.blue")).unwrap(),
        "user-d"
    );
    let rec = read_saved_record(&record);
    assert_eq!(rec.files.get("a.blue").unwrap(), &sha256_hex(b"v2"));
    assert_eq!(rec.files.get("c.blue").unwrap(), &sha256_hex(b"v2-new"));
    assert_eq!(rec.files.get("b.blue").unwrap(), &sha256_hex(b"v1"));
    assert!(!rec.files.contains_key("d.blue"));
}

#[test]
fn corrupt_record_errors_and_leaves_library_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);
    prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap();
    fs::write(&record, "{corrupt json").unwrap();
    let err = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap_err();
    assert!(
        err.contains(&record.to_string_lossy().into_owned()),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&record).unwrap(), "{corrupt json");
    assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1");
}

#[test]
fn missing_bundle_opens_valid_existing_library_or_errors() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let err = prepare(None, &library, &record).unwrap_err();
    assert_eq!(err, "No bundled Blue examples were found.");

    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("mine.blue"), "xml").unwrap();
    let PrepareOutcome::Ready(path) = prepare(None, &library, &record).unwrap() else {
        panic!("expected Ready when existing library has .blue file");
    };
    assert_eq!(path, library);
}

#[test]
fn unsafe_relative_paths_are_rejected() {
    for bad in [
        "",
        "/etc/passwd",
        "\\windows\\system32",
        "foo\\bar.blue",
        "../escape.blue",
        "sub/../escape.blue",
        "./dot.blue",
        "C:/temp/a.blue",
        "C:relative.blue",
        "bad\0name.blue",
    ] {
        assert!(validate_relative_path(bad).is_err(), "accepted {bad:?}");
    }
    assert!(validate_relative_path("pieces/daveSeidel/01/a.blue").is_ok());
}

#[cfg(unix)]
#[test]
fn symlinks_in_library_record_or_source_are_rejected_without_changes() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.blue"), "secret").unwrap();

    let bundle = temp.path().join("bundle");
    let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);

    // 1. Symlink inside library_dir
    let lib1 = temp.path().join("lib1");
    let rec1 = temp.path().join("rec1.json");
    prepare_with_entries(Some(&bundle), &lib1, &rec1, &entries).unwrap();
    let bad_link = lib1.join("evil.blue");
    symlink(outside.join("secret.blue"), &bad_link).unwrap();
    let err = prepare_with_entries(Some(&bundle), &lib1, &rec1, &entries).unwrap_err();
    assert!(
        err.contains(&bad_link.to_string_lossy().into_owned()),
        "{err}"
    );
    assert_eq!(
        fs::read_to_string(outside.join("secret.blue")).unwrap(),
        "secret"
    );

    // 2. Symlinked library_dir
    let lib2 = temp.path().join("lib2");
    let rec2 = temp.path().join("rec2.json");
    symlink(&outside, &lib2).unwrap();
    let err = prepare_with_entries(Some(&bundle), &lib2, &rec2, &entries).unwrap_err();
    assert!(err.contains(&lib2.to_string_lossy().into_owned()), "{err}");

    // 3. Symlinked record_path
    let lib3 = temp.path().join("lib3");
    let rec3 = temp.path().join("rec3.json");
    symlink(outside.join("secret.blue"), &rec3).unwrap();
    let err = prepare_with_entries(Some(&bundle), &lib3, &rec3, &entries).unwrap_err();
    assert!(err.contains(&rec3.to_string_lossy().into_owned()), "{err}");
    assert!(!lib3.exists());

    // 4. Symlink in source_root
    let bad_bundle = temp.path().join("bad_bundle");
    fs::create_dir_all(&bad_bundle).unwrap();
    symlink(outside.join("secret.blue"), bad_bundle.join("a.blue")).unwrap();
    fs::write(bad_bundle.join(NOTICE_FILE), "n1").unwrap();
    let lib4 = temp.path().join("lib4");
    let rec4 = temp.path().join("rec4.json");
    let err = prepare_with_entries(Some(&bad_bundle), &lib4, &rec4, &entries).unwrap_err();
    assert!(err.contains("a.blue"), "{err}");
    assert!(!lib4.exists());
}

#[test]
fn stale_pending_update_does_not_revert_completed_v2_record() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");

    let v1 = temp.path().join("v1");
    let v1_entries = write_bundle(&v1, &[("a.blue", "v1-a"), (NOTICE_FILE, "n1")]);
    prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap();

    let v2 = temp.path().join("v2");
    let v2_entries = write_bundle(&v2, &[("a.blue", "v2-a"), (NOTICE_FILE, "n2")]);
    let PrepareOutcome::UpdateAvailable(pending_a) =
        prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for window A");
    };
    let PrepareOutcome::UpdateAvailable(stale_pending) =
        prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for window B");
    };

    // Window A upgrades V1 -> V2.
    apply_update(&pending_a).unwrap();
    let v2_bytes = fs::read(&record).unwrap();
    let v2_record = read_saved_record(&record);
    assert_eq!(v2_record.bundle_hash, pending_a.manifest.bundle_hash);
    assert_eq!(v2_record.files.get("a.blue").unwrap(), &sha256_hex(b"v2-a"));

    // Window B's stale decline and apply are no-ops against the completed V2 record.
    assert_eq!(record_decline(&stale_pending).unwrap(), library);
    assert_eq!(fs::read(&record).unwrap(), v2_bytes);
    assert_eq!(apply_update(&stale_pending).unwrap(), library);
    assert_eq!(fs::read(&record).unwrap(), v2_bytes);

    // If Window A subsequently upgraded to V3, a stale V2 decline is a no-op and
    // a stale V2 apply errors without touching V3 files or record.
    let v3 = temp.path().join("v3");
    let v3_entries = write_bundle(&v3, &[("a.blue", "v3-a"), (NOTICE_FILE, "n3")]);
    let PrepareOutcome::UpdateAvailable(pending_v3) =
        prepare_with_entries(Some(&v3), &library, &record, &v3_entries).unwrap()
    else {
        panic!("expected UpdateAvailable for v3");
    };
    apply_update(&pending_v3).unwrap();
    let v3_bytes = fs::read(&record).unwrap();
    assert_eq!(record_decline(&stale_pending).unwrap(), library);
    assert_eq!(fs::read(&record).unwrap(), v3_bytes);
    let err = apply_update(&stale_pending).unwrap_err();
    assert!(err.contains("updated by another window"), "{err}");
    assert_eq!(fs::read(&record).unwrap(), v3_bytes);
    assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v3-a");
}

#[test]
fn non_regular_record_path_fails_before_creating_library() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);
    fs::create_dir_all(&record).unwrap();

    let err = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap_err();
    assert!(err.contains("not a regular file"), "{err}");
    assert!(!library.exists());
}

#[test]
fn missing_record_with_colliding_file_for_subdir_returns_update_available() {
    let temp = tempfile::tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let library = temp.path().join("user/examples");
    let record = temp.path().join("user/examples-record.json");
    let entries = write_bundle(
        &bundle,
        &[("features/mixer.blue", "v1"), (NOTICE_FILE, "n1")],
    );
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("features"), "user file").unwrap();

    let outcome = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap();
    assert!(
        matches!(outcome, PrepareOutcome::UpdateAvailable(_)),
        "expected UpdateAvailable, got {outcome:?}"
    );
    assert_eq!(
        fs::read_to_string(library.join("features")).unwrap(),
        "user file"
    );
}

#[test]
fn app_bundle_detection_matches_macos_bundle_layout() {
    assert!(in_app_bundle(Path::new(
        "/Applications/Blue.app/Contents/MacOS/Blue"
    )));
    assert!(!in_app_bundle(Path::new("/tmp/blue3/target/debug/Blue")));
}

#[test]
fn factory_catalog_matches_examples_and_all_blue_files_load() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut actual = BTreeSet::new();
    fn collect(base: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).unwrap();
            assert!(
                !is_symlink_or_reparse_point(&meta),
                "unexpected symlink {}",
                path.display()
            );
            if meta.file_type().is_dir() {
                collect(base, &path, out);
            } else {
                assert!(
                    meta.file_type().is_file(),
                    "non-regular file {}",
                    path.display()
                );
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel != NOTICE_FILE {
                    out.insert(rel);
                }
            }
        }
    }
    collect(&root, &root, &mut actual);

    let catalog_lines: Vec<String> = EXAMPLE_CATALOG
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let catalog_set: BTreeSet<String> = catalog_lines.iter().cloned().collect();
    assert_eq!(
        catalog_lines.len(),
        catalog_set.len(),
        "duplicate catalog entry"
    );
    assert_eq!(
        catalog_set, actual,
        "assets/examples.txt does not match examples/"
    );
    assert_eq!(catalog_set.len(), 107);

    let notices = fs::read_to_string(root.join(NOTICE_FILE)).unwrap();
    assert!(notices.contains("Gyre"), "missing Gyre notice");
    assert!(notices.contains("CC BY-NC 3.0"), "missing Gyre license");
    assert!(notices.contains("Triune"), "missing Triune notice");
    assert!(
        notices.contains("CC BY-NC-SA 3.0"),
        "missing Triune license"
    );

    let mut loaded_blue = 0usize;
    for rel in &catalog_set {
        let rel_path = validate_relative_path(rel).unwrap();
        let full = root.join(&rel_path);
        assert!(
            fs::symlink_metadata(&full).unwrap().file_type().is_file(),
            "missing regular file {rel}"
        );
        if rel.ends_with(".blue") {
            let xml =
                fs::read_to_string(&full).unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
            let mut doc = blue_data::project::ProjectDocument::default();
            let report = doc.load_xml(&xml, rel, "example-test");
            assert!(report.ok, "failed to load {rel}: {:?}", report.diagnostics);
            loaded_blue += 1;
        }
    }
    assert_eq!(loaded_blue, 67);
}

#[test]
fn bundled_root_skips_cargo_target_examples_dir_and_uses_dev_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let target_debug = dir.path().join("target").join("debug");
    let cargo_examples = target_debug.join("examples");
    fs::create_dir_all(&cargo_examples).unwrap();
    fs::write(cargo_examples.join("phase104_executor_probe"), b"bin").unwrap();
    let exe = target_debug.join("Blue");

    let fallback = dir.path().join("repo").join("examples");
    fs::create_dir_all(&fallback).unwrap();
    fs::write(fallback.join(NOTICE_FILE), b"notices").unwrap();

    assert_eq!(
        bundled_root_from(Some(&exe), Some(fallback.clone())),
        Some(fallback.clone())
    );

    // When adjacent examples/ actually contains THIRD_PARTY_NOTICES.md, prefer it.
    fs::write(cargo_examples.join(NOTICE_FILE), b"bundled").unwrap();
    assert_eq!(
        bundled_root_from(Some(&exe), Some(fallback)),
        Some(cargo_examples)
    );
}

#[test]
fn migration_preserves_flat_edits_and_ignores_electron_generations() {
    for old in ["Blue", "blue-gpui", "none"] {
        let temp = tempfile::tempdir().unwrap();
        let blue = temp.path().join("Blue");
        let bundle = temp.path().join("bundle");
        let entries = write_bundle(&bundle, &[("a.blue", "original"), ("b.blue", "original")]);
        let legacy = temp.path().join(old);
        let flat = legacy.join("examples");
        if old != "none" {
            prepare_with_entries(
                Some(&bundle),
                &flat,
                &legacy.join("examples-record.json"),
                &entries,
            )
            .unwrap();
            fs::write(flat.join("a.blue"), "edited").unwrap();
            fs::remove_file(flat.join("b.blue")).unwrap();
            write_bundle(&flat, &[("mine/c.blue", "mine")]);
        }
        let electron = blue.join("examples");
        write_bundle(
            &electron,
            &[
                ("current/content/a.blue", "beta example"),
                ("backup-123456/a.blue", "backup"),
                ("backup-mine.blue", "user"),
                ("staging-mine.files/input.wav", "recording"),
                ("operation.json", "journal"),
            ],
        );
        let lib = blue.join("desktop/examples");
        let record = blue.join("desktop/examples-record.json");
        prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap();
        assert!(!lib.join("current").exists());
        assert!(!lib.join("backup-123456").exists());
        if old == "Blue" {
            assert!(lib.join("backup-mine.blue").is_file());
            assert!(lib.join("staging-mine.files/input.wav").is_file());
        }
        assert!(!lib.join("operation.json").exists());
        assert_eq!(
            fs::read(electron.join("current/content/a.blue")).unwrap(),
            b"beta example"
        );
        if old != "none" {
            assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"edited");
            assert_eq!(fs::read(lib.join("mine/c.blue")).unwrap(), b"mine");
            assert!(!lib.join("b.blue").exists());
            fs::write(lib.join("a.blue"), "new edit").unwrap();
            assert_eq!(fs::read(flat.join("a.blue")).unwrap(), b"edited");
            fs::rename(&lib, temp.path().join("moved")).unwrap();
            let mut updated = read_record(&record).unwrap().unwrap();
            updated.declined_bundle_hash = Some("a".repeat(64));
            write_record(&record, &updated).unwrap();
            assert!(matches!(
                prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap(),
                PrepareOutcome::Missing(_)
            ));
            assert!(!lib.exists());
            assert_eq!(read_record(&record).unwrap(), Some(updated));
            let PrepareOutcome::Missing(missing) =
                prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap()
            else {
                panic!()
            };
            assert_eq!(missing.previous_folder(), Some(flat.as_path()));
            assert!(missing.can_install());
            let choice = if old == "Blue" {
                Choice::Restore
            } else {
                Choice::Fresh
            };
            missing.stage(choice).unwrap().publish().unwrap();
            if old == "Blue" {
                assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"edited");
                assert_eq!(fs::read(lib.join("mine/c.blue")).unwrap(), b"mine");
                assert!(!lib.join("b.blue").exists());
            } else {
                assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"original");
                assert_eq!(fs::read(lib.join("b.blue")).unwrap(), b"original");
                assert!(!lib.join("mine/c.blue").exists());
            }
            fs::write(lib.join("a.blue"), "after recovery").unwrap();
            assert!(matches!(
                prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap(),
                PrepareOutcome::Ready(_)
            ));
            assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"after recovery");
            assert_eq!(
                fs::read(temp.path().join("moved/a.blue")).unwrap(),
                b"new edit"
            );
            assert_eq!(fs::read(flat.join("a.blue")).unwrap(), b"edited");
            assert_eq!(
                fs::read(electron.join("current/content/a.blue")).unwrap(),
                b"beta example"
            );
            assert_eq!(
                fs::read(electron.join("operation.json")).unwrap(),
                b"journal"
            );
            assert!(!lib.join("current").exists());
            assert!(!lib.join("backup-123456").exists());
            assert!(!lib.join("operation.json").exists());
        } else {
            assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"original");
        }
    }
}

fn missing_example_locations(root: &Path) -> Locations {
    let blue = root.join("Blue");
    let locations = Locations {
        bundled: None,
        library: blue.join("desktop/examples"),
        record: blue.join("desktop/examples-record.json"),
    };
    let mut baseline = LibraryRecord {
        version: RECORD_VERSION,
        bundle_hash: "old".into(),
        declined_bundle_hash: None,
        files: BTreeMap::new(),
    };
    write_record(&blue.join("examples-record.json"), &baseline).unwrap();
    baseline.bundle_hash = "desktop".into();
    write_record(&locations.record, &baseline).unwrap();
    locations
}

#[test]
fn missing_examples_only_offer_existing_sources_and_ignore_electron_content() {
    let temp = tempfile::tempdir().unwrap();
    let paths = missing_example_locations(temp.path());
    let before = fs::read(&paths.record).unwrap();
    let bundle = temp.path().join("bundle");
    let entries = write_bundle(&bundle, &[("a.blue", "fresh")]);
    let electron = temp.path().join("Blue/examples/current/content");
    for generation in [false, true] {
        if generation {
            write_bundle(&electron, &[("mine.blue", "previous")]);
        }
        assert!(prepare(None, &paths.library, &paths.record).is_err());
        let PrepareOutcome::Missing(missing) =
            prepare_with_entries(Some(&bundle), &paths.library, &paths.record, &entries).unwrap()
        else {
            panic!()
        };
        assert!(missing.previous_folder().is_none());
        assert!(missing.can_install());
        assert!(missing.clone().stage(Choice::Restore).is_err());
        assert!(!paths.library.exists());
        assert_eq!(fs::read(&paths.record).unwrap(), before);
        if generation {
            missing.stage(Choice::Fresh).unwrap().publish().unwrap();
            assert_eq!(fs::read(paths.library.join("a.blue")).unwrap(), b"fresh");
            assert_eq!(fs::read(electron.join("mine.blue")).unwrap(), b"previous");
            assert!(!paths.library.join("current").exists());
        }
    }
}

#[test]
fn missing_examples_choose_the_usable_second_profile_but_require_consent_for_either_conflict() {
    for generation in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let paths = missing_example_locations(temp.path());
        let first = temp.path().join("Blue/examples-record.json");
        let electron = temp.path().join("Blue/examples/current/content");
        let second = temp.path().join("blue-gpui");
        let flat = second.join("examples");
        let mut previous = read_saved_record(&paths.record);
        if generation {
            write_bundle(&electron, &[("mine.blue", "previous")]);
            // The first record matches but the second conflicts.
            write_record(&first, &previous).unwrap();
            previous.bundle_hash = "second".into();
        }
        write_record(&second.join("examples-record.json"), &previous).unwrap();
        write_bundle(&flat, &[("mine.blue", "edited")]);
        let PrepareOutcome::Missing(missing) =
            prepare(None, &paths.library, &paths.record).unwrap()
        else {
            panic!()
        };
        assert_eq!(missing.previous_folder(), Some(flat.as_path()));
        assert!(!paths.library.exists());
        missing.stage(Choice::Restore).unwrap().publish().unwrap();
        assert_eq!(read_saved_record(&paths.record), previous);
        assert_eq!(
            fs::read(paths.library.join("mine.blue")).unwrap(),
            b"edited"
        );
        assert_eq!(fs::read(flat.join("mine.blue")).unwrap(), b"edited");
        if generation {
            assert_eq!(fs::read(electron.join("mine.blue")).unwrap(), b"previous");
            assert!(!paths.library.join("current").exists());
        }
    }
}

#[cfg(unix)]
#[test]
fn missing_examples_reject_bundle_symlink_swaps_even_with_the_same_bytes() {
    for rel in ["bundle", "bundle/group", "bundle/group/a.blue"] {
        let temp = tempfile::tempdir().unwrap();
        let paths = missing_example_locations(temp.path());
        let before = fs::read(&paths.record).unwrap();
        let bundle = temp.path().join("bundle");
        let entries = write_bundle(&bundle, &[("group/a.blue", "fresh")]);
        let PrepareOutcome::Missing(missing) =
            prepare_with_entries(Some(&bundle), &paths.library, &paths.record, &entries).unwrap()
        else {
            panic!()
        };
        let source = temp.path().join(rel);
        let moved = temp.path().join("moved");
        fs::rename(&source, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &source).unwrap();
        assert!(matches!(missing.stage(Choice::Fresh), Err(error) if error.contains("symlink")));
        assert!(!paths.library.exists());
        assert_eq!(fs::read(&paths.record).unwrap(), before);
    }
}

#[test]
fn missing_examples_refuse_stale_inputs_and_competing_destination() {
    let temp = tempfile::tempdir().unwrap();
    let paths = missing_example_locations(temp.path());
    let original = temp.path().join("Blue/examples/a.blue");
    write_bundle(original.parent().unwrap(), &[("a.blue", "user")]);
    let inspect = || {
        let PrepareOutcome::Missing(missing) =
            prepare(None, &paths.library, &paths.record).unwrap()
        else {
            panic!()
        };
        assert!(!missing.can_install());
        missing
    };
    let pending = inspect();
    fs::write(&original, "edited").unwrap();
    assert!(pending.stage(Choice::Restore).is_err());
    let staged = inspect().stage(Choice::Restore).unwrap();
    let mut changed = read_saved_record(&paths.record);
    changed.bundle_hash = "another window".into();
    write_record(&paths.record, &changed).unwrap();
    assert!(staged.publish().is_err());
    assert!(!paths.library.exists());

    let pending = inspect();
    let older = temp.path().join("Blue/examples-record.json");
    changed.declined_bundle_hash = Some("legacy change".into());
    write_record(&older, &changed).unwrap();
    assert!(pending.stage(Choice::Restore).is_err());
    let staged = inspect().stage(Choice::Restore).unwrap();
    write_bundle(&paths.library, &[("mine.blue", "competing save")]);
    assert!(staged.publish().is_err());
    assert_eq!(
        fs::read(paths.library.join("mine.blue")).unwrap(),
        b"competing save"
    );
    assert!(!paths.library.join("a.blue").exists());
    assert_eq!(fs::read(original).unwrap(), b"edited");
    assert_eq!(read_saved_record(&older), changed);
    assert_eq!(
        read_saved_record(&paths.record).bundle_hash,
        "another window"
    );
}

#[gpui::test]
fn missing_examples_prompt_cancels_and_rejects_a_replaced_window(cx: &mut gpui::TestAppContext) {
    use crate::test_support::{init, open};
    use crate::workbench::files::{ExampleLibraryOverride, set_example_library_override};
    use gpui::{AppContext as _, component::Root};
    let temp = tempfile::tempdir().unwrap();
    let paths = missing_example_locations(temp.path());
    let before = fs::read(&paths.record).unwrap();
    write_bundle(&temp.path().join("Blue/examples"), &[("mine.blue", "user")]);
    init(cx);
    cx.update(|cx| {
        set_example_library_override(
            ExampleLibraryOverride {
                bundled: None,
                library: paths.library.clone(),
                record: paths.record.clone(),
            },
            cx,
        )
    });
    let (_, mut view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    assert_eq!(cx.pending_prompt().unwrap().0, "Examples Folder Missing");
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
    assert!(!paths.library.exists());
    assert_eq!(fs::read(&paths.record).unwrap(), before);
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    view.update(|window, cx| {
        let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
        window.replace_root(cx, |window, cx| Root::new(welcome, window, cx));
    });
    cx.simulate_prompt_answer("Restore Previous Examples");
    view.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
    assert!(!paths.library.exists());
    assert_eq!(fs::read(&paths.record).unwrap(), before);
    let (_, mut next) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    next.dispatch_action(crate::OpenExample);
    next.run_until_parked();
    cx.simulate_prompt_answer("Restore Previous Examples");
    next.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    next.run_until_parked();
    assert_eq!(fs::read(paths.library.join("mine.blue")).unwrap(), b"user");
}
#[test]
fn competing_lock_and_edits_during_staging_prevent_publication() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let record = root.join("record.json");
    let guard = lock_library(&record).unwrap();
    assert!(
        prepare(None, &root, &record)
            .unwrap_err()
            .contains("Cannot lock")
    );
    drop(guard);
    let src = root.join("bundle");
    let dest = root.join("a.blue");
    fs::write(&src, "update").unwrap();
    fs::write(&dest, "original").unwrap();
    for replacement in [Some("edited"), None] {
        let staged = stage_example(&src, &dest, &sha256_hex(b"update")).unwrap();
        match replacement {
            Some(text) => fs::write(&dest, text).unwrap(),
            None => fs::remove_file(&dest).unwrap(),
        }
        assert!(replace_unchanged(staged, &root, &dest, &sha256_hex(b"original")).is_err());
        assert_eq!(fs::read_to_string(&dest).ok().as_deref(), replacement);
    }
}

#[test]
fn default_locations_use_blue_config_dir() {
    if config_dir().is_some() {
        let locations = default_locations().unwrap();
        assert!(
            locations
                .library
                .ends_with(Path::new("Blue/desktop/examples"))
        );
        assert!(
            locations
                .record
                .ends_with(Path::new("Blue/desktop/examples-record.json"))
        );
    }
}
