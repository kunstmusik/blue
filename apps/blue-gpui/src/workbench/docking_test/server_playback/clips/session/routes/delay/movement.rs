//! Move a saved delay while the captured Clips keep playing.
use super::*;
use gpui_kit::{Modifiers, MouseButton, point, px};

fn drag_to_master(view: &mut VisualTestContext) {
    let mods = Modifiers::default();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    let row = "mixer-entry-1-pre-0";
    let position = view.debug_bounds(row).unwrap().center();
    view.simulate_click(position, mods);
    view.run_until_parked();
    view.simulate_keystrokes("shift-escape");
    view.run_until_parked();
    let from = view.debug_bounds(row).unwrap().center();
    let to = view.debug_bounds("mixer-chain-2-post").unwrap().center();
    view.simulate_mouse_move(from, None, mods);
    view.run_until_parked();
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + point(px(10.), px(0.)), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-entry-selected-2-post-0").is_some());
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn drag_saved_delay_to_master_post_and_undo_on_held_clips(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&saved_delay(true));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("move-delay.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, initial) = cx.update(|_, cx| {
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
        (project.clone(), lease, doc.mixer_snapshot().channels)
    });
    let mut moved = initial.clone();
    let processor = moved[1].pre.remove(0);
    moved[2].post.push(processor);
    let check =
        |cx: &mut VisualTestContext, witness: &mut Witness<'_>, label, amount, on_master: bool| {
            let output = if on_master {
                Output::MasterDelay
            } else {
                Output::Delay
            };
            measure(witness, cx, label, amount, output, false);
            cx.update(|_, cx| {
                let history = project.read(cx).history().unwrap();
                assert_eq!(history.dirty(), on_master);
                assert_eq!(
                    history.undo_label(),
                    on_master.then_some("Move Mixer Chain Entry")
                );
                let strips = history.document().mixer_snapshot().channels;
                assert_eq!(&strips, if on_master { &moved } else { &initial });
            });
        };
    check(cx, &mut witness, "saved delay", 0.375, false);
    drag_to_master(cx);
    check(cx, &mut witness, "Master Post", 0.375, true);
    let entry = &initial[0].post[0];
    let target = |amount| {
        vec![(
            entry.id.clone(),
            entry.send.as_ref().unwrap().parameter_id.clone(),
            amount,
        )]
    };
    let preview = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        player
            .read(cx)
            .preview(doc.document_id(), doc.revision(), target(0.375))
            .unwrap()
    });
    assert!(preview.update(target(0.875)));
    check(cx, &mut witness, "moved preview", 0.875, true);
    drop(preview);
    check(cx, &mut witness, "cancel preview", 0.375, true);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "Subchannel Pre", 0.375, false);
    apply(&shell, cx, |_| Command::Redo);
    check(cx, &mut witness, "redo Master Post", 0.375, true);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "restore saved delay", 0.375, false);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
