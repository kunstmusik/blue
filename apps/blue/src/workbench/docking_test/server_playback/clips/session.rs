//! One launcher, two Tracks and three managed input owners. Source changes
//! must leave the other Track's oscillator on the same sample clock.
use super::*;
use crate::test_support::interleaved_pcm16;
use blue_data::project::BlueLiveTrigger;

mod cumulative;
mod orchestra;
mod rejection;
mod routes;

const RATE: usize = 48_000;
const WINDOW: usize = RATE / 10;
// All tones have integral cycles in a window. The held Track deliberately
// has a non-integral cycle per control block, exposing an accidental restart.
const TONES: [f64; 6] = [2250., 1560., 1500., 3000., 3750., 4500.];

fn session_study() -> String {
    let xml = study(64)
        .replace(
            "blueMixerOut aTone, aTone",
            "blueMixerOut aTone, aTone * 0.5",
        )
        .replace(" 1 440 0.12\n", " 1 1500 0.12\n")
        .replace(
            "<subjectiveDuration>4</subjectiveDuration>",
            "<subjectiveDuration>64</subjectiveDuration>",
        )
        .replace("i1 0 3.9 220 0.12", "i1 0 63.9 2250 0.12")
        .replace("i1 0 3.9 440 0.12", "i1 0 63.9 780 0.12");
    with_live_probe(&xml)
}

