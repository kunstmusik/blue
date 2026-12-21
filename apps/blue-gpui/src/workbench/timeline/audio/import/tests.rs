use super::*;
use crate::test_support::write_track_wave;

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
fn cancellation_during_staging_preserves_replacements_and_cleans_partial_copies() {
    let dir = tempfile::tempdir().unwrap();
    for replace in [false, true] {
        let mut stage = PathBuf::new();
        let result = StageVersion::prepare(dir.path(), |file, path| {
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
        time::{Duration, SystemTime},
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
