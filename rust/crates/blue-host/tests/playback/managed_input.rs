//! Opt-in null-device checks for managed input via the Rust engine worker.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use blue_data::project::{ProjectDocument, ScheduledScore};
use blue_host::engine::{
    DeliveryError, EngineConfig, EngineSession, ManagedInputDisposition, ManagedInputField,
    ManagedInputNote, ManagedInputReceipt,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RATE: u64 = 48_000;
const WINDOW: u64 = RATE / 20;
const LOW: f64 = 220.;
const HIGH: f64 = 440.;
const AUTHORED: f64 = 261.6255653005986;

fn score() -> ScheduledScore {
    let xml = include_str!("../../../../fixtures/scheduled-piano-roll.blue").replace(
        "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5, p4",
        "aTone poscil p5, p4",
    );
    let mut document = ProjectDocument::default();
    let loaded = document.load_xml(&xml, "managed-input.blue", "managed-input");
    assert!(loaded.ok, "{loaded:?}");
    document.prepare_scheduled_score().unwrap()
}

struct Capture(PathBuf);

impl Capture {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "blue-managed-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn pcm(&self) -> PathBuf {
        self.0.join("capture.pcm")
    }

    fn config(&self) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.working_directory = Some(self.0.clone());
        config.capture_path = Some(self.pcm());
        config.paced_capture = true;
        config
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn note(frequency: f64, delay: f64) -> ManagedInputNote {
    use ManagedInputField::Number;
    // Both sources use exactly the same fractional p1. Distinct p4 tones
    // reveal whether an exact release wrongly touches the other activation.
    ManagedInputNote {
        instrument: Number(1.06),
        onset_seconds: delay,
        duration_seconds: -1.,
        pfields: vec![Number(frequency), Number(0.12)],
    }
}

fn wait(
    session: &mut EngineSession,
    evidence: &mut Vec<ManagedInputReceipt>,
    token: u64,
    disposition: ManagedInputDisposition,
) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        evidence.extend(session.managed_input_receipts().unwrap());
        if let Some(receipt) = evidence
            .iter()
            .find(|r| r.token == token && r.disposition == disposition)
        {
            return receipt.frame.unwrap();
        }
        assert!(
            Instant::now() < deadline,
            "missing {disposition:?} for {token}: {evidence:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_frames(session: &mut EngineSession, frame: u64) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let state = session.state().unwrap();
        assert!(state.running, "{state:?}");
        if state.sample_frames >= frame {
            return state.sample_frames;
        }
        assert!(
            Instant::now() < deadline,
            "engine did not reach frame {frame}: {state:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn read_mono(path: &Path) -> Vec<f64> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    bytes[16..]
        .chunks_exact(16)
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect()
}

fn gain(pcm: &[f64], first: u64, frequency: f64) -> f64 {
    let (real, imag) = pcm[first as usize..(first + WINDOW) as usize]
        .iter()
        .enumerate()
        .fold((0., 0.), |(real, imag), (frame, sample)| {
            let angle = std::f64::consts::TAU * frequency * frame as f64 / RATE as f64;
            (real + sample * angle.cos(), imag + sample * angle.sin())
        });
    2. * real.hypot(imag) / WINDOW as f64
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn parked_input_releases_exact_voices_and_cancels_unstarted_notes() {
    use ManagedInputDisposition::{Cancelled, Finished, Started};

    let capture = Capture::new("parked");
    let mut session = EngineSession::prepare_input(capture.config(), &score(), 1).unwrap();
    assert!(session.supports_managed_input().unwrap());
    wait_frames(&mut session, 2 * WINDOW);
    let mut missing = note(880., 0.);
    missing.instrument = ManagedInputField::Number(999.);
    assert!(matches!(
        session.submit_managed_input(4, vec![note(660., 0.), missing]),
        Err(DeliveryError::Rejected(_))
    ));
    let rejected = session.state().unwrap().sample_frames;
    wait_frames(&mut session, rejected + 2 * WINDOW);
    let low = session
        .submit_managed_input(1, vec![note(LOW, 0.)])
        .unwrap()[0];
    let high = session
        .submit_managed_input(2, vec![note(HIGH, 0.)])
        .unwrap()[0];
    let delayed = session
        .submit_managed_input(3, vec![note(660., 2.)])
        .unwrap()[0];
    let mut evidence = vec![];
    let started = wait(&mut session, &mut evidence, low, Started).max(wait(
        &mut session,
        &mut evidence,
        high,
        Started,
    ));
    wait_frames(&mut session, started + 2 * WINDOW);
    assert!(matches!(
        session.release_managed_input(2, Some(low)),
        Err(DeliveryError::InvalidInput(_))
    ));
    session.release_managed_input(1, Some(low)).unwrap();
    session.release_managed_input(1, Some(low)).unwrap();
    let low_end = wait(&mut session, &mut evidence, low, Finished);
    wait_frames(&mut session, low_end + 2 * WINDOW);
    session.panic_managed_input().unwrap();
    let high_end = wait(&mut session, &mut evidence, high, Finished);
    let cancelled = wait(&mut session, &mut evidence, delayed, Cancelled);
    assert!(
        evidence
            .iter()
            .all(|r| r.token != delayed || r.disposition != Started)
    );
    let settled = high_end.max(cancelled);
    wait_frames(&mut session, settled + 2 * WINDOW);
    let next = session
        .submit_managed_input(1, vec![note(LOW, 0.)])
        .unwrap()[0];
    let restarted = wait(&mut session, &mut evidence, next, Started);
    wait_frames(&mut session, restarted + 2 * WINDOW);
    session.stop().unwrap();

    let pcm = read_mono(&capture.pcm());
    assert!(
        pcm[..(rejected + WINDOW) as usize]
            .iter()
            .all(|sample| sample.abs() < 1e-8)
    );
    assert!(gain(&pcm, started + 128, LOW) > 0.1);
    assert!(gain(&pcm, started + 128, HIGH) > 0.1);
    assert!(gain(&pcm, low_end + 128, LOW) < 1e-5);
    assert!(gain(&pcm, low_end + 128, HIGH) > 0.1);
    assert!(gain(&pcm, settled + 128, HIGH) < 1e-5);
    assert!(gain(&pcm, restarted + 128, LOW) > 0.1);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn panic_managed_input_preserves_the_authored_score() {
    use ManagedInputDisposition::{Finished, Started};

    let capture = Capture::new("score");
    let mut session = EngineSession::start_scheduled(capture.config(), &score(), 2).unwrap();
    let token = session
        .submit_managed_input(1, vec![note(HIGH, 0.)])
        .unwrap()[0];
    let mut evidence = vec![];
    let started = wait(&mut session, &mut evidence, token, Started);
    wait_frames(&mut session, started + 2 * WINDOW);
    session.panic_managed_input().unwrap();
    let stopped = wait(&mut session, &mut evidence, token, Finished);
    wait_frames(&mut session, stopped + 2 * WINDOW);
    assert!(session.scheduled_state().unwrap().beat > 0.);
    session.stop().unwrap();

    let pcm = read_mono(&capture.pcm());
    assert!(gain(&pcm, started + 128, HIGH) > 0.1);
    assert!(gain(&pcm, stopped + 128, HIGH) < 0.01);
    assert!(gain(&pcm, stopped + 128, AUTHORED) > 0.1);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn explicit_evaluation_performs_in_the_existing_parked_input_session() {
    use blue_host::engine::{EvaluationDisposition, EvaluationLanguage};

    let capture = Capture::new("evaluation");
    let mut session = EngineSession::prepare_input(capture.config(), &score(), 3).unwrap();
    let mut evidence = vec![];
    let token = session
        .submit_managed_input(1, vec![note(LOW, 0.)])
        .unwrap()[0];
    let started = wait(
        &mut session,
        &mut evidence,
        token,
        ManagedInputDisposition::Started,
    );
    wait_frames(&mut session, started + WINDOW * 2);

    let source = r#"instr EvaluateTone
aTone poscil 0.12, 440
outs aTone, aTone
endin"#;
    assert_eq!(
        session
            .evaluate_project_code(EvaluationLanguage::Orchestra, source)
            .unwrap(),
        EvaluationDisposition::Evaluated
    );
    assert!(matches!(
        session.evaluate_project_code(EvaluationLanguage::Orchestra, "invalidEvaluateOpcode\n"),
        Err(DeliveryError::Rejected(message)) if message.contains("could not evaluate the orchestra")
    ));
    assert!(session.state().unwrap().running);
    assert_eq!(
        session
            .evaluate_project_code(EvaluationLanguage::Score, "i \"EvaluateTone\" 0 0.35\r\n")
            .unwrap(),
        EvaluationDisposition::Submitted
    );
    let submitted = session.state().unwrap().sample_frames;
    wait_frames(&mut session, submitted + WINDOW * 2);
    session.release_managed_input(1, Some(token)).unwrap();
    let released = wait(
        &mut session,
        &mut evidence,
        token,
        ManagedInputDisposition::Finished,
    );
    wait_frames(&mut session, submitted + WINDOW * 10);
    session.stop().unwrap();

    let pcm = read_mono(&capture.pcm());
    assert!(gain(&pcm, started + 128, LOW) > 0.1);
    assert!(gain(&pcm, started + 128, HIGH) < 1e-5);
    assert!(gain(&pcm, submitted + 128, HIGH) > 0.1);
    assert!(gain(&pcm, submitted + 128, LOW) > 0.1);
    assert!(gain(&pcm, released + 128, LOW) < 1e-5);
    assert!(gain(&pcm, submitted + WINDOW * 9, HIGH) < 1e-5);
}
