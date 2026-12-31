//! Managed input over a new parallel Send. Held pitches alone cannot distinguish
//! a restart on a block boundary, so every attack also marks the right channel.
mod delay;
mod duplicate;
mod gestures;
mod pan;
mod saved;
use super::*;
use blue_data::project::MixerTap;

fn routed_voices() -> String {
    let xml = dry_score_and_clips()
        .replace("60 220 0.12", "60 2250 0.12")
        .replace("60 880 0.12", "60 1560 0.12")
        .replace(
            "blueMixerOut aTone, aTone",
            "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
        );
    device_mapping(&with_live_probe(&xml))
}

fn check_attacks(path: &Path, start: &mut usize, attacks: usize, gain: f64) {
    let bytes = fs::read(path).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let (peak, area) = frames[*start..]
        .iter()
        .map(|frame| {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
            (right - left * 0.5).abs()
        })
        .fold((0_f64, 0.), |(peak, area), marker| {
            assert!(marker.is_finite());
            (peak.max(marker), area + marker)
        });
    // Integrate each 20 ms triangular marker across the entire interval.
    // Two starts contribute twice the area even on the same sample. Allow
    // endpoint rounding without relying on when the worker starts each note.
    let height = 0.03 * gain;
    let count = area / (height * 0.020 * RATE as f64 * 0.5);
    assert!(
        (count - attacks as f64).abs() < 0.15
            && match attacks {
                0 => peak < 1e-6,
                1 => (peak - height).abs() < height * 0.15,
                _ => true,
            },
        "expected {attacks} attacks from {start} to {}, measured {count}, marker peak={peak}",
        frames.len()
    );
    *start = frames.len();
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn held_midi_preview_and_blue_live_follow_the_send_without_retriggering(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&routed_voices());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("voices.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let doc = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        project.read(cx).history().unwrap().document().clone()
    });
    let input = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .input
                .lease()
                .unwrap()
        })
    };
    let lease = input(cx);
    let original = trigger(&shell, cx);
    let master = 10_f64.powf(-6. / 20.);
    let mix = |paths: f64, live: f64, midi: f64, preview: f64| {
        [0.12, 0.12, 0., live, midi, preview].map(|v| v * master * paths)
    };
    let mut start = 0;
    witness.measure(cx, "before input", mix(1., 0., 0., 0.));
    check_attacks(&pcm, &mut start, 2, master);
    crate::workbench::midi::simulate_input_termination(&lease, &doc, false, || {
        witness.measure(cx, "held MIDI", mix(1., 0., 0.07, 0.));
        check_attacks(&pcm, &mut start, 1, master);
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
        });
        witness.measure(cx, "Subchannel", mix(1., 0., 0.07, 0.));
        apply(&shell, cx, |doc| {
            let strips = doc.mixer_snapshot().channels;
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
                channel: strips[0].id.clone(),
                tap: MixerTap::Post,
                destination: strips[1].id.clone(),
            }))
            .into()
        });
        witness.measure(cx, "held MIDI through Send", mix(2., 0., 0.07, 0.));
        check_attacks(&pcm, &mut start, 0, master);
        assert!(lease.same_run(&input(cx)));
        assert_eq!(
            lease.trigger(original.clone()).unwrap_err(),
            "The Live project changed before the trigger."
        );
        lease.trigger(trigger(&shell, cx)).unwrap();
        witness.measure(cx, "incoming Blue Live", mix(2., 0.09, 0.07, 0.));
        check_attacks(&pcm, &mut start, 1, 2. * master);
        // Piano Roll audition uses this same independent press_notes path.
        let preview = lease.press(1, 4500., 0.05).unwrap();
        witness.measure(cx, "incoming preview", mix(2., 0.09, 0.07, 0.05));
        check_attacks(&pcm, &mut start, 1, 2. * master);
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "Undo", mix(1., 0.09, 0.07, 0.05));
        apply(&shell, cx, |_| Command::Redo);
        witness.measure(cx, "Redo", mix(2., 0.09, 0.07, 0.05));
        assert!(preview.active() && lease.same_run(&input(cx)));
        drop(preview);
        witness.measure(cx, "preview released", mix(2., 0.09, 0.07, 0.));
    });
    witness.measure(cx, "device disconnected", mix(2., 0.09, 0., 0.));
    check_attacks(&pcm, &mut start, 0, master);

    let retiring = lease.press(1, 4500., 0.05).unwrap();
    witness.measure(cx, "before power off", mix(2., 0.09, 0., 0.05));
    check_attacks(&pcm, &mut start, 1, 2. * master);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
    let replay = dir.path().join("replay.pcm");
    capture(&shell, cx, &replay);
    power_and_launch(&shell, &player, cx);
    let mut next = Witness::new(cx, &replay, &player, true);
    let fresh = input(cx);
    assert_ne!(next.run, witness.run);
    assert!(!lease.same_port(&fresh));
    next.measure(
        cx,
        "only the scene through the restored Send",
        mix(2., 0., 0., 0.),
    );
    start = 0;
    check_attacks(&replay, &mut start, 2, 2. * master);
    let held = fresh.press(1, 4500., 0.05).unwrap();
    next.measure(cx, "fresh preview", mix(2., 0., 0., 0.05));
    check_attacks(&replay, &mut start, 1, 2. * master);
    assert!(lease.trigger(trigger(&shell, cx)).is_err());
    drop(retiring);
    next.measure(cx, "late callback and release", mix(2., 0., 0., 0.05));
    check_attacks(&replay, &mut start, 0, 2. * master);
    drop(held);
    next.measure(cx, "fresh release", mix(2., 0., 0., 0.));
    check_attacks(&replay, &mut start, 0, 2. * master);
    click_transport(cx, "blue-audio");
    next.await_retirement(cx, &fresh);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn powered_clips_follow_new_send_and_subchannel_automation(cx: &mut TestAppContext) {
    exercise_shared_automation(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn powered_clips_keep_both_curves_through_parallel_send_history(cx: &mut TestAppContext) {
    exercise_shared_automation(cx, true);
}

fn automation_study() -> String {
    // The two instrument Tracks cannot own Mixer lanes. Start with an
    // empty SoundLayer and no preassigned automation or extra signal path.
    routed_voices().replace(
        "</trackLayerGroup>",
        r#"</trackLayerGroup><soundObject type="blue.soundObject.PolyObject">
          <startTime>0</startTime><subjectiveDuration>64</subjectiveDuration>
          <timeBehavior>2</timeBehavior><soundLayer name="Curves"/></soundObject>"#,
    )
}

fn exercise_shared_automation(cx: &mut TestAppContext, parallel_path: bool) {
    use blue_data::project::AutomationEdit;

    let xml = automation_study();
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("shared-automation.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let lease = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap()
    });
    let master = 10_f64.powf(-6. / 20.);
    let combined = |amount: f64, db: f64, extra: f64| {
        let amplitude = 0.12 * master * (1. + amount * 10_f64.powf(db / 20.) + extra);
        [amplitude, amplitude, 0., 0., 0., 0.]
    };
    let mix = |amount, db| combined(amount, db, 0.);
    let mut start = 0;
    witness.measure(cx, "dry Clips", mix(0., 0.));
    check_attacks(&pcm, &mut start, 2, master);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    witness.measure(cx, "empty Subchannel", mix(0., 0.));
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Post,
            destination: strips[1].id.clone(),
        }))
        .into()
    });
    let parallel = mix(1., 0.);
    witness.measure(cx, "manual Send", parallel);

    let (layer, send, level) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let strips = doc.mixer_snapshot().channels;
        let entry = &strips[0].post[0];
        let room = &strips[1].id;
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| !l.track)
            .unwrap();
        (
            layer.id,
            (
                entry.id.clone(),
                entry.send.as_ref().unwrap().parameter_id.clone(),
            ),
            (
                room.clone(),
                doc.mixer_control_parameter_id(room, None)
                    .unwrap()
                    .to_owned(),
            ),
        )
    });
    let automate = |cx: &mut VisualTestContext, edit| {
        apply(&shell, cx, |doc| {
            ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit)).into()
        });
    };

    let assign = |cx: &mut VisualTestContext,
                  witness: &mut Witness<'_>,
                  (owner, id): &(String, String),
                  value,
                  before,
                  after| {
        automate(
            cx,
            AutomationEdit::Assign {
                owner: owner.clone(),
                id: id.clone(),
                enable: true,
            },
        );
        witness.measure(cx, "assigned at manual value", before);
        automate(
            cx,
            AutomationEdit::MovePoint {
                owner: owner.clone(),
                id: id.clone(),
                index: 0,
                time: 0.,
                value,
            },
        );
        witness.measure(cx, id, after);
    };

    if parallel_path {
        // Confirm both curves before adding a second path. Its unity
        // Subchannel bypasses the first one's attenuation entirely.
        let both = mix(0.25, -6.);
        assign(cx, &mut witness, &send, 0.25, parallel, mix(0.25, 0.));
        assign(cx, &mut witness, &level, -6., mix(0.25, 0.), both);
        // Assign selects the level. Select the Send again before changing
        // topology so the following point move can directly follow AddSend.
        automate(
            cx,
            AutomationEdit::Select {
                owner: send.0.clone(),
                id: send.1.clone(),
            },
        );
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
        });
        witness.measure(cx, "second empty Subchannel", both);
        apply(&shell, cx, |doc| {
            let strips = doc.mixer_snapshot().channels;
            assert_eq!(strips[0].post[0].id, send.0);
            assert_eq!(strips[1].id, level.0);
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
                channel: strips[0].id.clone(),
                tap: MixerTap::Post,
                destination: strips[2].id.clone(),
            }))
            .into()
        });
        let full = combined(0.25, -6., 1.);
        let reduced = combined(0.25, -6., 0.625);
        // No intervening wait for adoption. The deterministic queue test
        // pins the overlap; this capture verifies the audible result.
        automate(
            cx,
            AutomationEdit::MovePoint {
                owner: send.0.clone(),
                id: send.1.clone(),
                index: 0,
                time: 0.,
                value: 0.375,
            },
        );
        witness.measure(cx, "point behind the second Send", combined(0.375, -6., 1.));
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "undo point while retaining the second Send", full);
        join(&shell, &player, cx);
        witness.begin_score(cx);
        witness.measure(cx, "Score joins both paths", full);
        apply(&shell, cx, |doc| {
            let strips = doc.mixer_snapshot().channels;
            assert_eq!(strips[0].post[0].id, send.0);
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
                target: strips[0].post[1].id.clone(),
                amount: 0.625,
            }))
            .into()
        });
        witness.measure(cx, "second Send amount", reduced);
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "undo amount", full);
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "undo second Send", both);
        apply(&shell, cx, |_| Command::Redo);
        witness.measure(cx, "redo second Send", full);
        apply(&shell, cx, |_| Command::Redo);
        witness.measure(cx, "redo amount", reduced);
        for ((owner, id), expected) in [
            (send, combined(1., -6., 0.625)),
            (level, combined(1., 0., 0.625)),
        ] {
            automate(cx, AutomationEdit::Remove { owner, id });
            witness.measure(cx, "independent handback", expected);
        }
    } else {
        // Exercise one assignment at a time. The Send spans the Score join,
        // then the level changes while the Score advances beneath both Clips.
        for (target, value, changed) in [(send, 0.25, mix(0.25, 0.)), (level, -6., mix(1., -6.))] {
            assign(cx, &mut witness, &target, value, parallel, changed);
            let (owner, id) = target;
            if witness.score.is_none() {
                join(&shell, &player, cx);
                witness.begin_score(cx);
                witness.measure(cx, "Score joins held Send", changed);
            }
            apply(&shell, cx, |_| Command::Undo);
            witness.measure(cx, "undo point", parallel);
            apply(&shell, cx, |_| Command::Redo);
            witness.measure(cx, "redo point", changed);
            automate(cx, AutomationEdit::Remove { owner, id });
            witness.measure(cx, "release to manual", parallel);
        }
    }
    check_attacks(&pcm, &mut start, 0, master);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
