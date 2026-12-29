//! The return sums a Pre and a Post tap. Only one follows the source
//! fader. Stored strip order also differs from DSP order for these returns.
use super::*;
use crate::history::ProjectHistory;

// consume_meters retains the latest peak. On entry to each settled
// window fence off that sequence even if the expected level is unchanged.
fn fresh_reading(
    player: &Player,
    doc: &ProjectDocument,
    channels: &[blue_data::project::MixerChannel],
    baseline: &mut Option<(MeterPassId, u64)>,
) -> Option<MeterFrame> {
    let MeterObservation::Data(frame) = player.consume_meters() else {
        return None;
    };
    assert!(player.meter_matches(&frame.layout, doc.document_id(), doc.revision()));
    assert_eq!(frame.layout.nchnls(), 2);
    assert_eq!(frame.lanes.len(), 8);
    assert_eq!(channels.len(), 4);
    assert_eq!(frame.layout.strips().len(), 4);
    for (strip, channel) in frame.layout.strips().iter().zip(channels) {
        assert_eq!(strip.strip_id, channel.id);
    }
    let (pass, sequence) = *baseline.get_or_insert((frame.pass, frame.sequence));
    assert_eq!(frame.pass, pass);
    assert!(frame.sequence >= sequence);
    if frame.sequence == sequence {
        return None;
    }
    *baseline = None;
    Some(frame)
}

fn study(pan: bool) -> ProjectDocument {
    let xml = include_str!("../../../../../../../rust/fixtures/live-two-tap.blue")
        .replace("44100", "48000")
        .replace("0.16, 440", "0.16, 480")
        .replace("<csoundBeats>6", "<csoundBeats>10")
        .replace("i1 0 6", "i1 0 10");
    if pan {
        metered(&xml.replace(
            "<mixer>",
            r#"<mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">"#,
        ))
    } else {
        metered(&xml)
    }
}

#[test]
fn source_fader_preview_loses_authority_on_a_competing_routed_mute() {
    let mut doc = study(false);
    let (mut player, request) = built(&doc, true);
    let startup = request.mixer.as_ref().unwrap();
    assert!(matches!(startup, MixerStartup::Routing(..)));
    request.queue.activate_mixer(startup);
    player.position = Some(0.5);
    let channel = doc.mixer_snapshot().channels[0].id.clone();
    let level = doc
        .mixer_control_parameter_id(&channel, None)
        .unwrap()
        .to_owned();
    let change = || vec![(channel.clone(), level.clone(), -12.)];
    let revision = doc.revision();
    let lease = player
        .preview(doc.document_id(), revision, change())
        .unwrap();
    let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
        target: channel.clone(),
        muted: Some(true),
        solo: None,
    });
    let change_gate = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    player.reconcile(Some((&doc, change_gate.inverse.live_edit().unwrap())));
    assert!(!lease.update(change()));
    assert!(
        player
            .preview(doc.document_id(), revision, change())
            .is_none()
    );
    drop(lease);
    assert_eq!(doc.mixer_snapshot().channels[0].level, 0.);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn routed_source_trim_preserves_pre_tap_and_meters_through_cancel_mute_and_history() {
    let mut history = ProjectHistory::new(study(false));
    let doc = history.document();
    let channels = doc.mixer_snapshot().channels;
    let source = &channels[0].id;
    let level = doc
        .mixer_control_parameter_id(source, None)
        .unwrap()
        .to_owned();
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("routed-fader.pcm"));
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), true),
    );
    assert!(request.shared.is_none() && matches!(request.mixer, Some(MixerStartup::Routing(..))));
    let mut gesture = None;
    let mut readings = Vec::new();
    let mut baseline = None;
    let mut stage = 0;
    const STEP: f64 = 0.75;
    const TRIM: f64 = -1.25;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        let doc = history.document();
        if stage == 12 {
            return;
        }
        if readings.len() == stage
            && elapsed >= STEP * stage as f64 + 0.45
            && elapsed < STEP * (stage + 1) as f64
            && let Some(frame) = fresh_reading(player, doc, &channels, &mut baseline)
        {
            readings.push(frame);
        }
        if elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        assert_eq!(
            readings.len(),
            stage + 1,
            "no current meter frame in stage {stage}"
        );
        let preview = |value| vec![(source.clone(), level.clone(), value)];
        let edit = match stage {
            0 | 2 => {
                let lease = player
                    .preview(doc.document_id(), doc.revision(), preview(0.))
                    .unwrap();
                assert!(lease.update(preview(if stage == 0 { -12. } else { TRIM })));
                gesture = Some(lease);
                None
            }
            1 => {
                drop(gesture.take().unwrap());
                assert!(!history.dirty());
                None
            }
            3 => Some(MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: TRIM,
            }),
            4 => Some(MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(true),
                solo: None,
            }),
            6 => Some(MixerEdit::SetChannelLevel {
                target: channels[3].id.clone(),
                level: -12.,
            }),
            5 | 7 | 8 | 9 => {
                let redo = stage == 9;
                history.travel(redo).unwrap().unwrap();
                assert_eq!(
                    player.reconcile(Some((
                        history.document(),
                        history.live_change(!redo).unwrap()
                    ))),
                    None
                );
                if stage == 8 {
                    assert!(!history.dirty());
                }
                None
            }
            // An admission fallback would keep the direct path. The final
            // reading must instead show the Delay return feeding Room.
            10 => Some(MixerEdit::SetOutput {
                target: source.clone(),
                destination: channels[2].id.clone(),
            }),
            11 => None,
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
        stage += 1;
    });
    assert_eq!(stage, 12);
    assert!(
        !player.messages().contains("Using ordinary mixer playback"),
        "{}",
        player.messages()
    );
    assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    for pair in readings.windows(2) {
        assert_eq!(pair[0].pass, pair[1].pass);
        assert!(pair[0].sequence < pair[1].sequence);
    }
    for (i, frame) in readings.iter().enumerate() {
        let src = match i {
            0 | 2 | 9 => 1.,
            1 => gain(-12.),
            5 => 0.,
            _ => gain(TRIM),
        };
        let delay = if i == 11 { src * gain(-12.) } else { 0. };
        let room = if i == 5 { 0. } else { 0.5 + 0.25 * src + delay };
        let direct = if i == 11 { 0. } else { src };
        let master = (direct + room) * gain(if i == 7 { -12. } else { -6. });
        for (lane, pcm) in stereo.iter().enumerate() {
            let input = [0.16, 0.08][lane];
            let samples = window(pcm, i as f64 * STEP + 0.4, 0.2);
            let measured = tone(samples, 480.);
            println!(
                "stage {i} lane {lane} measured {measured} expected {}",
                input * master
            );
            close(measured, input * master);
            for (slot, scale) in [src, room, delay, master].into_iter().enumerate() {
                close(f64::from(frame.lanes[slot * 2 + lane].peak), input * scale);
            }
        }
    }
}

