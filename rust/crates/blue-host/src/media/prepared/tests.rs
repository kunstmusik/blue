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
