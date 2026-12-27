//! Explicit paced null-backend coverage. No realtime device is opened.
use blue_data::project::{
    LiveEdit, PianoRollEdit, ProjectChange, ProjectDocument, ProjectOperation,
};
use blue_host::engine::{
    DeliveryError, EngineConfig, EngineSession, ScheduledState, ScheduledTransport,
};
use std::{
    env, fs,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

const FIXTURE: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");
const RATE: usize = 48_000;
const SECONDS_PER_BEAT: f64 = 0.25;

struct CaptureDirectory(PathBuf);

impl CaptureDirectory {
    fn new() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!(
            "blue-scheduled-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn config(&self, capture: &Path) -> EngineConfig {
        let mut config = EngineConfig::new(
            PathBuf::from(env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH")),
            PathBuf::from(env::var_os("BLUE_ZMQ_LIBRARY").expect("Supply BLUE_ZMQ_LIBRARY")),
        );
        config.working_directory = Some(self.0.clone());
        config.csound_library = env::var_os("LIBCSOUND_PATH").map(PathBuf::from);
        config.capture_path = Some(capture.into());
        config.paced_capture = true;
        config
    }

    fn disk_reference(&self, document: &ProjectDocument) -> Vec<f64> {
        let csd = self.0.join("reference.csd");
        let pcm = self.0.join("reference.pcm");
        fs::write(&csd, document.to_disk_csd().unwrap()).unwrap();
        let result = Command::new(self.config(&pcm).executable)
            .current_dir(&self.0)
            .args(["--run-csound", "--", "-h", "-s", "-o"])
            .arg(&pcm)
            .arg(&csd)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        fs::read(pcm)
            .unwrap()
            .chunks_exact(4)
            .map(|frame| i16::from_le_bytes(frame[..2].try_into().unwrap()) as f64 / 32768.)
            .collect()
    }
}

impl Drop for CaptureDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn gain(pcm: &[f64], first: usize, seconds: f64, frequency: f64) -> f64 {
    let count = (seconds * RATE as f64) as usize;
    let (cosine, sine) = pcm[first..first + count].iter().enumerate().fold(
        (0., 0.),
        |(cosine, sine), (sample, &value)| {
            let (sin, cos) =
                (std::f64::consts::TAU * frequency * sample as f64 / RATE as f64).sin_cos();
            let weight =
                0.5 - 0.5 * (std::f64::consts::TAU * sample as f64 / (count - 1) as f64).cos();
            (cosine + value * weight * cos, sine + value * weight * sin)
        },
    );
    cosine.hypot(sine) * 4. / (count - 1) as f64
}

fn phase_residual(captured: &[f64], reference: &[f64], frames: Range<usize>) -> f64 {
    let count = frames.len();
    (captured[frames.clone()]
        .iter()
        .zip(&reference[frames])
        .map(|(actual, expected)| (actual - expected).powi(2))
        .sum::<f64>()
        / count as f64)
        .sqrt()
}

fn frame(beat: f64) -> usize {
    (beat * SECONDS_PER_BEAT * RATE as f64) as usize
}

fn read_pcm(path: &Path) -> Vec<f64> {
    read_channel(path, 0)
}

fn read_channel(path: &Path, channel: usize) -> Vec<f64> {
    let pcm = fs::read(path).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    pcm[16..]
        .chunks_exact(16)
        .map(|frame| f64::from_le_bytes(frame[channel * 8..][..8].try_into().unwrap()))
        .collect()
}

fn move_note(doc: &mut ProjectDocument, start: f64) -> ProjectChange {
    let roll = doc.piano_roll_targets()[0].id.clone();
    let note = doc.piano_roll(&roll).unwrap().notes[1].clone();
    let edit = doc.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index: 1,
            start,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    let change = doc
        .submit(ProjectOperation::PianoRoll(edit))
        .unwrap()
        .unwrap();
    assert_eq!(
        change.inverse.live_edit(),
        Some(LiveEdit::ScheduledNoteMove)
    );
    change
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
            "Shared Score did not advance: {state:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn scheduled_score_paced_move_history_missed_window_and_disk_pcm() {
    let xml = FIXTURE.replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
    );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "scheduled-pcm.blue", "scheduled-pcm");
    assert!(loaded.ok, "{loaded:?}");
    let initial = doc.prepare_scheduled_score().unwrap();
    let root = CaptureDirectory::new();
    let pcm = root.0.join("scheduled.pcm");
    let mut session = EngineSession::start_scheduled(root.config(&pcm), &initial, 1).unwrap();
    let original_launch = session.launch_name().to_owned();
    let first = wait_beat(&mut session, 1.);
    let moved = move_note(&mut doc, 11.);
    let applied = session
        .publish_scheduled(doc.prepare_scheduled_score().unwrap())
        .unwrap();
    let undo = doc.replay(&moved.inverse).unwrap();
    let restored = session
        .publish_scheduled(doc.prepare_scheduled_score().unwrap())
        .unwrap();
    doc.replay(&undo.inverse).unwrap();
    let revised = doc.prepare_scheduled_score().unwrap();
    let final_edit = session.publish_scheduled(revised.clone()).unwrap();
    assert!(
        applied.frame >= first.frame
            && restored.frame >= applied.frame
            && final_edit.frame >= restored.frame
    );
    assert!(final_edit.frame < first.origin_frame + frame(9.) as u64);
    assert_eq!(
        [applied.revision, restored.revision, final_edit.revision],
        [1, 2, 3]
    );

    let state = wait_beat(&mut session, 12.);
    assert_eq!(state.run_token, first.run_token);
    assert_eq!(state.applied_revision, 3);
    assert_eq!(session.launch_name(), original_launch);
    let reference = root.disk_reference(&doc);
    move_note(&mut doc, 13.);
    assert!(matches!(
        session.publish_scheduled(doc.prepare_scheduled_score().unwrap()),
        Err(DeliveryError::Rejected(message)) if message.contains("window")
    ));
    let missed = wait_beat(&mut session, 18.);
    assert_eq!(missed.applied_revision, 3);
    assert_eq!(missed.requested_revision, 4);
    session.stop().unwrap();

    let captured = read_pcm(&pcm);
    let captured = &captured[first.origin_frame as usize..];
    let held = revised.events[0].pfields[3];
    let moved = revised.events[1].pfields[3];
    let simultaneous = &revised.events[2..];
    let adoption_frames = [applied, restored, final_edit]
        .map(|receipt| (receipt.frame - first.origin_frame) as usize);
    // Compare actual aligned waveforms around the publication blocks. Peaks
    // alone could miss a restart or a brief interruption of the held voice.
    for center in adoption_frames.into_iter().chain([
        frame(0.5),
        frame(9.),
        frame(11.),
        frame(11.5),
        frame(13.),
    ]) {
        let residual = phase_residual(captured, &reference, center - 128..center + 128);
        assert!(
            residual < 0.002,
            "PCM phase residual at frame {center}: {residual}"
        );
    }
    let mut one_block_dropout = captured.to_vec();
    let first_adoption = adoption_frames[0];
    one_block_dropout[first_adoption..first_adoption + 64].fill(0.);
    assert!(
        phase_residual(
            &one_block_dropout,
            &reference,
            first_adoption - 128..first_adoption + 128
        ) > 0.01
    );

    for beat in [1.25, 9.1, 10.8, 11.1, 11.55, 16.1, 16.9] {
        let expected = gain(&reference, frame(beat), 0.07, held);
        let actual = gain(captured, frame(beat), 0.07, held);
        assert!(
            (actual - expected).abs() < 0.002 && actual > 0.117,
            "held voice at beat {beat}"
        );
    }
    let moved_peak = |pcm: &[f64], beat| gain(pcm, frame(beat), 0.07, moved);
    let one_attack = |pcm: &[f64]| (moved_peak(pcm, 11.1) - 0.12).abs() < 0.002;
    for beat in [9.1, 10.6, 11.55, 13.1] {
        assert!(
            moved_peak(captured, beat) < 0.002,
            "extra moved note at beat {beat}"
        );
    }
    assert!(one_attack(captured) && one_attack(&reference));
    let original_note =
        "<start>9</start><duration>0.5</duration><octave>8</octave><scaleDegree>4</scaleDegree>";
    let moved_note = original_note.replace("<start>9</start>", "<start>11</start>");
    let doubled = xml.replace(
        original_note,
        &format!("{moved_note}</pianoNote><pianoNote>{moved_note}"),
    );
    let mut duplicate = ProjectDocument::default();
    assert!(
        duplicate
            .load_xml(&doubled, "duplicate-attack.blue", "duplicate")
            .ok
    );
    let duplicated_reference = root.disk_reference(&duplicate);
    assert!(!one_attack(&duplicated_reference));
    assert!((moved_peak(&duplicated_reference, 11.1) - 0.24).abs() < 0.004);
    for event in simultaneous {
        let expected = gain(&reference, frame(16.1), 0.07, event.pfields[3]);
        let actual = gain(captured, frame(16.1), 0.07, event.pfields[3]);
        assert!((actual - expected).abs() < 0.002 && actual > 0.117);
        let release = event.end_beat + 0.04;
        let expected = gain(&reference, frame(release), 0.07, event.pfields[3]);
        let actual = gain(captured, frame(release), 0.07, event.pfields[3]);
        assert!(
            (actual - expected).abs() < 0.002 && actual < 0.009,
            "release at {release}: {actual} vs {expected}"
        );
    }

    let next_path = root.0.join("next.pcm");
    let next = EngineSession::start_scheduled(
        root.config(&next_path),
        &doc.prepare_scheduled_score().unwrap(),
        2,
    )
    .unwrap();
    assert_ne!(next.launch_name(), original_launch);
    next.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn shared_score_natural_completion_of_a_bounded_paced_pass() {
    let xml = FIXTURE
        .replace(
            "<arrangement>",
            "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
        )
        .replace(
            "</blueData>",
            "<renderEndTime>0.5</renderEndTime></blueData>",
        );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "scheduled-short.blue", "scheduled-short");
    assert!(loaded.ok, "{loaded:?}");
    let score = doc.prepare_scheduled_score().unwrap();
    let root = CaptureDirectory::new();
    let path = root.0.join("natural-completion.pcm");
    let mut session = EngineSession::start_scheduled(root.config(&path), &score, 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let completed = loop {
        let snapshot = session.scheduled_state().unwrap();
        if snapshot.transport == ScheduledTransport::Completed {
            break snapshot;
        }
        assert!(matches!(
            snapshot.transport,
            ScheduledTransport::Playing | ScheduledTransport::Draining
        ));
        assert!(Instant::now() < deadline, "{snapshot:?}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(completed.beat, score.end_beat);
    assert_eq!(completed.run_token, 2);
    assert_eq!(completed.requested_revision, score.revision);
    assert_eq!(completed.applied_revision, score.revision);
    assert_eq!(
        session.scheduled_state().unwrap().transport,
        ScheduledTransport::Completed
    );
    session.stop().unwrap();
    let captured = read_pcm(&path);
    let audible = &captured[completed.origin_frame as usize..];
    assert!(gain(audible, frame(0.08), 0.07, score.events[0].pfields[3]) > 0.11);
}

fn change_body(doc: &mut ProjectDocument, text: String) -> ProjectChange {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let voice = doc.instrument_targets().remove(0);
    doc.submit(ProjectOperation::Text(doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text,
                always_on: voice.always_on,
                global_orc: voice.global_orc,
                global_sco: voice.global_sco,
                ..Default::default()
            }),
            ..Default::default()
        },
    )))
    .unwrap()
    .unwrap()
}