fn with_live_probe(xml: &str) -> String {
    xml.replace("</blueData>", r#"<liveData><tempo>60</tempo><liveObjectBins columns="1" rows="1"><bin>
          <liveObject uniqueId="probe"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore">
            <name>Probe</name><score>i1 0 24 3000 0.09</score>
          </soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#)
}

fn device_mapping(xml: &str) -> String {
    // A three-degree scale puts key 69 exactly three octaves above 468.75 Hz.
    // This keeps the real device mapping on its own phase-aligned probe tone.
    xml.replace(
        "</blueData>",
        r#"<midiInputProcessor>
        <keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping>
        <ampConstant>0.07</ampConstant>
        <scale><baseFrequency>468.75</baseFrequency><octave>2</octave>
        <ratios><ratio>1</ratio><ratio>1.25</ratio><ratio>1.5</ratio></ratios>
        </scale></midiInputProcessor></blueData>"#,
    )
}

fn check_levels(lanes: &[Vec<f64>; 2], expected: [f64; 6], label: &str) {
    for (lane, samples) in lanes.iter().enumerate() {
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let scale = [1., 0.5][lane];
        for (hz, level) in TONES.into_iter().zip(expected) {
            let measured = amplitude(samples, RATE as f64, hz);
            let want = scale * level;
            assert!(
                (measured - want).abs() < 0.005,
                "{label}, lane {lane}, {hz} Hz: {measured}, expected {want}"
            );
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct HeldClip {
    token: u64,
    track: u32,
    instance: u64,
    activation: (u64, u32),
}

impl HeldClip {
    fn observe(status: &crate::engine::LauncherStatus) -> Self {
        let state = status.state.as_ref().unwrap();
        let high = status
            .bindings
            .iter()
            .find(|b| b.clip_id == "high")
            .unwrap();
        let track = state
            .tracks
            .iter()
            .find(|t| t.track_key == high.track_key)
            .unwrap();
        assert_eq!(track.source, ClipSource::Clip(high.instance_id));
        // Compare the published phase to the native activation clock. The
        // audible sine alone cannot expose a slip of a whole number of cycles.
        let activation = status.activations[&track.track_key];
        let elapsed = state.frame.checked_sub(activation.0).unwrap();
        let (phase, cycle) = track.phase_frames.unwrap();
        assert!(
            (phase - elapsed as f64 % cycle).abs() < 0.00001,
            "reported={phase}, elapsed={elapsed}, period={cycle}"
        );
        Self {
            token: state.run_token,
            track: track.track_key,
            instance: high.instance_id,
            activation,
        }
    }
}

struct Witness<'a> {
    path: &'a Path,
    player: &'a Entity<Player>,
    run: u64,
    held: HeldClip,
    phase: Option<f64>,
    score: Option<(u64, f64)>,
}

impl<'a> Witness<'a> {
    fn new(
        cx: &mut VisualTestContext,
        path: &'a Path,
        player: &'a Entity<Player>,
        powered: bool,
    ) -> Self {
        let (run, held) = cx.update(|_, cx| {
            let owner = player.read(cx);
            assert!(matches!(
                owner.generation.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            let status = owner.clips_status().unwrap();
            assert_eq!(status.powered, powered);
            assert!(!status.ordinary);
            assert!(!status.state.as_ref().unwrap().score_participating);
            (status.run, HeldClip::observe(status))
        });
        Self {
            path,
            player,
            run,
            held,
            phase: None,
            score: None,
        }
    }

    fn await_retirement(&self, cx: &mut VisualTestContext, lease: &crate::engine::input::Port) {
        // Player detaches before the worker finishes retiring the engine.
        // The generation lock spans the full worker and session teardown.
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let retired = cx.update(|_, cx| {
                let owner = self.player.read(cx);
                assert!(!owner.active(), "unexpected restart of Project Audio");
                owner.generation.try_lock().is_ok()
            });
            if retired && !lease.ready() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "run {}: worker retired {retired}, input ready {}",
                self.run,
                lease.ready()
            );
            drive(cx);
        }
        assert!(lease.press(1, 4500., 0.05).is_err());
    }

    fn playing_score(&self, cx: &mut VisualTestContext) -> (u64, f64) {
        cx.update(|_, cx| {
            let player = self.player.read(cx);
            let status = player.clips_status().unwrap();
            assert_eq!(status.run, self.run);
            let state = status.state.as_ref().unwrap();
            assert_eq!(state.transport, ScheduledTransport::Playing);
            assert!(state.score_participating && !player.transport_pending());
            (state.run_token, state.beat)
        })
    }

    fn begin_score(&mut self, cx: &mut VisualTestContext) {
        let next = self.playing_score(cx);
        if let Some((previous, _)) = self.score.replace(next) {
            assert_ne!(next.0, previous, "replay must start a fresh transport");
        } else {
            assert_eq!(
                next.0, self.held.token,
                "join must keep the Clips transport"
            );
        }
    }

    // All tones except the second Track complete whole cycles per 64-frame
    // block. Anchor that Track once to its reported launch clock, never to PCM.
    fn check_frame(&self, label: &str, frame: usize, left: f64, right: f64, expected: [f64; 6]) {
        let launch = self.held.activation.0 as f64;
        let frame = frame as f64;
        let reference: f64 = TONES
            .into_iter()
            .zip(expected)
            .map(|(hz, level)| {
                let origin = if hz == TONES[1] { launch } else { 0. };
                level * (std::f64::consts::TAU * hz * (frame - origin) / RATE as f64).sin()
            })
            .sum();
        for (lane, (actual, predicted)) in [(left, reference), (right, reference * 0.5)]
            .into_iter()
            .enumerate()
        {
            assert!(
                (actual - predicted).abs() < 0.0001,
                "{label}, frame {frame}, launch {launch}, lane {lane}: {actual} vs {predicted}"
            );
        }
    }

    fn measure(&mut self, cx: &mut VisualTestContext, label: &str, expected: [f64; 6]) {
        self.measure_with_notice(cx, label, expected, false);
    }

    fn measure_with_notice(
        &mut self,
        cx: &mut VisualTestContext,
        label: &str,
        expected: [f64; 6],
        deferred: bool,
    ) {
        // Wait for new PCM, allowing the worker to deliver queued controls
        // and the fader and gate ramps to settle before the measured window.
        let start = fs::metadata(self.path).map_or(0, |m| m.len());
        let deadline = Instant::now() + Duration::from_secs(5);
        while fs::metadata(self.path).map_or(0, |m| m.len()) < start + (WINDOW * 16 * 4) as u64 {
            drive(cx);
            cx.update(|_, cx| {
                let player = self.player.read(cx);
                assert!(
                    player.active() && !player.failed && Instant::now() < deadline,
                    "{label}: {}",
                    player.messages()
                );
            });
        }
        cx.update(|_, cx| {
            let player = self.player.read(cx);
            let status = player.clips_status().unwrap();
            assert_eq!(status.run, self.run, "{label}");
            if expected[1] > 0. {
                assert_eq!(HeldClip::observe(status), self.held, "{label}");
                assert_eq!(
                    status.state.as_ref().unwrap().score_participating,
                    self.score.is_some(),
                    "{label}"
                );
            }
            assert_eq!(
                player.messages().contains("next Play")
                    || player.messages().contains("turn Project Audio off"),
                deferred,
                "{label}: {}",
                player.messages()
            );
        });
        // While Clips still own both Tracks the Score is already running,
        // but its first tone becomes audible only on Return.
        if expected[2] > 0. || (self.score.is_some() && expected[1] > 0.) {
            let (token, beat) = self.score.unwrap();
            let next = self.playing_score(cx);
            assert_eq!(next.0, token, "{label}: Score transport restarted");
            assert!(
                next.1 > beat,
                "{label}: Score stayed at {beat} or went back to {}",
                next.1
            );
            self.score = Some(next);
        }
        let bytes = fs::read(self.path).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            RATE as u32
        );
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
        let frames = bytes[16..].as_chunks::<16>().0;
        let first = frames.len() - WINDOW;
        let lanes = [0, 8].map(|lane| {
            frames[first..]
                .iter()
                .map(|frame| f64::from_le_bytes(frame[lane..lane + 8].try_into().unwrap()))
                .collect()
        });
        check_levels(&lanes, expected, label);
        for (offset, (&left, &right)) in lanes[0].iter().zip(&lanes[1]).enumerate() {
            self.check_frame(label, first + offset, left, right, expected);
        }
        if expected == [0.; 6] {
            for (lane, samples) in lanes.iter().enumerate() {
                let peak = samples.iter().map(|v| v.abs()).fold(0., f64::max);
                let rms = (samples.iter().map(|v| v * v).sum::<f64>() / WINDOW as f64).sqrt();
                assert!(
                    peak < 1e-7 && rms < 1e-8,
                    "{label}, lane {lane}: peak {peak}, RMS {rms}"
                );
            }
        }
        if expected[1] > 0. {
            let (s, c) = lanes[0]
                .iter()
                .enumerate()
                .fold((0., 0.), |(s, c), (i, v)| {
                    let t = std::f64::consts::TAU * TONES[1] * (first + i) as f64 / RATE as f64;
                    (s + v * t.sin(), c + v * t.cos())
                });
            let phase = c.atan2(s);
            let initial = *self.phase.get_or_insert(phase);
            assert!(
                (phase - initial).cos() > 0.999,
                "{label}: held Track changed phase from {initial} to {phase}"
            );
        }
    }
}

fn fader(shell: &Entity<Workbench>, cx: &mut VisualTestContext, channel: &str) {
    apply(shell, cx, |doc| {
        let target = doc
            .mixer_snapshot()
            .channels
            .into_iter()
            .find(|c| c.name == channel)
            .unwrap()
            .id;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target,
            level: -6.0206,
        }))
        .into()
    });
}

