use super::*;
use std::time::{Duration, SystemTime};

fn project(root: &Path) -> PathBuf {
    let path = root.join("song.blue");
    fs::write(&path, "original").unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        .unwrap();
    path
}

fn publish(owner: &mut Sidecar, path: &Path, xml: &str) -> io::Result<()> {
    owner.publish(Sidecar::prepare(path, xml, "original")?)
}

#[test]
fn competing_windows_never_adopt_a_sibling_or_offer_a_live_copy() {
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let backup = temp.path().join("song.blue~");
    let mut a = Sidecar::default();
    let mut b = Sidecar::default();
    let stale = Sidecar::prepare(&path, "late", "original").unwrap();
    publish(&mut a, &path, "first").unwrap();
    assert!(b.publish(stale).is_err());
    assert!(publish(&mut b, &path, "second").is_err());
    b.retire().unwrap();
    assert!(newer(&path).unwrap().is_none());
    publish(&mut a, &path, "latest").unwrap();
    assert!(newer(&path).unwrap().is_none());
    drop(a);
    assert_eq!(newer(&path).unwrap().as_deref(), Some("latest"));
    assert!(publish(&mut b, &path, "foreign").is_err());
    b.retire().unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), "latest");
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
}

#[test]
fn same_bytes_new_identity_block_both_update_and_cleanup() {
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let backup = sibling(&path).unwrap();
    let mut owner = Sidecar::default();
    publish(&mut owner, &path, "same").unwrap();
    let staged = Sidecar::prepare(&path, "new", "original").unwrap();
    fs::rename(&backup, temp.path().join("previous")).unwrap();
    fs::write(&backup, "same").unwrap();
    assert!(owner.publish(staged).is_err());
    assert!(owner.retire().is_err());
    assert_eq!(fs::read_to_string(backup).unwrap(), "same");
}

#[cfg(unix)]
#[test]
fn in_place_foreign_edit_with_restored_metadata_survives() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let backup = sibling(&path).unwrap();
    let mut owner = Sidecar::default();
    publish(&mut owner, &path, "ours").unwrap();
    let metadata = backup.metadata().unwrap();
    assert_eq!(metadata.permissions().mode() & 0o077, 0);
    let staged = Sidecar::prepare(&path, "new", "original").unwrap();
    fs::write(&backup, "peer").unwrap();
    File::options()
        .write(true)
        .open(&backup)
        .unwrap()
        .set_modified(metadata.modified().unwrap())
        .unwrap();
    assert!(owner.publish(staged).is_err());
    assert!(owner.retire().is_err());
    assert_eq!(fs::read_to_string(backup).unwrap(), "peer");
}

#[test]
fn retargeting_and_competing_saves_invalidate_work_but_allow_owned_cleanup() {
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let other = temp.path().join("other.blue");
    fs::write(&other, "original").unwrap();
    let mut owner = Sidecar::default();
    publish(&mut owner, &path, "ours").unwrap();
    assert!(publish(&mut owner, &other, "wrong target").is_err());
    assert!(!sibling(&other).unwrap().exists());
    let staged = Sidecar::prepare(&path, "new", "original").unwrap();
    fs::rename(&path, temp.path().join("old")).unwrap();
    fs::write(&path, "replacement").unwrap();
    assert!(owner.publish(staged).is_err());
    assert!(publish(&mut owner, &path, "newer").is_err());
    owner.retire().unwrap();
    assert!(!sibling(&path).unwrap().exists());
    assert_eq!(fs::read_to_string(path).unwrap(), "replacement");
    publish(&mut owner, &other, "after save as").unwrap();
    owner.retire().unwrap();
    assert!(!sibling(&other).unwrap().exists());
}

#[test]
fn newer_requires_strictly_later_modification_and_bounded_utf8() {
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let backup = sibling(&path).unwrap();
    assert_eq!(newer(&path).unwrap(), None);
    fs::write(&backup, "foreign").unwrap();
    let file = File::options().write(true).open(&backup).unwrap();
    let timestamp = path.metadata().unwrap().modified().unwrap();
    for age in [0, 10] {
        file.set_modified(timestamp - Duration::from_secs(age))
            .unwrap();
        assert_eq!(newer(&path).unwrap(), None);
    }
    file.set_modified(timestamp + Duration::from_secs(10))
        .unwrap();
    assert_eq!(newer(&path).unwrap().as_deref(), Some("foreign"));
    fs::write(&backup, [255]).unwrap();
    assert!(newer(&path).is_err());
    file.set_len(LIMIT as u64 + 1).unwrap();
    assert!(newer(&path).is_err());
    assert!(Sidecar::prepare(&backup, "x", "original").is_err());
    assert!(Sidecar::prepare(Path::new("relative.blue"), "x", "original").is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_readonly_projects_and_redirected_siblings_are_preserved() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let alias = temp.path().join("alias.blue");
    symlink(&path, &alias).unwrap();
    assert!(Sidecar::prepare(&alias, "x", "original").is_err());
    let mut owner = Sidecar::default();
    let backup = sibling(&path).unwrap();
    publish(&mut owner, &path, "ours").unwrap();
    let staged = Sidecar::prepare(&path, "next", "original").unwrap();
    let moved = temp.path().join("moved");
    fs::rename(&backup, &moved).unwrap();
    symlink(&moved, &backup).unwrap();
    assert!(owner.publish(staged).is_err());
    assert!(owner.retire().is_err());
    assert!(newer(&path).is_err());
    assert_eq!(fs::read_to_string(&moved).unwrap(), "ours");
    fs::remove_file(&backup).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    assert!(Sidecar::prepare(&path, "x", "original").is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}

#[test]
fn changed_source_before_first_capture_or_during_staging_never_creates_a_backup() {
    let temp = tempfile::tempdir().unwrap();
    let path = project(temp.path());
    let saved_time = path.metadata().unwrap().modified().unwrap();
    let prepared = Sidecar::prepare(&path, "new", "original").unwrap();
    fs::write(&path, "external").unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(saved_time)
        .unwrap();
    assert!(Sidecar::default().publish(prepared).is_err());
    fs::rename(&path, temp.path().join("old")).unwrap();
    fs::write(&path, "replaced").unwrap();
    assert!(Sidecar::prepare(&path, "new", "original").is_err());
    assert!(!sibling(&path).unwrap().exists());
    assert_eq!(fs::read_to_string(path).unwrap(), "replaced");
}
