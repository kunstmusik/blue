//! Duplicate an already sounding, newly automated Send. No startup curve.
use super::*;
use blue_data::project::AutomationEdit;
use gpui_kit::Modifiers;

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn duplicate_automated_send_keeps_manual_copy_and_held_clips_independent(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = crate::test_support::open_score(cx, &automation_study(), true);
    let cx = &mut view;
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let pcm = dir.path().join("duplicate-send.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease) = cx.update(|_, cx| {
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
        (project.clone(), lease)
    });
    let master = 10_f64.powf(-6. / 20.);
    let mut cursor = 0;
    let mut measure = |cx: &mut VisualTestContext, label: &str, original: f64, copy: f64| {
        let level = 0.12 * master * (1. + original + copy);
        witness.measure(cx, label, [level, level, 0., 0., 0., 0.]);
        let attacks = if cursor == 0 { 2 } else { 0 };
        check_attacks(&pcm, &mut cursor, attacks, master);
    };

    measure(cx, "dry Clips", 0., 0.);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    measure(cx, "empty Subchannel", 0., 0.);
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Post,
            destination: strips[1].id.clone(),
        }))
        .into()
    });
    measure(cx, "unity Send", 1., 0.);
    let (layer, owner, parameter) = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let layer = doc
            .automation_snapshot()
            .layers
            .into_iter()
            .find(|l| !l.track)
            .unwrap();
        assert!(layer.ids.is_empty());
        let entry = &doc.mixer_snapshot().channels[0].post[0];
        (
            layer.id,
            entry.id.clone(),
            entry.send.as_ref().unwrap().parameter_id.clone(),
        )
    });
    let set_amount = |cx: &mut VisualTestContext, id: &str, amount| {
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
                target: id.to_owned(),
                amount,
            }))
            .into()
        });
    };
    set_amount(cx, &owner, 0.75);
    measure(cx, "stored amount", 0.75, 0.);
    let automate = |cx: &mut VisualTestContext, edit| {
        apply(&shell, cx, |doc| {
            ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit)).into()
        });
    };
    automate(
        cx,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: parameter.clone(),
            enable: true,
        },
    );
    measure(cx, "assigned at stored amount", 0.75, 0.);
    let point = |value| AutomationEdit::MovePoint {
        owner: owner.clone(),
        id: parameter.clone(),
        index: 0,
        time: 0.,
        value,
    };
    automate(cx, point(0.5));
    measure(cx, "original curve", 0.5, 0.);

    // Duplicate via the focused Mixer shortcut. Other edits use typed Workbench commands.
    cx.dispatch_action(crate::ShowMixer);
    cx.run_until_parked();
    // Maximize the dock before clicking the Post row, which can be
    // clipped at the default bottom dock height.
    cx.simulate_keystrokes("shift-escape");
    cx.run_until_parked();
    let at = cx.debug_bounds("mixer-entry-0-post-0").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("mixer-entry-selected-0-post-0").is_some(),
        "Post Send at {at:?} was not selected"
    );
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-d"
    } else {
        "ctrl-d"
    });
    cx.run_until_parked();
    let (copy, copy_parameter, revision) = cx.update(|_, cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Duplicate Send"));
        let doc = history.document();
        let post = &doc.mixer_snapshot().channels[0].post;
        assert_eq!(post.len(), 2);
        let id = post[1].send.as_ref().unwrap().parameter_id.clone();
        assert_ne!(post[1].id, owner);
        assert_ne!(id, parameter);
        (post[1].id.clone(), id, doc.revision())
    });
    let mut check =
        |cx: &mut VisualTestContext, label: &str, step: u32, value, amount, enabled: bool| {
            measure(cx, label, value, if enabled { amount } else { 0. });
            cx.update(|_, cx| {
                let history = project.read(cx).history().unwrap();
                let doc = history.document();
                assert_eq!(doc.revision(), revision + step, "{label}");
                assert!(history.dirty());
                let strips = doc.mixer_snapshot().channels;
                let post = &strips[0].post;
                assert_eq!(post.len(), 2);
                assert!(post[0].enabled);
                assert_eq!(post[1].enabled, enabled);
                let snapshot = doc.automation_snapshot();
                let lane = snapshot.layers.iter().find(|l| l.id == layer).unwrap();
                assert_eq!(lane.ids.as_slice(), [parameter.as_str()]);
                for (entry, key, id, stored, automated, curve) in [
                    (&post[0], &owner, &parameter, 0.75, true, value),
                    (&post[1], &copy, &copy_parameter, amount, false, 0.5),
                ] {
                    assert_eq!(&entry.id, key);
                    let send = entry.send.as_ref().unwrap();
                    assert_eq!(send.destination.as_ref(), Some(&strips[1].id));
                    assert_eq!(&send.parameter_id, id);
                    assert_eq!(send.amount, stored);
                    assert_eq!(send.amount_automated, automated);
                    let p = snapshot.parameters.iter().find(|p| &p.id == id).unwrap();
                    assert_eq!(&p.owner, key);
                    assert_eq!(p.enabled, automated);
                    assert_eq!(p.points, [(0., curve)]);
                }
            });
        };
    check(cx, "duplicate at stored amount", 0, 0.5, 0.75, true);
    set_amount(cx, &copy, 0.25);
    check(cx, "manual copy", 1, 0.5, 0.25, true);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, "undo manual amount", 2, 0.5, 0.75, true);
    apply(&shell, cx, |_| Command::Redo);
    check(cx, "redo manual amount", 3, 0.5, 0.25, true);
    automate(cx, point(0.125));
    check(
        cx,
        "only the original follows its curve",
        4,
        0.125,
        0.25,
        true,
    );
    // Both Sends feed the same Subchannel. Isolate the original so a
    // swap of the two sounding amounts cannot produce a passing sum.
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target: copy.clone(),
            enabled: false,
        }))
        .into()
    });
    check(cx, "only the automated Send", 5, 0.125, 0.25, false);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, "restore the manual copy", 6, 0.125, 0.25, true);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, "undo original curve", 7, 0.5, 0.25, true);

    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