#[test]
fn panned_return_writes_its_dsp_slot_while_meters_stay_in_strip_order() {
    use blue_data::project::MixerPanMode;
    let mut doc = study(true);
    let (mut player, request) = built(&doc, true);
    assert!(request.shared.is_none() && request.mixer.is_none());
    let room = &doc.mixer_snapshot().channels[1];
    assert_eq!(room.name, "Room");
    let patch = doc.mixer_patch(MixerEdit::SetPanMode {
        target: room.id.clone(),
        mode: MixerPanMode::StereoPan,
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert_eq!(
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap()))),
        None
    );
    let mut writes = Vec::new();
    live::Delivery::default()
        .record(&request.plan, &request.queue, &mut writes)
        .unwrap();
    // Delay feeds Room. The writer follows dependency order, not visual order.
    assert_eq!(writes, ["gk_blue_pan_mode_2=1"]);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn ordinary_return_pan_law_boost_and_mute_follow_independent_stereo_meters() {
    use blue_data::project::{MixerPanControl as Control, MixerPanMode as Mode};
    let mut doc = study(true);
    let channels = doc.mixer_snapshot().channels;
    let room = &channels[1].id;
    let mode = |mode| MixerEdit::SetPanMode {
        target: room.clone(),
        mode,
    };
    let value = |control, value| MixerEdit::SetPanValue {
        target: room.clone(),
        control,
        value,
    };
    let mute = |muted| MixerEdit::SetChannelGates {
        target: room.clone(),
        muted: Some(muted),
        solo: None,
    };
    let edits = [
        mode(Mode::StereoPan),
        value(Control::Width, 0.),
        MixerEdit::SetPanLaw { db: -6. },
        mode(Mode::DualPan),
        value(Control::Left, 1.),
        value(Control::Right, 0.),
        mute(true),
        MixerEdit::SetPanBoost { enabled: true },
        mute(false),
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -6.,
        },
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("return-pan.pcm"));
    let request = play_as_workbench(
        &mut player,
        &doc,
        PlaybackSnapshot::for_test(doc.clone(), true),
    );
    assert!(request.shared.is_none() && request.mixer.is_none());
    let mut stage = 0;
    let mut readings = Vec::new();
    let mut baseline = None;
    const STEP: f64 = 0.8;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage > edits.len() {
            return;
        }
        if readings.len() == stage
            && elapsed >= STEP * stage as f64 + 0.45
            && elapsed < STEP * (stage + 1) as f64
            && let Some(frame) = fresh_reading(player, &doc, &channels, &mut baseline)
        {
            readings.push(frame);
        }
        if elapsed >= STEP * (stage + 1) as f64 {
            assert_eq!(
                readings.len(),
                stage + 1,
                "no fresh pan meter frame in stage {stage}"
            );
            if let Some(edit) = edits.get(stage) {
                let patch = doc.mixer_patch(edit.clone());
                submit(player, &mut doc, ProjectOperation::Mixer(patch));
            }
            stage += 1;
        }
    });
    assert_eq!(stage, edits.len() + 1);
    // The correlated fixture sends 0.5 Pre and 0.25 Post of each lane.
    // Direct audio bypasses the return throughout, including its mute.
    let normal = [0.12, 0.06];
    let swap = [0.06, 0.12];
    let expected = [
        normal,
        normal,
        [0.18 * std::f64::consts::FRAC_1_SQRT_2; 2],
        [0.09; 2],
        normal,
        [0., 0.18],
        swap,
        [0.; 2],
        [0.; 2],
        swap.map(|v| v * gain(6.)),
        swap,
    ];
    for (i, frame) in readings.iter().enumerate() {
        assert_eq!(frame.pass, readings[0].pass);
        for (lane, pcm) in stereo.iter().enumerate() {
            let dry = [0.16, 0.08][lane];
            let wet = expected[i][lane];
            let master = (dry + wet) * gain(-6.);
            let measured = tone(window(pcm, i as f64 * STEP + 0.4, 0.2), 480.);
            println!("pan stage {i} lane {lane} measured {measured} expected {master}");
            close(measured, master);
            for (slot, peak) in [dry, wet, 0., master].into_iter().enumerate() {
                close(f64::from(frame.lanes[slot * 2 + lane].peak), peak);
            }
        }
    }
}
