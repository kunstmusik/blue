//! Mixer controls on shared Scores, from the production Play path.
use super::*;
use crate::project::PlaybackSnapshot;
use blue_data::project::{
    ClipsEdit, LiveEdit, MixerEdit, PianoRollEdit, ProjectChange, ProjectDocument, ProjectOperation,
};

const MIXER: &str = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
const SENDS: &str = include_str!("../../../../../rust/fixtures/live-send-study.blue");

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(xml, "shared.blue", id);
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn metered(xml: &str) -> ProjectDocument {
    let xml = xml.replace(
        "<extraRenderTime>",
        "<enableMeters>true</enableMeters><extraRenderTime>",
    );
    let doc = load(&xml, "metered-mixer");
    assert!(doc.realtime_meter_dimensions().is_some());
    doc
}

/// A pass built as Play builds it: the compiled completion, the plain live
/// state of the workbench and `plan_request`.
fn play_as_workbench(
    player: &mut Player,
    doc: &ProjectDocument,
    snapshot: PlaybackSnapshot,
) -> Request {
    let mut completion = snapshot.compile(Arc::default(), Arc::default());
    let plan = completion.result.clone().unwrap();
    let state = plan.live_state(doc).ok();
    let looping = completion.scope.looping();
    let bindings = (
        state,
        completion.shared_score.take(),
        completion.mixer.take(),
    );
    let layout = completion.meter_layout.take();
    let (request, live) =
        player.plan_request(plan, bindings, None, looping, layout, Runtime::default());
    player.live = live;
    request
}

fn built(doc: &ProjectDocument, meters: bool) -> (Player, Request) {
    let mut player = Player::default();
    let snapshot = PlaybackSnapshot::for_test(doc.clone(), meters);
    let request = play_as_workbench(&mut player, doc, snapshot);
    (player, request)
}

#[test]
fn the_first_routed_send_drag_after_play_previews() {
    let doc = load(SENDS, "first-drag");
    let (mut player, request) = built(&doc, false);
    player.position = Some(0.5);
    let send = doc.mixer_snapshot().channels[0].post[0].clone();
    let target = vec![(send.id, send.send.unwrap().parameter_id, 0.75)];
    let preview = |player: &Player| {
        let plan = &request.plan;
        player.preview(&plan.document, plan.revision, target.clone())
    };
    // The worker reports that routing was admitted.
    request
        .queue
        .activate_mixer(request.mixer.as_ref().unwrap());
    assert!(preview(&player).is_some());
}

#[test]
fn an_edit_before_routing_is_admitted_keeps_the_first_drag() {
    let mut doc = load(SENDS, "early-edit");
    let (mut player, request) = built(&doc, false);
    let patch = doc.clips_patch(ClipsEdit::CreateScene {});
    let change = doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    let mixer = request.mixer.as_ref().unwrap();
    request.queue.activate_mixer(mixer);
    player.position = Some(0.5);
    let send = doc.mixer_snapshot().channels[0].post[0].clone();
    let target = vec![(send.id, send.send.unwrap().parameter_id, 0.75)];
    let document = &request.plan.document;
    assert!(player.preview(document, doc.revision(), target).is_some());
}

#[test]
fn a_metered_mixer_score_is_shared_and_keeps_its_live_writer() {
    let doc = metered(MIXER);
    let (player, request) = built(&doc, true);
    assert!(matches!(
        request.shared,
        Some(SharedRequest::Scheduled(_, _, None))
    ));
    assert!(request.shared_writer);
    assert!(request.mixer.is_none());
    // A capability refusal plays ordinary with this same queue.
    assert!(request.queue.same(&player.live.as_ref().unwrap().queue()));
    assert_eq!(request.meters.unwrap().manifest(), "1:2:0,sub_Master");
}

