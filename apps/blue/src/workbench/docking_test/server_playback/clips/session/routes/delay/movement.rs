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
    exercise_move(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn drag_restored_delay_to_master_post_and_undo_on_held_clips(cx: &mut TestAppContext) {
    exercise_move(cx, true);
}

fn exercise_move(cx: &mut TestAppContext, restored: bool) {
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
    if restored {
        // Each measurement waits for at least 400 ms of new PCM. This also
        // lets the retired instance drain before we transfer its replacement.
        let cycle = |cx: &mut VisualTestContext, witness: &mut Witness<'_>, revision| {
            apply(&shell, cx, |doc| {
                ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::RemoveEntry {
                    target: initial[1].pre[0].id.clone(),
                }))
                .into()
            });
            measure(witness, cx, "retired", 0.375, Output::Bypass, false);
            let removed = application(cx, witness, revision);
            apply(&shell, cx, |_| Command::Undo);
            check(cx, witness, "restored at home", 0.375, false);
            let fresh = application(cx, witness, revision + 1);
            assert!(fresh > removed + 1600);
            fresh
        };
        let first = cycle(cx, &mut witness, 1);
        drag_to_master(cx);
        check(cx, &mut witness, "restored on Master", 0.375, true);
        let away = application(cx, &witness, 3);
        apply(&shell, cx, |_| Command::Undo);
        check(cx, &mut witness, "returned home", 0.375, false);
        let home = application(cx, &witness, 4);
        assert!(cx.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
        apply(&shell, cx, |_| Command::Redo);
        check(cx, &mut witness, "redo restored move", 0.375, true);
        assert!(cx.debug_bounds("mixer-entry-selected-2-post-0").is_some());
        let again = application(cx, &witness, 5);
        apply(&shell, cx, |_| Command::Undo);
        check(cx, &mut witness, "second return home", 0.375, false);
        assert!(cx.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
        let back = application(cx, &witness, 6);
        let next = cycle(cx, &mut witness, 7);
        check_echo_history(&witness, [first, away, home, again, back, next]);
        click_transport(cx, "blue-audio");
        witness.await_retirement(cx, &lease);

        let replay = dir.path().join("replay.pcm");
        capture(&shell, cx, &replay);
        power_and_launch(&shell, &player, cx);
        let mut fresh = Witness::new(cx, &replay, &player, true);
        let input = cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .input
                .lease()
                .unwrap()
        });
        assert_ne!(witness.run, fresh.run);
        assert!(!lease.same_port(&input));
        check(cx, &mut fresh, "new run, saved position", 0.375, false);
        click_transport(cx, "blue-audio");
        fresh.await_retirement(cx, &input);
        return;
    }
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

fn application(cx: &mut VisualTestContext, witness: &Witness<'_>, revision: usize) -> usize {
    let log = cx.update(|_, cx| witness.player.read(cx).messages());
    log.split_once(&format!("audible revision {revision} at frame "))
        .and_then(|(_, tail)| tail.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("missing Mixer receipt {revision}: {log}"))
}

fn check_echo_history(witness: &Witness<'_>, [first, away, home, again, back, next]: [usize; 6]) {
    let bytes = fs::read(witness.path).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let launch = witness.held.activation.0 as usize;
    let fader = 10_f64.powf(-6. / 20.);
    let master = |n| (away..home).contains(&n) || (again..back).contains(&n);
    let tone = |n: usize| {
        let t = std::f64::consts::TAU * (n - launch) as f64 / RATE as f64;
        0.12 * ((TONES[0] * t).sin() + (TONES[1] * t).sin())
    };
    let mut previous = launch;
    for boundary in [first, away, home, again, back, next] {
        assert!(boundary > previous + 1600 && frames.len() > boundary + 1600);
        previous = boundary;
        let fresh = boundary == first || boundary == next;
        for (lane, scale, lag, wet) in [(0usize, 1., 624, 0.125), (1, 0.5, 912, -0.25)] {
            // After the 10ms transition, both taps still have queued samples.
            // A move must emit them through the new destination, while a
            // fresh instance has no history until its first arrival.
            let mut peak = 0_f64;
            for (n, frame) in frames
                .iter()
                .enumerate()
                .take(boundary + 1600)
                .skip(boundary + 480)
            {
                let input = if fresh && n < boundary + lag {
                    0.
                } else if master(n - lag) {
                    (1. + 0.375 * fader) * fader
                } else {
                    0.375
                };
                let (dry, output) = if master(n) {
                    (0., 1.)
                } else {
                    (tone(n) * scale * fader, fader * fader)
                };
                let echo = scale * tone(n - lag) * input * wet * output;
                let actual = f64::from_le_bytes(frame[lane * 8..lane * 8 + 8].try_into().unwrap());
                assert!(
                    (actual - dry - echo).abs() < 0.0001,
                    "lane {lane}, frame {n}, boundary {boundary}: {actual} vs {}",
                    dry + echo
                );
                if n < boundary + lag {
                    peak = peak.max((actual - dry).abs());
                }
            }
            if fresh {
                assert!(peak < 0.0001);
            } else {
                assert!(peak > 0.0005);
            }
        }
    }
}
