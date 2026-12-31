//! Workbench history on a file-only engine. Host tests additionally check
//! the fresh processor's first arrivals at the exact receipt frame.
use super::*;

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn retiring_a_saved_delay_keeps_held_clips_and_rejects_an_identical_copy(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&saved_delay(true));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("retire-delay.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, initial, copy) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        let initial = doc.mixer_snapshot().channels;
        let copy = doc.copy_effect(&initial[1].pre[0].id).unwrap();
        (project.clone(), lease, initial, copy)
    });
    let mut absent = initial.clone();
    let original = absent[1].pre.remove(0);
    let check = |cx: &mut VisualTestContext, witness: &mut Witness<'_>, label, present: bool| {
        // With no processor the saved Send contributes a dry copy through
        // its original Subchannel fader, the same samples as full bypass.
        let output = if present {
            Output::Delay
        } else {
            Output::Bypass
        };
        measure(witness, cx, label, 0.375, output, false);
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.dirty(), !present);
            assert_eq!(
                history.undo_label(),
                (!present).then_some("Remove Mixer Chain Entry")
            );
            let strips = history.document().mixer_snapshot().channels;
            assert_eq!(&strips, if present { &initial } else { &absent });
        });
    };
    check(cx, &mut witness, "saved delay", true);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::RemoveEntry {
            target: original.id.clone(),
        }))
        .into()
    });
    check(cx, &mut witness, "retired", false);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "fresh delay", true);
    apply(&shell, cx, |_| Command::Redo);
    check(cx, &mut witness, "retired again", false);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::PasteEffect {
            channel: initial[1].id.clone(),
            tap: MixerTap::Pre,
            after: None,
            effect: copy,
        }))
        .into()
    });
    cx.update(|_, cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Paste Project Effect"));
        let strips = history.document().mixer_snapshot().channels;
        let replacement = &strips[1].pre[0];
        assert_ne!(replacement.id, original.id);
        assert_eq!(replacement.name, original.name);
        assert!(replacement.enabled);
    });
    measure(
        &mut witness,
        cx,
        "copy deferred",
        0.375,
        Output::Bypass,
        true,
    );
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "undo copy", false);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "fresh delay again", true);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