#[test]
fn a_metered_score_with_sends_uses_the_ordinary_writer_and_its_meter_layout() {
    let doc = metered(SENDS);
    let (player, request) = built(&doc, true);
    assert!(request.plan.playback.mixer_gate_bindings.is_some());
    assert!(request.shared.is_none() && !request.shared_writer);
    assert!(request.mixer.is_some() && player.live.is_some());
    assert!(request.meters.is_some());
}

#[test]
fn shared_selection_keeps_ordinary_playback_for_ineligible_mixers() {
    let looped = MIXER.replace(
        "</blueData>",
        "<loopRendering>true</loopRendering></blueData>",
    );
    let automated = MIXER.replace(
        r#"value="-6" bdresolution="-1"/>"#,
        r#"value="-6" bdresolution="-1" automationEnabled="true"><line version="2" min="-96" max="12" bdresolution="-1" rightBound="false"><linePoint x="0" y="-6"/><linePoint x="4" y="-12"/></line></parameter>"#,
    );
    for xml in [looped, automated] {
        let doc = load(&xml, "ineligible");
        let (player, request) = built(&doc, false);
        assert!(request.shared.is_none() && !request.shared_writer);
        assert!(player.live.is_some());
    }
}

#[test]
fn a_commit_as_the_first_routed_action_keeps_the_delta() {
    let mut doc = load(SENDS, "first-commit");
    let (mut player, request) = built(&doc, false);
    player.position = Some(0.5);
    request
        .queue
        .activate_mixer(request.mixer.as_ref().unwrap());
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
        target,
        level: -12.,
    });
    let change = doc.submit(ProjectOperation::Mixer(patch));
    let kind = change.unwrap().unwrap().inverse.live_edit().unwrap();
    player.reconcile(Some((&doc, kind)));
    assert!(player.live.is_some(), "{}", player.messages());
    let mut writes = Vec::new();
    live::Delivery::default()
        .record(&request.plan, &request.queue, &mut writes)
        .unwrap();
    assert!(
        matches!(writes.as_slice(), [only] if only.ends_with("=-12")),
        "{writes:?}"
    );
}

/// A shared run whose worker has observed playback, without an engine.
struct Sounding {
    doc: ProjectDocument,
    player: Player,
    request: Request,
    schedule: Schedule,
}

