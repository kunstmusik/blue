use super::*;
use crate::media::tests::Directory;
use std::{fs, sync::atomic::Ordering};

const RATE: u32 = 48_000;
const NAME: &str = "present sample.wav";

fn grant(root: &Directory) -> Options {
    Options {
        audio_root: Some(root.0.clone()),
        ..Options::default()
    }
}

// Match the 64-frame mono correction in Electron's live Mixer integration test.
fn mono() -> Vec<u8> {
    let mut bytes = b"RIFF\xa4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x80\0\0\0");
    for frame in 0..64i16 {
        bytes.extend((1000 + 32 * frame).to_le_bytes());
    }
    bytes
}

#[test]
fn missing_or_unsupported_selection_can_be_corrected_within_the_grant() {
    let root = Directory::new();
    let options = grant(&root);
    let path = root.0.join(NAME);
    assert!(prepare_mixer_sample(NAME, &options, RATE).is_err());
    for unsupported in [
        b"invalid".to_vec(),
        crate::audio_bin::stereo_take(),
        mono()[..44].to_vec(),
    ] {
        fs::write(&path, unsupported).unwrap();
        assert!(prepare_mixer_sample(NAME, &options, RATE).is_err());
    }
    fs::write(&path, mono()).unwrap();
    assert!(prepare_mixer_sample(NAME, &options, 44_100).is_err());
    let sample = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    sample.verify().unwrap();
    assert!(sample.matches_request(NAME, RATE));
    assert!(!sample.matches_request(NAME, RATE + 1));
    assert!(!sample.matches_request("./present sample.wav", RATE));
    let source = &sample.source;
    assert_eq!(source.recording.bytes, mono());
    assert!(matches!(source.reply, HostReply::Audio { frames: 64, .. }));
}

#[test]
fn changed_content_and_identical_replacement_do_not_refresh_an_old_capture() {
    let root = Directory::new();
    let options = grant(&root);
    let path = root.0.join(NAME);
    fs::write(&path, mono()).unwrap();
    let original = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    let mut changed = mono();
    changed[44] ^= 1;
    fs::write(&path, &changed).unwrap();
    assert!(original.verify().is_err());
    assert_eq!(original.source.recording.bytes, mono());
    let corrected = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    fs::rename(&path, root.0.join("old.wav")).unwrap();
    fs::write(&path, changed).unwrap();
    assert!(corrected.verify().is_err());
    prepare_mixer_sample(NAME, &options, RATE)
        .unwrap()
        .verify()
        .unwrap();
}

#[cfg(unix)]
#[test]
fn unlinking_the_captured_wave_cannot_recycle_its_identity() {
    use std::os::unix::fs::MetadataExt;
    let root = Directory::new();
    let path = root.0.join(NAME);
    fs::write(&path, mono()).unwrap();
    let captured = prepare_mixer_sample(NAME, &grant(&root), RATE).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(captured._retained.metadata().unwrap().nlink(), 0);
    fs::write(&path, mono()).unwrap();
    assert!(captured.verify().is_err());
}

#[test]
fn cancellation_and_revocation_apply_to_capture_and_recheck() {
    let root = Directory::new();
    fs::write(root.0.join(NAME), mono()).unwrap();
    let options = grant(&root);
    let sample = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    options.cancelled.store(true, Ordering::Release);
    assert!(matches!(sample.verify(), Err(EngineError::Cancelled)));
    assert!(matches!(
        prepare_mixer_sample(NAME, &options, RATE),
        Err(EngineError::Cancelled)
    ));

    let options = grant(&root);
    let sample = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    options.audio_revoked.store(true, Ordering::Release);
    assert!(sample.verify().is_err());
    assert!(prepare_mixer_sample(NAME, &options, RATE).is_err());
    let options = Options {
        timeout: Duration::ZERO,
        ..grant(&root)
    };
    assert!(matches!(
        prepare_mixer_sample(NAME, &options, RATE),
        Err(EngineError::Timeout(_))
    ));
}

#[test]
fn project_search_hints_do_not_authorize_files_or_allow_silent_retargeting() {
    let root = Directory::new();
    let media = root.0.join("media");
    fs::create_dir(&media).unwrap();
    fs::write(media.join(NAME), mono()).unwrap();
    let mut options = Options {
        project_dir: Some(root.0.clone()),
        ..Options::default()
    };
    assert!(prepare_mixer_sample(NAME, &options, RATE).is_err());
    options.audio_root = Some(media.clone());
    fs::write(root.0.join(NAME), mono()).unwrap();
    assert!(prepare_mixer_sample("../present sample.wav", &options, RATE).is_err());
    assert!(prepare_mixer_sample(root.0.join(NAME).to_str().unwrap(), &options, RATE).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.0.join(NAME), media.join("escape.wav")).unwrap();
        assert!(prepare_mixer_sample("escape.wav", &options, RATE).is_err());
    }
    fs::remove_file(root.0.join(NAME)).unwrap();
    options.audio_root = Some(root.0.clone());
    let sample = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    fs::write(root.0.join(NAME), mono()).unwrap();
    assert!(sample.verify().is_err());
}

#[test]
fn nonfinite_audio_and_oversized_files_are_refused_before_publication() {
    let root = Directory::new();
    let options = grant(&root);
    let path = root.0.join(NAME);
    let mut bytes = mono();
    bytes[20..22].copy_from_slice(&3u16.to_le_bytes());
    bytes[28..32].copy_from_slice(&(RATE * 4).to_le_bytes());
    bytes[32..34].copy_from_slice(&4u16.to_le_bytes());
    bytes[34..36].copy_from_slice(&32u16.to_le_bytes());
    bytes[44..].fill(0);
    fs::write(&path, &bytes).unwrap();
    prepare_mixer_sample(NAME, &options, RATE).unwrap();
    bytes[168..].copy_from_slice(&f32::NAN.to_le_bytes());
    fs::write(&path, bytes).unwrap();
    assert!(prepare_mixer_sample(NAME, &options, RATE).is_err());
    fs::File::create(&path)
        .unwrap()
        .set_len(super::super::MAX_FILE_BYTES + 1)
        .unwrap();
    assert!(matches!(
        prepare_mixer_sample(NAME, &options, RATE),
        Err(EngineError::UnsupportedCapability(_))
    ));
}

#[test]
fn float_validation_skips_metadata_and_checks_the_last_partial_chunk() {
    let root = Directory::new();
    let options = grant(&root);
    let path = root.0.join(NAME);
    let mut bytes = mono();
    bytes.truncate(36);
    bytes[20..22].copy_from_slice(&3u16.to_le_bytes());
    bytes[28..32].copy_from_slice(&(RATE * 8).to_le_bytes());
    bytes[32..34].copy_from_slice(&8u16.to_le_bytes());
    bytes[34..36].copy_from_slice(&64u16.to_le_bytes());
    bytes.extend(b"JUNK");
    bytes.extend(8u32.to_le_bytes());
    bytes.extend(f64::NAN.to_le_bytes());
    bytes.extend(b"data");
    let size = CHUNK_BYTES + 8;
    bytes.extend((size as u32).to_le_bytes());
    bytes.resize(bytes.len() + size, 0);
    let end = bytes.len() - 8;
    bytes[4..8].copy_from_slice(&(end as u32).to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    prepare_mixer_sample(NAME, &options, RATE).unwrap();
    bytes[end..].copy_from_slice(&f64::INFINITY.to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        prepare_mixer_sample(NAME, &options, RATE),
        Err(EngineError::InvalidInput(_))
    ));
}
