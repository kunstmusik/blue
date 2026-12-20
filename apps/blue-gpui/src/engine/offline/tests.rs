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