impl Sounding {
    fn new() -> Self {
        let doc = metered(MIXER);
        let (mut player, request) = built(&doc, true);
        let Some(SharedRequest::Scheduled(_, schedule, _)) = &request.shared else {
            panic!("expected shared playback");
        };
        let schedule = schedule.clone();
        schedule.activate();
        player.server = Some(Run {
            audition: None,
            schedule: Some(schedule.clone()),
            launcher: None,
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        player.position = Some(0.5);
        Self {
            doc,
            player,
            request,
            schedule,
        }
    }

    fn reconcile(&mut self, change: &ProjectChange) {
        let kind = change.inverse.live_edit().unwrap();
        self.player.reconcile(Some((&self.doc, kind)));
        self.assert_current();
    }

    fn assert_current(&self) {
        assert!(self.player.server.is_some(), "{}", self.player.messages());
        let layout = self.request.meters.as_ref().unwrap().layout();
        let (document, revision) = (self.doc.document_id(), self.doc.revision());
        assert!(self.player.meter_matches(layout, document, revision));
    }

    fn mixer(&mut self, edit: MixerEdit) -> ProjectChange {
        let patch = self.doc.mixer_patch(edit);
        let change = self.doc.submit(ProjectOperation::Mixer(patch));
        let change = change.unwrap().unwrap();
        self.reconcile(&change);
        change
    }

    fn level(&mut self, level: f64) -> ProjectChange {
        let target = self.doc.mixer_snapshot().channels[0].id.clone();
        self.mixer(MixerEdit::SetChannelLevel { target, level })
    }

    fn mute(&mut self, muted: bool) {
        let target = self.doc.mixer_snapshot().channels[0].id.clone();
        self.mixer(MixerEdit::SetChannelGates {
            target,
            muted: Some(muted),
            solo: None,
        });
    }

    fn replay(&mut self, change: &ProjectChange) -> ProjectChange {
        let next = self.doc.replay(&change.inverse).unwrap();
        self.reconcile(&next);
        next
    }

    /// The committed writes in the order the engine receives them.
    fn drain(&self, delivery: &mut live::Delivery) -> Vec<String> {
        let mut writes = Vec::new();
        delivery
            .record(&self.request.plan, &self.request.queue, &mut writes)
            .unwrap();
        writes
    }
}

fn move_note(doc: &mut ProjectDocument, start: f64) -> ProjectChange {
    let roll = doc.piano_roll_targets()[0].id.clone();
    let note = doc.piano_roll(&roll).unwrap().notes[1].clone();
    let patch = doc.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index: 1,
            start,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    let change = doc.submit(ProjectOperation::PianoRoll(patch));
    change.unwrap().unwrap()
}

#[test]
fn control_edits_and_note_moves_keep_one_revision_and_one_order() {
    let mut run = Sounding::new();
    let applied = run.doc.prepare_scheduled_score_with(true).unwrap();
    let mut delivery = live::Delivery::default();

    run.level(-9.);
    let moved = move_note(&mut run.doc, 11.);
    run.reconcile(&moved);
    // A control edit, then a note move after a gate.
    run.level(-12.);
    run.mute(true);
    let again = move_note(&mut run.doc, 12.);
    run.reconcile(&again);
    assert_eq!(
        run.drain(&mut delivery),
        ["source-level=-9", "source-level=-12", "gates=[0, 1]"]
    );
    let moves = run.schedule.take_moves();
    assert_eq!(moves.len(), 2);
    let mut last = applied;
    for (document, beat) in moves.iter().zip([11., 12.]) {
        let candidate = document.prepare_scheduled_note_move(&last, true).unwrap();
        assert_eq!(
            candidate.note_move_from(&last).unwrap().new_start_beat,
            beat
        );
        last = candidate;
    }

    // Preview then cancel returns to the committed level.
    let target = {
        let plan = &run.request.plan;
        let binding = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "source-level")
            .unwrap();
        (binding.owner.clone(), binding.parameter_id.clone(), -30.)
    };
    let preview = run.player.preview(
        run.doc.document_id(),
        run.doc.revision(),
        vec![target.clone()],
    );
    assert_eq!(run.drain(&mut delivery), ["source-level=-30"]);
    drop(preview.unwrap());
    assert_eq!(run.drain(&mut delivery), ["source-level=-12"]);

    // Undo and redo of a control edit and of a note move.
    let undone = run.replay(&again);
    assert_eq!(run.schedule.take_moves().len(), 1);
    run.replay(&undone);
    run.schedule.take_moves();
    let target = run.doc.mixer_snapshot().channels[0].id.clone();
    let louder = run.mixer(MixerEdit::SetChannelLevel { target, level: -6. });
    let quieter = run.replay(&louder);
    run.replay(&quieter);
    assert_eq!(
        run.drain(&mut delivery),
        ["source-level=-6", "source-level=-12", "source-level=-6"]
    );

    // A dormant grid edit writes nothing and keeps both revisions current.
    let patch = run.doc.clips_patch(ClipsEdit::CreateScene {});
    let change = run.doc.submit(ProjectOperation::Clips(patch));
    let change = change.unwrap().unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Clips));
    run.reconcile(&change);
    assert!(run.drain(&mut delivery).is_empty());
    let after = move_note(&mut run.doc, 13.);
    run.reconcile(&after);
    run.level(-3.);

    // An edit the pass can no longer take is never dropped silently.
    assert!(
        run.request
            .queue
            .finish_pass()
            .unwrap_err()
            .contains("Play again")
    );
    let target = run.doc.mixer_snapshot().channels[0].id.clone();
    let patch = run
        .doc
        .mixer_patch(MixerEdit::SetChannelLevel { target, level: -1. });
    let change = run.doc.submit(ProjectOperation::Mixer(patch));
    let change = change.unwrap().unwrap();
    let kind = change.inverse.live_edit().unwrap();
    run.player.reconcile(Some((&run.doc, kind)));
    assert!(run.player.server.is_none());
    assert!(run.player.messages().contains("Play again"));
}

