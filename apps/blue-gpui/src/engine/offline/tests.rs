use super::*;

#[test]
fn offline_cancellation_and_publication_are_exclusive() {
    let cancelled = Cancellation::default();
    assert!(cancelled.request());
    assert!(cancelled.compilation().load(Ordering::Acquire));
    assert!(cancelled.begin_publication().is_err());

    let publishing = Cancellation::default();
    assert!(publishing.begin_publication().is_ok());
    assert!(!publishing.request());
    assert!(!publishing.compilation().load(Ordering::Acquire));
}

#[test]
fn offline_csd_keeps_existing_and_racing_outputs_and_cleans_staging() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("study copy.csd");
    let reserved = Destination::new(&path).unwrap();
    fs::write(&path, "competing writer").unwrap();
    assert_eq!(
        reserved
            .export_csd("new", &Cancellation::default())
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "competing writer");
    assert!(Destination::new(&path).is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);

    let path = root.path().join("another.csd");
    let cancelled = Cancellation::default();
    cancelled.request();
    let destination = Destination::new(&path).unwrap();
    assert!(destination.export_csd("new", &cancelled).is_err());
    assert!(!path.exists());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn offline_output_refuses_destination_parent_retargeted_during_render() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let second = root.path().join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let link = root.path().join("link");
    symlink(&first, &link).unwrap();
    let path = link.join("export.csd");
    let reserved = Destination::new(&path).unwrap();
    fs::remove_file(&link).unwrap();
    symlink(&second, &link).unwrap();
    assert!(
        reserved
            .export_csd("text", &Cancellation::default())
            .is_err()
    );
    assert_eq!(fs::read_dir(&first).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&second).unwrap().count(), 0);
}

#[test]
fn offline_rejects_truncated_and_empty_wave() {
    use blue_host::validate_render_wave;
    let dir = tempfile::tempdir().unwrap();
    let wave = dir.path().join("test.wav");
    crate::test_support::write_track_wave(&wave, 10, 20);
    assert!(validate_render_wave(&fs::File::open(&wave).unwrap()).is_ok());

    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&wave)
        .unwrap();
    file.set_len(file.metadata().unwrap().len() - 1).unwrap();
    assert!(validate_render_wave(&file).is_err());
    assert!(validate_render_wave(&tempfile::tempfile().unwrap()).is_err());
}

#[cfg(unix)]
#[test]
fn offline_running_child_reports_progress_and_exits_on_cancel() {
    use std::sync::mpsc;
    let cancellation = Arc::new(Cancellation::default());
    let token = cancellation.clone();
    let log = Log::default();
    let (progress, observed) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let mut child = Command::new("/bin/sh");
        child.args([
            "-c",
            "printf 'BLUE_PROGRESS 250000\\n'; while true; do :; done",
        ]);
        perform(&mut child, &token, log, &mut |seconds| {
            let _ = progress.try_send(seconds);
        })
    });
    let received = observed.recv_timeout(Duration::from_secs(3));
    assert!(cancellation.request());
    assert_eq!(received.unwrap(), 0.25);
    assert_eq!(
        worker.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
}

