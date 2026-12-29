//! Ordinary Score playback, through the same compilation, admission and history
//! paths used by Play. Drive typed Mixer actions without synthetic UI input.
use super::*;
use crate::history::ProjectHistory;

fn study() -> ProjectDocument {
    held_score(11, "<mixer>")
}

fn held_score(seconds: u32, mixer: &str) -> ProjectDocument {
    load(&held_xml(seconds, mixer), "held-dynamic-mixer")
}

fn held_xml(seconds: u32, mixer: &str) -> String {
    // One held note. Distinct frequencies make
    // cross-lane leakage observable as well as preserving the gain ratio.
    include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .replace("44100", "48000")
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("aTone, aTone * 0.5", "aTone, aSide")
        .replace("<mixer>", mixer)
        .replace("<csoundBeats>6", &format!("<csoundBeats>{seconds}"))
        .replace("i1 0 6", &format!("i1 0 {seconds}"))
}

fn assert_dynamic(request: &Request) {
    assert!(request.shared.is_none() && !request.shared_writer);
    let Some(MixerStartup::Routing(startup, ..)) = &request.mixer else {
        panic!("expected an ordinary routed pass");
    };
    assert_eq!(startup.graph.strips.len(), 2);
    assert!(startup.graph.sends.is_empty());
    assert!(startup.dynamic_owners().is_some());
}

#[test]
fn ordinary_score_without_taps_or_returns_requests_dynamic_routing() {
    let (_, request) = built(&study(), false);
    assert_dynamic(&request);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn first_ordinary_score_drag_previews_and_cancels_the_saved_send_with_master_trim() {
    first_saved_send_drag(MixerTap::Post);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn first_ordinary_score_drag_previews_and_cancels_a_single_parallel_pre_send() {
    first_saved_send_drag(MixerTap::Pre);
}

fn first_saved_send_drag(tap: MixerTap) {
    use blue_data::project::EffectEdit;

    // Use different frequencies on each lane. Reopen so the Send and
    // optional Master trim both predate this playback session.
    let xml = include_str!("../../../../../../rust/fixtures/live-terminal-return.blue")
        .replace("44100", "48000")
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("aTone, aTone * 0.5", "aTone, aSide")
        .replace(
            "<outChannel>Room</outChannel>",
            "<outChannel>Master</outChannel>",
        );
    let mut source = load(&xml, "trim-setup");
    let edit = if tap == MixerTap::Pre {
        MixerEdit::MoveEntry {
            target: source.mixer_snapshot().channels[0].post[0].id.clone(),
            tap,
            index: 0,
        }
    } else {
        let master = source.mixer_snapshot().channels.last().unwrap().id.clone();
        MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Trim".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                comments: String::new(),
            }],
        }
    };
    let patch = source.mixer_patch(edit);
    source
        .submit(ProjectOperation::Mixer(patch))
        .unwrap()
        .unwrap();
    let saved = source.project().unwrap().checked_save_xml().unwrap();
    let doc = load(&saved, "first-drag");
    let source = &doc.mixer_snapshot().channels[0];
    let send = match tap {
        MixerTap::Pre => &source.pre[0],
        MixerTap::Post => &source.post[0],
    }
    .clone();
    let amount = send.send.unwrap();
    assert_eq!(amount.amount, 0.25);
    let targets = |value| vec![(send.id.clone(), amount.parameter_id.clone(), value)];

    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("first-drag.pcm"));
    let mut request = play_as_workbench(
        &mut player,
        &doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert!(request.shared.is_none() && !request.shared_writer);
    let Some(MixerStartup::Routing(layout, fixed, _)) = &mut request.mixer else {
        panic!("expected ordinary Score routing");
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    assert_eq!(layout.graph.sends.len(), 1);
    // The source fader is at unity. Audio alone cannot identify the tap.
    let row = usize::from(layout.graph.strips[0].slot) * 2 + usize::from(tap == MixerTap::Post);
    assert_eq!(layout.graph.chains[row].len(), 1);
    assert!(layout.graph.chains[row ^ 1].is_empty());
    assert_eq!(
        layout.initial().processors.len(),
        usize::from(tap == MixerTap::Post)
    );
    // An older engine's fixed fallback can preview via a different writer.
    // Require the routed session to supply the first gesture's actual handle.
    assert!(fixed.take().is_some());

    let mut stage = 0;
    let mut drag = None;
    let mut run = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage == 2 || elapsed < (stage + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        if stage == 0 {
            let lease = player
                .preview(doc.document_id(), doc.revision(), targets(amount.amount))
                .expect("first preview needs the admitted Send handle before any project edit");
            assert!(lease.update(targets(0.75)));
            drag = Some(lease);
        } else {
            drop(drag.take().unwrap());
        }
        stage += 1;
    });
    assert_eq!(stage, 2);
    assert!(
        !player
            .messages()
            .to_lowercase()
            .contains("using ordinary mixer playback")
    );
    assert_eq!(doc.revision(), 0);
    let fader = gain(-6.);
    let trim = if tap == MixerTap::Pre {
        [1., 1.]
    } else {
        [0.5, 0.25]
    };
    for (signal, hz, input, trim) in [
        (&stereo[0], 448., 0.16, trim[0]),
        (&stereo[1], 712., 0.08, trim[1]),
    ] {
        let initial = window(signal, 0.5, 0.125);
        for (time, value) in [(0.5, 0.25), (1.5, 0.75), (2.5, 0.25)] {
            let observed = window(signal, time, 0.125);
            let mix = 1. + value * fader;
            close(tone(observed, hz), input * trim * fader * mix);
            let ratio = mix / (1. + 0.25 * fader);
            assert!(
                observed
                    .iter()
                    .zip(initial)
                    .all(|(a, b)| (a - b * ratio).abs() < 1e-5),
                "{hz} Hz at {time} s"
            );
        }
    }
}

