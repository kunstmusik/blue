//! Ordinary Score playback, through the same compilation, admission and history
//! paths used by Play. Drive typed Mixer actions without synthetic UI input.
use super::*;
use crate::history::ProjectHistory;

fn study() -> ProjectDocument {
    // One held note, no initial Sends or returns. Distinct frequencies make
    // cross-lane leakage observable as well as preserving the gain ratio.
    let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .replace("44100", "48000")
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("aTone, aTone * 0.5", "aTone, aSide")
        .replace("<csoundBeats>6", "<csoundBeats>11")
        .replace("i1 0 6", "i1 0 11");
    load(&xml, "held-dynamic-mixer")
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
    // Each step spans whole cycles in both lanes. An interrupted oscillator
    // or doubled path can fail the waveform check even at the right pitch.
    for (signal, hz, input) in [(&stereo[0], 448., 0.16), (&stereo[1], 712., 0.08)] {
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
