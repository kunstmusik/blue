use super::*;

const AIFF: Format = Format {
    container: Container::Aiff,
    sample: Some(SampleFormat::Short),
};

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
    assert_eq!(
        publishing.polling.try_lock().unwrap().try_recv(),
        Err(mpsc::TryRecvError::Empty)
    );
}

#[test]
fn offline_cancel_queues_one_wake_only_for_its_job() {
    let current = Cancellation::default();
    let next = Cancellation::default();
    let polling = current.polling.try_lock().unwrap();
    current.check().unwrap();
    assert!(current.request());
    assert!(!current.request());
    assert_eq!(polling.try_recv(), Ok(()));
    assert_eq!(polling.try_recv(), Err(mpsc::TryRecvError::Empty));
    assert_eq!(
        next.polling.try_lock().unwrap().try_recv(),
        Err(mpsc::TryRecvError::Empty)
    );
    assert!(current.child_exit().is_none());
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
fn offline_progress_shutdown_releases_reader_with_an_open_writer() {
    use crate::engine::{Progress, output::Output};
    use std::{net::Shutdown, os::unix::net::UnixStream, thread};

    let (reader, mut writer) = UnixStream::pair().unwrap();
    reader.set_nonblocking(true).unwrap();
    let cancel = Arc::default();
    let mut pipe = Output::new(reader, &cancel);
    let interrupt = pipe.wait_for_progress().unwrap();
    assert!(interrupt.read_timeout().unwrap().is_some());
    let (reports, observed) = mpsc::channel();
    let progress = Progress(Arc::default(), Some(reports));
    let worker = thread::spawn(move || progress.read(pipe));
    writer.write_all(b"BLUE_PROGRESS 250000\n").unwrap();
    assert_eq!(
        observed.recv_timeout(Duration::from_secs(3)).unwrap().1,
        250000
    );
    // Keep both the writer and the cancellation flag unchanged. Only shutdown
    // can release the reader and disconnect its observer here.
    interrupt.shutdown(Shutdown::Read).unwrap();
    assert_eq!(
        observed.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    worker.join().unwrap();
    drop(writer);
}

#[cfg(windows)]
#[test]
fn offline_progress_polls_until_eof_or_cancel_with_an_inherited_writer() {
    use crate::engine::{Progress, output::Output};
    use std::thread;

    for inherited in [false, true] {
        let (reader, mut writer) = io::pipe().unwrap();
        let cancel = Arc::default();
        let mut pipe = Output::new(reader, &cancel);
        pipe.poll_progress();
        let (reports, observed) = mpsc::channel();
        let progress = Progress(Arc::default(), Some(reports));
        let worker = thread::spawn(move || progress.read(pipe));
        writer.write_all(b"BLUE_PROGRESS 200000\n").unwrap();
        let timeout = Duration::from_secs(3);
        assert_eq!(observed.recv_timeout(timeout).unwrap().1, 200000);
        if inherited {
            // No EOF or further data to wake a blocking read.
            cancel.store(true, Ordering::Release);
            worker.thread().unpark();
        } else {
            writer.write_all(b"BLUE_PROGRESS 4001333\n").unwrap();
            drop(writer);
            assert_eq!(observed.recv_timeout(timeout).unwrap().1, 4001333);
        }
        assert_eq!(
            observed.recv_timeout(timeout),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        worker.join().unwrap();
    }
}

#[cfg(windows)]
#[test]
fn offline_progress_checks_cancellation_even_with_pending_bytes() {
    let (reader, mut writer) = io::pipe().unwrap();
    let cancel = Arc::default();
    let mut pipe = crate::engine::output::Output::new(reader, &cancel);
    pipe.poll_progress();
    writer.write_all(b"a").unwrap();
    assert_eq!(pipe.read(&mut [0]).unwrap(), 1);
    writer.write_all(b"b").unwrap();
    cancel.store(true, Ordering::Release);
    assert_eq!(pipe.read(&mut [0]).unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn offline_running_child_reports_progress_and_exits_on_cancel() {
    use std::thread;
    let cancellation = Arc::new(Cancellation::default());
    let token = cancellation.clone();
    let log = Log::default();
    let (progress, observed) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "printf 'BLUE_PROGRESS 250000\\n'; exec /bin/sleep 30"]);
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
    let exit = cancellation.child_exit().unwrap();
    assert!(exit.kill_requested);
    assert!(exit.observed_at.unwrap() <= exit.reaped_at);
}

#[cfg(unix)]
#[test]
fn offline_cancel_during_progress_wakes_the_next_wait() {
    let token = Cancellation::default();
    let mut child = Command::new("/bin/sh");
    child.args(["-c", "printf 'BLUE_PROGRESS 250000\\n'; exec /bin/sleep 30"]);
    let error = perform(&mut child, &token, Log::default(), &mut |_| {
        assert!(token.request());
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    // A polling sleep would leave this notification queued after returning.
    assert_eq!(
        token.polling.try_lock().unwrap().try_recv(),
        Err(mpsc::TryRecvError::Empty)
    );
}

#[test]
fn offline_receipt_keeps_cancellation_observed_during_reader_drain() {
    let token = Cancellation::default();
    let probe = token.start_probe().unwrap();
    probe.reaped(false);
    let first = token.child_exit().unwrap();
    assert!(first.observed_at.is_none());

    assert!(token.request());
    probe.observed_cancel();
    probe.reaped(false); // Process drop observes the same exit.
    let exit = token.child_exit().unwrap();
    assert_eq!(exit.reaped_at, first.reaped_at);
    assert!(!exit.kill_requested);
    assert!(exit.observed_at.unwrap() >= exit.reaped_at);
}

#[test]
fn offline_later_stage_cannot_change_the_first_child_receipt() {
    let token = Cancellation::default();
    token.start_probe().unwrap().reaped(false);
    assert!(token.start_probe().is_none());
    assert!(token.request());
    assert!(token.child_exit().unwrap().observed_at.is_none());
}

#[cfg(unix)]
#[test]
fn offline_natural_exit_releases_the_worker_for_another_stage() {
    let token = Cancellation::default();
    for _ in 0..2 {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "exit 0"]);
        perform(&mut child, &token, Log::default(), &mut |_| {}).unwrap();
    }
    let exit = token.child_exit().unwrap();
    assert!(!exit.kill_requested);
    assert!(exit.observed_at.is_none());
    assert!(token.request());
    assert_eq!(token.child_exit().unwrap().reaped_at, exit.reaped_at);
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

pub(crate) fn staged_wave(target: &Path) -> StagedWave {
    let destination = Destination::new(target).expect("reserve the offline export directory");
    let directory =
        tempfile::tempdir_in(destination.directory()).expect("create private WAV stage");
    let path = directory.path().join("render.wav");
    crate::test_support::write_track_wave(&path, 10, 20);
    let mut stage = WaveStage::new(
        directory,
        #[cfg(windows)]
        &destination,
    )
    .expect("retain WAV stage identity");
    stage.capture().expect("capture staged WAV");
    stage
        .finish(destination)
        .expect("validate and sync staged WAV")
}

#[test]
#[ignore = "requires BLUE_TEST_EXPORT_DIR pointing to an existing disposable directory"]
fn offline_wave_publication_on_selected_volume() {
    let base =
        PathBuf::from(std::env::var_os("BLUE_TEST_EXPORT_DIR").expect("set BLUE_TEST_EXPORT_DIR"));
    assert!(
        base.is_absolute() && base.symlink_metadata().unwrap().is_dir(),
        "choose an absolute, existing directory"
    );
    let root = Builder::new()
        .prefix("blue-export-test-")
        .tempdir_in(base)
        .unwrap();

    let target = root.path().join("new export.wav");
    let staged = staged_wave(&target);
    #[cfg(windows)]
    {
        let other = tempfile::tempdir_in(root.path()).unwrap();
        let parent = &staged.destination.parent;
        assert!(
            parent
                .matches(root.path())
                .expect("recheck selected parent")
        );
        assert!(
            !parent
                .matches(other.path())
                .expect("verify distinct parent")
        );
        other.close().unwrap();
        if parent.is_exfat() {
            check_exfat_rollback_with_busy_files(root.path());
        }
    }
    let published = staged
        .publish(&Cancellation::default())
        .expect("publish validated WAV without replacing");
    assert_eq!(published, target.canonicalize().unwrap());
    let bytes = fs::read(&target).unwrap();
    let (rate, samples) = crate::test_support::interleaved_pcm16(&bytes);
    assert_eq!((rate, samples.len()), (48_000, 96_000));
    assert!(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|&frame| frame == [10, 20])
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);

    let csd = root.path().join("test.csd");
    Destination::new(&csd)
        .unwrap()
        .export_csd("export", &Cancellation::default())
        .expect("publish staged CSD");
    assert_eq!(fs::read(&csd).unwrap(), b"export");
    fs::remove_file(&csd).unwrap();
    let reserved = Destination::new(&csd).unwrap();
    fs::write(&csd, b"competing CSD").unwrap();
    let error = reserved
        .export_csd("export", &Cancellation::default())
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&csd).unwrap(), b"competing CSD");
    fs::remove_file(csd).unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);

    let owned = root.path().join("owned.wav");
    let replaced = root.path().join("replaced.wav");
    let moved = root.path().join("moved.wav");
    let edited = root.path().join("edited.wav");
    let published = StagedWave::publish_batch(
        vec![
            staged_wave(&owned),
            staged_wave(&replaced),
            staged_wave(&edited),
        ],
        &Cancellation::default(),
    )
    .expect("verify published WAVs before rollback");
    fs::write(&edited, b"in-place edit").unwrap();
    let modified = fs::metadata(&replaced).unwrap().modified().unwrap();
    fs::rename(&replaced, &moved).unwrap();
    let replacement = vec![42; bytes.len()];
    fs::write(&replaced, &replacement).unwrap();
    OpenOptions::new()
        .write(true)
        .open(&replaced)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    published
        .rollback()
        .expect("recheck live WAV identities during rollback");
    assert!(!owned.exists());
    assert_eq!(fs::read(&replaced).unwrap(), replacement);
    assert_eq!(fs::read(&moved).unwrap(), bytes);
    assert_eq!(fs::read(&edited).unwrap(), b"in-place edit");
    fs::remove_file(&edited).unwrap();
    fs::remove_file(&replaced).unwrap();
    fs::remove_file(moved).unwrap();

    let competing = root.path().join("competing export.wav");
    let staged = staged_wave(&competing);
    fs::File::create_new(&competing)
        .unwrap()
        .write_all(b"other writer")
        .unwrap();
    let error = staged.publish(&Cancellation::default()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(fs::read(&competing).unwrap(), b"other writer");
    assert_eq!(fs::read(&target).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    root.close().unwrap();
}

#[cfg(windows)]
fn check_exfat_rollback_with_busy_files(root: &Path) {
    use std::os::windows::fs::OpenOptionsExt;
    let unlocked = root.join("unlocked.wav");
    let read_path = root.join("reader.wav");
    let write_path = root.join("writer.wav");
    // Rollback walks backwards. Both sharing failures precede the free file.
    let published = StagedWave::publish_batch(
        vec![
            staged_wave(&unlocked),
            staged_wave(&read_path),
            staged_wave(&write_path),
        ],
        &Cancellation::default(),
    )
    .unwrap();
    let bytes = fs::read(&unlocked).unwrap();
    let reader = OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&read_path)
        .unwrap();
    let writer = OpenOptions::new().write(true).open(&write_path).unwrap();
    let error = published.rollback().unwrap_err();
    assert_eq!(
        error.raw_os_error(),
        Some(32),
        "expected ERROR_SHARING_VIOLATION: {error}"
    );
    drop((reader, writer));
    assert!(!unlocked.exists());
    for path in [read_path, write_path] {
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn offline_batch_rejects_another_valid_wav_after_child_exit() {
    let root = tempfile::tempdir().unwrap();
    let destination = Destination::new(&root.path().join("target.wav")).unwrap();
    let mut stage = WaveStage::new(
        tempfile::tempdir_in(root.path()).unwrap(),
        #[cfg(windows)]
        &destination,
    )
    .unwrap();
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
            // Windows cannot move a directory containing an open child.
            // Keep the captured file alive outside it during the swap.
            let original = root.path().join("original.wav");
            fs::rename(&path, &original).unwrap();
            if replace_directory {
                fs::rename(parent, root.path().join("moved")).unwrap();
                fs::create_dir(parent).unwrap();
                assert!(!wave.stage.current());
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
    let info = sync_render(&path, Some(AIFF)).unwrap().0.unwrap();
    assert_eq!(
        (info.channels, info.sample_rate, info.frames),
        (1, 44100, 2)
    );
    assert!(sync_wave(&path).is_err());
    for invalid in [&bytes[..bytes.len() - 1], &bytes[..20]] {
        fs::write(&path, invalid).unwrap();
        assert!(sync_render(&path, Some(AIFF)).is_err());
    }
    for (offset, value) in [(20, 0x80), (25, 3), (49, 1), (53, 1)] {
        let mut malformed = bytes.clone();
        malformed[offset] = value;
        fs::write(&path, malformed).unwrap();
        assert!(sync_render(&path, Some(AIFF)).is_err(), "byte {offset}");
    }
    let wave = dir.path().join("original.wav");
    crate::test_support::write_track_wave(&wave, 10, 20);
    assert!(sync_wave(&wave).is_ok());
    assert!(sync_render(&wave, Some(AIFF)).is_err());
}

#[test]
fn freeze_plan_keeps_fixed_pcm16_wav_arguments() {
    let plan = freeze_plan(7);
    assert_eq!(plan.args, ["-d", "-W", "-s", "-m7"]);
    assert_eq!(plan.resolved, Some(PCM16_WAV));
}

// An odd number of mono frames also exercises chunk padding.
const TONE: &str = "<CsoundSynthesizer>
<CsInstruments>
sr=22050
ksmps=1
nchnls=1
0dbfs=1
instr 1
out oscili(0.2, 440)
endin
</CsInstruments>
<CsScore>
i1 0 0.1
</CsScore>
</CsoundSynthesizer>
";

fn render(root: &Path, path: &Path, plan: &RenderPlan) -> io::Result<PathBuf> {
    let cancellation = Cancellation::default();
    let log = Log::default();
    stage_audio(
        TONE,
        root,
        Destination::new(path)?,
        plan,
        &cancellation,
        log.clone(),
        |_| {},
    )
    .and_then(|staged| staged.publish(&cancellation))
    .map_err(|error| {
        let log = log.lock().unwrap().snapshot();
        io::Error::new(error.kind(), format!("{error}\n{:?}\n{log:?}", plan.args))
    })
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7; writes disposable audio only"]
fn real_offline_engine_renders_every_container_advanced_options_and_override() {
    use command::{DiskOutput, plan_override, resolve_destination};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().canonicalize().unwrap();
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(
        document
            .load_xml(crate::test_support::SINE, "tone.blue", "formats")
            .ok
    );
    let mut properties = document.project_properties().unwrap();
    properties.disk_advanced.clear();
    let mut files = 0;
    let mut failures = Vec::new();
    for container in Container::ALL {
        if container == Container::Sd2 && !cfg!(target_os = "macos") {
            continue;
        }
        for sample in SampleFormat::ALL {
            if !container.supports(sample)
                || (container == Container::Ogg && sample != SampleFormat::Short)
            {
                continue;
            }
            let settings = DiskOutput {
                format: container,
                sample,
                ..Default::default()
            };
            let name = dir.join(format!("{} {}", container.label(), sample.label()));
            let (path, format) = settings.output(&name, false).unwrap();
            // `.wav` alone would not keep a distinct WAVEX name.
            assert_eq!(format.container, container);
            let plan = settings.plan(&properties, format, false).unwrap();
            match render(&dir, &path, &plan) {
                Ok(published) => {
                    files += 1;
                    let file = fs::File::open(&published).unwrap();
                    header::validate(&file, &published, Some(format)).unwrap();
                }
                Err(error) => failures.push(format!("{container:?} {sample:?}: {error}")),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));

    let plain = DiskOutput {
        sample: SampleFormat::Float,
        peak: false,
        dither: true,
        rewrite_header: false,
        displays_disabled: false,
        ..Default::default()
    };
    let (path, format) = plain.output(&dir.join("flags.wav"), false).unwrap();
    let plan = plain.plan(&properties, format, false).unwrap();
    render(&dir, &path, &plan).unwrap();

    for (options, filename) in [
        ("--format=wav:double", "precision.wav"),
        ("--format=ogg:vorbis", "advanced.ogg"),
    ] {
        properties.disk_advanced = options.into();
        let plan = plain.plan(&properties, format, false).unwrap();
        render(&dir, &dir.join(filename), &plan).unwrap();
        files += 1;
    }
    properties.disk_advanced = "--format=flac:24bit".into();
    let plan = plain.plan(&properties, format, false).unwrap();
    assert_eq!(
        plan.resolved,
        Some(Format {
            container: Container::Flac,
            sample: Some(SampleFormat::Bits24)
        })
    );
    let advanced = render(&dir, &dir.join("advanced.flac"), &plan).unwrap();
    assert_eq!(&fs::read(advanced).unwrap()[..4], b"fLaC");

    properties.disk_advanced = "-d -W -f -o \"over ride.wav\"".into();
    let (plan, named) = plan_override(&properties, "", false).unwrap();
    let target = resolve_destination(&named, Some(&dir)).unwrap();
    let published = render(&dir, &target, &plan).unwrap();
    let original = fs::read(&published).unwrap();
    assert_eq!(&original[..4], b"RIFF");
    let error = render(&dir, &target, &plan).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&published).unwrap(), original);
    // No staging directory or sidecar file is left behind.
    assert_eq!(fs::read_dir(&dir).unwrap().count(), files + 3);
}

#[cfg(any(windows, unix))]
#[test]
fn offline_refuses_same_path_parent_replacement_at_publication() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("output");
    let moved = root.path().join("original");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("piece.csd");
    let reserved = Destination::new(&path).unwrap();
    let staged = OwnedStage::new(&reserved.path, |f| f.write_all(b"original")).unwrap();
    let stage_name = staged.path().file_name().unwrap().to_owned();
    // Windows cannot move the parent while the staged child is open.
    #[cfg(windows)]
    fs::rename(staged.path(), root.path().join("pinned")).unwrap();
    fs::rename(&folder, &moved).unwrap();
    fs::create_dir(&folder).unwrap();
    let foreign = folder.join(&stage_name);
    fs::write(&foreign, b"untouched").unwrap();
    let cancellation = Cancellation::default();
    let error = reserved.publish(staged, &cancellation).unwrap_err();
    assert!(error.to_string().contains("output directory changed"));
    assert!(cancellation.request());
    assert!(!path.exists());
    assert_eq!(fs::read(&foreign).unwrap(), b"untouched");
    #[cfg(unix)]
    assert_eq!(fs::read(moved.join(stage_name)).unwrap(), b"original");
    #[cfg(windows)]
    assert_eq!(fs::read(root.path().join("pinned")).unwrap(), b"original");
}

#[test]
fn offline_csd_never_publishes_or_cleans_a_substitute() {
    for cancel in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("piece.csd");
        let reserved = Destination::new(&path).unwrap();
        let staged = OwnedStage::new(&reserved.path, |f| f.write_all(b"original")).unwrap();
        let foreign = staged.path().to_owned();
        let moved = root.path().join("moved");
        fs::rename(&foreign, &moved).unwrap();
        fs::write(&foreign, b"other").unwrap();
        let cancellation = Cancellation::default();
        if cancel {
            assert!(cancellation.request());
        }
        assert!(reserved.publish(staged, &cancellation).is_err());
        assert!(!path.exists());
        assert_eq!(fs::read(&foreign).unwrap(), b"other");
        assert_eq!(fs::read(&moved).unwrap(), b"original");
    }
}
