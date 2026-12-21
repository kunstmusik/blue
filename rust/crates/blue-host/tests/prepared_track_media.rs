//! Real prepared Track playback via a paced null backend and signed PCM.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use blue_data::project::{CsdOptions, ProjectDocument};
use blue_host::{
    Options, TrackMediaPreparationError, compile_observed, compile_playback_observed,
    engine::{EngineConfig, EngineError, EngineSession, ScheduledTransport},
    prepare_track_media,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const RATE: u32 = 48_000;
const EXCERPT: &str = include_str!("../../../fixtures/scheduled-track-excerpt.blue");
const FIXTURE: &str = include_str!("../../../fixtures/scheduled-track-media.blue");

struct CaptureDirectory(PathBuf);

impl CaptureDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("blue-track-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn config(&self, capture: Option<&Path>) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = capture.map(Path::to_owned);
        config.paced_capture = capture.is_some();
        config
    }

    fn options(&self) -> Options {
        Options {
            audio_root: Some(self.0.canonicalize().unwrap()),
            ..Options::default()
        }
    }
}

impl Drop for CaptureDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn document(fixture: &str, mixer: bool) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let xml = if mixer {
        fixture.replace("<enabled>false</enabled>", "<enabled>true</enabled>")
    } else {
        fixture.into()
    };
    let loaded = doc.load_xml(&xml, "prepared-track.blue", "prepared-track");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn wave(polarity: i16) -> Vec<u8> {
    let data = RATE * 4;
    let mut bytes = vec![];
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    for word in [1_u16, 2] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for frame in 0..RATE {
        // Two distinct signed, aperiodic channel signals expose an incorrect
        // entry frame, channel swap, gain, silence or stale content.
        let left = ((frame * 73 + frame / 113) % 4711) as i16 - 2355;
        let right = ((frame * 149 + frame / 203) % 6427) as i16 - 3213;
        bytes.extend_from_slice(&(left * polarity).to_le_bytes());
        bytes.extend_from_slice(&(right * polarity).to_le_bytes());
    }
    bytes
}

fn stereo(path: &Path) -> Vec<[f64; 2]> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    bytes[16..]
        .chunks_exact(16)
        .map(|frame| {
            [
                f64::from_le_bytes(frame[..8].try_into().unwrap()),
                f64::from_le_bytes(frame[8..].try_into().unwrap()),
            ]
        })
        .collect()
}

