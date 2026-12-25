//! Live real-engine loopback TCP transport qualification (paced null backend).
#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use blue_data::project::{
    PreparedClip, PreparedClipEvent, PreparedClipScore, ProjectDocument, ScheduledTempoPoint,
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
    PreparedClipScore {
        document: "loopback-clips".into(),
        revision,
        startup,
        tempo: vec![ScheduledTempoPoint {
            beat: 0.,
            bpm: 240.,
            linear: false,
        }],
        tracks: vec![1, 2],
        clips,
        events: vec![],
        score_track_keys: vec![],
        start_beat: 0.,
        end_beat: 0.,
        bounded: false,
        tail_seconds: 0.,
        grid: vec![(0., 4.)],
        compiled_graph: None,
    }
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn loopback_tcp_playback_controls_meters_and_clean_teardown() {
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

    let capture = Capture::new("scheduled");
    let mut config = capture.config("scheduled.pcm");
    config.shared_meters = Some(manifest);
    config.project = Some(blue_host::engine::ProjectOutput {
        meter_manifest: None,
    });

    let mut session = EngineSession::start_scheduled_with_plan(config, &score, &plan, 1).unwrap();
    assert!(session.launch_name().starts_with("blue-"));

    let master_level = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "master-level")
        .expect("master-level control binding");
    session
        .write_controls(vec![(master_level.channel.clone(), -6.0)])
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(6);
    let mut saw_playing = false;
    let mut saw_meters = false;
    while Instant::now() < deadline {
        let state = session.scheduled_state().unwrap();
        if state.transport == ScheduledTransport::Playing {
            saw_playing = true;
        }
        if let Some(window) = state.meters
            && !window.lanes.is_empty()
        {
            saw_meters = true;
        }
        if saw_playing && saw_meters && state.beat >= 0.5 {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_playing, "expected Playing transport over loopback TCP");
    assert!(saw_meters, "expected advisory meters over loopback TCP");

    session.stop().unwrap();
    let pcm = fs::read(capture.0.join("scheduled.pcm")).unwrap();
    assert!(pcm.starts_with(b"BLUEMAST"));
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
