//! Add Room after launch, preserving the original Send and delay.
use super::*;

// Both dry paths have R = L/2. Subtract them to isolate the original
// asymmetric delay even while the parallel level is changing. A reset
// or missing delay block must fail even if the later windows recover.
fn check_continuous_delay(witness: &Witness<'_>, removals: [std::ops::Range<usize>; 3]) {
    let bytes = fs::read(witness.path).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let launch = witness.held.activation.0 as usize;
    let gain = 10_f64.powf(-6. / 20.);
    let source = |frame: usize| {
        let t = std::f64::consts::TAU * (frame - launch) as f64 / RATE as f64;
        0.12 * ((TONES[0] * t).sin() + (TONES[1] * t).sin())
    };
    let delayed = |i: usize| {
        let wet = -0.25 * source(i - 912) - 0.125 * source(i - 624);
        0.5 * gain * gain * 0.375 * wet
    };
    let stereo = |i: usize| {
        let frame = frames[i];
        [
            f64::from_le_bytes(frame[..8].try_into().unwrap()),
            f64::from_le_bytes(frame[8..].try_into().unwrap()),
        ]
    };
    // smooth_master holds both previous samples on the first frame of
    // each removal. Locate that frame independently of the wet model,
    // then check its linear 10 ms offset, including the final zero.
    let last = RATE / 100 - 1;
    let boundaries = removals.map(|range| {
        let starts: Vec<_> = range
            .filter(|&i| {
                let [l, r] = stereo(i);
                let [prev_l, prev_r] = stereo(i - 1);
                (l - prev_l).abs() < 1e-12 && (r - prev_r).abs() < 1e-12
            })
            .collect();
        assert_eq!(starts.len(), 1, "expected one smoothed removal: {starts:?}");
        starts[0]
    });
    for i in launch + RATE / 20..frames.len() {
        let [left, right] = stereo(i);
        let mut expected = delayed(i);
        for start in boundaries {
            if (start..=start + last).contains(&i) {
                expected +=
                    (delayed(start - 1) - delayed(start)) * (start + last - i) as f64 / last as f64;
            }
        }
        assert!(
            (right - left * 0.5 - expected).abs() < 0.0001,
            "interrupted saved delay at frame {i}: {} vs {expected}",
            right - left * 0.5
        );
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn parallel_pre_send_preserves_the_saved_post_delay_through_history(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&saved_delay(true));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("parallel-delay.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, source, original, master) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let [source, original, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        (project.clone(), lease, source, original, master)
    });
    let edit = |cx: &mut VisualTestContext, edit| {
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(edit)).into()
        })
    };
    let check = |cx: &mut VisualTestContext, witness: &mut Witness<'_>, label: &str, extra| {
        measure(witness, cx, label, 0.375, Output::Parallel(extra), false);
        cx.update(|_, cx| {
            let strips = project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_snapshot()
                .channels;
            assert_eq!(strips[0].id, source.id);
            assert_eq!(strips[1].id, original.id);
            assert_eq!(strips[1].pre[0].id, original.pre[0].id);
            assert_eq!(strips.last().unwrap().id, master.id);
            let entry = &strips[0].post[0];
            assert_eq!(entry.id, source.post[0].id);
            let saved = entry.send.as_ref().unwrap();
            assert_eq!(
                saved.parameter_id,
                source.post[0].send.as_ref().unwrap().parameter_id
            );
            assert_eq!(saved.destination.as_ref(), Some(&original.id));
            assert_eq!(saved.amount, 0.375);
        });
    };
    check(cx, &mut witness, "saved delay", 0.);
    edit(cx, MixerEdit::AddSubchannel {});
    check(cx, &mut witness, "empty parallel path", 0.);
    let room = cx.update(|_, cx| {
        let strips = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels;
        assert_eq!(strips.len(), 4);
        assert!(strips.iter().all(|s| s.name != "Room"));
        strips[2].id.clone()
    });
    edit(
        cx,
        MixerEdit::RenameSubchannel {
            target: room.clone(),
            name: "Room".into(),
        },
    );
    edit(
        cx,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room.clone(),
        },
    );
    check(cx, &mut witness, "parallel Send", 1.);
    let binding = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let strips = project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_snapshot()
                .channels;
            assert_eq!(strips[2].name, "Room");
            let entry = &strips[0].pre[0];
            let send = entry.send.as_ref().unwrap();
            assert_eq!(send.destination.as_ref(), Some(&room));
            assert_ne!(entry.id, source.post[0].id);
            assert_ne!(
                send.parameter_id,
                source.post[0].send.as_ref().unwrap().parameter_id
            );
            (entry.id.clone(), send.parameter_id.clone())
        })
    };
    let pre = binding(cx);
    let target = |value| vec![(pre.0.clone(), pre.1.clone(), value)];
    let preview = |cx: &mut VisualTestContext, amount| {
        cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            player
                .read(cx)
                .preview(doc.document_id(), doc.revision(), target(amount))
        })
    };
    let captured = || (fs::metadata(&pcm).unwrap().len() as usize - 16) / 16;
    let old = preview(cx, 1.).unwrap();
    assert!(old.update(target(0.25)));
    check(cx, &mut witness, "parallel preview", 0.25);
    let undo_creation = captured();
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "Undo creation", 0.);
    let undo_creation = undo_creation..captured();
    assert!(!old.update(target(0.75)));
    assert!(preview(cx, 1.).is_none());
    apply(&shell, cx, |_| Command::Redo);
    check(cx, &mut witness, "restore parallel Send", 1.);
    assert_eq!(binding(cx), pre);
    let fresh = preview(cx, 1.).unwrap();
    assert!(fresh.update(target(0.5)));
    assert!(!old.update(target(0.125)));
    drop(old);
    check(cx, &mut witness, "restored preview", 0.5);
    drop(fresh);
    check(cx, &mut witness, "restore unity", 1.);
    edit(
        cx,
        MixerEdit::SetSendAmount {
            target: pre.0.clone(),
            amount: 0.625,
        },
    );
    check(cx, &mut witness, "Room amount", 0.625);
    edit(
        cx,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -6.,
        },
    );
    check(
        cx,
        &mut witness,
        "Room fader",
        0.625 * 10_f64.powf(-6. / 20.),
    );
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "Room unity", 0.625);
    let remove_send = captured();
    edit(
        cx,
        MixerEdit::RemoveEntry {
            target: pre.0.clone(),
        },
    );
    check(cx, &mut witness, "remove Room Send", 0.);
    let remove_send = remove_send..captured();
    let remove_room = captured();
    edit(
        cx,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    check(cx, &mut witness, "remove empty Room", 0.);
    let remove_room = remove_room..captured();
    cx.update(|_, cx| {
        assert!(
            !project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_snapshot()
                .channels
                .iter()
                .any(|strip| strip.id == room)
        );
    });
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "restore empty Room", 0.);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "restore adjusted Room Send", 0.625);
    assert_eq!(binding(cx), pre);
    check_continuous_delay(&witness, [undo_creation, remove_send, remove_room]);
    edit(
        cx,
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.,
        },
    );
    measure(
        &mut witness,
        cx,
        "Room alone",
        0.,
        Output::Parallel(0.625),
        false,
    );
    apply(&shell, cx, |_| Command::Undo);
    check(cx, &mut witness, "restore saved Send", 0.625);
    assert_eq!(binding(cx), pre);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