fn step(history: &mut ProjectHistory, index: usize) {
    if (9..=11).contains(&index) {
        // Undo removal, redo it and restore the same authorship once more.
        history.travel(index == 10).unwrap().unwrap();
        return;
    }
    let doc = history.document();
    let channels = doc.mixer_snapshot().channels;
    let source = &channels[0];
    let room = || channels[1].id.clone();
    let edit = match index {
        0 => MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -6.,
        },
        1 => MixerEdit::AddSubchannel {},
        2 | 12 => MixerEdit::SetChannelLevel {
            target: room(),
            level: if index == 2 { -9. } else { -3. },
        },
        3 => MixerEdit::SetOutput {
            target: source.id.clone(),
            destination: room(),
        },
        4 => MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room(),
        },
        5 => MixerEdit::SetSendAmount {
            target: source.pre[0].id.clone(),
            amount: 0.25,
        },
        6 => MixerEdit::MoveSend {
            target: source.pre[0].id.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
        },
        7 => MixerEdit::DuplicateSend {
            target: source.post[0].id.clone(),
        },
        8 => MixerEdit::RemoveSubchannel { target: room() },
        _ => unreachable!(),
    };
    let label = edit.label();
    let operation = ProjectOperation::Mixer(doc.mixer_patch(edit));
    history
        .perform(operation, label, &[], None)
        .unwrap()
        .unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_stereo_score_adopts_new_return_send_copy_and_history_in_one_run() {
    const STEP: f64 = 0.75;
    let source = gain(-6.);
    let room = gain(-9.);
    let direct = source * room;
    let parallel = source * 1.5;
    let scales = [
        1.,
        source,
        source,
        source,
        direct,
        (source + 1.) * room, // Pre at unity
        (source + 0.25) * room,
        direct * 1.25,   // Post
        parallel * room, // Two Post taps
        parallel,        // Removed return redirects output and both taps to Master
        parallel * room,
        parallel,
        parallel * room,
        parallel * gain(-3.),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("dynamic.pcm"));
    let mut history = ProjectHistory::new(study());
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let mut run = None;
    let mut index = 0;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if index + 1 == scales.len() || elapsed < STEP * (index + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        step(&mut history, index);
        let edit = history.live_change(matches!(index, 9 | 11)).unwrap();
        let notice = player.reconcile(Some((history.document(), edit)));
        assert_eq!(notice, None, "Mixer edit {index}: {}", player.messages());
        assert!(player.server.is_some());
        index += 1;
    });
    assert_eq!(index + 1, scales.len());
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("using ordinary mixer playback") && !messages.contains("next play"),
        "{messages}"
    );

    verify_windows(&stereo, &scales, STEP, 0.5);
}

