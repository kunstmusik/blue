//! Each tap has a distinct gain even if a binding or a destination swaps.
use super::*;

const PRE: f64 = 0.75;
const POST: f64 = 0.375;

fn paired_sends(voices: &str) -> String {
    // Post goes to the first Subchannel. Add Pre to the second, so iterating
    // the taps and destinations in lockstep would cross the saved paths.
    let xml = saved_shared_send(voices, MixerTap::Post);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "pair.blue", "before-save").ok);
    let edit = |doc: &mut ProjectDocument, edit| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
    };
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, _, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (target, level) in [(source.id.clone(), -4.), (room.id.clone(), -3.)] {
        edit(&mut doc, MixerEdit::SetChannelLevel { target, level });
    }
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: room.id,
        },
    );
    let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: PRE,
        },
    );
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn gain(pre: f64, post: f64) -> f64 {
    let db = |level: f64| 10_f64.powf(level / 20.);
    // Only Post and the direct signal pass through the source fader.
    db(-6.) * (pre * db(-3.) + db(-4.) * (1. + post * db(-6.)))
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn reopened_pair_keeps_pre_and_post_independent_on_the_held_clip(cx: &mut TestAppContext) {
    exercise_pair(cx, &routed_voices(), ("1", ""));
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn reopened_pair_follows_instrument_association_on_a_renamed_strip(cx: &mut TestAppContext) {
    let voices = routed_voices().replacen(
        "<channel><name>1</name>",
        r#"<channel association="1"><name>Lead</name>"#,
        1,
    );
    exercise_pair(cx, &voices, ("Lead", "1"));
}

fn exercise_pair(cx: &mut TestAppContext, voices: &str, binding: (&str, &str)) {
    let (dir, _, input) = editable(&paired_sends(voices));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("paired-sends.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, revision, pre, post) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.undo_label(), None);
        let doc = history.document();
        let [source, first, second, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        assert_eq!((source.name.as_str(), source.association.as_str()), binding);
        assert_eq!(
            [source.level, first.level, second.level, master.level],
            [-4., -6., -3., -6.]
        );
        let pre = source.pre[0].clone();
        let post = source.post[0].clone();
        for (entry, destination, amount) in [(&pre, second.id, PRE), (&post, first.id, POST)] {
            let send = entry.send.as_ref().unwrap();
            assert!(entry.enabled && !send.amount_automated);
            assert_eq!(send.destination, Some(destination));
            assert_eq!(send.amount, amount);
        }
        assert_ne!(pre.id, post.id);
        assert_ne!(
            pre.send.as_ref().unwrap().parameter_id,
            post.send.as_ref().unwrap().parameter_id
        );
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        (project.clone(), lease, doc.revision(), pre, post)
    });

    let mut cursor = 0;
    let mut frame = 0;
    let mut measure = |cx: &mut VisualTestContext, label: &str, pre, post| {
        let gain = gain(pre, post);
        let level = 0.12 * gain;
        witness.measure(cx, label, [level, level, 0., 0., 0., 0.]);
        cx.update(|_, cx| {
            let status = player.read(cx).clips_status().unwrap();
            let state = status.state.as_ref().unwrap();
            assert_eq!(state.transport, ScheduledTransport::Playing, "{label}");
            assert!(state.frame > frame, "{label}: transport stalled at {frame}");
            frame = state.frame;
        });
        let attacks = if cursor == 0 { 2 } else { 0 };
        check_attacks(&pcm, &mut cursor, attacks, gain);
    };
    measure(cx, "saved pair", PRE, POST);

    // Each path can be taken out in isolation. Cancelling its preview
    // must restore it before we measure the other saved amount.
    for (entry, label, a, b) in [
        (&post, "preview Post at zero", PRE, 0.),
        (&pre, "preview Pre at zero", 0., POST),
    ] {
        let send = entry.send.as_ref().unwrap();
        let target = |amount| vec![(entry.id.clone(), send.parameter_id.clone(), amount)];
        let preview = cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            assert_eq!(doc.revision(), revision);
            player
                .read(cx)
                .preview(doc.document_id(), revision, target(send.amount))
                .unwrap()
        });
        assert!(preview.update(target(0.)));
        measure(cx, label, a, b);
        drop(preview);
        measure(cx, "cancel preview", PRE, POST);
    }

    const EDITED: f64 = 0.875;
    apply(&shell, cx, |doc| {
        assert_eq!(doc.revision(), revision);
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
            target: post.id.clone(),
            amount: EDITED,
        }))
        .into()
    });
    for (step, label, amount) in [
        (1, "Post edit", EDITED),
        (2, "Undo", POST),
        (3, "Redo", EDITED),
    ] {
        if step > 1 {
            apply(&shell, cx, |_| {
                if step == 2 {
                    Command::Undo
                } else {
                    Command::Redo
                }
            });
        }
        measure(cx, label, PRE, amount);
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.dirty(), amount != POST);
            assert_eq!(history.document().revision(), revision + step);
            let source = &history.document().mixer_snapshot().channels[0];
            assert_eq!((source.name.as_str(), source.association.as_str()), binding);
            let mut expected = post.clone();
            expected.send.as_mut().unwrap().amount = amount;
            assert_eq!(source.pre[0], pre);
            assert_eq!(source.post[0], expected);
        });
    }
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
