//! Open a manual Send. The first history operation, with no prior routing
//! edits, assigns it to a Score layer while Clips own both sounding voices.
use super::*;
use blue_data::project::AutomationEdit;

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn saved_send_assignment_and_release_follow_held_clips_without_restarting(cx: &mut TestAppContext) {
    let xml = saved_shared_send(&automation_study(), MixerTap::Post);
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("saved-automation.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease, layer, owner, id, revision) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        let doc = project.read(cx).history().unwrap().document();
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| !l.track)
            .unwrap();
        assert!(layer.ids.is_empty());
        let entry = &doc.mixer_snapshot().channels[0].post[0];
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.amount, 0.375);
        assert!(!send.amount_automated);
        (
            project.clone(),
            lease,
            layer.id,
            entry.id.clone(),
            send.parameter_id.clone(),
            doc.revision(),
        )
    });
    let target = |amount| vec![(owner.clone(), id.clone(), amount)];
    let preview = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let doc = project.read(cx).history().unwrap().document();
            player
                .read(cx)
                .preview(doc.document_id(), doc.revision(), target(0.375))
        })
    };
    let automate = |cx: &mut VisualTestContext, edit| {
        apply(&shell, cx, |doc| {
            ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit)).into()
        });
    };
    let attenuation = 10_f64.powf(-6. / 20.);
    let mut cursor = 0;
    let mut measure =
        |cx: &mut VisualTestContext, label: &str, step: u32, assigned: bool, amount: f64| {
            let gain = attenuation * (1. + amount * attenuation);
            let level = 0.12 * gain;
            witness.measure(cx, label, [level, level, 0., 0., 0., 0.]);
            let attacks = if cursor == 0 { 2 } else { 0 };
            check_attacks(&pcm, &mut cursor, attacks, gain);
            cx.update(|_, cx| {
                let doc = project.read(cx).history().unwrap().document();
                assert_eq!(doc.revision(), revision + step, "{label}");
                let entry = &doc.mixer_snapshot().channels[0].post[0];
                let send = entry.send.as_ref().unwrap();
                assert_eq!(entry.id, owner);
                assert_eq!(send.parameter_id, id);
                assert_eq!(send.amount, 0.375);
                assert_eq!(send.amount_automated, assigned);
                let snapshot = doc.automation_snapshot();
                let ids = &snapshot.layers.iter().find(|l| l.id == layer).unwrap().ids;
                if assigned {
                    assert_eq!(ids.as_slice(), [id.as_str()]);
                } else {
                    assert!(ids.is_empty());
                }
            });
            if assigned {
                assert!(preview(cx).is_none(), "{label}: manual writer admitted");
            }
        };
    measure(cx, "saved manual Send", 0, false, 0.375);
    let old = preview(cx).unwrap();
    assert!(old.update(target(0.75)));
    measure(cx, "manual preview", 0, false, 0.75);
    automate(
        cx,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    assert!(!old.update(target(0.125)));
    measure(cx, "assignment replaces preview", 1, true, 0.375);

    // Confirm that this same transport advances beyond the endpoint before
    // authoring the ramp. A curve relative to the edit would take two more
    // seconds at 240 BPM to reach the new amount.
    let beat = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let state = player
                .read(cx)
                .clips_status()
                .unwrap()
                .state
                .as_ref()
                .unwrap();
            assert_eq!(state.transport, ScheduledTransport::Playing);
            state.beat
        })
    };
    let before = beat(cx);
    let deadline = Instant::now() + Duration::from_secs(5);
    while beat(cx) <= before.max(8.) {
        assert!(Instant::now() < deadline, "waiting for beat eight");
        drive(cx);
    }
    let offset = (fs::metadata(&pcm).unwrap().len() as usize - 16) / 16;
    automate(
        cx,
        AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: id.clone(),
            index: 1,
            time: 8.,
            value: 0.875,
        },
    );
    measure(cx, "curve on the current project beat", 2, true, 0.875);
    // Even if the UI stalls, inspect exactly 700–800 ms after the edit
    // boundary. A reset ramp could only be 40% complete in this interval.
    let end = offset + 8 * WINDOW;
    let deadline = Instant::now() + Duration::from_secs(5);
    while fs::metadata(&pcm).unwrap().len() < (16 + end * 16) as u64 {
        assert!(
            Instant::now() < deadline,
            "waiting for the early ramp window"
        );
        drive(cx);
    }
    let bytes = fs::read(&pcm).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    let samples = [0, 8].map(|lane| {
        frames[end - WINDOW..end]
            .iter()
            .map(|frame| f64::from_le_bytes(frame[lane..lane + 8].try_into().unwrap()))
            .collect()
    });
    let level = 0.12 * attenuation * (1. + 0.875 * attenuation);
    check_levels(
        &samples,
        [level, level, 0., 0., 0., 0.],
        "joined project clock",
    );

    apply(&shell, cx, |_| Command::Undo);
    measure(cx, "undo point", 3, true, 0.375);
    apply(&shell, cx, |_| Command::Redo);
    measure(cx, "redo point", 4, true, 0.875);
    automate(
        cx,
        AutomationEdit::Remove {
            owner: owner.clone(),
            id: id.clone(),
        },
    );
    measure(cx, "release to stored amount", 5, false, 0.375);
    apply(&shell, cx, |_| Command::Undo);
    measure(cx, "undo release", 6, true, 0.875);
    apply(&shell, cx, |_| Command::Redo);
    measure(cx, "redo release", 7, false, 0.375);
    let fresh = preview(cx).unwrap();
    assert!(fresh.update(target(0.125)));
    assert!(!old.update(target(0.75)));
    drop(old);
    measure(cx, "only fresh preview survives", 7, false, 0.125);
    drop(fresh);
    measure(cx, "cancel after handback", 7, false, 0.375);

    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