#[test]
fn a_move_keeps_pending_assignment_text_private_and_scoped_to_one_revision() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(FIXTURE, "study.blue", "project").ok);
    let startup = doc.prepare_live_orchestra_with(true).unwrap();
    let mut fork = doc.clone();
    let original = startup.authored_body();
    change_body(&mut doc, original.replace(", p4", ", p4 + 550"));
    change_body(&mut fork, original.replace(", p4", ", p4 + 330"));
    move_note(&mut doc, 11.);
    move_note(&mut fork, 11.);
    let moved = startup.note_move_score(&doc).unwrap();
    let other = startup.note_move_score(&fork).unwrap();
    assert!(moved.note_move_from(startup.score()).is_ok());
    assert_eq!(moved.startup.csd_text, startup.score().startup.csd_text);
    // A move at the same revision prepared without any pending body
    // serializes exactly the same way, with no additional wire fields.
    let mut plain = startup.score().clone();
    plain.revision = moved.revision;
    plain.events.clone_from(&moved.events);
    let wire = serde_json::to_value(&moved).unwrap();
    assert_eq!(wire, serde_json::to_value(&plain).unwrap());
    assert!(wire.get("movedBody").is_none());
    let candidate = doc.prepare_live_orchestra_with(true).unwrap();
    startup.check_replacement(&candidate, &moved).unwrap();
    assert!(candidate.matches_note_move_body(&moved));
    assert!(!candidate.matches_note_move_body(&other));
    assert!(
        !doc.prepare_live_orchestra()
            .unwrap()
            .matches_note_move_body(&moved)
    );
    assert!(!candidate.matches_note_move_body(candidate.score()));
    let mut stale = moved;
    stale.revision += 1;
    assert!(!candidate.matches_note_move_body(&stale));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn an_applied_move_admits_only_its_pending_assignment_body_on_explicit_apply() {
    use blue_host::engine::OrchestraApplied;

    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(FIXTURE, "study.blue", "project").ok);
    let plan = doc.prepare_live_orchestra_with(true).unwrap();
    let root = CaptureDirectory::new();
    let pcm = root.0.join("move-before-apply.pcm");
    let mut session = EngineSession::start_live_orchestra(root.config(&pcm), &plan, 1).unwrap();
    let before = wait_beat(&mut session, 1.);
    let mut fork = doc.clone();
    let original = plan.authored_body();
    change_body(&mut doc, original.replace(", p4", ", p4 + 550"));
    change_body(&mut fork, original.replace(", p4", ", p4 + 330"));
    let stale = doc.prepare_live_orchestra_with(true).unwrap();
    move_note(&mut doc, 11.);
    move_note(&mut fork, 11.);
    session
        .publish_scheduled(plan.note_move_score(&doc).unwrap())
        .unwrap();
    for invalid in [
        stale,
        fork.prepare_live_orchestra_with(true).unwrap(),
        doc.prepare_live_orchestra().unwrap(),
    ] {
        assert!(matches!(
            session.replace_orchestra(invalid),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    let moved = session.scheduled_state().unwrap();
    assert_eq!(moved.applied_revision, doc.revision());
    assert_eq!(moved.orchestra.unwrap().sounding_request, 0);
    let desired = Arc::new(AtomicU32::new(doc.revision()));
    let candidate = doc.prepare_live_orchestra_with(true).unwrap();
    let (result, base) = session
        .replace_orchestra_with_base(candidate.clone(), desired.clone())
        .unwrap();
    assert_eq!(base, 0);
    let OrchestraApplied::Applied { request, .. } = result else {
        panic!("The matching pending body did not apply");
    };
    assert_eq!(
        session
            .replace_orchestra_with_base(candidate, desired)
            .unwrap(),
        (OrchestraApplied::Unchanged, request)
    );
    let after = session.scheduled_state().unwrap();
    assert_eq!(after.run_token, before.run_token);
    assert_eq!(after.orchestra.unwrap().sounding_request, request);
    session.stop().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn live_orchestra_preserves_held_audio_and_recovers_from_refusal() {
    use blue_host::engine::OrchestraApplied;
    let xml = FIXTURE.replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
    );
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&xml, "live-orchestra.blue", "live-orchestra")
            .ok
    );
    let original = doc.instrument_targets().remove(0).text.unwrap();
    let plan = doc.prepare_live_orchestra().unwrap();
    let root = CaptureDirectory::new();
    let pcm = root.0.join("orchestra.pcm");
    let mut session = EngineSession::start_live_orchestra(root.config(&pcm), &plan, 1).unwrap();
    let before = wait_beat(&mut session, 1.);
    assert_eq!(before.orchestra.unwrap().sounding_request, 0);

    let bad = original.replace("aTone poscil", "aBad linseg 0, aEnv, 1\naTone poscil");
    let edit = change_body(&mut doc, bad);
    assert_eq!(edit.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let bad_plan = doc.prepare_live_orchestra().unwrap();
    for _ in 0..2 {
        let rejected = session.replace_orchestra(bad_plan.clone());
        assert!(
            matches!(rejected, Err(DeliveryError::Rejected(_))),
            "{rejected:?}"
        );
    }
    let ongoing = session.scheduled_state().unwrap();
    assert_eq!(ongoing.run_token, before.run_token);
    assert_eq!(ongoing.orchestra.unwrap().sounding_request, 0);

    // A note-move plan ignores both a native syntax refusal and an
    // unapplied body. Publication retains the current performer.
    move_note(&mut doc, 11.);
    session
        .publish_scheduled(plan.note_move_score(&doc).unwrap())
        .unwrap();

    change_body(&mut doc, original.clone());
    let mut fork = doc.clone();
    change_body(&mut fork, original.replace("p4\n", "p4 + 330\n"));
    let edit = change_body(&mut doc, original.replace("p4\n", "p4 + 550\n"));
    assert_eq!(edit.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let candidate = doc.prepare_live_orchestra().unwrap();
    let superseded = Arc::new(AtomicU32::new(candidate.score().revision + 1));
    assert!(matches!(
        session.replace_current_orchestra(candidate.clone(), superseded),
        Err(DeliveryError::Fenced)
    ));
    assert_eq!(
        session
            .scheduled_state()
            .unwrap()
            .orchestra
            .unwrap()
            .sounding_request,
        0
    );
    let OrchestraApplied::Applied {
        request,
        frame: applied,
        revision: 1,
        ..
    } = session.replace_orchestra(candidate.clone()).unwrap()
    else {
        panic!("The corrected body was not applied");
    };
    // Two explicit refused attempts preceded this correction. Neither an
    // obsolete request nor the note move sent a body to the performer.
    assert_eq!(request, 3);
    assert_eq!(
        session.replace_orchestra(candidate).unwrap(),
        OrchestraApplied::Unchanged
    );
    assert_eq!(fork.revision(), doc.revision());
    assert!(matches!(
        session.replace_orchestra(fork.prepare_live_orchestra().unwrap()),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(applied > before.origin_frame + frame(1.) as u64 - 64);
    assert!(applied < before.origin_frame + frame(11.) as u64);
    let after = wait_beat(&mut session, 12.);
    assert_eq!(after.run_token, before.run_token);
    assert_eq!(after.origin_frame, before.origin_frame);
    assert_eq!(after.orchestra.unwrap().sounding_request, request);
    let undo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let restored = session.replace_orchestra(doc.prepare_live_orchestra().unwrap());
    if !matches!(restored, Ok(OrchestraApplied::Applied { revision: 2, .. })) {
        let state = session.scheduled_state().unwrap();
        panic!("{restored:?}: {}", String::from_utf8_lossy(&state.output));
    }
    wait_beat(&mut session, 17.);
    let redo = doc.replay(&undo.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert!(matches!(
        session
            .replace_orchestra(doc.prepare_live_orchestra().unwrap())
            .unwrap(),
        OrchestraApplied::Applied { revision: 3, .. }
    ));

    session.stop().unwrap();
    let samples = read_pcm(&pcm);
    let origin = before.origin_frame as usize;
    let at = |beat| origin + frame(beat);
    let original_hold = 261.6255653005986;
    let onset = 329.6275569128699;
    assert!(gain(&samples, at(0.2), 0.16, original_hold) > 0.11);
    assert!(gain(&samples, at(11.08), 0.085, original_hold) > 0.10);
    assert!(gain(&samples, at(11.08), 0.085, onset + 550.) > 0.10);
    assert!(gain(&samples, at(11.08), 0.085, onset) < 0.005);
    assert!(gain(&samples, at(9.08), 0.085, onset + 550.) < 0.005);
    let after_undo = 391.9954359817494;
    assert!(gain(&samples, at(16.08), 0.085, after_undo) > 0.10);
    assert!(gain(&samples, at(16.08), 0.085, after_undo + 550.) < 0.005);
}

fn change_gain(doc: &mut ProjectDocument, value: f64) {
    use blue_data::project::{ArrangementEdit, BsbEdit};
    let assignment = doc.instrument_targets().remove(0).id;
    let widget = doc.bsb_interface(&assignment).unwrap().widgets.remove(0).id;
    let control = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: assignment,
        edit: BsbEdit::SetValue { widget, value },
    });
    doc.submit(ProjectOperation::Arrangement(control))
        .unwrap()
        .unwrap();
}

fn builder_score() -> String {
    include_str!("../../../fixtures/scheduled-parameter-mixer.blue")
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone")
        .replace(
            "<arrangement>",
            "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
        )
        .replace(
            "<start>16</start><duration>0.75</duration>",
            "<start>23</start><duration>0.75</duration>",
        )
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn live_builder_body_switches_only_future_attacks_and_recovers_with_fixed_knob_pcm() {
    use blue_host::engine::OrchestraApplied;

    let xml = builder_score();
    let mut document = ProjectDocument::default();
    let loaded = document.load_xml(&xml, "live-builder.blue", "live-builder-pcm");
    assert!(loaded.ok, "{loaded:?}");
    let original = document.instrument_targets().remove(0).text.unwrap();
    let startup = document.prepare_live_orchestra().unwrap();
    let writer = document.to_realtime_engine_plan().unwrap();
    let writable = document
        .prepare_writable_live_orchestra(&writer, false)
        .unwrap();
    assert!(startup.startup_csd().contains("gk_blue_auto0 init 0.5"));
    assert!(startup.source().contains("aEnv * p5 * gk_blue_auto0, p4"));

    let root = CaptureDirectory::new();
    let path = root.0.join("builder-body.pcm");
    let mut session = EngineSession::start_live_orchestra(root.config(&path), &startup, 1).unwrap();
    let before = wait_beat(&mut session, 1.);
    let run = before.run_token;
    assert_eq!(before.orchestra.unwrap().sounding_request, 0);

    let revised = original.replace("p5 * <gain>, p4", "p5 * <gain> * 0.75, p4 + 550");
    assert_ne!(revised, original);
    let mut changed_control = document.clone();
    change_gain(&mut changed_control, 0.25);
    change_body(&mut changed_control, revised.clone());
    // A writer-free session cannot borrow a candidate's authority, even
    // though its original seed and voice match the other startup.
    assert!(matches!(
        session.replace_orchestra(
            writable
                .prepare_replacement(&changed_control, false)
                .unwrap()
        ),
        Err(DeliveryError::InvalidInput(_))
    ));
    let wrong_seed = changed_control.prepare_live_orchestra().unwrap();
    assert!(wrong_seed.startup_csd().contains("gk_blue_auto0 init 0.25"));
    assert!(matches!(
        session.replace_orchestra(wrong_seed),
        Err(DeliveryError::InvalidInput(_))
    ));

    let mut foreign = ProjectDocument::default();
    assert!(
        foreign
            .load_xml(&xml, "other-builder.blue", "other-builder")
            .ok
    );
    change_body(&mut foreign, revised.clone());
    assert!(matches!(
        session.replace_orchestra(foreign.prepare_live_orchestra().unwrap()),
        Err(DeliveryError::InvalidInput(_))
    ));

    let malformed = original.replace("aTone poscil", "aBad linseg 0, aEnv, 1\naTone poscil");
    assert_eq!(
        change_body(&mut document, malformed).inverse.live_edit(),
        Some(LiveEdit::Orchestra)
    );
    let rejected = session.replace_orchestra(document.prepare_live_orchestra().unwrap());
    assert!(
        matches!(rejected, Err(DeliveryError::Rejected(_))),
        "{rejected:?}"
    );
    let ongoing = session.scheduled_state().unwrap();
    assert_eq!(ongoing.run_token, run);
    assert_eq!(ongoing.orchestra.unwrap().sounding_request, 0);

    change_body(&mut document, original);
    let edit = change_body(&mut document, revised);
    assert_eq!(edit.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let candidate = document.prepare_live_orchestra().unwrap();
    let obsolete = Arc::new(AtomicU32::new(candidate.score().revision + 1));
    assert!(matches!(
        session.replace_current_orchestra(candidate.clone(), obsolete),
        Err(DeliveryError::Fenced)
    ));
    let OrchestraApplied::Applied {
        request,
        frame: applied,
        revision: 1,
        ..
    } = session.replace_orchestra(candidate).unwrap()
    else {
        panic!("The corrected Builder body did not apply");
    };
    assert!(applied < before.origin_frame + frame(9.) as u64);
    let corrected = wait_beat(&mut session, 10.);
    assert_eq!(corrected.run_token, run);
    assert_eq!(corrected.origin_frame, before.origin_frame);
    assert_eq!(corrected.orchestra.unwrap().sounding_request, request);

    let undo = document.replay(&edit.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert!(matches!(
        session
            .replace_orchestra(document.prepare_live_orchestra().unwrap())
            .unwrap(),
        OrchestraApplied::Applied { revision: 2, .. }
    ));
    wait_beat(&mut session, 17.);
    let redo = document.replay(&undo.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert!(matches!(
        session
            .replace_orchestra(document.prepare_live_orchestra().unwrap())
            .unwrap(),
        OrchestraApplied::Applied { revision: 3, .. }
    ));
    let after = wait_beat(&mut session, 24.);
    assert_eq!(after.run_token, run);
    assert_eq!(after.origin_frame, before.origin_frame);
    session.stop().unwrap();

    let samples = read_pcm(&path);
    let at = |beat| before.origin_frame as usize + frame(beat);
    let pitch = |beat| {
        startup
            .score()
            .events
            .iter()
            .find(|event| event.start_beat == beat)
            .unwrap()
            .pfields[3]
    };
    for beat in [0.2, 9.08, 16.08, 23.08] {
        let held = gain(&samples, at(beat), 0.085, pitch(0.));
        assert!(
            (0.055..0.065).contains(&held),
            "held gain at beat {beat}: {held}"
        );
    }
    for beat in [9., 23.] {
        let new = gain(&samples, at(beat + 0.08), 0.085, pitch(beat) + 550.);
        assert!(
            (0.040..0.050).contains(&new),
            "replacement gain at beat {beat}: {new}"
        );
        assert!(gain(&samples, at(beat + 0.08), 0.085, pitch(beat)) < 0.005);
    }
    assert!((0.055..0.065).contains(&gain(&samples, at(16.08), 0.085, pitch(16.))));
    assert!(gain(&samples, at(16.08), 0.085, pitch(16.) + 550.) < 0.005);
}

#[test]
fn live_builder_writer_must_belong_to_the_exact_startup_before_launch() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&builder_score(), "voice.blue", "voice").ok);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_orchestra().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    let config = || EngineConfig::new("missing-engine".into(), "missing-zmq".into());
    let refused = |result| {
        assert!(
            matches!(result, Err(blue_host::engine::EngineError::InvalidInput(_))),
            "{result:?}"
        );
    };
    refused(EngineSession::start_live_orchestra(config(), &startup, 1));
    refused(EngineSession::start_live_orchestra_with_plan(
        config(),
        &fixed,
        &writer,
        1,
    ));
    let other = doc.to_realtime_engine_plan().unwrap();
    refused(EngineSession::start_live_orchestra_with_plan(
        config(),
        &startup,
        &other,
        1,
    ));
    let mutations: [fn(&mut blue_data::project::EnginePlan); 7] = [
        |p| p.revision += 1,
        |p| p.controls[0].channel.push('x'),
        |p| p.controls[0].parameter_id.push('x'),
        |p| p.controls[0].manual_locked = true,
        |p| p.controls[0].value = 0.25,
        |p| p.controls[0].max = 2.,
        |p| p.controls.push(p.controls[0].clone()),
    ];
    for mutate in mutations {
        let mut forged = writer.clone();
        mutate(&mut forged);
        refused(EngineSession::start_live_orchestra_with_plan(
            config(),
            &startup,
            &forged,
            1,
        ));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn a_writable_builder_keeps_one_gain_and_held_phase_across_refusal_move_and_apply_pcm() {
    use blue_host::engine::OrchestraApplied;

    // Sustain the later attack long enough to hear both voices change gain.
    let xml = builder_score().replace(
        "<start>9</start><duration>0.5</duration>",
        "<start>9</start><duration>4</duration>",
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "voice.blue", "writer-pcm").ok);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let channel = writer.controls[0].channel.clone();
    let startup = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    let original = startup.authored_body();
    let root = CaptureDirectory::new();
    let reference = root.disk_reference(&doc);
    let path = root.0.join("builder-writer.pcm");
    let mut session =
        EngineSession::start_live_orchestra_with_plan(root.config(&path), &startup, &writer, 1)
            .unwrap();
    let first = wait_beat(&mut session, 1.);
    assert!(matches!(
        session.write_controls(vec![("other".into(), 1.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    change_gain(&mut doc, 0.25);
    session
        .write_controls(vec![(channel.clone(), 0.25)])
        .unwrap();
    change_body(
        &mut doc,
        original.replace("aTone poscil", "aBad linseg 0, aEnv, 1\naTone poscil"),
    );
    let bad = startup.prepare_replacement(&doc, false).unwrap();
    assert!(matches!(
        session.replace_orchestra(bad),
        Err(DeliveryError::Rejected(_))
    ));
    let mut fork = doc.clone();
    change_body(&mut doc, original.replace(", p4", ", p4 + 550"));
    change_body(&mut fork, original.replace(", p4", ", p4 + 330"));
    let stale = startup.prepare_replacement(&doc, false).unwrap();
    move_note(&mut doc, 11.);
    move_note(&mut fork, 11.);
    session
        .publish_scheduled(startup.note_move_score(&doc).unwrap())
        .unwrap();
    for invalid in [
        stale,
        startup.prepare_replacement(&fork, false).unwrap(),
        doc.prepare_live_orchestra().unwrap(),
    ] {
        assert!(matches!(
            session.replace_orchestra(invalid),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    let moved = wait_beat(&mut session, 5.);
    assert_eq!(moved.applied_revision, doc.revision());
    assert_eq!(moved.orchestra.unwrap().sounding_request, 0);
    let candidate = startup.prepare_replacement(&doc, false).unwrap();
    let OrchestraApplied::Applied {
        request,
        frame: applied,
        ..
    } = session.replace_orchestra(candidate).unwrap()
    else {
        panic!("Corrected body did not apply")
    };
    assert!(applied >= moved.frame && applied < first.origin_frame + frame(9.) as u64);
    wait_beat(&mut session, 12.);
    session.write_controls(vec![(channel, 0.75)]).unwrap();
    let last = wait_beat(&mut session, 15.5);
    assert_eq!(last.run_token, first.run_token);
    assert_eq!(last.origin_frame, first.origin_frame);
    assert_eq!(last.orchestra.unwrap().sounding_request, request);
    session.stop().unwrap();

    let held = startup.score().events[0].pfields[3];
    let later = startup.score().events[1].pfields[3];
    let half: Vec<_> = reference.iter().map(|sample| sample * 0.5).collect();
    let center = (applied - first.origin_frame) as usize;
    for side in 0..2 {
        let pcm = read_channel(&path, side);
        let pcm = &pcm[first.origin_frame as usize..];
        let level = |beat, pitch, expected: f64| {
            let actual = gain(pcm, frame(beat), 0.12, pitch);
            assert!(
                (actual - expected).abs() < 0.002,
                "side {side} beat {beat} {pitch} Hz: {actual} vs {expected}"
            );
        };
        level(0.2, held, 0.06);
        level(4., held, 0.03);
        let residual = phase_residual(pcm, &half, center - 128..center + 128);
        assert!(residual < 0.002, "held phase across adoption: {residual}");
        level(9.2, held, 0.03);
        level(9.2, later, 0.);
        level(9.2, later + 550., 0.);
        for (beat, amplitude) in [(11.2, 0.03), (14., 0.09)] {
            level(beat, held, amplitude);
            level(beat, later + 550., amplitude);
            level(beat, later, 0.);
        }
    }
}

mod scheduled_score {
    use super::*;
    mod mixer_order;
    mod mixer_voice;
    mod retire;

    // One dry stereo strip feeding Master, with no inserts or panning.
    fn dry_score(target: u32, first_beats: u32) -> ProjectDocument {
        let (_, mixer) = include_str!("../../../fixtures/scheduled-parameter-mixer.blue")
            .split_once("<mixer ")
            .unwrap();
        let (mixer, _) = mixer.split_once("</mixer>").unwrap();
        let mixer = mixer.replace("panningEnabled=\"true\"", "panningEnabled=\"false\"");
        let xml = FIXTURE
            .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
            .replace(
                "</arrangement>",
                &format!("</arrangement><mixer {mixer}</mixer>"),
            )
            .replace(
                "<arrangement>",
                "<globalOrcSco><globalSco>t 0 240</globalSco></globalOrcSco><arrangement>",
            )
            .replace(
                "arrangementId=\"1\"",
                &format!("arrangementId=\"{target}\""),
            )
            .replace(
                "<instrumentId>1</instrumentId>",
                &format!("<instrumentId>{target}</instrumentId>"),
            )
            .replace("<name>1</name>", &format!("<name>{target}</name>"))
            .replace(
                "<duration>30</duration>",
                &format!("<duration>{first_beats}</duration>"),
            )
            .replace(
                "<start>9</start><duration>0.5</duration>",
                "<start>9</start><duration>12</duration>",
            )
            .replace("<start>16</start>", "<start>24</start>");
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(&xml, "mixer-voice.blue", "mixer-voice");
        assert!(loaded.ok, "{loaded:?}");
        doc
    }

    fn record_attack(mut session: EngineSession) -> usize {
        let origin = wait_beat(&mut session, 2.).origin_frame;
        session.stop().unwrap();
        origin as usize
    }

    // Align to each transport origin, never to the attacks. A Mixer that
    // reads before the source would delay the attack by one control block.
    fn assert_same_attack(
        reference_path: &Path,
        reference_origin: usize,
        candidate_path: &Path,
        candidate_origin: usize,
    ) {
        for side in 0..2 {
            let reference = read_channel(reference_path, side);
            let reference = &reference[reference_origin..][..frame(1.5)];
            let revised = read_channel(candidate_path, side);
            let revised = &revised[candidate_origin..][..frame(1.5)];
            assert_same_note(side, reference, revised);
        }
    }

    fn assert_same_note(side: usize, reference: &[f64], revised: &[f64]) {
        const KSMPS: usize = 64;
        let pitch = 261.6255653005986;
        let expected = 0.12 * 10_f64.powf(-9. / 20.);
        let onset = |pcm: &[f64]| {
            pcm.iter()
                .position(|v| v.abs() > 1e-8)
                .expect("silent attack")
        };
        let first = onset(reference);
        assert!(first < KSMPS, "side {side} reference onset {first}");
        assert_eq!(onset(revised), first, "side {side} candidate onset");
        for pcm in [reference, revised] {
            assert!(
                pcm[frame(1.) + KSMPS..].iter().all(|v| v.abs() < 1e-8),
                "side {side} still sounding after the one-beat note"
            );
            let amplitude = gain(pcm, frame(0.4), 0.12, pitch);
            assert!(
                (amplitude - expected).abs() < 0.001,
                "side {side} gain {amplitude}"
            );
        }
        for (i, (&actual, &baseline)) in revised.iter().zip(reference).enumerate() {
            assert!(
                (actual - baseline).abs() < 1e-8,
                "side {side} frame {i}: {actual} vs {baseline}"
            );
        }
    }
}