fn verify_windows(stereo: &[Vec<f64>; 2], scales: &[f64], step: f64, offset: f64) {
    verify_stereo_windows(stereo, [scales, scales], step, offset);
}

fn verify_stereo_windows(stereo: &[Vec<f64>; 2], scales: [&[f64]; 2], step: f64, offset: f64) {
    // Each step spans whole cycles in both lanes. An interrupted oscillator
    // or doubled path can fail the waveform check even at the right pitch.
    for (signal, hz, input, scales) in [
        (&stereo[0], 448., 0.16, scales[0]),
        (&stereo[1], 712., 0.08, scales[1]),
    ] {
        let reference = window(signal, offset, 0.125);
        for (i, scale) in scales.iter().copied().enumerate() {
            let samples = window(signal, i as f64 * step + offset, 0.125);
            let amplitude = tone(samples, hz);
            let expected = input * gain(-6.) * scale;
            let peak_error = samples
                .iter()
                .zip(reference)
                .map(|(sample, dry)| (sample - dry * scale).abs())
                .fold(0., f64::max);
            println!(
                "{hz} Hz window {i}: measured {amplitude}, expected {expected}, peak error {peak_error}"
            );
            close(amplitude, expected);
            assert!(peak_error < 1e-5, "{hz} Hz window {i}: {peak_error}");
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_dynamic_return_and_send_previews_cancel_commit_and_reject_a_retired_drag() {
    // Both tones span whole cycles every 125 ms. Leave several hundred
    // milliseconds between a command and its measured window.
    const STEP: f64 = 0.625;
    let source = gain(-6.);
    let room = gain(-9.);
    let committed = (source + 0.25) * room;
    let scales = [
        1.,
        source,
        source,
        source,
        source * room,
        (source + 1.) * room,
        committed,
        (source + 0.25) * gain(-15.), // return preview
        committed,                    // cancel
        (source + 0.75) * room,       // Send preview
        (source + 0.5) * room,        // commit a different final amount
        committed,                    // undo
        (source + 0.125) * room,      // drag interrupted by removal
        source * room,
        committed,               // undo restores a new incarnation
        (source + 0.375) * room, // stale update and drop cannot cancel this drag
        committed,
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("dynamic-preview.pcm"));
    let mut history = ProjectHistory::new(study());
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let mut stage = 0;
    let mut gesture: Option<crate::engine::Preview> = None;
    let mut baseline = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage + 1 == scales.len() || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let doc = history.document();
        let channels = doc.mixer_snapshot().channels;
        let send = || &channels[0].pre[0];
        let mut reconcile = true;
        match stage {
            0..=5 => step(&mut history, stage),
            6 | 8 | 11 | 14 => {
                let (owner, parameter, initial, value) = if stage == 6 {
                    baseline = Some(doc.mixer_snapshot());
                    let id = &channels[1].id;
                    (
                        id,
                        doc.mixer_control_parameter_id(id, None).unwrap(),
                        -9.,
                        -15.,
                    )
                } else {
                    let entry = send();
                    let value = match stage {
                        8 => 0.75,
                        11 => 0.125,
                        _ => 0.375,
                    };
                    (
                        &entry.id,
                        entry.send.as_ref().unwrap().parameter_id.as_str(),
                        0.25,
                        value,
                    )
                };
                let targets = |value| vec![(owner.clone(), parameter.to_owned(), value)];
                if stage == 14 {
                    assert!(!gesture.as_ref().unwrap().update(targets(1.)));
                }
                // Wait for a confirmed address. A route proposal or a
                // different revision is not permission to preview.
                let Some(lease) =
                    player.preview(doc.document_id(), doc.revision(), targets(initial))
                else {
                    assert!(
                        elapsed < STEP * (stage + 1) as f64 + 0.25,
                        "No preview binding at stage {stage}: {}",
                        player.messages()
                    );
                    return;
                };
                assert!(lease.update(targets(value)));
                if stage == 14 {
                    let stale = gesture.take().unwrap();
                    assert!(!stale.update(targets(1.)));
                    drop(stale);
                }
                gesture = Some(lease);
                reconcile = false;
            }
            7 | 15 => {
                drop(gesture.take().unwrap());
                reconcile = false;
            }
            9 | 12 => {
                let target = send().id.clone();
                let edit = if stage == 9 {
                    MixerEdit::SetSendAmount {
                        target,
                        amount: 0.5,
                    }
                } else {
                    MixerEdit::RemoveEntry { target }
                };
                let label = edit.label();
                let operation = ProjectOperation::Mixer(doc.mixer_patch(edit));
                history
                    .perform(operation, label, &[], None)
                    .unwrap()
                    .unwrap();
            }
            10 | 13 => {
                history.travel(false).unwrap().unwrap();
            }
            _ => unreachable!(),
        }
        if reconcile {
            let kind = history.live_change(matches!(stage, 10 | 13)).unwrap();
            let notice = player.reconcile(Some((history.document(), kind)));
            assert_eq!(notice, None, "stage {stage}: {}", player.messages());
            if stage == 9 {
                drop(gesture.take().unwrap());
            }
        }
        if matches!(stage, 6..=8 | 10..=11 | 13..=15) {
            assert_eq!(
                &history.document().mixer_snapshot(),
                baseline.as_ref().unwrap()
            );
        }
        stage += 1;
    });
    assert_eq!(stage + 1, scales.len());
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("using ordinary mixer playback") && !messages.contains("next play"),
        "{messages}"
    );
    verify_windows(&stereo, &scales, STEP, 0.375);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn dynamic_return_meters_track_stereo_pcm_clear_removal_and_restore_at_both_scales() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    let mut previous = None;
    for scale in [1., 8.] {
        let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
            .replace("44100", "48000")
            .replace("0.16, 440", "0.16, 480\naSide poscil 0.08, 720")
            .replace("aTone, aTone * 0.5", "aTone, aSide")
            .replace(
                "<zeroDbFS>1</zeroDbFS>",
                &format!("<zeroDbFS>{scale}</zeroDbFS>"),
            );
        let mut history = ProjectHistory::new(metered(&xml));
        let doc = history.document();
        let stock = doc.mixer_snapshot().channels;
        player.test_capture_path = Some(dir.path().join(format!("meters-{scale}.pcm")));
        let request = play_as_workbench(
            &mut player,
            doc,
            PlaybackSnapshot::for_test(doc.clone(), true),
        );
        assert_dynamic(&request);
        assert!(request.meters.is_some());
        let mut room = String::new();
        let mut readings: Vec<crate::engine::MeterFrame> = Vec::new();
        let mut stage = 0;
        let mut cleared = None;
        let mut active = None;
        // Let the original Master peak accumulate unconsumed through
        // insertion, routing via Room, and then a 9 dB return trim.
        let edits = [(0.6, 1), (1.4, 3), (2.2, 2), (3.6, 8), (4.7, 9)];
        let checkpoints = [3.1, 4.35, 5.5];
        let stereo = perform_stereo(&mut player, request, |player, elapsed| {
            if let Some(&(at, index)) = edits.get(stage)
                && elapsed >= at
            {
                step(&mut history, index);
                let edit = history.live_change(index == 9).unwrap();
                let doc = history.document();
                assert_eq!(
                    player.reconcile(Some((doc, edit))),
                    None,
                    "{}",
                    player.messages()
                );
                if index == 1 {
                    room = doc.mixer_snapshot().channels[1].id.clone();
                }
                stage += 1;
                return;
            }
            if active.is_none()
                && let MeterObservation::Data(frame) = player.consume_meters()
            {
                active = Some(frame.pass);
            }
            if stage == 3 && elapsed >= 2.85 && cleared.is_none() {
                // Clear Room only. Its next observation must be newer,
                // while Master must still hold its earlier, louder peak.
                let key = player.meter_pass().unwrap().return_key(&room).unwrap();
                cleared = Some(
                    player
                        .clear_meter_peaks(active.unwrap(), &room, &key)
                        .unwrap(),
                );
                return;
            }
            let i = readings.len();
            if i == checkpoints.len() || elapsed < checkpoints[i] {
                return;
            }
            let MeterObservation::Data(frame) = player.consume_meters() else {
                return;
            };
            let doc = history.document();
            assert!(player.meter_matches(&frame.layout, doc.document_id(), doc.revision()));
            assert_eq!(Some(frame.pass), active);
            let strips = frame.layout.strips();
            for (strip, original) in strips.iter().zip(&stock) {
                assert_eq!(strip.strip_id, original.id);
            }
            if i == 1 {
                assert_eq!(strips.len(), 2);
                assert_eq!(frame.dynamic, None);
                assert!(
                    player
                        .clear_meter_peaks(
                            frame.pass,
                            &room,
                            &readings[0].layout.strips()[2].csd_key
                        )
                        .is_none()
                );
            } else {
                let (first, sequence, _) = frame.dynamic.unwrap();
                assert_eq!(first, 2);
                assert_eq!(strips.len(), 3);
                assert_eq!(strips[first].strip_id, room);
                if sequence <= cleared.unwrap() {
                    return;
                }
            }
            readings.push(frame);
        });
        assert_eq!(readings.len(), 3, "{}", player.messages());
        assert!(matches!(player.consume_meters(), MeterObservation::Idle));
        assert_ne!(
            readings[0].layout.strips()[2].csd_key,
            readings[2].layout.strips()[2].csd_key
        );
        for pair in readings.windows(2) {
            assert_eq!(pair[0].pass, pair[1].pass);
            assert!(pair[0].sequence < pair[1].sequence);
        }
        if let Some(retired) = previous.replace(readings[0].pass) {
            assert_ne!(retired.run, readings[0].pass.run);
        }
        for (i, frame) in readings.iter().enumerate() {
            for (lane, signal) in stereo.iter().enumerate() {
                // BLUEMAST records raw spout. A return feeding Master
                // directly has exactly the inverse of Master's trim.
                let samples = window(signal, checkpoints[i] - 0.15, 0.2);
                let peak = samples.iter().copied().map(f64::abs).fold(0., f64::max);
                let rms =
                    (samples.iter().map(|v| v * v).sum::<f64>() / samples.len() as f64).sqrt();
                let input = [0.16, 0.08][lane];
                let trim = if i == 1 { 1. } else { gain(-9.) };
                close(peak, input * trim * gain(-6.));
                close(f64::from(frame.lanes[lane].peak), input / scale);
                close(f64::from(frame.lanes[2 + lane].peak), peak / scale);
                if i != 1 {
                    // In both cases a louder Master reading precedes
                    // the change (insertion and, later, removal/Undo).
                    close(
                        f64::from(frame.lanes[2 + lane].max_peak),
                        input * gain(-6.) / scale,
                    );
                    let level = frame.lanes[4 + lane];
                    let reference = rms / (gain(-6.) * scale);
                    close(f64::from(level.peak), peak / (gain(-6.) * scale));
                    close(f64::from(level.max_peak), peak / (gain(-6.) * scale));
                    assert!((f64::from(level.rms) - reference).abs() < 0.08 * reference);
                }
            }
        }
    }
}

