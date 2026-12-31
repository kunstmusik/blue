use super::*;
use std::process::Command;

fn publish(lease: &mut Lease, original: Option<&Path>, xml: &str) {
    let prepared = lease.prepare(original, xml).unwrap();
    lease.publish(prepared).unwrap();
}

#[test]
fn forced_exit_releases_only_the_dead_process_lease() {
    const CHILD: &str = "BLUE_TEST_RECOVERY_CHILD_DIRECTORY";
    if let Some(directory) = std::env::var_os(CHILD) {
        let root = Path::new(&directory);
        let mut lease = Lease::create(root).unwrap();
        publish(&mut lease, None, "<untitled/>");
        let scan = scan(root).unwrap();
        assert!(scan.records.is_empty());
        assert_eq!(scan.damaged, 0);
        // Skip destructors, including Lease::drop.
        std::process::exit(73);
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("recovery");
    assert!(scan(&root).unwrap().records.is_empty());
    assert!(!root.exists());
    let original = temp.path().join("original.blue");
    fs::write(&original, "unchanged").unwrap();
    let mut live = Lease::create(&root).unwrap();
    publish(&mut live, Some(&original), "<live/>");
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(std::thread::current().name().unwrap())
        .env(CHILD, &root)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(73));
    let mut found = scan(&root).unwrap();
    assert_eq!(found.records.len(), 1);
    let record = &mut found.records[0];
    assert_eq!(record.xml, "<untitled/>");
    assert_eq!(record.original, None);
    assert!(record.timestamp > 0);
    assert!(scan(&root).unwrap().records.is_empty());
    record.lease.retire().unwrap();
    drop(found);
    assert!(scan(&root).unwrap().records.is_empty());
    drop(live);
    let recovered = scan(&root).unwrap();
    assert_eq!(recovered.records.len(), 1);
    assert_eq!(
        recovered.records[0].original.as_deref(),
        Some(original.as_path())
    );
    assert_eq!(recovered.records[0].xml, "<live/>");
    drop(recovered);
    scan(&root).unwrap().records[0].lease.retire().unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(original).unwrap(), "unchanged");
}

#[test]
fn competing_preparations_are_bound_to_one_lease_and_generation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut first = Lease::create(root).unwrap();
    let mut second = Lease::create(root).unwrap();
    let foreign = first.prepare(None, "<foreign/>").unwrap();
    assert!(second.publish(foreign).is_err());
    let stale = first.prepare(None, "<stale/>").unwrap();
    publish(&mut first, None, "<initial/>");
    assert!(first.publish(stale).is_err());
    publish(&mut second, None, "<second/>");
    let retired = second.prepare(None, "<retired/>").unwrap();
    second.retire().unwrap();
    assert!(second.publish(retired).is_err());
    publish(&mut first, None, "<updated/>");
    assert!(
        first
            .prepare(Some(Path::new("relative")), "<bad/>")
            .is_err()
    );
    drop((first, second));
    let found = scan(root).unwrap();
    assert_eq!(found.records.len(), 1);
    assert_eq!(found.records[0].xml, "<updated/>");
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn foreign_files_and_replacements_survive_failed_publication_and_retirement() {
    let temp = tempfile::tempdir().unwrap();
    let mut lease = Lease::create(temp.path()).unwrap();
    let path = lease.path();
    let first = lease.prepare(None, "<first/>").unwrap();
    fs::write(&path, "other").unwrap();
    assert!(lease.publish(first).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    fs::remove_file(&path).unwrap();
    publish(&mut lease, None, "<valid/>");
    let next = lease.prepare(None, "<next/>").unwrap();
    fs::rename(&path, temp.path().join("moved")).unwrap();
    fs::write(&path, "new owner").unwrap();
    assert!(lease.publish(next).is_err());
    assert!(lease.retire().is_err());
    drop(lease);
    assert_eq!(fs::read_to_string(path).unwrap(), "new owner");
}

#[test]
fn damaged_truncated_foreign_and_oversize_records_stay_on_disk() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut lease = Lease::create(root).unwrap();
    publish(&mut lease, None, "<healthy/>");
    let healthy = lease.path();
    drop(lease);
    let mut lease = Lease::create(root).unwrap();
    publish(&mut lease, None, "<private/>");
    let path = lease.path();
    drop(lease);
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    for payload in [bytes, vec![0; 5], fs::read(&healthy).unwrap()] {
        fs::write(&path, &payload).unwrap();
        let found = scan(root).unwrap();
        assert_eq!(found.damaged, 1);
        assert_eq!(found.records.len(), 1);
        assert_eq!(found.records[0].xml, "<healthy/>");
        assert_eq!(fs::read(&path).unwrap(), payload);
    }
    File::create(&path)
        .unwrap()
        .set_len(RECORD_LIMIT as u64 + 1)
        .unwrap();
    assert_eq!(scan(root).unwrap().damaged, 1);
    assert!(path.exists());
    let mut partial = Scan::default();
    let mut remaining = 1;
    claim(&healthy, &mut partial, &mut remaining).unwrap();
    assert_eq!(partial.deferred, 1);
    assert!(partial.records.is_empty());
    assert_eq!(scan(root).unwrap().records.len(), 1);
}

