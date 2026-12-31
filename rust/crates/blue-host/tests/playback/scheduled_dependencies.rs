//! Capture an eligible parameterized Score through the shared engine's paced null sink.
use blue_data::project::{
    MixerChannelKind, MixerEdit, PianoRollEdit, ProjectDocument, ProjectOperation,
};
use blue_host::engine::{
    DeliveryError, EngineConfig, EngineSession, ScheduledState, ScheduledTransport,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const FIXTURE: &str = include_str!("../../../../fixtures/scheduled-parameter-mixer.blue");
const RATE: u32 = 48_000;
const OLD_ONSET: f64 = 9.;
const NEW_ONSET: f64 = 11.;
const SECONDS_PER_BEAT: f64 = 0.25;

struct Capture(PathBuf);

impl Capture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "blue-scheduled-dependencies-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn config(&self, path: &Path) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = Some(path.to_owned());
        config.paced_capture = true;
        config
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_beat(session: &mut EngineSession, beat: f64) -> ScheduledState {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = session.scheduled_state().unwrap();
        assert_eq!(state.transport, ScheduledTransport::Playing, "{state:?}");
        if state.beat >= beat {
            return state;
        }
        assert!(
            Instant::now() < deadline,
            "Score did not advance: {state:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pcm(path: &Path, state: &ScheduledState) -> Vec<[f64; 2]> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    assert_eq!(state.sample_rate, f64::from(RATE));
    bytes[16..]
        .chunks_exact(16)
        .skip(state.origin_frame as usize)
        .map(|frame| {
            [
                f64::from_le_bytes(frame[..8].try_into().unwrap()),
                f64::from_le_bytes(frame[8..].try_into().unwrap()),
            ]
        })
        .collect()
}

fn tone(pcm: &[[f64; 2]], beat: f64, hz: f64) -> [f64; 2] {
    let frame = f64::from(RATE);
    let start = (beat * SECONDS_PER_BEAT * frame) as usize;
    let count = (0.07 * frame) as usize;
    let mut real = [0.; 2];
    let mut imaginary = [0.; 2];
    for (i, sample) in pcm[start..start + count].iter().enumerate() {
        let angle = std::f64::consts::TAU * i as f64;
        let weight = 0.5 - 0.5 * (angle / (count - 1) as f64).cos();
        let (sin, cos) = (angle * hz / frame).sin_cos();
        for channel in 0..2 {
            real[channel] += sample[channel] * weight * cos;
            imaginary[channel] += sample[channel] * weight * sin;
        }
    }
    std::array::from_fn(|channel| real[channel].hypot(imaginary[channel]) * 4. / (count - 1) as f64)
}

fn assert_levels(actual: [f64; 2], left: f64) {
    for (actual, expected) in actual.into_iter().zip([left, left * 0.5]) {
        assert!((actual - expected).abs() < 0.001, "{actual} vs {expected}");
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared Score; paced null audio"]
fn scheduled_mixer_and_instrument_seeds_survive_note_movement_until_replay() {
    let xml = FIXTURE.replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "scheduled-dependencies.blue", "dependencies");
    assert!(report.ok, "{report:?}");
    let initial = doc.prepare_scheduled_score().unwrap();
    assert!(!initial.startup.parameters.is_empty());
    assert!(initial.startup.mixer_gate_bindings.is_some());
    assert!(initial.startup.panner_bindings.is_some());

    let capture = Capture::new();
    let first_path = capture.0.join("first.pcm");
    let mut session = EngineSession::start_scheduled(capture.config(&first_path), &initial, 1)
        .expect("Start the qualified parameterized Score");
    let first_launch = session.launch_name().to_owned();
    let first = wait_beat(&mut session, 1.);
    assert_eq!(first.applied_revision, initial.revision);

    let target = doc.piano_roll_targets()[0].id.clone();
    let roll = doc.piano_roll(&target).unwrap();
    let note = &roll.notes[1];
    assert_eq!(note.start, OLD_ONSET);
    let move_note = doc.piano_roll_patch(
        target,
        PianoRollEdit::MoveNote {
            index: 1,
            start: NEW_ONSET,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    doc.submit(ProjectOperation::PianoRoll(move_note))
        .unwrap()
        .unwrap();
    let moved = doc.prepare_scheduled_score().unwrap();
    assert_eq!(
        moved.startup_dependency_signature,
        initial.startup_dependency_signature
    );
    let mut foreign = moved.clone();
    foreign.document.push_str("-alternate-document");
    assert!(matches!(
        session.publish_scheduled(foreign),
        Err(DeliveryError::InvalidInput(_))
    ));
    let adopted = session.publish_scheduled(moved.clone()).unwrap();
    assert_eq!(adopted.revision, initial.revision + 1);
    assert!(adopted.frame >= first.frame);
    assert!(
        adopted.frame - first.origin_frame
            < (OLD_ONSET * SECONDS_PER_BEAT * first.sample_rate) as u64
    );

    let master = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.kind == MixerChannelKind::Master)
        .unwrap();
    let level = doc.mixer_patch(MixerEdit::SetChannelLevel {
        target: master.id,
        level: -12.,
    });
    doc.submit(ProjectOperation::Mixer(level)).unwrap().unwrap();
    let changed = doc.prepare_scheduled_score().unwrap();
    assert_ne!(
        changed.startup_dependency_signature,
        moved.startup_dependency_signature
    );
    assert!(matches!(
        session.publish_scheduled(changed.clone()),
        Err(DeliveryError::InvalidInput(message)) if message.contains("dependencies")
    ));
    let playing = wait_beat(&mut session, 12.);
    assert_eq!(playing.run_token, first.run_token);
    assert_eq!(playing.origin_frame, first.origin_frame);
    assert_eq!(playing.applied_revision, adopted.revision);
    assert_eq!(playing.requested_revision, adopted.revision);
    session.stop().unwrap();

    let held = initial.events[0].pfields[3];
    let attack = initial.events[1].pfields[3];
    // The voice's gain is 0.5, the faders sum to -9 dB, and the
    // source's 0.25 balance halves the right channel.
    let first_level = 0.12 * 0.5 * 10f64.powf(-9. / 20.);
    let captured = pcm(&first_path, &first);
    assert_levels(tone(&captured, 1.5, held), first_level);
    assert_levels(tone(&captured, 10., held), first_level);
    assert_levels(tone(&captured, OLD_ONSET + 0.1, attack), 0.);
    assert_levels(tone(&captured, NEW_ONSET + 0.1, attack), first_level);

    let replay_path = capture.0.join("replay.pcm");
    let mut replay =
        EngineSession::start_scheduled(capture.config(&replay_path), &changed, 2).unwrap();
    assert_ne!(replay.launch_name(), first_launch);
    let restarted = wait_beat(&mut replay, 2.);
    assert_eq!(restarted.applied_revision, changed.revision);
    replay.stop().unwrap();
    let captured = pcm(&replay_path, &restarted);
    assert_levels(
        tone(&captured, 1.5, held),
        first_level * 10f64.powf(-6. / 20.),
    );
}
