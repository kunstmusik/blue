use super::*;
use std::process::{Command, Stdio};

const TEXT: &str = "<CsoundSynthesizer/>";

#[test]
fn live_run_holds_lease_and_normal_cleanup_requires_unchanged_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("csd");
    let run = Snapshot {
        candidate: Candidate::create_in(&root, TEXT).unwrap().into(),
        _directory: dir,
    };
    let path = run.to_path_buf();
    assert!(scan(&root).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), TEXT);
    fs::write(&path, "changed").unwrap();
    run.candidate.retire().unwrap_err();
    assert_eq!(fs::read_to_string(&path).unwrap(), "changed");

    let untouched = Candidate::create_in(&root, TEXT).unwrap();
    untouched.retire().unwrap();
    assert!(!untouched.path().exists());
    assert!(!untouched.manifest().exists());
}

#[test]
fn interruption_releases_lease_and_review_is_exclusive_and_optional() {
    const CHILD: &str = "BLUE_TEST_CSD_INTERRUPTION";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        let _run = Candidate::create_in(&root, TEXT).unwrap();
        // Rust's test harness captures stdout, so use an explicit piped
        // stream to signal the parent after the lease has been published.
        io::stdout().write_all(b"lease-ready\n").unwrap();
        let mut byte = [0];
        io::stdin().read_exact(&mut byte).unwrap();
        std::process::exit(0);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("csd");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .env(CHILD, &root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.ends_with("lease-ready\n") {
        assert_ne!(
            std::io::BufRead::read_line(&mut output, &mut line).unwrap(),
            0
        );
    }
    let live = scan(&root);
    child.stdin.take().unwrap().write_all(b"x").unwrap();
    assert!(child.wait().unwrap().success());
    assert!(live.unwrap().is_empty());
    let review = scan(&root).unwrap();
    assert_eq!(review.len(), 1);
    let path = review[0].path().to_owned();
    assert!(scan(&root).unwrap().is_empty());
    drop(review);
    assert!(path.exists());
    assert!(matches!(
        scan(&root).unwrap().pop().unwrap().remove().unwrap(),
        Removal::Deleted
    ));
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn a_duplicate_descriptor_cannot_extend_the_review_lease() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("csd");
    let run = Candidate::create_in(&root, TEXT).unwrap();
    let duplicate = run.lease.as_file().try_clone().unwrap();
    assert!(scan(&root).unwrap().is_empty());
    drop(run);
    let mut review = scan(&root).unwrap();
    assert_eq!(review.len(), 1);
    drop(duplicate);
    assert!(scan(&root).unwrap().is_empty());
    assert!(matches!(
        review.pop().unwrap().remove().unwrap(),
        Removal::Deleted
    ));
}

#[test]
fn replacement_before_or_after_review_and_unowned_snapshots_survive() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("csd");
    for reviewed in [false, true] {
        let original = Candidate::create_in(&root, TEXT).unwrap();
        let path = original.path().to_owned();
        drop(original);
        let review = reviewed.then(|| scan(&root).unwrap().pop().unwrap());
        fs::rename(&path, path.with_extension("saved")).unwrap();
        fs::write(&path, TEXT).unwrap();
        if let Some(candidate) = review {
            assert!(matches!(candidate.remove().unwrap(), Removal::Skipped));
        }
        assert!(scan(&root).unwrap().is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), TEXT);
    }
    let original = Candidate::create_in(&root, TEXT).unwrap();
    let path = original.path().to_owned();
    drop(original);
    let copy = root.join(format!("blue-{}.csd", "x".repeat(ID_LEN)));
    fs::copy(&path, &copy).unwrap();
    fs::copy(path.with_extension("lease"), copy.with_extension("lease")).unwrap();
    fs::remove_file(path.with_extension("lease")).unwrap();
    assert!(scan(&root).unwrap().is_empty());
    assert!(copy.exists() && path.exists());
}

#[cfg(unix)]
#[test]
fn links_and_changed_manifest_are_never_retired() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("csd");
    for extension in ["lease", "csd"] {
        let original = Candidate::create_in(&root, TEXT).unwrap();
        let path = original.path().with_extension(extension);
        drop(original);
        let candidate = scan(&root).unwrap().pop().unwrap();
        let backup = path.with_extension(format!("{extension}-saved"));
        fs::rename(&path, &backup).unwrap();
        symlink(&backup, &path).unwrap();
        assert!(matches!(candidate.remove().unwrap(), Removal::Skipped));
        assert!(path.is_symlink() && backup.exists());
        assert!(scan(&root).unwrap().is_empty());
    }
    let original = Candidate::create_in(&root, TEXT).unwrap();
    let path = original.path().to_owned();
    drop(original);
    let candidate = scan(&root).unwrap().pop().unwrap();
    fs::write(candidate.manifest(), "changed").unwrap();
    assert!(matches!(candidate.remove().unwrap(), Removal::Skipped));
    assert!(path.exists());
}

#[test]
fn changed_manifest_after_csd_removal_is_reported_separately() {
    let dir = tempfile::tempdir().unwrap();
    let owner = Candidate::create_in(&dir.path().join("csd"), TEXT).unwrap();
    fs::remove_file(owner.path()).unwrap();
    fs::rename(owner.manifest(), dir.path().join("prior")).unwrap();
    fs::write(owner.manifest(), "another record").unwrap();
    assert!(
        matches!(owner.retire_manifest(),Removal::ManifestLeft(path,_) if path == owner.manifest())
    );
    assert!(owner.manifest().exists());
    fs::remove_file(owner.manifest()).unwrap();
    assert!(matches!(owner.retire_manifest(), Removal::Deleted));
}
