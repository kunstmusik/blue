//! Follow a single installed gain across manual and one-point automation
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_master_post_gain_hands_off_to_one_point_and_undo_restores_manual_audio() {
    let mut history = ProjectHistory::new(post_only());
    let doc = history.document();
    let saved = doc.project().unwrap().save_xml();
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("handoff.pcm"));
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), true),
    );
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

    // Both tones complete an integral number of cycles between windows.
    // A gain-scaled startup window must therefore match sample for sample.
    for (signal, hz, other, input) in [
        (&stereo[0], 448., 712., 0.16),
        (&stereo[1], 712., 448., 0.08),
    ] {
        let reference = window(signal, 0.375, 0.125);
        let gains = [0.75, 0.25, 0.75, 0.125, 0.75, 0.75, 0.5, 0.75];
        for (i, gain) in gains.into_iter().enumerate() {
            let samples = window(signal, STEP * i as f64 + 0.375, 0.125);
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
                .map(|(s, r)| (s - r * gain / 0.75).abs())
                .fold(0., f64::max);
            println!("{hz} Hz window {i}: gain {gain}, amplitude {amplitude}, peak error {error}");
            close(amplitude, input * gain);
            assert!(error < 0.001);
        }
    }
}