#[test]
fn prepared_track_media_requires_authorized_recording() {
    let root = CaptureDirectory::new();
    fs::write(root.0.join("source.wav"), wave(1)).unwrap();
    let doc = document(FIXTURE, false);
    let mut expired = root.options();
    expired.timeout = Duration::ZERO;
    assert!(matches!(
        prepare_track_media(&doc, &expired),
        Err(TrackMediaPreparationError::Media(EngineError::Timeout(_)))
    ));
    assert!(matches!(
        prepare_track_media(&doc, &Options::default()),
        Err(TrackMediaPreparationError::Media(EngineError::InvalidInput(message))) if message.contains("Authorize")
    ));
    let options = root.options();
    let prepared = prepare_track_media(&doc, &options).unwrap();
    let ordinary = compile_playback_observed(&doc, &options, CsdOptions::default())
        .0
        .unwrap();
    assert_eq!(
        prepared.scope(),
        (
            ordinary.document.as_str(),
            ordinary.revision,
            ordinary.render_start
        )
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn prepared_track_media_matches_linked_pcm_and_rejects_same_size_replacement() {
    let root = CaptureDirectory::new();
    let source = root.0.join("source.wav");
    let initial = wave(1);
    let replaced = wave(-1);
    assert_eq!(replaced.len(), initial.len());
    fs::write(&source, &initial).unwrap();
    let doc = document(FIXTURE, true);
    let options = root.options();
    let prep = prepare_track_media(&doc, &options).unwrap();

    let path = root.0.join("prepared.pcm");
    fs::write(&source, &replaced).unwrap();
    assert!(matches!(
        EngineSession::start_track_media(root.config(Some(&path)), &prep, 1),
        Err(EngineError::InvalidInput(message)) if message.contains("changed during preparation")
    ));
    assert!(!path.exists(), "stale media reached a performance");

    fs::write(&source, &initial).unwrap();
    assert!(matches!(
        EngineSession::start_track_media(root.config(None), &prep, 2),
        Err(EngineError::UnsupportedCapability(reason)) if reason.contains("audio device")
    ));
    let reference_path = root.0.join("ordinary.pcm");
    let ordinary = compile_playback_observed(&doc, &options, CsdOptions::default())
        .0
        .unwrap();
    let mut reference =
        EngineSession::start_plan(root.config(Some(&reference_path)), &ordinary, 3).unwrap();
    assert_eq!(
        reference
            .wait_for_completion(Duration::from_secs(4))
            .unwrap()
            .csound_errors,
        Some(0),
    );
    reference.stop().unwrap();

    let mut session = EngineSession::start_track_media(root.config(Some(&path)), &prep, 4).unwrap();
    let launch = session.launch_name().to_owned();
    // The admitted revision's immutable copy remains authoritative even if
    // the source changes while the engine is consuming its PCM.
    fs::write(&source, &replaced).unwrap();
    // Wait beyond the .375 s performance before the first read so the
    // engine has already rendered idle blocks in its warm parked state.
    std::thread::sleep(Duration::from_millis(620));
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Completed);
    assert_eq!(state.beat, 1.625);
    assert_eq!(state.run_token, 2);
    assert_eq!(state.frame - state.origin_frame, 17_984);
    std::thread::sleep(Duration::from_millis(100));
    let later = session.scheduled_state().unwrap();
    assert_eq!(later.transport, ScheduledTransport::Completed);
    assert_eq!(later.frame, state.frame);
    assert_eq!(later.beat, state.beat);
    session.stop().unwrap();

    let expected = stereo(&reference_path);
    let captured = stereo(&path);
    let actual = &captured[state.origin_frame as usize..];
    let end = (f64::from(RATE) * 0.375) as usize;
    // The native mixer keeps its normal tail after the reader releases.
    assert!(actual.len() >= end - 64, "{}", actual.len());
    let aligned = 128..end - 128;
    let residual = actual[aligned.clone()]
        .iter()
        .zip(&expected[aligned])
        .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
        .fold(0., f64::max);
    assert!(residual < 1e-9, "linked prepared PCM error {residual}");
    assert!(
        actual[256..1024]
            .iter()
            .any(|frame| frame[0].abs() > 0.03 && frame[1].abs() > 0.03)
    );
    assert!(
        actual
            .iter()
            .skip(end + 64)
            .flatten()
            .all(|sample| sample.abs() < 1e-12)
    );

    fs::write(&source, &initial).unwrap();
    let replay_path = root.0.join("replay.pcm");
    let cancelled = root.config(Some(&replay_path));
    cancelled
        .cancelled
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(matches!(
        EngineSession::start_track_media(cancelled, &prep, 5),
        Err(EngineError::Cancelled)
    ));
    let replay =
        EngineSession::start_track_media(root.config(Some(&replay_path)), &prep, 6).unwrap();
    assert_ne!(replay.launch_name(), launch);
    replay.stop().unwrap();
    assert_eq!(fs::read(source).unwrap(), initial);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn prepared_excerpt_matches_linked_disk_pcm_and_stops_at_source_end() {
    let root = CaptureDirectory::new();
    let source = wave(1);
    fs::write(root.0.join("source.wav"), &source).unwrap();
    let doc = document(EXCERPT, true);
    let options = root.options();
    let prepared = prepare_track_media(&doc, &options).unwrap();
    let ordinary = compile_playback_observed(&doc, &options, CsdOptions::default())
        .0
        .unwrap();
    assert!(prepared.matches_plan(&ordinary));

    let offline = compile_observed(&doc, true, &options).0.unwrap();
    let input = root.0.join("linked.csd");
    let output = root.0.join("linked.raw");
    fs::write(&input, offline).unwrap();
    let result = Command::new(root.config(None).executable)
        .current_dir(&root.0)
        .args(["--run-csound", "--", "-h", "-s", "-o"])
        .arg(&output)
        .arg(input)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let disk = fs::read(output).unwrap();
    let path = root.0.join("excerpt.pcm");
    let mut session =
        EngineSession::start_track_media(root.config(Some(&path)), &prepared, 1).unwrap();
    // Let the selected range finish, including its silence after source end.
    std::thread::sleep(Duration::from_millis(500));
    let state = session.scheduled_state().unwrap();
    assert_eq!(state.transport, ScheduledTransport::Completed);
    assert_eq!(state.beat, 1.625);
    assert_eq!(state.frame - state.origin_frame, 17_984);
    session.stop().unwrap();
    let blocks = stereo(&path);
    let captured = &blocks[state.origin_frame as usize..];
    // 0.125 s source start plus the 0.25 s timeline entry. The source
    // is active after 0.628 s, so continued reading would be audible.
    let start = 18_000;
    let end = 30_144;
    let frames = end - start;
    assert!(captured.len() >= 17_984);
    for (frame, channels) in captured[..frames].iter().enumerate() {
        for (channel, actual) in channels.iter().enumerate() {
            let source_offset = 44 + (start + frame) * 4 + channel * 2;
            let disk_offset = frame * 4 + channel * 2;
            let signal =
                i16::from_le_bytes(source[source_offset..source_offset + 2].try_into().unwrap());
            let linked = i16::from_le_bytes(disk[disk_offset..disk_offset + 2].try_into().unwrap());
            assert_eq!(
                *actual,
                f64::from(signal) / 32768.,
                "frame {frame}, channel {channel}"
            );
            assert_eq!(
                linked, signal,
                "linked disk frame {frame}, channel {channel}"
            );
        }
    }
    assert!(
        captured[frames..]
            .iter()
            .flatten()
            .all(|&sample| sample == 0.)
    );
    let disk_end = 17_984 * 4;
    // The stock gate advances a ramp in seconds and can round the
    // endpoint by one frame. Compare every common audible frame above.
    assert!(
        disk[(frames + 1) * 4..disk_end]
            .iter()
            .all(|&byte| byte == 0)
    );
}