fn join(shell: &Entity<Workbench>, player: &Entity<Player>, cx: &mut VisualTestContext) -> u32 {
    command(shell, player, cx, LauncherCommand::PlayScore);
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        drive(cx);
        let ready = cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(p.active() && Instant::now() < deadline, "{}", p.messages());
            let s = p.clips_status()?;
            (s.state.as_ref()?.score_participating && !p.transport_pending()).then(|| {
                s.bindings
                    .iter()
                    .find(|b| b.clip_id == "low")
                    .unwrap()
                    .track_key
            })
        });
        if let Some(key) = ready {
            return key;
        }
    }
}

fn return_first(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    first: u32,
) {
    command(
        shell,
        player,
        cx,
        LauncherCommand::Return(vec![first], ClipGrid::Immediate),
    );
    settle(player, cx, 1);
}

fn trigger(
    shell: &Entity<Workbench>,
    cx: &mut VisualTestContext,
) -> blue_data::project::BlueLiveBatch {
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap()
    })
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn powered_mixer_keeps_clip_phase_score_and_managed_owners(cx: &mut TestAppContext) {
    let (dir, path, input) = editable(&session_study());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("powered.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    witness.measure(cx, "scene", [0.12, 0.18, 0., 0., 0., 0.]);
    let port = cx.update(|_, cx| player.read(cx).clips_status().unwrap().input.clone());
    let lease = port.lease().unwrap();
    let midi = lease
        .press_midi(MidiTarget::Number(1), 84, 3750., 0.07)
        .unwrap();
    let check_lease = |cx: &mut VisualTestContext| {
        assert!(midi.active() && lease.ready());
        cx.update(|_, cx| {
            let current = player.read(cx).clips_status().unwrap();
            assert!(lease.same_run(&current.input.lease().unwrap()));
        });
    };
    let scene = [0.12, 0.18, 0., 0., 0.07, 0.];
    witness.measure(cx, "MIDI over Clips", scene);
    check_lease(cx);
    let first = join(&shell, &player, cx);
    witness.begin_score(cx);
    witness.measure(cx, "MIDI over joined transport", scene);
    check_lease(cx);
    return_first(&shell, &player, cx, first);
    witness.measure(
        cx,
        "MIDI over returned Score",
        [0., 0.18, 0.12, 0., 0.07, 0.],
    );
    check_lease(cx);

    lease.trigger(trigger(&shell, cx)).unwrap();
    // Independent held batch, through the same press_notes seam used by Piano Roll.
    let preview = lease.press(1, 4500., 0.05).unwrap();
    let joined = [0., 0.18, 0.12, 0.09, 0.07, 0.05];
    witness.measure(cx, "all owners", joined);
    // Instrument 1 carries Score and every managed voice. The still-playing
    // second Track has a separate strip and must retain its original gain.
    fader(&shell, cx, "1");
    witness.measure(cx, "managed gain", [0., 0.18, 0.06, 0.045, 0.035, 0.025]);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "managed gain restored", joined);
    fader(&shell, cx, "Room");
    for _ in 0..3 {
        apply(&shell, cx, |_| Command::Undo);
        apply(&shell, cx, |_| Command::Redo);
    }
    assert!(midi.active() && preview.active() && lease.ready());
    witness.measure(cx, "return gain", [0., 0.15, 0.12, 0.09, 0.07, 0.05]);
    drop(preview);
    witness.measure(cx, "preview released", [0., 0.15, 0.12, 0.09, 0.07, 0.]);
    lease.all_notes_off();
    assert!(!lease.ready() && !midi.active());
    witness.measure(cx, "All Notes Off", [0., 0.15, 0.12, 0., 0., 0.]);
    assert!(lease.press(1, 4500., 0.05).is_err());
    assert!(port.ready());
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::StopAll(ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    witness.measure(cx, "Stop All Clips", [0., 0., 0.12, 0., 0., 0.]);
    click_transport(cx, "blue-stop");
    witness.measure(cx, "powered idle", [0.; 6]);
    assert!(cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .transport
            == ScheduledTransport::Parked
    }));
    fader(&shell, cx, "1");
    let fresh = port.lease().unwrap();
    let key = fresh
        .press_midi(MidiTarget::Number(1), 84, 3750., 0.07)
        .unwrap();
    witness.measure(cx, "idle fader", [0., 0., 0., 0., 0.035, 0.]);
    drop(key);
    // All edits reached this pass. Toolbar Play should reuse the parked
    // session, with fresh transport authority and the same input port.
    click_transport(cx, "blue-play");
    settle(&player, cx, 0);
    witness.begin_score(cx);
    witness.measure(cx, "replayed Score", [0., 0., 0.06, 0., 0., 0.]);
    assert!(fresh.ready());
    cx.update(|_, cx| {
        let current = player.read(cx).clips_status().unwrap();
        assert!(fresh.same_run(&current.input.lease().unwrap()));
    });
    click_transport(cx, "blue-audio");
    assert!(!cx.update(|_, cx| player.read(cx).active()));
    witness.await_retirement(cx, &fresh);
    // Save through the desktop and compile a fresh document from the
    // written bytes. Reopening the full window is a separate UI check.
    apply(&shell, cx, |_| Command::Save);
    let mut reopened = ProjectDocument::default();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(reopened.load_xml(&saved, "saved.blue", "shared-reopen").ok);
    let disk = reopened.to_disk_csd().unwrap();
    let (rate, samples) = interleaved_pcm16(&Player::render_test_wave(&disk));
    assert_eq!(rate, RATE as u32);
    let lanes = [0, 1].map(|lane| {
        samples[WINDOW * 2..WINDOW * 4]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| f64::from(s[lane]) / 32768.)
            .collect()
    });
    check_levels(&lanes, [0., 0., 0.06, 0., 0., 0.], "fresh Disk");
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn automatic_mixer_start_keeps_off_edits_and_stops_the_shared_owner(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&session_study());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("automatic.pcm");
    let player = capture(&shell, cx, &pcm);
    fader(&shell, cx, "Second");
    assert!(!cx.update(|_, cx| player.read(cx).active()));
    assert!(!pcm.exists());
    start(&player, &shell, cx);
    settle(&player, cx, 2);
    let mut witness = Witness::new(cx, &pcm, &player, false);
    witness.measure(cx, "fresh launcher", [0.12, 0.09, 0., 0., 0., 0.]);
    let first = join(&shell, &player, cx);
    witness.begin_score(cx);
    return_first(&shell, &player, cx, first);
    witness.measure(cx, "automatic join", [0., 0.09, 0.12, 0., 0., 0.]);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "undo after startup", [0., 0.18, 0.12, 0., 0., 0.]);
    let lease = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap()
    });
    click_transport(cx, "blue-stop");
    assert!(!cx.update(|_, cx| player.read(cx).active()));
    apply(&shell, cx, |_| Command::Redo);
    witness.await_retirement(cx, &lease);
}