mod cold_inserts;
mod subchannel_automation;
mod warm_transfers;
mod writer_protection;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_score_follows_new_send_automation_and_history() {
    use blue_data::project::AutomationEdit;
    const STEP: f64 = 0.5;
    let source = gain(-6.);
    let room = gain(-9.);
    let mix = |amount| (source + amount) * room;
    let scales = [
        1.,
        source,
        source,
        source,
        mix(0.),
        mix(1.),
        mix(0.25),
        mix(0.5),   // Transient Send preview, restored on assignment.
        mix(0.25),  // Assign a one-point hold.
        mix(0.375), // A ramp ending at second 2 is already past its end.
        mix(0.75),
        mix(0.375),
        mix(0.75), // Move, undo, redo.
        0.,
        mix(0.75), // Gate-only receipts refresh the same owner.
        mix(0.25),
        mix(0.75),
        mix(0.25),  // Release, undo, redo.
        mix(0.625), // Manual input resumes on the confirmed release.
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("send-automation.pcm"));
    let mut history = ProjectHistory::new(study());
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let mut run = None;
    let mut stage = 0;
    let mut preview: Option<crate::engine::Preview> = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage + 1 == scales.len() || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        let doc = history.document();
        let channels = doc.mixer_snapshot().channels;
        let ids = || {
            let send = &channels[0].pre[0];
            (
                send.id.clone(),
                send.send.as_ref().unwrap().parameter_id.clone(),
            )
        };
        let targets = |value| {
            let (owner, id) = ids();
            vec![(owner, id, value)]
        };
        match stage {
            0..=5 => step(&mut history, stage),
            6 | 17 => {
                let lease = player
                    .preview(doc.document_id(), doc.revision(), targets(0.25))
                    .expect("manual Send lease");
                assert!(lease.update(targets(if stage == 6 { 0.5 } else { 0.625 })));
                preview = Some(lease);
            }
            7..=9 | 14 => {
                let (owner, id) = ids();
                let edit = match stage {
                    7 => AutomationEdit::Assign {
                        owner,
                        id,
                        enable: true,
                    },
                    8 => AutomationEdit::InsertPoint {
                        owner,
                        id,
                        index: 1,
                        time: 2.,
                        value: 0.375,
                    },
                    9 => AutomationEdit::MovePoint {
                        owner,
                        id,
                        index: 1,
                        time: 2.,
                        value: 0.75,
                    },
                    _ => AutomationEdit::Remove { owner, id },
                };
                let label = edit.label();
                let patch =
                    doc.automation_patch(doc.automation_snapshot().layers[0].id.clone(), edit);
                history
                    .perform(ProjectOperation::Automation(patch), label, &[], None)
                    .unwrap()
                    .unwrap();
            }
            10 | 11 | 15 | 16 => {
                history.travel(matches!(stage, 11 | 16)).unwrap().unwrap();
            }
            12 | 13 => {
                let edit = MixerEdit::SetChannelGates {
                    target: channels[1].id.clone(),
                    muted: Some(stage == 12),
                    solo: None,
                };
                let label = edit.label();
                history
                    .perform(
                        ProjectOperation::Mixer(doc.mixer_patch(edit)),
                        label,
                        &[],
                        None,
                    )
                    .unwrap()
                    .unwrap();
            }
            _ => unreachable!(),
        }
        if !matches!(stage, 6 | 17) {
            let kind = history.live_change(matches!(stage, 10 | 15)).unwrap();
            let doc = history.document();
            let notice = player.reconcile(Some((doc, kind)));
            assert_eq!(notice, None, "stage {stage}: {}", player.messages());
            if stage == 7 {
                assert!(!preview.take().unwrap().update(targets(1.)));
            }
            if matches!(stage, 7..=13 | 15) {
                assert!(
                    player
                        .preview(doc.document_id(), doc.revision(), targets(0.5))
                        .is_none()
                );
            }
        }
        stage += 1;
    });
    assert_eq!(stage + 1, scales.len());
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("next play") && !messages.contains("deferred"),
        "{messages}"
    );
    verify_windows(&stereo, &scales, STEP, 0.3125);
}
