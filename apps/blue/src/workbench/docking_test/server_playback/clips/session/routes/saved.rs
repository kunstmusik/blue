//! Start from serialized manual controls, before any dynamic route receipt.
mod automation;
mod boot;
mod independent;
mod pair;
use super::*;
use crate::test_support::saved_shared_send;

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn reopened_send_and_fader_preview_cancel_and_history_keep_the_held_clip(cx: &mut TestAppContext) {
    let xml = saved_shared_send(&routed_voices(), MixerTap::Post);
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("saved-send.pcm");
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
    let (send, fader, revision) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let entry = &source.post[0];
        let saved = entry.send.as_ref().unwrap();
        assert_eq!(saved.amount, 0.375);
        assert_eq!(room.level, -6.);
        let id = doc
            .mixer_control_parameter_id(&room.id, None)
            .unwrap()
            .to_owned();
        (
            (entry.id.clone(), saved.parameter_id.clone()),
            (room.id, id),
            doc.revision(),
        )
    });
    let master = 10_f64.powf(-6. / 20.);
    let gain =
        |amount: f64, db: f64, extra: f64| master * (1. + amount * 10_f64.powf(db / 20.) + extra);
    let mix = |amount, db, extra| {
        let level = 0.12 * gain(amount, db, extra);
        [level, level, 0., 0., 0., 0.]
    };
    let saved = mix(0.375, -6., 0.);
    let mut start = 0;
    witness.measure(cx, "stored Send and Subchannel", saved);
    check_attacks(&pcm, &mut start, 2, gain(0.375, -6., 0.));

    // Exercise the same leases held by Mixer gestures. A dropped lease
    // restores the committed value, without advancing project history.
    for ((owner, parameter), initial, value, expected) in [
        (&send, 0.375, 0.875, mix(0.875, -6., 0.)),
        (&fader, -6., 0., mix(0.375, 0., 0.)),
    ] {
        let target = |value| vec![(owner.clone(), parameter.clone(), value)];
        let preview = cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("editable project")
            };
            let doc = project.read(cx).history().unwrap().document();
            assert_eq!(doc.revision(), revision);
            player
                .read(cx)
                .preview(doc.document_id(), revision, target(initial))
                .unwrap()
        });
        assert!(preview.update(target(value)));
        witness.measure(cx, "preview saved control", expected);
        drop(preview);
        witness.measure(cx, "cancel saved control", saved);
    }

    apply(&shell, cx, |doc| {
        assert_eq!(doc.revision(), revision);
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
            target: send.0.clone(),
            amount: 0.625,
        }))
        .into()
    });
    let edited = mix(0.625, -6., 0.);
    witness.measure(cx, "edited saved Send", edited);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "undo to saved amount", saved);
    apply(&shell, cx, |_| Command::Redo);
    witness.measure(cx, "redo saved amount", edited);

    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    witness.measure(cx, "second empty Subchannel", edited);
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        assert_eq!(strips[0].post[0].id, send.0);
        assert_eq!(strips[1].id, fader.0);
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Pre,
            destination: strips[2].id.clone(),
        }))
        .into()
    });
    let parallel = mix(0.625, -6., 1.);
    witness.measure(cx, "parallel Pre and saved Post", parallel);
    join(&shell, &player, cx);
    witness.begin_score(cx);
    witness.measure(cx, "Score joins Clips", parallel);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: fader.0.clone(),
            level: -12.,
        }))
        .into()
    });
    witness.measure(
        cx,
        "only the saved Subchannel changes",
        mix(0.625, -12., 1.),
    );
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "undo saved fader", parallel);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "undo parallel Pre", edited);
    apply(&shell, cx, |_| Command::Redo);
    witness.measure(cx, "redo parallel Pre", parallel);
    check_attacks(&pcm, &mut start, 0, master);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
