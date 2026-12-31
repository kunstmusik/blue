//! Live real-engine loopback TCP transport qualification (paced null backend).
#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use blue_data::project::{
    EnginePlan, PreparedClip, PreparedClipEvent, PreparedClipScore, ProjectDocument,
    ScheduledScore, ScheduledTempoPoint,
};
use blue_host::engine::{
    ClipGrid, ClipLaunch, ClipResultCode, ClipSessionState, ClipTicket, EngineConfig,
    EngineSession, EngineTransport, ScheduledTransport,
};
use std::{
    env, fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Capture(PathBuf);

impl Capture {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "blue-loopback-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn config(&self, name: &str) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.transport = EngineTransport::LoopbackTcp;
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = Some(self.0.join(name));
        config.paced_capture = true;
        config
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clip_graph(revision: u32, extra_clip: bool) -> PreparedClipScore {
    let xml = include_str!("fixtures/clips-launcher.blue");
    let mut doc = ProjectDocument::default();
    let load = doc.load_xml(xml, "launcher.blue", "loopback-clips");
    assert!(load.ok, "{load:?}");
    let startup = doc.to_runtime_score_csd(true).unwrap().startup;
    let clip = |id: &str, instance, track, length, duration, frequency, looping| PreparedClip {
        clip_id: id.into(),
        instance_id: instance,
        track_key: track,
        length_beats: length,
        looping,
        events: vec![PreparedClipEvent {
            key: instance,
            source_order: 0,
            start_beat: 0.,
            end_beat: duration,
            pfields: vec![1., 0., duration, frequency, 0.12],
        }],
    };
    let mut clips = vec![
        clip("low", 10, 1, 4., 3.9, 220., true),
        clip("high", 11, 2, 4., 3.9, 440., true),
    ];
    if extra_clip {
        clips.push(clip("rev", 12, 2, 2., 1.8, 660., true));
    }
    PreparedClipScore::from_clips(
        "loopback-clips".into(),
        revision,
        startup,
        vec![ScheduledTempoPoint {
            beat: 0.,
            bpm: 240.,
            linear: false,
        }],
        vec![1, 2],
        clips,
        vec![(0., 4.)],
    )
}

fn wait_clips<T>(
    session: &mut EngineSession,
    mut ready: impl FnMut(ClipSessionState) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = session.clips_state().unwrap();
        if let Some(value) = ready(state) {
            return value;
        }
        assert!(Instant::now() < deadline, "missing loopback clip evidence");
        thread::sleep(Duration::from_millis(10));
    }
}

fn applied_clip(session: &mut EngineSession, ticket: ClipTicket) {
    let effect = wait_clips(session, |state| {
        state
            .effects
            .into_iter()
            .find(|effect| effect.receipt.command_id == ticket.id())
    });
    assert_eq!(effect.receipt.code, ClipResultCode::Applied, "{effect:?}");
}

struct MeteredScore {
    plan: EnginePlan,
    score: ScheduledScore,
    manifest: String,
    master_level: String,
}

impl MeteredScore {
    fn new() -> Self {
        let xml = include_str!("../../../fixtures/scheduled-parameter-mixer.blue").replace(
            "<enabled>true</enabled><extraRenderTime>",
            "<enabled>true</enabled><enableMeters>true</enableMeters><extraRenderTime>",
        );
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(&xml, "loopback-mixer.blue", "loopback-mixer");
        assert!(loaded.ok, "{loaded:?}");
        let plan = blue_host::compile_playback_observed(
            &doc,
            &Default::default(),
            blue_data::project::CsdOptions {
                emit_metering: true,
            },
        )
        .0
        .unwrap();
        let score = doc.prepare_scheduled_score_with(true).unwrap();
        let bindings = plan
            .playback
            .meter_binding_map
            .as_ref()
            .expect("fixture enables mixer meters");
        let manifest = format!(
            "1:{}:{}",
            bindings.nchnls,
            bindings
                .entries
                .iter()
                .map(|entry| entry.csd_key.as_str())
                .collect::<Vec<_>>()
                .join(",")
        );

        assert_eq!(bindings.nchnls, 2);
        assert_eq!(bindings.entries.last().unwrap().csd_key, "sub_Master");
        let master_level = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "master-level")
            .expect("master-level control binding")
            .channel
            .clone();
        Self {
            plan,
            score,
            manifest,
            master_level,
        }
    }

    fn play(&self, capture: &Capture, file: &str, id: u64) -> EngineSession {
        let mut config = capture.config(file);
        config.shared_meters = Some(self.manifest.clone());
        config.project = Some(blue_host::engine::ProjectOutput {
            meter_manifest: None,
        });
        let session =
            EngineSession::start_scheduled_with_plan(config, &self.score, &self.plan, id).unwrap();
        assert!(session.launch_name().starts_with("blue-"));
        session
    }

    fn gain(&self, session: &mut EngineSession, db: f64) {
        session
            .write_controls(vec![(self.master_level.clone(), db)])
            .unwrap();
    }
}

