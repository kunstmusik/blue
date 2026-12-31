//! Live panning on one ordinary Score pass. Compare the complex amplitude
//! of each input in each output against the same note at startup.
use super::*;
use crate::history::ProjectHistory;
use blue_data::project::{MixerPanControl as Control, MixerPanMode as Mode};

fn project(routed: bool) -> ProjectDocument {
    // A global orchestra makes the original ordinary test ineligible
    // for the companion. Keep the same two independent tones on both.
    let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .replace("44100", "48000")
        .replace("<mixer>", r#"<mixer panningEnabled="true" panLawDb="-3">"#)
        .replace(
            "</arrangement>",
            if routed {
                "</arrangement>"
            } else {
                "</arrangement><globalOrcSco><globalOrc>gkStudy init 0</globalOrc></globalOrcSco>"
            },
        )
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("aTone, aTone * 0.5", "aTone, aSide")
        .replace(
            "<csoundBeats>6",
            if routed {
                "<csoundBeats>11"
            } else {
                "<csoundBeats>8"
            },
        )
        .replace("i1 0 6", if routed { "i1 0 11" } else { "i1 0 8" });
    load(&xml, "ordinary-pan")
}

#[test]
fn shared_panner_settings_wait_while_ordinary_history_writes_mode_and_law() {
    for (mut doc, ordinary) in [(project(false), true), (metered(MIXER), false)] {
        let (mut player, request) = built(&doc, !ordinary);
        assert_eq!(request.shared.is_none(), ordinary);
        assert!(request.mixer.is_none());
        player.position = Some(0.5);
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let mut delivery = live::Delivery::default();
        for (edit, expected) in [
            (
                MixerEdit::SetPanMode {
                    target,
                    mode: Mode::DualPan,
                },
                "gk_blue_pan_mode_0=2",
            ),
            (MixerEdit::SetPanLaw { db: -6. }, "gk_blue_score_pan_law=-6"),
            (
                MixerEdit::SetPanBoost { enabled: true },
                "gk_blue_score_pan_boost=1",
            ),
        ] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            let notice = player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            let mut writes = Vec::new();
            delivery
                .record(&request.plan, &request.queue, &mut writes)
                .unwrap();
            if ordinary {
                assert_eq!(writes, [expected]);
                assert_eq!(notice, None);
            } else {
                assert!(writes.is_empty());
                assert!(notice.unwrap().contains("next Play"));
            }
        }
    }
}

#[test]
fn pan_writers_survive_routing_and_both_capability_fallbacks() {
    for refusals in 0..=2 {
        let mut doc = project(true);
        let (mut player, mut request) = built(&doc, false);
        assert!(request.shared.is_none());
        let mut admission = request.mixer.take().unwrap();
        assert!(matches!(&admission, MixerStartup::Routing(layout, ..) if layout.is_dynamic()));
        let mut attempts = 0;
        let result = admission.admit(&request.queue, &Default::default(), |_| {
            attempts += 1;
            if attempts <= refusals {
                Err(blue_host::engine::EngineError::UnsupportedCapability(
                    "fixture",
                ))
            } else {
                Ok(())
            }
        });
        if refusals == 2 {
            assert!(result.is_err());
            request.queue.abandon_mixer();
        } else {
            result.unwrap();
            request.queue.activate_mixer(&admission);
        }
        assert_eq!(attempts, (refusals + 1).min(2));
        player.position = Some(0.5);
        let patch = doc.mixer_patch(MixerEdit::SetPanLaw { db: -6. });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert_eq!(
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap()))),
            None
        );
        let mut writes = Vec::new();
        live::Delivery::default()
            .record(&request.plan, &request.queue, &mut writes)
            .unwrap();
        assert_eq!(writes, ["gk_blue_score_pan_law=-6"]);
    }
}

#[test]
fn companion_never_displaces_ordinary_controls_when_capacity_is_exhausted() {
    let doc = project(true);
    let mut plan = doc.to_realtime_engine_plan().unwrap();
    assert!(matches!(
        MixerStartup::prepare(&doc, &plan),
        Some(MixerStartup::Routing(..))
    ));
    let original = plan.controls[0].clone();
    plan.controls.resize(4096, original);
    assert!(MixerStartup::prepare(&doc, &plan).is_none());
}

