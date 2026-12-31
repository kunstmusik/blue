use super::*;
use crate::{Options, prepare_mixer_sample};
use std::{
    fs::{self, File},
    path::Path,
    sync::atomic::Ordering,
    time::Duration,
};

const RATE: u32 = 48_000;
const NAME: &str = "authored sample.wav";

fn capture() -> (Private, Options, PreparedMixerSample) {
    let mut root = Private::new().unwrap();
    let path = root.dir.join(NAME);
    // Odd-sized 8-bit data, arbitrary padding and a chunk containing a path.
    let mut source = b"RIFF4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    source.extend(RATE.to_le_bytes());
    source.extend(RATE.to_le_bytes());
    source.extend(b"\x01\0\x08\0JUNK\x04\0\0\0/tmpdata\x03\0\0\0\x01\x7f\xff\x11");
    fs::write(&path, source).unwrap();
    root.remember_recording(path.clone(), &File::open(&path).unwrap())
        .unwrap();
    let options = Options {
        // Private uses the conventional spelling for Csound. Capture the
        // native canonical grant just as the desktop folder picker does.
        audio_root: Some(root.dir.canonicalize().unwrap()),
        ..Options::default()
    };
    let sample = prepare_mixer_sample(NAME, &options, RATE).unwrap();
    (root, options, sample)
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

#[test]
fn only_the_canonical_payload_reaches_the_private_reader() {
    let (root, _, sample) = capture();
    let mut private = Private::new().unwrap();
    let staged = private
        .stage_mixer_sample(&sample, later(), || Ok(()))
        .unwrap();
    let path = Path::new(&staged);
    assert!(path.is_absolute());
    assert_eq!(
        path.parent().unwrap().canonicalize().unwrap(),
        private.dir.canonicalize().unwrap()
    );
    assert!(!staged.contains(NAME));
    let mut expected = fs::read(root.dir.join(NAME)).unwrap();
    expected[4..8].copy_from_slice(&40u32.to_le_bytes());
    expected.drain(36..48);
    expected[47] = 0;
    assert_eq!(fs::read(path).unwrap(), expected);
    let second = private
        .stage_mixer_sample(&sample, later(), || Ok(()))
        .unwrap();
    assert_ne!(staged, second);
    // With the original identity pinned, a Windows delete can leave the
    // name unavailable until the last handle closes. Move it aside instead.
    #[cfg(windows)]
    fs::rename(path, path.with_extension("original")).unwrap();
    #[cfg(unix)]
    fs::remove_file(path).unwrap();
    fs::write(path, b"replacement").unwrap();
    drop(private);
    assert!(!Path::new(&second).exists());
    assert_eq!(fs::read(path).unwrap(), b"replacement");
    fs::remove_file(path).unwrap();
    #[cfg(windows)]
    fs::remove_file(path.with_extension("original")).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
}

#[test]
fn stale_cancelled_revoked_and_expired_staging_leave_no_reader() {
    let (root, options, sample) = capture();
    let mut private = Private::new().unwrap();
    assert!(matches!(
        private.stage_mixer_sample(&sample, Instant::now(), || Ok(())),
        Err(EngineError::Timeout(_))
    ));
    options.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        private.stage_mixer_sample(&sample, later(), || Ok(())),
        Err(EngineError::Cancelled)
    ));
    let (_other, grant, revoked) = capture();
    grant.audio_revoked.store(true, Ordering::Release);
    assert!(
        private
            .stage_mixer_sample(&revoked, later(), || Ok(()))
            .is_err()
    );
    let (fresh, _, changed) = capture();
    fs::write(fresh.dir.join(NAME), b"changed").unwrap();
    assert!(
        private
            .stage_mixer_sample(&changed, later(), || Ok(()))
            .is_err()
    );
    assert_eq!(fs::read_dir(&private.dir).unwrap().count(), 0);
    assert!(root.dir.join(NAME).exists());
}

#[test]
fn staging_is_exclusive_and_bounded_across_a_performance() {
    let (_root, _, sample) = capture();
    let mut private = Private::new().unwrap();
    let existing = private.dir.join("s1.wav");
    fs::write(&existing, b"foreign").unwrap();
    assert!(
        private
            .stage_mixer_sample(&sample, later(), || Ok(()))
            .is_err()
    );
    assert_eq!(fs::read(&existing).unwrap(), b"foreign");
    fs::remove_file(existing).unwrap();
    private.mixer_samples.bytes = MAX_BYTES - sample.staging_budget();
    private
        .stage_mixer_sample(&sample, later(), || Ok(()))
        .unwrap();
    assert!(
        private
            .stage_mixer_sample(&sample, later(), || Ok(()))
            .is_err()
    );
    assert_eq!(private.track_copies.len(), 1);
    let mut other = Private::new().unwrap();
    for _ in 0..MAX_FILES {
        other
            .stage_mixer_sample(&sample, later(), || Ok(()))
            .unwrap();
    }
    assert!(
        other
            .stage_mixer_sample(&sample, later(), || Ok(()))
            .is_err()
    );
    assert_eq!(other.track_copies.len(), MAX_FILES);
}

#[test]
fn cancellation_during_staging_and_expired_final_checks_are_recoverable() {
    let (_root, _, sample) = capture();
    let mut private = Private::new().unwrap();
    let started = std::cell::Cell::new(false);
    let result = private.stage_mixer_sample(&sample, later(), || {
        if started.replace(true) {
            Err(EngineError::Cancelled)
        } else {
            Ok(())
        }
    });
    assert!(matches!(result, Err(EngineError::Cancelled)));
    assert!(private.track_copies.is_empty());
    assert_eq!(fs::read_dir(&private.dir).unwrap().count(), 0);
    assert!(matches!(
        sample.verify_until(Instant::now(), || Ok(())),
        Err(EngineError::Timeout(_))
    ));
    sample.verify_until(later(), || Ok(())).unwrap();
}