#[test]
fn original_path_keeps_native_units() {
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(b"bad\xff.blue".to_vec())
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xd800, 46, 98, 108, 117, 101])
    };
    let temp = tempfile::tempdir().unwrap();
    let original = temp.path().join(name);
    let mut lease = Lease::create(temp.path()).unwrap();
    publish(&mut lease, Some(&original), "<project>\n🎶\n</project>");
    drop(lease);
    let recovered = scan(temp.path()).unwrap();
    assert_eq!(
        recovered.records[0].original.as_deref(),
        Some(original.as_path())
    );
    assert_eq!(recovered.records[0].xml, "<project>\n🎶\n</project>");
}

#[cfg(unix)]
#[test]
fn skips_symlinks_and_ignores_unrelated_names() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("private");
    let mut lease = Lease::create(&root).unwrap();
    publish(&mut lease, None, "<project/>");
    let path = lease.path();
    let lock = lease.lock.clone();
    drop(lease);
    for item in [&root, &path, &lock] {
        assert_eq!(fs::metadata(item).unwrap().permissions().mode() & 0o077, 0);
    }
    let alias = temp.path().join("alias");
    symlink(&root, &alias).unwrap();
    assert!(scan(&alias).is_err());
    assert!(Lease::create(&alias).is_err());
    fs::copy(&path, root.join("other.snapshot")).unwrap();
    for item in [path, lock] {
        let destination = temp.path().join("real");
        fs::rename(&item, &destination).unwrap();
        symlink(&destination, &item).unwrap();
        let found = scan(&root).unwrap();
        assert_eq!(found.damaged, 1);
        assert!(found.records.is_empty());
        fs::remove_file(&item).unwrap();
        fs::rename(&destination, &item).unwrap();
    }
    assert_eq!(scan(&root).unwrap().records.len(), 1);
}

#[test]
fn in_place_edits_survive_replacement_and_cleanup_before_and_after_claim() {
    for claim_first in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let mut lease = Lease::create(temp.path()).unwrap();
        publish(&mut lease, None, "<ours/>");
        let path = lease.path();
        let duplicate = lease.owner.as_file().try_clone().unwrap();
        if claim_first {
            drop(lease);
            lease = scan(temp.path()).unwrap().records.pop().unwrap().lease;
        }
        drop(duplicate);
        let next = lease.prepare(None, "<next/>").unwrap();
        let mut changed = fs::read(&path).unwrap();
        let start = changed.len() - "<ours/>".len();
        changed[start..].copy_from_slice(b"<peer/>");
        let digest = sha256_hex(&changed[HASH_LEN..]);
        changed[..HASH_LEN].copy_from_slice(digest.as_bytes());
        fs::write(&path, &changed).unwrap();
        assert!(lease.publish(next).is_err());
        assert!(lease.retire().is_err());
        drop(lease);
        assert_eq!(fs::read(&path).unwrap(), changed);
        let mut damaged = scan(temp.path()).unwrap().records.pop().unwrap().lease;
        *changed.last_mut().unwrap() ^= 1;
        fs::write(&path, &changed).unwrap();
        assert!(damaged.retire().is_err());
        assert_eq!(fs::read(path).unwrap(), changed);
    }
}

#[test]
fn edited_stage_cannot_replace_an_earlier_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut lease = Lease::create(dir.path()).unwrap();
    publish(&mut lease, None, "first");
    let next = lease.prepare(None, "second").unwrap();
    fs::write(next.staged.path(), "edited").unwrap();
    assert!(lease.publish(next).is_err());
    drop(lease);
    assert_eq!(scan(dir.path()).unwrap().records[0].xml, "first");
}

#[test]
fn swapped_stage_cannot_replace_a_snapshot_or_be_cleaned_by_its_lease() {
    let dir = tempfile::tempdir().unwrap();
    let mut lease = Lease::create(dir.path()).unwrap();
    publish(&mut lease, None, "first");
    let next = lease.prepare(None, "second").unwrap();
    let source = next.staged.path().to_owned();
    fs::rename(&source, dir.path().join("moved")).unwrap();
    fs::write(&source, "foreign").unwrap();
    assert!(lease.publish(next).is_err());
    assert_eq!(fs::read(&source).unwrap(), b"foreign");
    drop(lease);
    assert_eq!(scan(dir.path()).unwrap().records[0].xml, "first");
}
