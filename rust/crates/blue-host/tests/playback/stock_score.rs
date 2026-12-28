//! Opt-in stock Score engine verification with a paced null backend.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use ScheduledTransport::{Completed, Parked, Paused, Playing};
use blue_data::{
    project::{CsdOptions, EnginePlan, ProjectDocument, StockScore},
    time::{Curve, TempoPoint},
};
use blue_host::{
    Options, compile_playback_observed,
    engine::{EngineConfig, EngineError, EngineSession, ScheduledState, ScheduledTransport},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RATE: u32 = 44_100;
const SCORE: &str = "t 0 60\ni1 0 0.55 440 0.2\ns\nt 0 60\ni1 0 0.44 550 0.1\ne";
const MARKERS: &str = concat!(
    ";@blue-score-host-v1\n",
    ";@blue-score-clips-v2\n",
    ";@blue-clip-targets\n",
    ";@blue-score-shared-v1\n",
    ";@blue-score-shared-stock-v1\n",
);

fn plans() -> (EnginePlan, StockScore) {
    let mut doc = ProjectDocument::default();
    let load = doc.load_xml(
        include_str!("../../../../fixtures/sine.blue"),
        "stock.blue",
        "stock",
    );
    assert!(load.ok, "{load:?}");
    let (plan, _) = compile_playback_observed(&doc, &Options::default(), CsdOptions::default());
    let mut ordinary = plan.unwrap();
    // Inject the same intact two-section engine input in both modes. The
    // portable compiler's project eligibility is tested at its own boundary.
    let (before, _) = ordinary
        .playback
        .csd_text
        .split_once("<CsScore>\n\n")
        .unwrap();
    ordinary.playback.csd_text =
        format!("{before}<CsScore>\n\n{SCORE}\n\n</CsScore>\n\n</CsoundSynthesizer>");
    let mut plan = ordinary.clone();
    plan.playback.csd_text = plan.playback.csd_text.replacen(
        "<CsInstruments>\n",
        &format!("<CsInstruments>\n{MARKERS}"),
        1,
    );
    let shared = StockScore {
        plan,
        end_beat: 0.,
        tempo: vec![TempoPoint {
            beat: 0.,
            bpm: 60.,
            curve: Curve::Constant,
        }],
    };
    (ordinary, shared)
}

struct CaptureDirectory(PathBuf);

impl CaptureDirectory {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!("blue-stock-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn config(&self, path: Option<&Path>) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = path.map(Path::to_owned);
        config.paced_capture = config.capture_path.is_some();
        config
    }
}

impl Drop for CaptureDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_for(
    session: &mut EngineSession,
    ready: impl Fn(&ScheduledState) -> bool,
) -> ScheduledState {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let snapshot = session.stock_state().unwrap();
        if ready(&snapshot) {
            return snapshot;
        }
        assert!(Instant::now() < deadline, "{snapshot:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn capture(path: &Path) -> Vec<u8> {
    let pcm = fs::read(path).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(pcm[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    pcm[16..].to_vec()
}

#[test]
fn stock_score_marker_range_and_tempo_are_preflighted_without_a_child() {
    let (ordinary, score) = plans();
    let config = || EngineConfig::new("/missing/engine".into(), "/missing/libzmq".into());
    let mut candidate = score.clone();
    candidate.plan = ordinary;
    assert!(matches!(
        EngineSession::prepare_stock(config(), &candidate, 1),
        Err(EngineError::UnsupportedCapability(reason)) if reason.contains("declarations")
    ));
    candidate = score.clone();
    candidate.end_beat = 200_000_000_000.;
    assert!(matches!(
        EngineSession::prepare_stock(config(), &candidate, 1),
        Err(EngineError::UnsupportedCapability(reason)) if reason.contains("frame budget")
    ));
    candidate.end_beat = -1.;
    assert!(matches!(
        EngineSession::prepare_stock(config(), &candidate, 1),
        Err(EngineError::InvalidInput(reason)) if reason.contains("range")
    ));
    candidate = score;
    candidate.tempo[0].bpm = f64::NAN;
    assert!(matches!(
        EngineSession::prepare_stock(config(), &candidate, 1),
        Err(EngineError::InvalidInput(reason)) if reason.contains("tempo")
    ));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn stock_score_parks_pauses_matches_ordinary_pcm_and_reaps_for_replay() {
    let (ordinary, stock) = plans();
    let root = CaptureDirectory::new();
    let reference_path = root.0.join("ordinary.pcm");
    // No null test authorization yields a real native readiness refusal
    // before publication. An ordinary run can immediately follow its cleanup.
    assert!(matches!(
        EngineSession::prepare_stock(root.config(None), &stock, 1),
        Err(EngineError::UnsupportedCapability(reason)) if reason.contains("audio device")
    ));
    let mut reference =
        EngineSession::start_plan(root.config(Some(&reference_path)), &ordinary, 2).unwrap();
    let ended = reference
        .wait_for_completion(Duration::from_secs(4))
        .unwrap();
    assert_eq!(ended.csound_errors, Some(0));
    reference.stop().unwrap();

    let shared_path = root.0.join("shared.pcm");
    let mut session =
        EngineSession::prepare_stock(root.config(Some(&shared_path)), &stock, 3).unwrap();
    let launch = session.launch_name().to_owned();
    let parked = session.stock_state().unwrap();
    assert_eq!(parked.transport, Parked);
    assert_eq!(parked.applied_revision, stock.plan.revision);
    assert_eq!((parked.run_token, parked.frame), (0, 0));
    thread::sleep(Duration::from_millis(40));
    assert_eq!(session.stock_state().unwrap().frame, 0);
    assert!(matches!(
        session.resume_stock(),
        Err(EngineError::InvalidInput(_))
    ));

    let playing = session.play_stock().unwrap();
    assert_eq!(playing.transport, Playing);
    assert_eq!(playing.run_token, 1);
    assert!(matches!(
        session.play_stock(),
        Err(EngineError::InvalidInput(_))
    ));
    wait_for(&mut session, |snapshot| {
        snapshot.frame > u64::from(RATE / 10)
    });

    let paused = session.pause_stock().unwrap();
    assert_eq!(paused.transport, Paused);
    assert_eq!(paused.run_token, playing.run_token);
    thread::sleep(Duration::from_millis(80));
    let still_paused = session.stock_state().unwrap();
    assert_eq!(
        (still_paused.frame, still_paused.beat),
        (paused.frame, paused.beat)
    );

    let resumed = session.resume_stock().unwrap();
    assert_eq!(resumed.transport, Playing);
    assert_eq!(resumed.run_token, playing.run_token);
    assert_eq!(session.launch_name(), launch);
    let finished = wait_for(&mut session, |snapshot| snapshot.transport == Completed);
    assert_eq!(finished.run_token, playing.run_token + 1);
    assert!(finished.beat > 0.9);
    let terminal = session.wait_for_completion(Duration::from_secs(2)).unwrap();
    assert_eq!(terminal.csound_errors, Some(0));
    assert_eq!(terminal.sample_frames, finished.frame);
    assert!(matches!(
        session.play_stock(),
        Err(EngineError::InvalidInput(_))
    ));
    session.stop().unwrap();

    let expected = capture(&reference_path);
    let actual = capture(&shared_path);
    assert_eq!(actual.len(), expected.len());
    let frames = actual.len() / 16;
    assert!(
        (RATE as usize * 95 / 100..RATE as usize * 102 / 100).contains(&frames),
        "{frames} samples"
    );
    let residual = actual
        .chunks_exact(8)
        .zip(expected.chunks_exact(8))
        .map(|(a, b)| {
            let a = f64::from_le_bytes(a.try_into().unwrap());
            let b = f64::from_le_bytes(b.try_into().unwrap());
            (a - b).abs()
        })
        .fold(0., f64::max);
    assert!(residual < 1e-12, "stock waveform changed by {residual}");

    let replay_path = root.0.join("replay.pcm");
    let mut next =
        EngineSession::prepare_stock(root.config(Some(&replay_path)), &stock, 4).unwrap();
    assert_ne!(next.launch_name(), launch);
    assert_eq!(next.play_stock().unwrap().run_token, 1);
    wait_for(&mut next, |snapshot| snapshot.frame > u64::from(RATE / 10));
    assert_eq!(next.pause_stock().unwrap().transport, Paused);
    next.stop().unwrap();
    let replay = capture(&replay_path);
    assert!(!replay.is_empty() && replay.len() < actual.len());
    assert!(actual.starts_with(&replay));
}