#[test]
fn edits_before_the_first_position_stop_the_pass() {
    let mut run = Sounding::new();
    run.player.position = None;
    let target = run.doc.mixer_snapshot().channels[0].id.clone();
    let patch = run
        .doc
        .mixer_patch(MixerEdit::SetChannelLevel { target, level: -9. });
    let change = run.doc.submit(ProjectOperation::Mixer(patch));
    let kind = change.unwrap().unwrap().inverse.live_edit().unwrap();
    run.player.reconcile(Some((&run.doc, kind)));
    assert!(run.player.server.is_none() && !run.player.active());
}

const RATE: usize = 48_000;

/// Run a production request on the real engine and drive it from the UI side.
/// `step` sees each observed position until the worker ends.
fn perform_on_engine(
    player: &mut Player,
    request: Request,
    mut step: impl FnMut(&mut Player, f64),
) -> Vec<f64> {
    let capture = request.capture_path.clone().unwrap();
    player.server = Some(Run::start(request, player.generation.clone()).unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while player.server.is_some() {
        assert!(std::time::Instant::now() < deadline, "the pass never ended");
        player.poll_server();
        if let Some(elapsed) = player.position {
            step(player, elapsed);
        }
        thread::sleep(std::time::Duration::from_millis(10));
    }
    player.refresh_messages();
    assert_eq!(
        player.outcome.as_deref(),
        Some("Finished"),
        "{}",
        player.messages()
    );
    assert!(
        !player.messages().contains("Playing the prepared Score"),
        "shared playback fell back: {}",
        player.messages()
    );
    // The left lane from the first audible frame, where the Score starts.
    let bytes = std::fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let left: Vec<f64> = bytes[16..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect();
    let start = left.iter().position(|v| v.abs() > 1e-6).unwrap();
    left[start..].to_vec()
}

fn window(signal: &[f64], from: f64, seconds: f64) -> &[f64] {
    let start = (from * RATE as f64) as usize;
    &signal[start..start + (seconds * RATE as f64) as usize]
}

/// Amplitude of one frequency in a Hann window.
fn tone(signal: &[f64], frequency: f64) -> f64 {
    let (mut re, mut im, mut sum) = (0., 0., 0.);
    for (n, value) in signal.iter().enumerate() {
        let phase = std::f64::consts::TAU * n as f64 / signal.len() as f64;
        let weight = 0.5 - 0.5 * phase.cos();
        let angle = std::f64::consts::TAU * frequency * n as f64 / RATE as f64;
        re += weight * value * angle.cos();
        im += weight * value * angle.sin();
        sum += weight;
    }
    2. * f64::hypot(re, im) / sum
}

fn close(measured: f64, expected: f64) {
    assert!(
        (measured - expected).abs() <= expected * 0.02 + 1e-6,
        "measured {measured}, expected {expected}"
    );
}

fn submit(player: &mut Player, doc: &mut ProjectDocument, operation: ProjectOperation) {
    let change = doc.submit(operation).unwrap().unwrap();
    player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
    assert!(player.server.is_some(), "{}", player.messages());
}

fn set_level(player: &mut Player, doc: &mut ProjectDocument, level: f64) {
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level });
    submit(player, doc, ProjectOperation::Mixer(patch));
}

fn set_mute(player: &mut Player, doc: &mut ProjectDocument, muted: bool) {
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
        target,
        muted: Some(muted),
        solo: None,
    });
    submit(player, doc, ProjectOperation::Mixer(patch));
}