#[cfg(unix)]
#[test]
fn offline_stage_refuses_symlinks_and_nonregular_files() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let wave = root.path().join("source.wav");
    let link = root.path().join("render.wav");
    crate::test_support::write_track_wave(&wave, 10, 20);
    symlink(&wave, &link).unwrap();
    assert_eq!(
        sync_wave(&link).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(
        sync_wave(root.path()).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    sync_wave(&wave).unwrap();
}

#[test]
fn offline_validates_six_channel_pcm_extensible_format() {
    let root = tempfile::tempdir().unwrap();
    let wave = root.path().join("surround.wav");
    let mut bytes = Vec::from(b"RIFF".as_slice());
    bytes.extend_from_slice(&84_u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&40_u32.to_le_bytes());
    bytes.extend_from_slice(&0xfffe_u16.to_le_bytes());
    bytes.extend_from_slice(&6_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&576_000_u32.to_le_bytes());
    bytes.extend_from_slice(&12_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(&22_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(&0x3f_u32.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&24_u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    fs::write(&wave, &bytes).unwrap();
    sync_wave(&wave).unwrap();

    for (offset, value) in [(36, 21_u16), (36, 23), (38, 0), (38, 17)] {
        let mut invalid = bytes.clone();
        invalid[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        fs::write(&wave, invalid).unwrap();
        assert_eq!(
            sync_wave(&wave).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

fn staged_wave(target: &Path) -> StagedWave {
    let destination = Destination::new(target).unwrap();
    let directory = tempfile::tempdir_in(destination.directory()).unwrap();
    let path = directory.path().join("render.wav");
    crate::test_support::write_track_wave(&path, 10, 20);
    let mut stage = WaveStage::new(directory).unwrap();
    stage.capture().unwrap();
    stage.finish(destination).unwrap()
}

#[test]
fn offline_batch_rejects_another_valid_wav_after_child_exit() {
    let root = tempfile::tempdir().unwrap();
    let destination = Destination::new(&root.path().join("target.wav")).unwrap();
    let mut stage = WaveStage::new(tempfile::tempdir_in(root.path()).unwrap()).unwrap();
    let path = stage.path();
    crate::test_support::write_track_wave(&path, 10, 20);
    stage.capture().unwrap();
    fs::rename(&path, root.path().join("moved.wav")).unwrap();
    crate::test_support::write_track_wave(&path, 20, 10);
    let replacement = fs::read(&path).unwrap();
    assert!(stage.finish(destination).is_err());
    assert_eq!(fs::read(&path).unwrap(), replacement);
}

#[test]
fn offline_batch_keeps_replacements_in_rejected_and_cancelled_stages() {
    for cancel in [true, false] {
        for replace_directory in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let wave = staged_wave(&root.path().join("target.wav"));
            let path = wave.stage.path();
            let parent = path.parent().unwrap();
            if replace_directory {
                fs::rename(parent, root.path().join("moved")).unwrap();
                fs::create_dir(parent).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
            fs::write(&path, b"replacement").unwrap();
            fs::write(parent.join("unrelated"), b"other").unwrap();
            let token = Cancellation::default();
            if cancel {
                assert!(token.request());
            }
            assert!(StagedWave::publish_batch(vec![wave], &token).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"replacement");
            assert_eq!(fs::read(parent.join("unrelated")).unwrap(), b"other");
        }
    }
}

#[test]
fn offline_batch_rolls_back_first_wave_on_second_destination_conflict() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("freeze0.wav");
    let second = root.path().join("freeze1.wav");
    let third = root.path().join("freeze2.wav");
    let waves = vec![
        staged_wave(&first),
        staged_wave(&second),
        staged_wave(&third),
    ];
    fs::write(&second, b"competing output").unwrap();

    let cancellation = Cancellation::default();
    let error = StagedWave::publish_batch(waves, &cancellation).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(!cancellation.request());
    assert!(!first.exists());
    assert!(!third.exists());
    assert_eq!(fs::read(&second).unwrap(), b"competing output");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn offline_batch_cancellation_and_empty_input_publish_nothing() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("freeze0.wav");
    let second = root.path().join("freeze1.wav");
    let waves = vec![staged_wave(&first), staged_wave(&second)];
    let cancellation = Cancellation::default();
    assert!(cancellation.request());
    let error = StagedWave::publish_batch(waves, &cancellation).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);

    let empty = Cancellation::default();
    assert_eq!(
        StagedWave::publish_batch(vec![], &empty)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    assert!(empty.request());
}

#[test]
fn offline_batch_accept_releases_both_files_and_returns_the_last_path() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("freeze0.wav");
    let second = root.path().join("freeze1.wav");
    let waves = vec![staged_wave(&first), staged_wave(&second)];
    let cancellation = Cancellation::default();
    let published = StagedWave::publish_batch(waves, &cancellation).unwrap();
    assert!(!cancellation.request());
    assert_eq!(published.accept(), second.canonicalize().unwrap());
    for path in [first, second] {
        let wave = fs::File::open(path).unwrap();
        assert!(blue_host::validate_render_wave(&wave).is_ok());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn offline_batch_rollback_and_drop_preserve_replaced_and_edited_outputs() {
    for explicit in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("freeze0.wav");
        let replaced = root.path().join("freeze1.wav");
        let edited = root.path().join("freeze2.wav");
        let relocated = root.path().join("saved.wav");
        let waves = vec![
            staged_wave(&first),
            staged_wave(&replaced),
            staged_wave(&edited),
        ];
        let published = StagedWave::publish_batch(waves, &Cancellation::default()).unwrap();

        fs::rename(&replaced, &relocated).unwrap();
        fs::write(&replaced, b"replacement").unwrap();
        fs::write(&edited, b"updated in place").unwrap();
        if explicit {
            published.rollback().unwrap();
        } else {
            drop(published);
        }

        assert!(!first.exists());
        assert_eq!(fs::read(&replaced).unwrap(), b"replacement");
        assert_eq!(fs::read(&edited).unwrap(), b"updated in place");
        assert!(blue_host::validate_render_wave(&fs::File::open(&relocated).unwrap()).is_ok());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
    }
}

#[test]
fn aiff_validation_rejects_truncation_and_mismatched_frames() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("render.aiff");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"FORM\0\0\0\x32AIFFCOMM\0\0\0\x12");
    bytes.extend_from_slice(&[
        0, 1, 0, 0, 0, 2, 0, 16, 0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0,
    ]);
    bytes.extend_from_slice(b"SSND\0\0\0\x0c\0\0\0\0\0\0\0\0\0\x01\0\x02");
    fs::write(&path, &bytes).unwrap();
    let (info, _) = sync_render(&path, RenderFormat::Aiff).unwrap();
    assert_eq!(
        (info.channels, info.sample_rate, info.frames),
        (1, 44100, 2)
    );
    assert!(sync_wave(&path).is_err());
    for invalid in [&bytes[..bytes.len() - 1], &bytes[..20]] {
        fs::write(&path, invalid).unwrap();
        assert!(sync_render(&path, RenderFormat::Aiff).is_err());
    }
    for (offset, value) in [(20, 0x80), (25, 3), (49, 1), (53, 1)] {
        let mut malformed = bytes.clone();
        malformed[offset] = value;
        fs::write(&path, malformed).unwrap();
        assert!(
            sync_render(&path, RenderFormat::Aiff).is_err(),
            "byte {offset}"
        );
    }
    let wave = dir.path().join("original.wav");
    crate::test_support::write_track_wave(&wave, 10, 20);
    assert!(sync_wave(&wave).is_ok());
    assert!(sync_render(&wave, RenderFormat::Aiff).is_err());
}
