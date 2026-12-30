use super::*;
use crate::test_support::write_track_wave;
use std::{
    cell::Cell,
    sync::{TryLockError, mpsc},
    thread,
    time::Duration,
};

struct Fixture {
    _project: tempfile::TempDir,
    _source: tempfile::TempDir,
    project: PathBuf,
    source: PathBuf,
    options: Options,
}

impl Fixture {
    fn new() -> Self {
        let project_dir = tempfile::tempdir().unwrap();
        let source_dir = tempfile::tempdir().unwrap();
        let root = project_dir.path().canonicalize().unwrap();
        let project = root.join("study.blue");
        fs::write(&project, b"project path").unwrap();
        let source = source_dir.path().join("Percussion.wav");
        write_track_wave(&source, 3000, -2000);
        Self {
            _project: project_dir,
            _source: source_dir,
            project,
            source,
            options: Options {
                audio_root: Some(root),
                ..Default::default()
            },
        }
    }

    fn stage(&self, folder: &str) -> io::Result<PreparedCopy> {
        PreparedCopy::stage(&self.source, &self.project, folder, &self.options)
    }

    fn media(&self) -> PathBuf {
        self.project.with_file_name("media")
    }
}

#[test]
fn audio_file_revocation_blocks_staging_and_discards_an_unadopted_copy() {
    let f = Fixture::new();
    let copy = f.stage("media").unwrap();
    f.options.audio_revoked.store(true, Ordering::Release);
    assert_eq!(
        copy.adopt(|_, _| panic!("adopted after revocation"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    assert!(!f.media().exists());
    assert_eq!(
        f.stage("media").err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
    assert!(!f.media().exists());
    assert!(f.source.is_file());
}

#[test]
fn cancellation_during_staging_preserves_replacements_and_cleans_partial_copies() {
    let dir = tempfile::tempdir().unwrap();
    for replace in [false, true] {
        let mut stage = PathBuf::new();
        let result =
            StageVersion::prepare(NamedTempFile::new_in(dir.path()).unwrap(), |file, path| {
                stage = path.to_owned();
                file.write_all(b"partial")?;
                if replace {
                    fs::rename(path, dir.path().join("moved"))?;
                    fs::write(path, b"external")?;
                }
                Err(io::Error::from(io::ErrorKind::Interrupted))
            });
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
        if replace {
            assert_eq!(fs::read(stage).unwrap(), b"external");
        } else {
            assert!(!stage.exists());
        }
    }
}

#[test]
fn copies_and_reuses_identical_bytes_and_suffixes_collisions() {
    let f = Fixture::new();
    let original = fs::read(&f.source).unwrap();
    // Ordinary references still require the playback grant.
    assert!(select_track_audio(&f.source, Some(&f.project), &f.options).is_err());
    f.stage(" ")
        .unwrap()
        .adopt(|audio, name| {
            assert_eq!(audio.path, "media/Percussion.wav");
            assert_eq!(name, "Percussion.wav");
            assert_eq!(audio.channels, 2);
            true
        })
        .unwrap();
    f.stage("media")
        .unwrap()
        .adopt(|audio, _| {
            assert_eq!(audio.path, "media/Percussion.wav");
            false
        })
        .unwrap();
    assert_eq!(fs::read_dir(f.media()).unwrap().count(), 1);
    assert_eq!(
        fs::read(f.media().join("Percussion.wav")).unwrap(),
        original
    );

    write_track_wave(&f.source, 4000, -5000);
    let pending = f.stage("media").unwrap();
    let competing = f.media().join("Percussion-001.wav");
    fs::write(&competing, b"other writer").unwrap();
    pending
        .adopt(|audio, _| {
            assert_eq!(audio.path, "media/Percussion-002.wav");
            true
        })
        .unwrap();
    assert_eq!(fs::read(&competing).unwrap(), b"other writer");
    assert_eq!(
        fs::read(f.media().join("Percussion.wav")).unwrap(),
        original
    );
    assert_eq!(
        fs::read(f.media().join("Percussion-002.wav")).unwrap(),
        fs::read(&f.source).unwrap()
    );
}

#[test]
fn rejects_stale_reuse_and_rolls_back_only_an_unchanged_created_file() {
    let f = Fixture::new();
    f.stage("media").unwrap().adopt(|_, _| false).unwrap();
    // The import made the folder for this file only, so it goes too.
    assert!(!f.media().exists());
    // A folder that was already there stays.
    fs::create_dir(f.media()).unwrap();
    f.stage("media").unwrap().adopt(|_, _| false).unwrap();
    assert_eq!(fs::read_dir(f.media()).unwrap().count(), 0);
    f.stage("media").unwrap().adopt(|_, _| true).unwrap();
    let pending_reuse = f.stage("media").unwrap();
    let target = f.media().join("Percussion.wav");
    fs::rename(&target, f.media().join("earlier.wav")).unwrap();
    fs::write(&target, b"replacement").unwrap();
    assert!(
        pending_reuse
            .adopt(|_, _| panic!("stale file was adopted"))
            .is_err()
    );
    assert_eq!(fs::read(&target).unwrap(), b"replacement");

    let pending = f.stage("media").unwrap();
    let suffix = f.media().join("Percussion-001.wav");
    assert!(
        pending
            .adopt(|_, _| {
                fs::rename(&suffix, f.media().join("moved.wav")).unwrap();
                fs::write(&suffix, b"another replacement").unwrap();
                false
            })
            .is_err()
    );
    assert_eq!(fs::read(&suffix).unwrap(), b"another replacement");
    assert_eq!(fs::read(&target).unwrap(), b"replacement");
}

#[test]
fn changed_staging_contents_are_neither_adopted_nor_removed_on_abandon() {
    use std::{
        fs::{FileTimes, OpenOptions},
        io::SeekFrom,
        time::SystemTime,
    };

    for adopt in [false, true] {
        let f = Fixture::new();
        let pending = f.stage("media").unwrap();
        let path = pending.staged.path().to_path_buf();
        let mut writer = OpenOptions::new().write(true).open(&path).unwrap();
        writer.seek(SeekFrom::Start(44)).unwrap();
        writer.write_all(&1_i16.to_le_bytes()).unwrap();
        writer
            .set_times(
                FileTimes::new()
                    .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)),
            )
            .unwrap();
        drop(writer);
        let changed = fs::read(&path).unwrap();
        if adopt {
            let error = pending
                .adopt(|_, _| panic!("edited staging file was adopted"))
                .unwrap_err();
            assert!(error.to_string().contains("staged recording changed"));
        } else {
            drop(pending);
        }
        assert_eq!(fs::read(&path).unwrap(), changed);
        assert!(!f.media().join("Percussion.wav").exists());
    }
}

#[test]
fn swapped_staging_path_is_neither_adopted_nor_removed_on_abandon() {
    for adopt in [false, true] {
        let f = Fixture::new();
        let pending = f.stage("media").unwrap();
        let path = pending.staged.path().to_path_buf();
        let old = f.media().join("original-stage.wav");
        fs::rename(&path, &old).unwrap();
        fs::write(&path, fs::read(&old).unwrap()).unwrap();
        if adopt {
            let error = pending
                .adopt(|_, _| panic!("replacement staging file was adopted"))
                .unwrap_err();
            assert!(error.to_string().contains("staged recording changed"));
        } else {
            drop(pending);
        }
        assert_eq!(fs::read(&path).unwrap(), fs::read(&old).unwrap());
        assert!(!f.media().join("Percussion.wav").exists());
    }

    let f = Fixture::new();
    let pending = f.stage("media").unwrap();
    let path = pending.staged.path().to_path_buf();
    drop(pending);
    assert!(!path.exists());
}

#[test]
fn folder_permissions_and_validation_leave_existing_media_intact() {
    let f = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    let absolute = outside.path().join("not-created");
    assert!(f.stage(absolute.to_str().unwrap()).is_err());
    assert!(f.stage("../not-created").is_err());
    assert!(!absolute.exists());

    #[cfg(unix)]
    {
        let link = f.project.with_file_name("alias");
        std::os::unix::fs::symlink(outside.path(), link).unwrap();
        assert!(f.stage("alias/nested").is_err());
        assert!(!outside.path().join("nested").exists());
    }

    fs::write(&f.source, b"not a WAV").unwrap();
    assert!(f.stage("media").is_err());
    assert!(!f.media().exists());
    write_track_wave(&f.source, 3000, -2000);
    f.options.cancelled.store(true, Ordering::Release);
    assert_eq!(
        f.stage("media").err().unwrap().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(!f.media().exists());
}

#[test]
fn cleanup_keeps_a_folder_that_replaced_the_one_it_made() {
    let f = Fixture::new();
    let pending = f.stage("media").unwrap();
    // Move the open child first so Windows permits the directory swap.
    let staged = f.project.with_file_name("staged.wav");
    fs::rename(pending.staged.path(), &staged).unwrap();
    fs::rename(f.media(), f.media().with_file_name("moved")).unwrap();
    fs::create_dir(f.media()).unwrap();
    drop(pending);
    assert!(f.media().is_dir());
    assert!(staged.is_file());
}

// Only disposable workers use a private lock. Observe their first actual
// acquisition attempt, without coordinating unrelated imports in other tests.
thread_local! {
    static PRIVATE_FOLDERS: Cell<Option<&'static Mutex<()>>> = const { Cell::new(None) };
    static ON_CONTENTION: Cell<Option<mpsc::Sender<()>>> = const { Cell::new(None) };
}

pub(super) fn folder_lock(default: &'static Mutex<()>) -> &'static Mutex<()> {
    let folders = PRIVATE_FOLDERS.get().unwrap_or(default);
    if let Some(signal) = ON_CONTENTION.take()
        && matches!(folders.try_lock(), Err(TryLockError::WouldBlock))
    {
        let _ = signal.send(());
    }
    folders
}

fn contender<T>(
    folders: &'static Mutex<()>,
    work: impl FnOnce() -> T,
) -> (impl FnOnce() -> T, mpsc::Receiver<()>) {
    let (signal, blocked) = mpsc::channel();
    let run = move || {
        PRIVATE_FOLDERS.set(Some(folders));
        ON_CONTENTION.set(Some(signal));
        work()
    };
    (run, blocked)
}

const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn finding_and_removing_a_media_folder_exclude_each_other() {
    static FOLDERS: Mutex<()> = Mutex::new(());
    let f = Fixture::new();
    let pending = f.stage("media").unwrap();
    let (cleanup, removing) = contender(&FOLDERS, move || drop(pending));
    let (stage, staging) = contender(&FOLDERS, || f.stage("media"));
    thread::scope(|scope| {
        // Another import is between finding the folder and occupying it.
        let other = FOLDERS.lock().unwrap();
        let cleanup = scope.spawn(cleanup);
        let next = scope.spawn(stage);
        let removing = removing.recv_timeout(LOCK_TIMEOUT);
        let staging = staging.recv_timeout(LOCK_TIMEOUT);
        let waiting = !cleanup.is_finished() && !next.is_finished();
        let intact = f.media().is_dir();
        drop(other);
        removing.expect("cleanup must wait for the folder lock");
        staging.expect("staging must wait for the folder lock");
        assert!(waiting && intact);
        cleanup.join().unwrap();
        let next = next.join().unwrap().unwrap();
        assert!(next.staged.path().is_file());
    });
}

#[test]
fn a_folder_removed_before_the_lock_is_made_again() {
    static FOLDERS: Mutex<()> = Mutex::new(());
    let f = Fixture::new();
    fs::create_dir(f.media()).unwrap();
    let (stage, staging) = contender(&FOLDERS, || f.stage("media"));
    thread::scope(|scope| {
        let cleanup = FOLDERS.lock().unwrap();
        let next = scope.spawn(stage);
        let staging = staging.recv_timeout(LOCK_TIMEOUT);
        // What another import's cleanup does while it holds the lock.
        let removed = fs::remove_dir(f.media());
        drop(cleanup);
        staging.expect("staging must wait for the folder lock");
        removed.unwrap();
        let next = next.join().unwrap().unwrap();
        assert!(next.staged.path().is_file());
    });
}

/// Run on another thread, so that a deadlock fails instead of hanging.
fn finishes<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, result) = mpsc::channel();
    thread::spawn(move || done.send(work()));
    result
        .recv_timeout(LOCK_TIMEOUT)
        .expect("the import is waiting for a lock")
}

#[cfg(unix)]
#[test]
fn a_read_only_folder_fails_the_import_without_blocking_later_ones() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    for existing in [true, false] {
        let f = std::sync::Arc::new(Fixture::new());
        let locked = if existing {
            fs::create_dir(f.media()).unwrap();
            f.media()
        } else {
            f.project.parent().unwrap().to_path_buf()
        };
        mode(&locked, 0o555);
        let import = f.clone();
        assert!(finishes(move || import.stage("media").is_err()));
        mode(&locked, 0o755);
        let import = f.clone();
        assert!(finishes(move || import.stage("media").is_ok()));
    }
}

#[test]
fn an_adopted_import_is_dropped_without_the_folder_lock() {
    let f = Fixture::new();
    let pending = f.stage("media").unwrap();
    let _other = media_folders();
    finishes(move || pending.adopt(|_, _| true).unwrap());
    assert!(f.media().join("Percussion.wav").is_file());
}

#[test]
fn interrupted_media_folder_staging_rechecks_the_destination_and_retries() {
    finishes(|| {
        static PRIVATE: Mutex<()> = Mutex::new(());
        PRIVATE_FOLDERS.set(Some(&PRIVATE));
        let f = Fixture::new();
        f.stage("media").unwrap().adopt(|_, _| true).unwrap();
        let reuse = f.stage("media").unwrap();
        let target = f.media().join("Percussion.wav");
        let earlier = f.media().join("earlier.wav");
        let project = &f.project;
        let interrupted = std::panic::catch_unwind(|| {
            let _ = MediaDirectory::new(
                project,
                "scratch/nested",
                &Options {
                    audio_root: project.parent().map(Path::to_owned),
                    ..Default::default()
                },
                |folder| {
                    assert!(folder.is_dir());
                    fs::rename(&target, &earlier)?;
                    fs::write(&target, b"replacement")?;
                    panic!("interrupted temporary file creation");
                },
            );
        });
        assert!(interrupted.is_err() && PRIVATE.is_poisoned());
        assert!(!project.with_file_name("scratch").exists());
        assert!(reuse.adopt(|_, _| panic!("adopted stale bytes")).is_err());
        assert_eq!(fs::read_dir(f.media()).unwrap().count(), 2);
        assert_eq!(fs::read(&earlier).unwrap(), fs::read(&f.source).unwrap());

        // A new obstacle after cleanup must be checked under the recovered lock.
        let scratch = project.with_file_name("scratch");
        fs::write(&scratch, b"other writer").unwrap();
        assert!(matches!(f.stage("scratch"), Err(e) if e.kind() == io::ErrorKind::NotADirectory));
        assert_eq!(fs::read(scratch).unwrap(), b"other writer");
        f.stage("media")
            .unwrap()
            .adopt(|audio, _| {
                assert_eq!(audio.path, "media/Percussion-001.wav");
                true
            })
            .unwrap();
        assert_eq!(fs::read(target).unwrap(), b"replacement");
        assert_eq!(
            fs::read(f.media().join("Percussion-001.wav")).unwrap(),
            fs::read(f.source).unwrap()
        );
    });
}
