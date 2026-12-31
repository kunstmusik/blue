//! Follow a single installed gain across manual and automation
//! ownership without restarting the two held tones.
use super::*;
use crate::history::ProjectHistory;
use blue_data::project::{AutomationEdit, EffectEdit};

const ID: &str = "master-post-gain";

fn post_only() -> ProjectDocument {
    let mut xml = include_str!("../../../../../../rust/fixtures/mixer-insert-study.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="false">"#)
        .replace("44100", "48000")
        .replace("0.16, 440", "0.16, 448\naSide poscil 0.08, 712")
        .replace("blueMixerOut aTone, aTone", "blueMixerOut aTone, aSide")
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>7</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 7");
    // Qualify the movable rack without the Subchannel, Pre insert or unused UDO.
    let subs = xml.find(r#"<channelList list="subChannels">"#).unwrap();
    let end = subs + xml[subs..].find("</channelList>").unwrap() + "</channelList>".len();
    xml.replace_range(subs..end, "");
    let pre = xml.find(r#"<effectsChain bin="pre">"#).unwrap();
    let post = xml.find(r#"<effectsChain bin="post">"#).unwrap();
    xml.replace_range(pre..post, r#"<effectsChain bin="pre"/>"#);
    let start = xml.find("<opcodeList>").unwrap();
    let end = xml.find("</opcodeList>").unwrap() + "</opcodeList>".len();
    xml.replace_range(start..end, "");
    metered(&xml)
}

fn start_gain(player: &mut Player, doc: &ProjectDocument) -> (Request, String) {
    let request = play_as_workbench(player, doc, PlaybackSnapshot::for_test(doc.clone(), true));
    assert!(request.shared.is_none());
    let Some(MixerStartup::Routing(layout, Some(fixed), _)) = &request.mixer else {
        panic!("expected a routed Master Post rack");
    };
    assert!(layout.is_dynamic());
    assert_eq!(layout.initial(), fixed.initial());
    let owner = fixed.initial().processors[0].key.clone();
    assert!(fixed.initial().processors[0].binding.is_some());
    let writer = request
        .plan
        .controls
        .iter()
        .find(|c| c.parameter_id == ID)
        .unwrap();
    assert_eq!(writer.owner, owner);
    assert!(!writer.manual_locked);
    (request, owner)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_master_post_gain_hands_off_to_one_point_and_undo_restores_manual_audio() {
    let mut history = ProjectHistory::new(post_only());
    let doc = history.document();
    let saved = doc.project().unwrap().save_xml();
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("handoff.pcm"));
    let (request, owner) = start_gain(&mut player, doc);
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let targets = |value| vec![(owner.clone(), ID.to_owned(), value)];
    let mut stale = None;
    let mut run = None;
    let mut stage = 0;
    const STEP: f64 = 0.75;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage >= 7 || elapsed < f64::from(stage + 1) * STEP {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);

        let doc = history.document();
        match stage {
            0 => {
                stale = Some(
                    player
                        .preview(doc.document_id(), doc.revision(), targets(0.25))
                        .unwrap(),
                );
                assert!(!history.dirty());
            }
            1 | 2 => {
                let edit = if stage == 1 {
                    AutomationEdit::Assign {
                        owner: owner.clone(),
                        id: ID.into(),
                        enable: true,
                    }
                } else {
                    AutomationEdit::MovePoint {
                        owner: owner.clone(),
                        id: ID.into(),
                        index: 0,
                        time: 0.,
                        value: 0.125,
                    }
                };
                let label = edit.label();
                let op = ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit));
                history.perform(op, label, &[], None).unwrap().unwrap();
            }
            3 | 4 | 6 => {
                history.travel(false).unwrap().unwrap();
            }
            5 => {
                let edit = MixerEdit::EditEffect {
                    target: owner.clone(),
                    edits: vec![EffectEdit::Widget {
                        edit: BsbEdit::SetValue {
                            widget: "post-knob".into(),
                            value: 0.5,
                        },
                    }],
                };
                let label = edit.label();
                let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
                history.perform(op, label, &[], None).unwrap().unwrap();
            }
            _ => unreachable!(),
        }
        let doc = history.document();
        if stage != 0 {
            let undo = matches!(stage, 3 | 4 | 6);
            assert_eq!(
                player.reconcile(Some((doc, history.live_change(undo).unwrap()))),
                None
            );
        }
        if (1..=3).contains(&stage) {
            assert!(!stale.as_ref().unwrap().update(targets(0.95)));
            assert!(
                player
                    .preview(doc.document_id(), doc.revision(), targets(0.95))
                    .is_none()
            );
        } else if stage == 4 {
            // Undo restores manual authority, never the earlier lease.
            assert!(!history.dirty());
            assert!(!stale.take().unwrap().update(targets(0.95)));
        }
        stage += 1;
    });
    assert_eq!(stage, 7);
    assert!(!player.messages().contains("Using ordinary mixer playback"));
    assert!(!history.dirty());
    assert_eq!(history.undo_label(), None);
    assert_eq!(history.document().project().unwrap().save_xml(), saved);

    let gains = [0.75, 0.25, 0.75, 0.125, 0.75, 0.75, 0.5, 0.75];
    verify_gain(&stereo, STEP, gains.len(), |i, _| gains[i]);
}

fn verify_gain(
    stereo: &[Vec<f64>; 2],
    step: f64,
    count: usize,
    gain_at: impl Fn(usize, f64) -> f64,
) {
    // Both tones complete an integral number of cycles between windows at either step size.
    // A gain-scaled startup window must therefore match sample for sample.
    for (signal, hz, other, input) in [
        (&stereo[0], 448., 712., 0.16),
        (&stereo[1], 712., 448., 0.08),
    ] {
        let reference = window(signal, 0.375, 0.125);
        for i in 0..count {
            let start = step * i as f64 + 0.375;
            let gain = gain_at(i, start + 0.0625);
            let samples = window(signal, start, 0.125);
            let amplitude = tone(samples, hz);
            // A stereo leak already in the reference could scale perfectly.
            let leak = tone(samples, other);
            assert!(
                leak < 0.0001,
                "{hz} Hz window {i}: {other} Hz leaked at {leak}"
            );
            let error = samples
                .iter()
                .zip(reference)
                .enumerate()
                .map(|(n, (s, r))| {
                    let beat = start + n as f64 / RATE as f64;
                    (s - r * gain_at(i, beat) / 0.75).abs()
                })
                .fold(0., f64::max);
            println!("{hz} Hz window {i}: gain {gain}, amplitude {amplitude}, peak error {error}");
            close(amplitude, input * gain);
            assert!(error < 0.001);
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn moved_gain_tracks_project_time_through_curve_edits_and_undo() {
    let mut history = ProjectHistory::new(post_only());
    let doc = history.document();
    let saved = doc.project().unwrap().save_xml();
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("moved.pcm"));
    let (request, owner) = start_gain(&mut player, doc);
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let targets = |value| vec![(owner.clone(), ID.to_owned(), value)];
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(master.post[0].id, owner);
    let receipts = player.watch_mixer_adoptions();
    let mut stale: Option<crate::engine::live::Preview> = None;
    let mut run = None;
    let mut stage = 0;
    let mut moved_frame = None;
    const STEP: f64 = 0.625;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage >= 10 || elapsed < f64::from(stage + 1) * STEP {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);

        let doc = history.document();
        if stage == 1 {
            let (revision, audible, frame) = receipts.try_recv().expect("move not yet confirmed");
            assert_eq!((revision, audible), (doc.revision(), 1));
            let [strip, main] = doc.mixer_snapshot().channels.try_into().unwrap();
            assert_eq!(strip.id, source.id);
            assert_eq!(strip.pre[0].id, owner);
            assert!(main.post.is_empty());
            moved_frame = Some(frame);
        }
        assert!(receipts.try_iter().next().is_none());
        match stage {
            0 => {
                let edit = MixerEdit::MoveEntryTo {
                    target: owner.clone(),
                    channel: source.id.clone(),
                    tap: MixerTap::Pre,
                    index: 0,
                };
                let label = edit.label();
                let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
                history.perform(op, label, &[], None).unwrap().unwrap();
            }
            1 | 8 => {
                let previous = stale.take();
                let value = if stage == 1 { 0.25 } else { 0.5 };
                stale = Some(
                    player
                        .preview(doc.document_id(), doc.revision(), targets(value))
                        .unwrap(),
                );
                if let Some(old) = previous {
                    assert!(!old.update(targets(0.95)));
                }
            }
            2..=4 => {
                let edit = match stage {
                    2 => AutomationEdit::Assign {
                        owner: owner.clone(),
                        id: ID.into(),
                        enable: true,
                    },
                    3 => AutomationEdit::InsertPoint {
                        owner: owner.clone(),
                        id: ID.into(),
                        index: 1,
                        time: 6.,
                        value: 0.15,
                    },
                    _ => AutomationEdit::MovePoint {
                        owner: owner.clone(),
                        id: ID.into(),
                        index: 1,
                        time: 6.,
                        value: 0.45,
                    },
                };
                let label = edit.label();
                let op = ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit));
                history.perform(op, label, &[], None).unwrap().unwrap();
            }
            5..=7 | 9 => {
                history.travel(false).unwrap().unwrap();
            }
            _ => unreachable!(),
        }
        let doc = history.document();
        if !matches!(stage, 1 | 8) {
            assert_eq!(
                player.reconcile(Some((doc, history.live_change(stage >= 5).unwrap()))),
                None,
                "stage {stage}: {}",
                player.messages()
            );
        }
        if (2..=7).contains(&stage) || stage == 9 {
            assert!(!stale.as_ref().unwrap().update(targets(0.95)));
        }
        if (2..=6).contains(&stage) {
            assert!(
                player
                    .preview(doc.document_id(), doc.revision(), targets(0.95))
                    .is_none()
            );
        }
        assert_eq!(history.dirty(), stage != 9);
        stage += 1;
    });
    assert_eq!(stage, 10);
    assert!(!player.messages().contains("Using ordinary mixer playback"));
    assert_eq!(history.undo_label(), None);
    assert_eq!(history.document().project().unwrap().save_xml(), saved);
    let (revision, audible, frame) = receipts.try_recv().expect("Undo not confirmed");
    assert_eq!((revision, audible), (history.document().revision(), 2));
    assert!(receipts.try_iter().next().is_none());
    let moved = moved_frame.unwrap();
    println!("Move and Undo adoption frames: {moved}, {frame}");
    assert!(moved < frame);
    let [strip, main] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    assert_eq!(main.id, master.id);
    assert_eq!(main.post[0].id, owner);
    assert!(strip.pre.is_empty());

    // Include transitions between settled windows. A held oscillator
    // completes at least two cycles per full block of 256 frames.
    for (lane, input) in [0.16, 0.08].into_iter().enumerate() {
        for (block, samples) in window(&stereo[lane], 0.375, 6.375).chunks(256).enumerate() {
            assert!(samples.iter().all(|s| s.is_finite()));
            let peak = samples.iter().map(|s| s.abs()).fold(0., f64::max);
            assert!(
                peak > input * 0.06,
                "lane {lane} block {block}: peak {peak}"
            );
        }
    }

    // Assignment occurs at beat 1.875 and insertion at 2.5. A ramp
    // starting at either edit, or restarted on Undo, misses these windows.
    verify_gain(&stereo, STEP, 11, |i, beat| match i {
        2 => 0.25,
        4 | 6 => 0.75 - 0.1 * beat,
        5 => 0.75 - 0.05 * beat,
        9 => 0.5,
        _ => 0.75,
    });
}