// A 125 ms window contains an integer number of cycles of both tones.
// Reference phase to the whole pass, never to a particular edit boundary.
fn phasor(signal: &[f64], at: f64, hz: f64) -> [f64; 2] {
    let first = (at * RATE as f64).round() as usize;
    let count = RATE / 8;
    let mut v = [0.; 2];
    for (n, &sample) in signal[first..first + count].iter().enumerate() {
        let angle = std::f64::consts::TAU * hz * (first + n) as f64 / RATE as f64;
        let (s, c) = angle.sin_cos();
        v[0] += s * sample;
        v[1] += c * sample;
    }
    v.map(|value| 2. * value / count as f64)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn ordinary_pan_modes_preserve_stereo_phase_preview_history_and_recovery() {
    measure_pan(false);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn routed_pan_retains_compiled_writers_and_places_both_taps_before_the_matrix() {
    measure_pan(true);
}

fn measure_pan(routed: bool) {
    let mut history = ProjectHistory::new(project(routed));
    let doc = history.document();
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let param = |control| {
        doc.mixer_control_parameter_id(&target, Some(control))
            .unwrap()
            .to_owned()
    };
    let position = param(Control::Position);
    let width = param(Control::Width);
    let left = param(Control::Left);
    let right = param(Control::Right);
    let preview = |doc: &ProjectDocument, player: &Player, id: &str, value| {
        player.preview(
            doc.document_id(),
            doc.revision(),
            vec![(target.clone(), id.to_owned(), value)],
        )
    };
    let set = |control, value| MixerEdit::SetPanValue {
        target: target.clone(),
        control,
        value,
    };
    let mode = |mode| MixerEdit::SetPanMode {
        target: target.clone(),
        mode,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("pan.pcm"));
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert!(request.shared.is_none());
    if routed {
        assert!(
            matches!(&request.mixer, Some(MixerStartup::Routing(layout, ..)) if layout.is_dynamic())
        );
    } else {
        assert!(request.mixer.is_none());
    }
    let mut gesture = None;
    let mut before_drag = None;
    let lead = if routed { 3 } else { 0 };
    let end = if routed { 18 } else { 16 };
    let mut step = -lead;
    const STEP: f64 = 0.43;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if elapsed < STEP * f64::from(step + lead + 1) || step >= end {
            return;
        }
        let doc = history.document();
        let room = || doc.mixer_snapshot().channels[1].id.clone();
        let edit = match step {
            -3 => Some(MixerEdit::AddSubchannel {}),
            -2 => Some(MixerEdit::SetChannelLevel {
                target: room(),
                level: -6.,
            }),
            -1 => Some(MixerEdit::SetOutput {
                target: target.clone(),
                destination: room(),
            }),
            16 | 17 => Some(MixerEdit::AddSend {
                channel: target.clone(),
                tap: if step == 16 {
                    MixerTap::Pre
                } else {
                    MixerTap::Post
                },
                destination: room(),
            }),
            0 => {
                // Routed playback already committed three topology edits.
                assert_eq!(history.dirty(), routed);
                before_drag = Some((doc.revision(), history.dirty(), history.undo_label()));
                gesture = Some(preview(doc, player, &position, 0.25).unwrap());
                None
            }
            1 => {
                drop(gesture.take().unwrap());
                assert_eq!(
                    (doc.revision(), history.dirty(), history.undo_label()),
                    before_drag.take().unwrap()
                );
                None
            }
            2 => Some(mode(Mode::StereoPan)),
            3 => {
                gesture = Some(preview(doc, player, &width, 0.).unwrap());
                None
            }
            4 => Some(set(Control::Width, 0.)),
            5 | 6 => {
                history.travel(step == 6).unwrap().unwrap();
                assert_eq!(
                    player.reconcile(Some((
                        history.document(),
                        history.live_change(step == 5).unwrap()
                    ))),
                    None
                );
                None
            }
            7 => Some(MixerEdit::SetPanLaw { db: -6. }),
            8 => Some(mode(Mode::DualPan)),
            9 => {
                assert!(preview(doc, player, &left, 2.).is_none());
                let invalid = set(Control::Left, 2.);
                let patch = doc.mixer_patch(invalid.clone());
                let before = doc.revision();
                assert!(
                    history
                        .perform(ProjectOperation::Mixer(patch), invalid.label(), &[], None)
                        .is_err()
                );
                assert_eq!(history.document().revision(), before);
                None
            }
            10 => {
                gesture = Some(preview(doc, player, &left, 1.).unwrap());
                None
            }
            11 => Some(set(Control::Left, 1.)),
            12 => {
                gesture = Some(preview(doc, player, &right, 0.).unwrap());
                None
            }
            13 => Some(set(Control::Right, 0.)),
            14 => Some(MixerEdit::SetPanLaw { db: -3. }),
            15 => Some(MixerEdit::SetPanBoost { enabled: true }),
            _ => unreachable!(),
        };
        if let Some(edit) = edit {
            let label = edit.label();
            let patch = history.document().mixer_patch(edit);
            history
                .perform(ProjectOperation::Mixer(patch), label, &[], None)
                .unwrap()
                .unwrap();
            assert_eq!(history.undo_label(), Some(label));
            assert_eq!(
                player.reconcile(Some((
                    history.document(),
                    history.live_change(false).unwrap()
                ))),
                None
            );
            drop(gesture.take());
        }
        step += 1;
    });
    assert_eq!(step, end);
    if routed {
        let messages = player.messages().to_lowercase();
        assert!(
            !messages.contains("using ordinary mixer playback") && !messages.contains("next play"),
            "{messages}"
        );
    }
    assert!(player.server.is_none() && player.generation.try_lock().is_ok());
    assert_eq!(history.document().mixer_snapshot().channels[0].id, target);
    let full = [[1., 0.], [0., 1.]];
    let mono = [[std::f64::consts::FRAC_1_SQRT_2; 2]; 2];
    let together = [[0., 0.], [1., 1.]];
    let swap = [[0., 1.], [1., 0.]];
    let boost = gain(3.);
    let mut expected = vec![
        full,
        [[1., 0.], [0., 0.5]],
        full,
        full,
        mono,
        mono,
        full,
        mono,
        [[0.5; 2]; 2],
        full,
        full,
        together,
        together,
        swap,
        swap,
        swap,
        [[0., boost], [boost, 0.]],
    ];
    if routed {
        // Both Sends add unswapped lanes to the swapped boosted output.
        expected.extend([[[1., boost], [boost, 1.]], [[2., boost], [boost, 2.]]]);
        for value in expected.iter_mut().flatten().flatten() {
            *value *= gain(-6.);
        }
        expected.splice(..0, [full; 3]);
    }
    for (input, hz) in [448., 712.].into_iter().enumerate() {
        let [s, c] = phasor(&stereo[input], 0.22, hz);
        close(s.hypot(c), [0.16, 0.08][input] * gain(-6.));
        for (index, matrix) in expected.iter().enumerate() {
            for (output, lane) in stereo.iter().enumerate() {
                let [a, b] = phasor(lane, STEP * index as f64 + 0.22, hz);
                let scale = matrix[output][input];
                let error = (a - scale * s).hypot(b - scale * c) / s.hypot(c);
                eprintln!(
                    "pan window {index}, {hz} Hz to {output}, gain {}, phase-sensitive error {error}",
                    a.hypot(b) / s.hypot(c)
                );
                assert!(
                    error < 0.002,
                    "window {index}, {hz} Hz to {output}: {error}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn fresh_balance_preserves_stereo_lanes_history_and_upstream_sends() {
    const STEP: f64 = 0.625;
    let unity = [1., 1.];
    let g = gain(-6.);
    let center = [g, g];
    let left = [g, 0.];
    let right = [0., g];
    let quarter = [g, 0.5 * g];
    let gains = [
        unity,
        unity,
        unity,
        center,
        left,
        center, // Preview, cancel.
        right,
        quarter,
        center,
        quarter, // Preview, commit a different value, undo, redo.
        right,
        unity,
        quarter, // A drag interrupted by deletion, then Undo.
        right,
        quarter,                     // Retired gesture cannot cancel a new one.
        [2. * g, 1.5 * g],           // Post adds the attenuated but unbalanced source.
        [1. + 2. * g, 1. + 1.5 * g], // Pre adds the original source.
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("return-balance.pcm"));
    let mut history = ProjectHistory::new(project(true));
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert!(
        matches!(&request.mixer, Some(MixerStartup::Routing(layout, ..)) if layout.is_dynamic())
    );
    let mut stage = 0;
    let mut drag: Option<crate::engine::Preview> = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage + 1 == gains.len() || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let doc = history.document();
        let channels = doc.mixer_snapshot().channels;
        let room = || channels[1].id.clone();
        let edit = match stage {
            0 => Some(MixerEdit::AddSubchannel {}),
            1 => Some(MixerEdit::SetChannelLevel {
                target: room(),
                level: -6.,
            }),
            2 => Some(MixerEdit::SetOutput {
                target: channels[0].id.clone(),
                destination: room(),
            }),
            3 | 5 | 9 | 12 => {
                let id = doc
                    .mixer_control_parameter_id(&room(), Some(Control::Position))
                    .unwrap();
                let targets = |v| vec![(room(), id.to_owned(), v)];
                let Some(lease) = player.preview(
                    doc.document_id(),
                    doc.revision(),
                    targets(if stage < 9 { 0.5 } else { 0.25 }),
                ) else {
                    assert!(
                        elapsed < STEP * (stage + 1) as f64 + 0.2,
                        "stage {stage}: {}",
                        player.messages()
                    );
                    return;
                };
                assert!(!lease.update(targets(-0.1)));
                assert!(!lease.update(targets(1.1)));
                let fader = doc.mixer_control_parameter_id(&room(), None).unwrap();
                assert!(!lease.update(vec![(room(), fader.to_owned(), 0.)]));
                assert!(lease.update(targets(if stage == 3 { 0. } else { 1. })));
                if stage == 12 {
                    let old = drag.take().unwrap();
                    assert!(!old.update(targets(0.)));
                    drop(old);
                }
                drag = Some(lease);
                None
            }
            4 | 13 => {
                drop(drag.take().unwrap());
                None
            }
            6 => Some(MixerEdit::SetPanValue {
                target: room(),
                control: Control::Position,
                value: 0.25,
            }),
            7 | 8 | 11 => {
                history.travel(stage == 8).unwrap().unwrap();
                None
            }
            10 => Some(MixerEdit::RemoveSubchannel { target: room() }),
            14 | 15 => Some(MixerEdit::AddSend {
                channel: room(),
                tap: if stage == 14 {
                    MixerTap::Post
                } else {
                    MixerTap::Pre
                },
                destination: channels[2].id.clone(),
            }),
            _ => unreachable!(),
        };
        let changed = edit.is_some() || matches!(stage, 7 | 8 | 11);
        if let Some(edit) = edit {
            let label = edit.label();
            let patch = history.document().mixer_patch(edit);
            history
                .perform(ProjectOperation::Mixer(patch), label, &[], None)
                .unwrap()
                .unwrap();
        }
        if changed {
            let kind = history.live_change(matches!(stage, 7 | 11)).unwrap();
            assert_eq!(
                player.reconcile(Some((history.document(), kind))),
                None,
                "stage {stage}: {}",
                player.messages()
            );
            if stage == 6 {
                drop(drag.take().unwrap());
            }
        }
        stage += 1;
    });
    assert_eq!(stage + 1, gains.len());
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("using ordinary mixer playback") && !messages.contains("next play"),
        "{messages}"
    );
    check_held_stereo(&stereo, STEP, &gains);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn subchannel_balance_resumes_after_deferred_pan_edits_without_interrupting_the_send() {
    const STEP: f64 = 0.625;
    // The dry source stays at unity. Its Post Send adds a second copy
    // through the Subchannel with the last confirmed Balance and level.
    let held = [2., 1.5];
    let right = [1., 2.];
    let trimmed = [1., 1. + gain(-6.)];
    let gains = [
        [1.; 2],
        [1.; 2],
        [2.; 2],
        held,
        // A new Position during Stereo Pan stays inaudible throughout both deferred modes.
        held,
        held,
        held,
        held,
        held,
        held,
        // Balance must restore that Position before the next live write.
        [1.5, 2.],
        right,
        trimmed,
        right,
        trimmed,
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("subchannel-balance.pcm"));
    let mut history = ProjectHistory::new(project(true));
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert!(
        matches!(&request.mixer, Some(MixerStartup::Routing(layout, ..)) if layout.is_dynamic())
    );
    let mut stage = 0;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage + 1 == gains.len() || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let channels = history.document().mixer_snapshot().channels;
        let room = || channels[1].id.clone();
        let mode = |mode| MixerEdit::SetPanMode {
            target: room(),
            mode,
        };
        let pan = |control, value| MixerEdit::SetPanValue {
            target: room(),
            control,
            value,
        };
        if stage >= 12 {
            history.travel(stage == 13).unwrap().unwrap();
        } else {
            let edit = match stage {
                0 => MixerEdit::AddSubchannel {},
                1 => MixerEdit::AddSend {
                    channel: channels[0].id.clone(),
                    tap: MixerTap::Post,
                    destination: room(),
                },
                2 => pan(Control::Position, 0.25),
                3 => mode(Mode::StereoPan),
                4 => pan(Control::Width, 0.),
                5 => pan(Control::Position, 0.75),
                6 => mode(Mode::DualPan),
                7 => pan(Control::Left, 1.),
                8 => pan(Control::Right, 0.),
                9 => mode(Mode::Balance),
                10 => pan(Control::Position, 1.),
                11 => MixerEdit::SetChannelLevel {
                    target: room(),
                    level: -6.,
                },
                _ => unreachable!(),
            };
            let label = edit.label();
            let patch = history.document().mixer_patch(edit);
            history
                .perform(ProjectOperation::Mixer(patch), label, &[], None)
                .unwrap()
                .unwrap();
        }
        let kind = history.live_change(stage == 12).unwrap();
        let notice = player.reconcile(Some((history.document(), kind)));
        if matches!(stage, 3 | 6) {
            assert!(
                notice.is_some_and(|text| text.contains("next Play")),
                "stage {stage}: {notice:?}"
            );
        } else if !(3..=8).contains(&stage) {
            assert_eq!(notice, None, "stage {stage}: {}", player.messages());
        }
        stage += 1;
    });
    assert_eq!(stage + 1, gains.len());
    let room = &history.document().mixer_snapshot().channels[1];
    assert_eq!(room.pan_mode, Mode::Balance);
    assert_eq!(
        [room.pan_width, room.dual_pan_left, room.dual_pan_right],
        [0., 1., 0.]
    );
    assert!(
        !player.messages().contains("Using ordinary mixer playback"),
        "{}",
        player.messages()
    );
    check_held_stereo(&stereo, STEP, &gains);
}

// Each stage spans whole cycles of both tones. Check phase as well as gain.
fn check_held_stereo(stereo: &[Vec<f64>; 2], step: f64, gains: &[[f64; 2]]) {
    for (lane, samples) in stereo.iter().enumerate() {
        let reference = window(samples, 0.375, 0.125);
        close(
            tone(reference, [448., 712.][lane]),
            [0.16, 0.08][lane] * gain(-6.),
        );
        for (index, scale) in gains.iter().enumerate() {
            let measured = window(samples, step * index as f64 + 0.375, 0.125);
            let error = measured
                .iter()
                .zip(reference)
                .map(|(observed, original)| (observed - original * scale[lane]).abs())
                .fold(0., f64::max);
            assert!(error < 1e-5, "lane {lane}, window {index}: {error}");
        }
    }
}