/// Pause once `elapsed` passes `at`, commit `level` while the pause holds,
/// then Resume. Returns the next phase.
fn pause_edit_resume(
    player: &mut Player,
    doc: &mut ProjectDocument,
    phase: u8,
    elapsed: f64,
    at: f64,
    level: f64,
    since: &mut std::time::Instant,
) -> u8 {
    let held = since.elapsed() > std::time::Duration::from_millis(400);
    let status = player.ordinary_pause_status();
    match (phase, status) {
        (0, Some(state)) if elapsed >= at => {
            let pause = OrdinaryPauseCommand::Pause;
            player.command_ordinary_pause(state.run, pause).unwrap();
            1
        }
        (1, Some(state)) if state.paused => {
            set_level(player, doc, level);
            *since = std::time::Instant::now();
            2
        }
        (2, Some(state)) if held => {
            let resume = OrdinaryPauseCommand::Resume;
            player.command_ordinary_pause(state.run, resume).unwrap();
            3
        }
        _ => phase,
    }
}

fn gain(db: f64) -> f64 {
    10_f64.powf(db / 20.)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn a_shared_scheduled_score_sounds_level_mute_note_move_and_paused_edits() {
    // A held C4, an E4 moved from 2.5 to 3.5 and a G4 at 5 seconds.
    let start = MIXER.find("          <pianoNote>").unwrap();
    let end = MIXER.rfind("</pianoNote>").unwrap() + "</pianoNote>".len();
    let note = |start: f64, duration: f64, degree: u8| {
        format!(
            "<pianoNote><start>{start}</start><duration>{duration}</duration><octave>8</octave><scaleDegree>{degree}</scaleDegree></pianoNote>"
        )
    };
    let xml = [
        &MIXER[..start],
        &note(0., 30., 0),
        &note(2.5, 0.5, 4),
        &note(5., 1., 7),
        &MIXER[end..],
    ]
    .concat()
    .replace(
        "</blueData>",
        "<renderEndTime>6.5</renderEndTime></blueData>",
    );
    let mut doc = load(&xml, "scheduled-pcm");
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("score.pcm"));
    let snapshot = PlaybackSnapshot::for_test(doc.clone(), false);
    let request = play_as_workbench(&mut player, &doc, snapshot);
    assert!(request.shared_writer);

    let (mut phase, mut paused, mut since) = (0, 0, std::time::Instant::now());
    let signal = perform_on_engine(&mut player, request, |player, elapsed| match phase {
        0 if elapsed >= 0.8 => {
            set_level(player, &mut doc, -15.);
            let moved = move_note(&mut doc, 3.5);
            player.reconcile(Some((&doc, moved.inverse.live_edit().unwrap())));
            phase = 1;
        }
        1 if elapsed >= 1.6 => {
            set_mute(player, &mut doc, true);
            phase = 2;
        }
        2 if elapsed >= 2.1 => {
            set_mute(player, &mut doc, false);
            phase = 3;
        }
        3 => {
            paused = pause_edit_resume(player, &mut doc, paused, elapsed, 4.3, -9., &mut since);
        }
        _ => {}
    });

    const C4: f64 = 261.625_565_300_598_6;
    const E4: f64 = 329.627_556_912_869_9;
    const G4: f64 = 391.995_435_981_749_4;
    let at = |from, frequency| tone(window(&signal, from, 0.25), frequency);
    let committed = at(0.3, C4);
    let lowered = at(1.1, C4);
    let muted = at(1.75, C4);
    let unmuted = at(2.2, C4);
    let old_onset = at(2.65, E4);
    let moved = at(3.6, E4);
    let resumed = signal
        .as_chunks::<{ RATE / 20 }>()
        .0
        .iter()
        .position(|block| tone(block, G4) > 0.5 * lowered)
        .expect("the note after Resume") as f64
        / 20.;
    let after_pause = at(resumed + 0.2, G4);
    println!(
        "scheduled C4 {committed} level {lowered} mute {muted} unmute {unmuted} \
         E4 at old onset {old_onset} moved {moved} G4 after Resume {after_pause} at {resumed}"
    );
    close(lowered / committed, gain(-12.));
    assert!(muted < committed * 1e-3, "{muted}");
    close(unmuted, lowered);
    assert!(old_onset < lowered * 0.02, "{old_onset}");
    // The moved note keeps the changed level.
    close(moved, lowered);
    close(after_pause / committed, gain(-6.));
    assert!(resumed > 5.3, "the pause is in the capture: {resumed}");
}

