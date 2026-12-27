//! Managed input over a new parallel Send. Held pitches alone cannot distinguish
//! a restart on a block boundary, so every attack also marks the right channel.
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
