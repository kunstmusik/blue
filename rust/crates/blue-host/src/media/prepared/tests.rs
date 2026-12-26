use super::*;

#[test]
fn quotas_cover_total_retained_and_decoded_media() {
    let mut budget = Budget::default();
    assert!(budget.retain(MAX_FILE_BYTES + 1).is_err());
    budget.retain(MAX_FILE_BYTES).unwrap();
    budget.retain(MAX_FILE_BYTES).unwrap();
    assert!(budget.retain(1).is_err());
    assert_eq!(budget.retained, MAX_RETAINED_BYTES);

    budget.admit_reader(MAX_READER_SAMPLES / 2, 2).unwrap();
    assert!(budget.admit_reader(1, 1).is_err());
    assert!(budget.admit_reader(u64::MAX, 2).is_err());
    assert_eq!(budget.reader_samples, MAX_READER_SAMPLES);
}

#[test]
fn cancellation_is_checked_before_grant_or_worker_access() {
    let document = ProjectDocument::default();
    let options = Options::default();
    options.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        prepare_track_media_with_engine(&document, &options, Path::new("no-engine")),
        Err(TrackMediaPreparationError::Media(EngineError::Cancelled))
    ));
}

#[test]
fn captured_bin_rejects_replacement_even_with_matching_bytes_and_times() {
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "blue-capture-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let path = root.join("take.wav");
    let replacement = root.join("replacement.wav");
    let bytes = crate::audio_bin::stereo_take();
    fs::write(&path, &bytes).unwrap();
    let options = Options {
        audio_root: Some(root.clone()),
        ..Default::default()
    };
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../tests/fixtures/audio-bin.blue"),
            "take.blue",
            "test"
        )
        .ok
    );
    let capture = || {
        prepare_launcher(&doc, false, &options)
            .unwrap()
            .2
            .unwrap()
            .recording
    };
    let original = capture();
    let (file, before) = open_source(&path, &mut || Ok(())).unwrap();
    let metadata = file.metadata().unwrap();
    fs::write(&replacement, &bytes).unwrap();
    let times = fs::FileTimes::new().set_modified(metadata.modified().unwrap());
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::FileTimesExt;
        times.set_created(metadata.created().unwrap())
    };
    fs::OpenOptions::new()
        .write(true)
        .open(&replacement)
        .unwrap()
        .set_times(times)
        .unwrap();
    fs::rename(&path, root.join("old.wav")).unwrap();
    fs::rename(&replacement, &path).unwrap();
    #[cfg(windows)]
    assert_eq!(
        fs::metadata(&path).unwrap().created().unwrap(),
        metadata.created().unwrap()
    );
    assert_eq!(
        fs::metadata(&path).unwrap().modified().unwrap(),
        metadata.modified().unwrap()
    );
    assert!(verify_open_source(&path, &before, &file).is_err());
    assert!(original.verify_sources(|| Ok(())).is_err());
    capture().verify_sources(|| Ok(())).unwrap();
    drop((file, before, original));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn source_capture_and_reverification_check_cancellation_before_open() {
    let dir = crate::media::tests::Directory::new();
    let file = dir.0.join("take.wav");
    fs::write(&file, crate::audio_bin::stereo_take()).unwrap();
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let search = Search::new(&options).unwrap();
    let mut sources = BTreeMap::new();
    let mut budget = Budget::default();
    let mut calls = 0;
    let mut cancel_after_lookup = || {
        calls += 1;
        if calls == 2 {
            Err(EngineError::Cancelled)
        } else {
            Ok(())
        }
    };
    assert!(matches!(
        observe_source(
            &search,
            "take.wav".into(),
            &mut sources,
            &mut budget,
            &mut cancel_after_lookup
        ),
        Err(EngineError::Cancelled)
    ));
    assert_eq!(budget.retained, 0);
    observe_source(
        &search,
        "take.wav".into(),
        &mut sources,
        &mut budget,
        &mut || Ok(()),
    )
    .unwrap();
    assert!(matches!(
        verify_sources(&search, &sources, &mut || Err(EngineError::Cancelled)),
        Err(EngineError::Cancelled)
    ));
}