struct Reading {
    frames: std::ops::Range<usize>,
    sequence: u64,
    peak: [f32; 2],
}

fn measurement_start(session: &mut EngineSession) -> u64 {
    // Only the constant-gain sine sounds before beat 9. Allow 250 ms
    // after the write and note onset, then measure the next 250 ms.
    let written = session.scheduled_state().unwrap();
    assert_eq!(written.sample_rate, 48_000.);
    written.frame.max(written.origin_frame) + 12_000
}

fn measure(session: &mut EngineSession, start: u64) -> Reading {
    let deadline = Instant::now() + Duration::from_secs(6);
    let end = start + 12_000;
    while Instant::now() < deadline {
        let state = session.scheduled_state().unwrap();
        assert!(state.beat < 9., "measurement crossed the second attack");
        if state.transport == ScheduledTransport::Playing
            && state.beat >= 0.5
            && state.frame >= end
            && let Some(window) = state.meters
        {
            // Source and Master are stereo. Read the latest peak, not
            // the interval maximum which can include an earlier gain.
            assert_eq!(window.lanes.len(), 4);
            let peak = [window.lanes[2][1], window.lanes[3][1]];
            assert!(peak.iter().all(|&v| v.is_finite() && v > 0.), "{window:?}");
            return Reading {
                frames: start as usize..end as usize,
                sequence: window.sequence,
                peak,
            };
        }
        thread::sleep(Duration::from_millis(15));
    }
    panic!("expected Playing and live meters after the loopback measurement window");
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn loopback_tcp_playback_controls_meters_and_clean_teardown() {
    let mixer = MeteredScore::new();
    let capture = Capture::new("scheduled");
    let play_and_stop = |file: &str, id, gain_db| {
        let mut session = mixer.play(&capture, file, id);
        let launch = session.launch_name().to_owned();
        mixer.gain(&mut session, gain_db);
        let start = measurement_start(&mut session);
        let reading = measure(&mut session, start);
        session.stop().expect("explicit Stop and worker retirement");
        let pcm = fs::read(capture.0.join(file)).unwrap();
        let rms = settled_stereo_rms(&pcm, reading.frames);
        (launch, pcm, rms)
    };

    let (first, retired, baseline) = play_and_stop("scheduled.pcm", 1, -6.);
    let (replay, _, quieter) = play_and_stop("replay.pcm", 2, -12.);
    assert_ne!(first, replay, "replay must start a fresh engine");
    let expected = 10_f64.powf(-6. / 20.);
    for lane in 0..2 {
        let ratio = quieter[lane] / baseline[lane];
        // At least 65 sine cycles per window, with independent start phases.
        assert!(
            (ratio / expected - 1.).abs() < 0.01,
            "lane {lane} RMS ratio {ratio}, expected {expected}"
        );
    }
    assert!(
        fs::read(capture.0.join("scheduled.pcm")).unwrap() == retired,
        "replay changed the retired capture"
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn loopback_tcp_concurrent_owners_keep_controls_and_meters_independent() {
    let mixer = MeteredScore::new();
    let capture = Capture::new("concurrent");
    // Use identical project, pass and channel identities in both launches.
    let mut first = mixer.play(&capture, "first.pcm", 1);
    let mut second = mixer.play(&capture, "second.pcm", 1);
    assert_ne!(first.launch_name(), second.launch_name());
    mixer.gain(&mut first, -9.);
    mixer.gain(&mut second, -21.);
    // Start both measurement windows together to stay before beat 9.
    let paired = |a: &mut EngineSession, b: &mut EngineSession| {
        let starts = (measurement_start(a), measurement_start(b));
        (measure(a, starts.0), measure(b, starts.1))
    };
    let (loud, quiet) = paired(&mut first, &mut second);
    // A second write to the first owner must not reach its peer. The
    // initial -21 dB write could otherwise mask that direction of leakage.
    mixer.gain(&mut first, -15.);
    let (changed, unchanged) = paired(&mut first, &mut second);
    assert!(changed.sequence > loud.sequence && unchanged.sequence > quiet.sequence);
    first.stop().unwrap();
    let retired = fs::read(capture.0.join("first.pcm")).unwrap();

    mixer.gain(&mut second, -9.);
    let start = measurement_start(&mut second);
    let recovered = measure(&mut second, start);
    assert!(recovered.sequence > unchanged.sequence);
    second.stop().unwrap();
    assert!(fs::read(capture.0.join("first.pcm")).unwrap() == retired);
    let survivor = fs::read(capture.0.join("second.pcm")).unwrap();
    let baseline = settled_stereo_rms(&retired, loud.frames);
    for (label, pcm, reading, delta_db) in [
        ("second", &survivor, quiet, -12.),
        ("first changed", &retired, changed, -6.),
        ("second unchanged", &survivor, unchanged, -12.),
        ("survivor after Stop", &survivor, recovered, 0.),
    ] {
        let rms = settled_stereo_rms(pcm, reading.frames);
        let expected = 10_f64.powf(delta_db / 20.);
        for lane in 0..2 {
            let audio = rms[lane] / baseline[lane];
            let meter = f64::from(reading.peak[lane] / loud.peak[lane]);
            assert!(
                (audio / expected - 1.).abs() < 0.01 && (meter / expected - 1.).abs() < 0.01,
                "{label} lane {lane}: PCM ratio {audio}, Master peak ratio {meter}, expected {expected}"
            );
        }
    }
}

fn settled_stereo_rms(pcm: &[u8], window: std::ops::Range<usize>) -> [f64; 2] {
    assert!(pcm.starts_with(b"BLUEMAST") && pcm.len() >= 16);
    assert_eq!(&pcm[8..12], &48_000_u32.to_le_bytes());
    assert_eq!(&pcm[12..16], &2_u32.to_le_bytes());
    let frames = pcm[16..].chunks_exact(16);
    assert!(frames.remainder().is_empty());
    assert!(frames.len() >= window.end, "short capture");
    let mut power = [0., 0.];
    let mut sounding = [0, 0];
    for (i, frame) in frames.enumerate() {
        for (lane, sample) in frame.chunks_exact(8).enumerate() {
            let value = f64::from_le_bytes(sample.try_into().unwrap());
            assert!(value.is_finite());
            if window.contains(&i) {
                power[lane] += value * value;
                if value.abs() > 1e-4 {
                    sounding[lane] += 1;
                }
            }
        }
    }
    assert!(
        sounding.iter().all(|&count| count >= 2400),
        "sounding samples per lane {sounding:?}"
    );
    let rms = power.map(|sum| (sum / window.len() as f64).sqrt());
    assert!(rms.iter().all(|&value| value > 1e-4), "silent lane {rms:?}");
    rms
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn loopback_tcp_clips_launch_revision_and_forced_drop_teardown() {
    let capture = Capture::new("clips");
    let initial = clip_graph(7, false);
    let mut session =
        EngineSession::prepare_clips(capture.config("clips.pcm"), &initial, 1).unwrap();
    assert!(session.launch_name().starts_with("blue-"));

    let launch = session
        .reserve_clips(
            &[ClipLaunch {
                track_key: 1,
                instance_id: 10,
                entry: blue_host::engine::ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
        .unwrap();
    applied_clip(&mut session, launch);

    let revised = clip_graph(8, true);
    let applied_rev = session.publish_clips_revision(revised, None).unwrap();
    assert_eq!(applied_rev, 9);
    let state = session.clips_state().unwrap();
    assert_eq!(state.applied_revision, 7);
    assert_eq!(state.applied_wire_revision, applied_rev);
    let launch_rev = session
        .reserve_clips(
            &[ClipLaunch {
                track_key: 2,
                instance_id: 12,
                entry: blue_host::engine::ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
        .unwrap();
    applied_clip(&mut session, launch_rev);

    // Drop abruptly without calling stop(); worker cleanup must reap the child.
    let marker = session.launch_name().to_owned();
    drop(session);

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let output = std::process::Command::new("pgrep")
            .args(["-f", &marker])
            .output();
        match output {
            Ok(out) if !out.status.success() => break,
            Ok(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Ok(out) => panic!(
                "orphan blue-engine process remained for {marker}: {}",
                String::from_utf8_lossy(&out.stdout)
            ),
            Err(err) => {
                // On platforms without pgrep (e.g. Windows), skip external scan.
                if cfg!(unix) {
                    panic!("failed to check for orphan process: {err}");
                }
                break;
            }
        }
    }
}
