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
const EXCERPT: &str = include_str!("../../../../fixtures/scheduled-track-excerpt.blue");
const FIXTURE: &str = include_str!("../../../../fixtures/scheduled-track-media.blue");

struct CaptureDirectory(PathBuf);

impl CaptureDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // Parallel cases can observe the same clock tick.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "blue-track-{}-{nonce}-{serial}",
            std::process::id()
        ));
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
fn prepared_track_media_supports_multiple_tracks_with_mixed_channels() {
    let xml = r#"<blueData version="2.10.1">
  <projectProperties>
    <sampleRate>48000</sampleRate><ksmps>64</ksmps><channels>2</channels>
    <useZeroDbFS>true</useZeroDbFS><zeroDbFS>1</zeroDbFS>
  </projectProperties>
  <renderStartTime>0</renderStartTime><renderEndTime>1</renderEndTime>
  <arrangement/>
  <mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">
    <enabled>true</enabled>
    <channelListGroups>
      <channelList listName="Tracks" association="g1">
        <channel association="t-mono"><name>Mono</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="t-stereo"><name>Stereo</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
      </channelList>
    </channelListGroups>
    <channel><name>Master</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
  </mixer>
  <score trackLayerMuteSoloMode="audio">
    <trackLayerGroup name="Tracks" uniqueId="g1">
      <tracks>
        <track name="Mono" uniqueId="t-mono">
          <audioClip><name>M1</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>0</startTime><duration>0.5</duration><looping>false</looping></audioClip>
        </track>
        <track name="Stereo" uniqueId="t-stereo">
          <audioClip><name>S1</name><audioFile>stereo.wav</audioFile><numChannels>2</numChannels><startTime>0.25</startTime><duration>0.5</duration><looping>false</looping></audioClip>
        </track>
      </tracks>
    </trackLayerGroup>
  </score>
</blueData>"#;
    let root = CaptureDirectory::new();
    let stereo = wave(1);
    fs::write(root.0.join("stereo.wav"), &stereo).unwrap();
    // Build a valid 1-channel PCM16 WAV for mono.wav.
    let mut mono = Vec::new();
    let data = RATE * 2;
    mono.extend_from_slice(b"RIFF");
    mono.extend_from_slice(&(36 + data).to_le_bytes());
    mono.extend_from_slice(b"WAVEfmt ");
    mono.extend_from_slice(&16_u32.to_le_bytes());
    mono.extend_from_slice(&1_u16.to_le_bytes());
    mono.extend_from_slice(&1_u16.to_le_bytes());
    mono.extend_from_slice(&RATE.to_le_bytes());
    mono.extend_from_slice(&(RATE * 2).to_le_bytes());
    mono.extend_from_slice(&2_u16.to_le_bytes());
    mono.extend_from_slice(&16_u16.to_le_bytes());
    mono.extend_from_slice(b"data");
    mono.extend_from_slice(&data.to_le_bytes());
    for frame in 0..RATE {
        let sample = ((frame * 73) % 4711) as i16 - 2355;
        mono.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(root.0.join("mono.wav"), &mono).unwrap();
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "multi.blue", "multi");
    assert!(report.ok, "{report:?}");
    let prepared = prepare_track_media(&doc, &root.options()).unwrap();
    let plan = doc
        .prepare_track_score(&mut |request| match request {
            blue_data::project::HostRequest::Audio { path } if path == "mono.wav" => {
                Ok(blue_data::project::HostReply::Audio {
                    path: root
                        .0
                        .join("mono.wav")
                        .canonicalize()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    channels: 1,
                    sample_rate: RATE,
                    frames: u64::from(RATE),
                })
            }
            blue_data::project::HostRequest::Audio { path } if path == "stereo.wav" => {
                Ok(blue_data::project::HostReply::Audio {
                    path: root
                        .0
                        .join("stereo.wav")
                        .canonicalize()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    channels: 2,
                    sample_rate: RATE,
                    frames: u64::from(RATE),
                })
            }
            other => panic!("unexpected: {other:?}"),
        })
        .unwrap();
    assert_eq!(plan.events.len(), 2);
    assert_ne!(plan.events[0].track_key, plan.events[1].track_key);
    assert_ne!(plan.events[0].media_id, plan.events[1].media_id);
    assert!(
        plan.startup
            .csd_text
            .contains(";@blue-shared-prepared-readers 1 2")
    );
    assert_eq!(prepared.scope().1, doc.revision());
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn overlapping_scheduled_stretches_match_score_pcm_and_reprepare_replaced_source() {
    use blue_host::prepare_track_media_with_engine;
    use std::time::Instant;

    let root = CaptureDirectory::new();
    let source = root.0.join("source.wav");
    let initial = wave(1);
    let replacement = wave(-1);
    assert_eq!(initial.len(), replacement.len());
    fs::write(&source, &initial).unwrap();

    // The Sync placements use the same excerpt and derived file, but start at
    // different positions. Re-Pitch needs a distinct derivative of those bytes.
    let clip = |name: &str, mode: &str, start: f64| {
        format!(
            r#"<audioClip><name>{name}</name><audioFile>source.wav</audioFile><numChannels>2</numChannels>
               <fileStart>0.125</fileStart><startTime>{start}</startTime><duration>0.8</duration>
               <audioTiming version="1" mode="{mode}" endSeconds="0.525" sourceBpm="120"/>
             </audioClip>"#
        )
    };
    let (head, rest) = EXCERPT.split_once("<tracks>").unwrap();
    let (_, tail) = rest.split_once("</tracks>").unwrap();
    let fixture = format!(
        r#"{head}<tracks>
             <track name="Signal" uniqueId="media-track">{}{}{}</track>
           </tracks>{tail}"#,
        // A clip may have moved left of an earlier sibling in XML order.
        clip("Sync second", "sync", 0.4),
        clip("Sync first", "sync", 0.2),
        clip("Re-Pitch", "repitch", 0.6),
    )
    .replace(
        "<score trackLayerMuteSoloMode=\"audio\">",
        r#"<score trackLayerMuteSoloMode="audio">
           <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="60"/></tempoMap></timeContext>"#,
    )
    .replace("<renderStartTime>1.25</renderStartTime>", "<renderStartTime>0</renderStartTime>")
    .replace("<renderEndTime>1.625</renderEndTime>", "<renderEndTime>1.6</renderEndTime>");
    let doc = document(&fixture, false);
    let options = root.options();
    let engine = root.config(None).executable;
    let media = prepare_track_media_with_engine(&doc, &options, &engine).unwrap();
    let ordinary = compile_playback_observed(&doc, &options, CsdOptions::default())
        .0
        .unwrap();
    let reference_path = root.0.join("stretch-reference.pcm");
    let mut reference =
        EngineSession::start_plan(root.config(Some(&reference_path)), &ordinary, 41).unwrap();
    assert_eq!(
        reference
            .wait_for_completion(Duration::from_secs(4))
            .unwrap()
            .csound_errors,
        Some(0)
    );
    reference.stop().unwrap();
    let reference = stereo(&reference_path);

    let collect = |mut session: EngineSession, path: &Path| {
        let private = env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(&session.launch_name()[..25]);
        let copies = fs::read_dir(&private)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "wav")
            })
            .count();
        assert_eq!(copies, 2, "one staged derivative per mode, not per cursor");
        let deadline = Instant::now() + Duration::from_secs(4);
        let completed = loop {
            let state = session.scheduled_state().unwrap();
            if state.transport == ScheduledTransport::Completed {
                break state;
            }
            assert!(
                Instant::now() < deadline,
                "timed out while waiting for prepared Score"
            );
            std::thread::sleep(Duration::from_millis(25));
        };
        assert_eq!(completed.run_token, 2);
        assert_eq!(completed.requested_revision, doc.revision());
        assert_eq!(completed.applied_revision, doc.revision());
        assert_eq!(completed.beat, 1.6);
        assert_eq!(completed.frame - completed.origin_frame, 76_800);
        assert!(
            private.is_dir(),
            "reader files must outlive transport completion"
        );
        session.stop().unwrap();
        assert!(!private.exists(), "reaped engine left private recordings");
        let frames = stereo(path);
        frames[completed.origin_frame as usize..completed.frame as usize].to_vec()
    };

    let capture_path = root.0.join("scheduled-stretch.pcm");
    let session =
        EngineSession::start_track_media(root.config(Some(&capture_path)), &media, 42).unwrap();
    let launch = session.launch_name().to_owned();
    fs::write(&source, &replacement).unwrap();
    let first = collect(session, &capture_path);

    let relative_residual = |actual: &[[f64; 2]], expected: &[[f64; 2]], sign: f64| {
        let scale = expected
            .iter()
            .flatten()
            .map(|sample| sample * sample)
            .sum::<f64>();
        assert!(
            scale / (expected.len() * 2) as f64 > 1e-6,
            "expected audible samples"
        );
        let residual = actual
            .iter()
            .flatten()
            .zip(expected.iter().flatten())
            .map(|(a, b)| (a - sign * b).powi(2))
            .sum::<f64>();
        (residual / scale).sqrt()
    };
    let frames = |from, to| (f64::from(RATE) * from) as usize..(f64::from(RATE) * to) as usize;
    for (description, range) in [
        ("single Sync", frames(0.28, 0.36)),
        ("overlapping Sync readers", frames(0.46, 0.56)),
        ("both Sync readers and Re-Pitch", frames(0.72, 0.90)),
        ("Re-Pitch alone", frames(1.24, 1.34)),
    ] {
        let error = relative_residual(&first[range.clone()], &reference[range], 1.);
        assert!(error < 0.005, "{description}: relative PCM error {error}");
    }
    for range in [frames(0.04, 0.16), frames(1.45, 1.58)] {
        assert!(
            first[range]
                .iter()
                .flatten()
                .all(|sample| sample.abs() < 1e-12)
        );
    }

    let stale_path = root.0.join("stale-stretch.pcm");
    assert!(matches!(
        EngineSession::start_track_media(root.config(Some(&stale_path)), &media, 43),
        Err(EngineError::InvalidInput(message)) if message.contains("changed during preparation")
    ));
    assert!(
        !stale_path.exists(),
        "stale preparation reached a performance"
    );

    let refreshed = prepare_track_media_with_engine(&doc, &options, &engine).unwrap();
    let replay_path = root.0.join("replayed-stretch.pcm");
    let replay =
        EngineSession::start_track_media(root.config(Some(&replay_path)), &refreshed, 44).unwrap();
    assert_ne!(replay.launch_name(), launch);
    let second = collect(replay, &replay_path);
    let range = frames(1.24, 1.34);
    let error = relative_residual(&second[range.clone()], &first[range], -1.);
    assert!(
        error < 0.005,
        "new Re-Pitch reader did not use the replacement recording: {error}"
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn overlapping_original_readers_sum_under_small_tempo_steps_and_ramps() {
    let root = CaptureDirectory::new();
    fs::write(root.0.join("source.wav"), wave(1)).unwrap();
    let clip = |start: f64| {
        format!(
            r#"<audioClip><name>Original</name><audioFile>source.wav</audioFile><numChannels>2</numChannels>
            <fileStart>0.125</fileStart><startTime>{start}</startTime><subjectiveDuration type="SECONDS"><totalSeconds>0.4</totalSeconds></subjectiveDuration>
            <audioTiming version="1" mode="original" endSeconds="0.525"/>
            </audioClip>"#
        )
    };
    let (head, rest) = EXCERPT.split_once("<tracks>").unwrap();
    let (_, tail) = rest.split_once("</tracks>").unwrap();
    for curve in ["CONSTANT", "LINEAR"] {
        let render = |clips: &str, name: &str| {
            let fixture = format!(r#"{head}<tracks><track name="Signal" uniqueId="media-track">{clips}</track></tracks>{tail}"#)
                .replace("<score trackLayerMuteSoloMode=\"audio\">", &format!(r#"<score trackLayerMuteSoloMode="audio"><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="60" curve="{curve}"/><tempoPoint beat="0.45" tempo="60.01"/></tempoMap></timeContext>"#))
                .replace("<renderStartTime>1.25</renderStartTime>", "<renderStartTime>0</renderStartTime>")
                .replace("<renderEndTime>1.625</renderEndTime>", "<renderEndTime>1.2</renderEndTime>");
            let doc = document(&fixture, false);
            let plan = compile_playback_observed(&doc, &root.options(), CsdOptions::default())
                .0
                .unwrap();
            if name == "both" {
                let offline = compile_observed(&doc, true, &root.options()).0.unwrap();
                let tempo: Vec<f64> = offline
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("t "))
                    .expect("offline score must contain a tempo statement")
                    .split_whitespace()
                    .map(|token| token.parse().expect("numeric tempo point"))
                    .collect();
                // A step repeats the beat with the prior value; a ramp does not.
                // The final point holds the last tempo through the render boundary.
                let expected: &[f64] = if curve == "CONSTANT" {
                    &[0., 60., 0.45, 60., 0.45, 60.01, 1.2, 60.01]
                } else {
                    &[0., 60., 0.45, 60.01, 1.2, 60.01]
                };
                assert_eq!(tempo, expected, "{curve}: emitted tempo map");
                let input = root.0.join(format!("{curve}-offline.csd"));
                let output = root.0.join(format!("{curve}-offline.raw"));
                fs::write(&input, offline).unwrap();
                let result = Command::new(root.config(None).executable)
                    .current_dir(&root.0)
                    .args(["--run-csound", "--", "-h", "-s", "-o"])
                    .arg(&output)
                    .arg(&input)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            let path = root.0.join(format!("{curve}-{name}.pcm"));
            let mut session =
                EngineSession::start_plan(root.config(Some(&path)), &plan, 1).unwrap();
            assert_eq!(
                session
                    .wait_for_completion(Duration::from_secs(4))
                    .unwrap()
                    .csound_errors,
                Some(0)
            );
            session.stop().unwrap();
            stereo(&path)
        };
        let first = clip(0.2);
        let second = clip(0.4);
        let a = render(&first, "first");
        let b = render(&second, "second");
        let both = render(&format!("{first}{second}"), "both");
        let range = (RATE as f64 * 0.48) as usize..(RATE as f64 * 0.56) as usize;
        let disk = fs::read(root.0.join(format!("{curve}-offline.raw"))).unwrap();
        for voice in [&a, &b] {
            let energy: f64 = voice[range.clone()]
                .iter()
                .flatten()
                .map(|sample| sample * sample)
                .sum();
            assert!(energy > 1e-4, "{curve}: each reader must be audible");
        }
        for silence in [0.04..0.16, 0.9..1.0] {
            let frames =
                (RATE as f64 * silence.start) as usize..(RATE as f64 * silence.end) as usize;
            assert!(
                both[frames]
                    .iter()
                    .flatten()
                    .all(|sample| sample.abs() < 1e-12),
                "{curve}: expected silence"
            );
        }
        let mut energy = 0.;
        let mut error = 0.;
        let mut disk_error = 0.;
        for i in range {
            for channel in 0..2 {
                let expected = a[i][channel] + b[i][channel];
                energy += expected * expected;
                error += (both[i][channel] - expected).powi(2);
                let offset = i * 4 + channel * 2;
                let disk_sample = i16::from_le_bytes(disk[offset..offset + 2].try_into().unwrap());
                disk_error += (both[i][channel] - f64::from(disk_sample) / 32768.).powi(2);
            }
        }
        assert!(
            energy > 1e-4,
            "{curve}: expected audible overlapping samples"
        );
        assert!(
            (disk_error / energy).sqrt() < 0.005,
            "{curve}: offline PCM mismatch"
        );
        assert!(
            (error / energy).sqrt() < 0.005,
            "{curve}: overlapping readers differ from the independent sum"
        );
    }
}

const TWO_TRACKS: &str = include_str!("../../../../fixtures/scheduled-two-track-stretch.blue");
const FRAMES: usize = 76_800;

fn two_track_disk(root: &CaptureDirectory, doc: &ProjectDocument, name: &str) -> Vec<[f64; 2]> {
    let offline = compile_observed(doc, true, &root.options()).0.unwrap();
    let csd = root.0.join(format!("{name}.csd"));
    let path = root.0.join(format!("{name}.raw"));
    fs::write(&csd, offline).unwrap();
    let result = Command::new(root.config(None).executable)
        .current_dir(&root.0)
        .args(["--run-csound", "--", "--format=raw:double", "-o"])
        .arg(&path)
        .arg(&csd)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len() % 16, 0);
    let audio: Vec<_> = bytes
        .chunks_exact(16)
        .map(|pair| {
            [0, 8].map(|offset| f64::from_le_bytes(pair[offset..offset + 8].try_into().unwrap()))
        })
        .collect();
    // The offline end instrument may write a silent release after the render range.
    assert!(audio[FRAMES..].iter().flatten().all(|v| v.abs() < 1e-12));
    audio[..FRAMES].to_vec()
}

fn two_track_capture(root: &CaptureDirectory, doc: &ProjectDocument, name: &str) -> Vec<[f64; 2]> {
    let config = root.config(None);
    let options = root.options();
    let plan = compile_playback_observed(doc, &options, CsdOptions::default())
        .0
        .unwrap();
    let media =
        blue_host::prepare_track_media_for_plan(doc, &options, Some(&config.executable), &plan)
            .unwrap();
    let path = root.0.join(format!("{name}.pcm"));
    let mut run =
        EngineSession::start_track_media_with_plan(root.config(Some(&path)), &media, &plan, 1)
            .unwrap();
    let private = env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(&run.launch_name()[..25]);
    let copies = fs::read_dir(&private)
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "wav")
        })
        .count();
    assert_eq!(copies, 2);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let done = loop {
        let state = run.scheduled_state().unwrap();
        if state.transport == ScheduledTransport::Completed {
            break state;
        }
        assert!(std::time::Instant::now() < deadline, "{state:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(done.frame - done.origin_frame, FRAMES as u64);
    assert!(private.is_dir());
    run.stop().unwrap();
    assert!(!private.exists());
    stereo(&path)[done.origin_frame as usize..done.frame as usize].to_vec()
}

fn check_two_track_pcm(label: &str, actual: &[[f64; 2]], expected: &[[f64; 2]]) {
    // Both paths use double precision. Compare the entire span with no shift or
    // gain fit. The tolerances are below one 16-bit source step and allow DSP roundoff.
    assert_eq!((actual.len(), expected.len()), (FRAMES, FRAMES));
    for lane in 0..2 {
        let mut peak = 0f64;
        let mut energy = 0.;
        for (a, b) in actual.iter().zip(expected) {
            let error = (a[lane] - b[lane]).abs();
            peak = peak.max(error);
            energy += error * error;
        }
        let rms = (energy / FRAMES as f64).sqrt();
        eprintln!("{label} lane {lane}: peak {peak:e}, rms {rms:e}");
        assert!(peak < 1e-5 && rms < 1e-6);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn two_track_stretch_sum_matches_independently_gated_offline_pcm() {
    let root = CaptureDirectory::new();
    fs::write(root.0.join("source.wav"), wave(1)).unwrap();
    let capture = |name, muted: &str| {
        let xml = TWO_TRACKS.replace(
            &format!(r#"<channel association="{muted}">"#),
            &format!(r#"<channel association="{muted}"><muted>true</muted>"#),
        );
        let doc = document(&xml, false);
        let disk = two_track_disk(&root, &doc, name);
        let pcm = two_track_capture(&root, &doc, name);
        check_two_track_pcm(name, &pcm, &disk);
        pcm
    };
    let combined = capture("combined", "");
    let first = capture("first", "other-track");
    let second = capture("second", "media-track");
    let sum: Vec<_> = first
        .iter()
        .zip(&second)
        .map(|(a, b)| [a[0] + b[0], a[1] + b[1]])
        .collect();
    check_two_track_pcm("sum", &combined, &sum);
    for (signal, start, end) in [(&first, 9600, 67200), (&second, 19200, 57600)] {
        assert!(
            signal[..start]
                .iter()
                .chain(&signal[end..])
                .flatten()
                .all(|v| v.abs() < 1e-12)
        );
        for lane in 0..2 {
            assert!(
                signal[34_560..43_200]
                    .iter()
                    .any(|frame| frame[lane].abs() > 0.01)
            );
        }
    }
}

#[test]
fn two_track_plan_shares_only_derivatives_and_bounds_placements_before_io() {
    let prepare = |xml: &str| {
        let mut calls = 0;
        let plan = document(xml, false)
            .prepare_track_score(&mut |_| {
                calls += 1;
                Ok(blue_data::project::HostReply::Audio {
                    path: "/verified/source.wav".into(),
                    channels: 2,
                    sample_rate: RATE,
                    frames: u64::from(RATE),
                })
            })
            .unwrap();
        assert_eq!(calls, 1);
        plan.events
    };
    let events = prepare(TWO_TRACKS);
    let [sync, other, repitch] = events.as_slice() else {
        panic!("expected three placements")
    };
    assert_eq!(
        [sync.start_beat, other.start_beat, repitch.start_beat],
        [0.2, 0.4, 0.6]
    );
    assert_eq!(
        [sync.source_order, other.source_order, repitch.source_order],
        [1, 2, 0]
    );
    assert_ne!(sync.track_key, other.track_key);
    assert_eq!(sync.track_key, repitch.track_key);
    assert_eq!(sync.media_id, other.media_id);
    assert_ne!(sync.media_id, repitch.media_id);
    assert_eq!(sync.stretch, other.stretch);
    assert_ne!(sync.stretch, repitch.stretch);
    assert!(
        events
            .iter()
            .all(|e| e.stretch.as_ref().unwrap().output_frames == 38_400)
    );
    let (head, last) = TWO_TRACKS.rsplit_once("<audioClip>").unwrap();
    let (body, tail) = last.split_once("</audioClip>").unwrap();
    let expanded = |count| {
        format!(
            "{head}{}{tail}",
            format!("<audioClip>{body}</audioClip>").repeat(count)
        )
    };
    let full = prepare(&expanded(62));
    assert_eq!(full.len(), 64);
    assert_eq!(
        full.iter()
            .map(|e| e.key)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        64
    );
    assert_eq!(
        full.iter()
            .map(|e| e.media_id)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        2
    );
    assert!(
        document(&expanded(63), false)
            .prepare_track_score(&mut |_| panic!("over capacity"))
            .unwrap_err()
            .message
            .contains("1–64")
    );
}

#[test]
fn two_track_tempo_variation_is_checked_per_pass_offline_and_per_profile_for_scheduling() {
    let root = CaptureDirectory::new();
    fs::write(root.0.join("source.wav"), wave(1)).unwrap();
    for (curve, at, accepted) in [
        ("CONSTANT", 0.45, false),
        ("LINEAR", 0.45, false),
        ("CONSTANT", 0.2, true),
        ("CONSTANT", 1.4, true),
        ("CONSTANT", 1.5, true),
    ] {
        let xml = TWO_TRACKS.replace("CONSTANT", curve).replace(
            "</tempoMap>",
            &format!(r#"<tempoPoint beat="{at}" tempo="60.01"/></tempoMap>"#),
        );
        let doc = document(&xml, false);
        let err = doc
            .prepare_track_score(&mut |_| panic!("unsupported clock"))
            .unwrap_err();
        assert!(err.message.contains("steps and ramps"), "{err}");
        let offline = compile_observed(&doc, true, &root.options()).0;
        if accepted {
            let csd = offline.unwrap();
            assert!(csd.contains("mincer") && csd.contains("aReadFraction"));
        } else {
            let err = offline.unwrap_err();
            assert!(err.to_string().contains("constant project tempo"), "{err}");
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn two_track_second_worker_failure_cancellation_and_replacement_retire_both_derivatives() {
    use blue_host::prepare_track_media_with_engine;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::atomic::Ordering;
    let root = CaptureDirectory::new();
    let source = root.0.join("source.wav");
    fs::write(&source, wave(1)).unwrap();
    fs::write(root.0.join("new.wav"), wave(-1)).unwrap();
    let doc = document(TWO_TRACKS, false);
    let engine = root.config(None).executable;
    symlink(&engine, root.0.join("engine")).unwrap();
    // Forward the first job to the real renderer. The second records its
    // private directory before triggering the chosen interruption.
    let wrapper = root.0.join("worker");
    let log = root.0.join("stages");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
set -eu
dir=${0%/*}
if test -f "$dir/stages"; then
    pwd >> "$dir/stages"
    case "$(cat "$dir/action")" in
      fail) exit 17 ;;
      cancel) exec /bin/sleep 20 ;;
      replace) mv "$dir/new.wav" "$dir/source.wav" ;;
    esac
else
    pwd > "$dir/stages"
fi
exec "$dir/engine" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    for action in ["fail", "cancel", "replace"] {
        fs::write(root.0.join("action"), action).unwrap();
        let options = root.options();
        let result = std::thread::scope(|scope| {
            let worker = scope.spawn(|| prepare_track_media_with_engine(&doc, &options, &wrapper));
            if action == "cancel" {
                while !worker.is_finished() {
                    if fs::read_to_string(&log).is_ok_and(|text| text.lines().count() == 2) {
                        options.cancelled.store(true, Ordering::Release);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            worker.join().unwrap()
        });
        match (action, result) {
            ("fail", Err(TrackMediaPreparationError::Media(EngineError::Performance(_))))
            | ("cancel", Err(TrackMediaPreparationError::Media(EngineError::Cancelled))) => (),
            (
                "replace",
                Err(TrackMediaPreparationError::Media(EngineError::InvalidInput(message))),
            ) => assert!(message.contains("changed during preparation")),
            (_, Err(error)) => panic!("{action}: {error}"),
            (_, Ok(_)) => panic!("{action} published a partial preparation"),
        }
        let stages = fs::read_to_string(&log).unwrap();
        assert_eq!(stages.lines().count(), 2);
        for path in stages.lines() {
            assert!(!Path::new(path).exists(), "{action}: leaked {path}");
        }
        fs::remove_file(&log).unwrap();
    }
    let options = root.options();
    let media = prepare_track_media_with_engine(&doc, &options, &engine).unwrap();
    let path = root.0.join("stop.pcm");
    let mut session =
        EngineSession::start_track_media(root.config(Some(&path)), &media, 9).unwrap();
    let private = env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(&session.launch_name()[..25]);
    assert!(private.is_dir());
    // Stop after all three readers have entered the overlapping passage.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let state = session.scheduled_state().unwrap();
        let elapsed = state.frame.saturating_sub(state.origin_frame);
        if elapsed >= 36_000 {
            assert_eq!(state.transport, ScheduledTransport::Playing);
            assert!(
                elapsed < 48_000,
                "missed overlapping readers at frame {elapsed}"
            );
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no overlap at frame {elapsed}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    session.stop().unwrap();
    assert!(!private.exists());
    let fresh = two_track_capture(&root, &doc, "replay");
    let disk = two_track_disk(&root, &doc, "replay");
    check_two_track_pcm("replay", &fresh, &disk);
}