#[test]
#[cfg(unix)]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn a_shared_track_score_sounds_level_mute_and_paused_edits() {
    use crate::test_support::TRACK_MEDIA;
    let dir = tempfile::tempdir().unwrap();
    // Six seconds of a constant 0.25 on the left.
    let data = 6 * RATE as u32 * 4;
    let mut wave = Vec::from(b"RIFF".as_slice());
    wave.extend((36 + data).to_le_bytes());
    wave.extend(b"WAVEfmt ");
    wave.extend(16_u32.to_le_bytes());
    wave.extend([1, 0, 2, 0]);
    wave.extend((RATE as u32).to_le_bytes());
    wave.extend((RATE as u32 * 4).to_le_bytes());
    wave.extend([4, 0, 16, 0]);
    wave.extend(b"data");
    wave.extend(data.to_le_bytes());
    for _ in 0..6 * RATE {
        wave.extend(8192_i16.to_le_bytes());
        wave.extend((-4096_i16).to_le_bytes());
    }
    std::fs::write(dir.path().join("source.wav"), wave).unwrap();
    let xml = TRACK_MEDIA
        .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
        .replace("<mixer>", r#"<mixer panningEnabled="true">"#)
        .replace("<fileStart>0.125</fileStart>", "<fileStart>0</fileStart>")
        .replace("<startTime>1</startTime>", "<startTime>0</startTime>")
        .replace("<duration>0.75</duration>", "<duration>5</duration>")
        .replace("<renderStartTime>1.25", "<renderStartTime>0")
        .replace("<renderEndTime>1.625", "<renderEndTime>5");
    let mut doc = load(&xml, "track-pcm");
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("track.pcm"));
    let snapshot = PlaybackSnapshot::for_test(doc.clone(), false).with_host(blue_host::Options {
        audio_root: Some(dir.path().canonicalize().unwrap()),
        ..Default::default()
    });
    let request = play_as_workbench(&mut player, &doc, snapshot);
    assert!(matches!(request.shared, Some(SharedRequest::TrackMedia(_))));
    assert!(request.shared_writer);

    let (mut phase, mut paused, mut since) = (0, 0, std::time::Instant::now());
    let signal = perform_on_engine(&mut player, request, |player, elapsed| match phase {
        0 if elapsed >= 0.8 => {
            set_level(player, &mut doc, -12.);
            phase = 1;
        }
        1 if elapsed >= 1.6 => {
            set_mute(player, &mut doc, true);
            phase = 2;
        }
        2 if elapsed >= 2.1 => {
            set_mute(player, &mut doc, false);
            phase = 3;
        }
        3 => {
            paused = pause_edit_resume(player, &mut doc, paused, elapsed, 3., -6., &mut since);
        }
        _ => {}
    });

    let at = |from: f64| {
        let samples = window(&signal, from, 0.2);
        samples.iter().sum::<f64>() / samples.len() as f64
    };
    let committed = at(0.3);
    let lowered = at(1.1);
    let muted = at(1.75);
    let unmuted = at(2.3);
    let last = signal.iter().rposition(|v| v.abs() > 1e-6).unwrap() as f64 / RATE as f64;
    let after_pause = at(last - 0.6);
    println!(
        "track level {committed} lowered {lowered} mute {muted} unmute {unmuted} \
         after Resume {after_pause}, ends at {last}"
    );
    close(lowered / committed, gain(-12.));
    assert!(muted.abs() < committed * 1e-3, "{muted}");
    close(unmuted, lowered);
    close(after_pause / committed, gain(-6.));
    assert!(last > 5.3, "the pause is in the capture: {last}");
}
