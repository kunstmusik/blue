//! A typed project command, not a simulated multi-selection clipboard.
use super::*;
use blue_data::project::MixerEntryTransfer;

#[gpui::test]
fn occupied_score_group_pre(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, false);
}

#[gpui::test]
fn occupied_score_group_post(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_group_pre_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, true);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_group_post_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, true);
}

fn exercise(cx: &mut TestAppContext, tap: MixerTap, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &study(tap), MASTER_DELAY);
    let initial = mixer(cx, &project);
    let [gain, send] = chain(&initial, tap) else {
        panic!("expected trim and Send")
    };
    let master = &initial.channels[2].post[0];
    let path = dir.path().join("group.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    let (base, patch) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let effect = |entry: &MixerEntry| MixerEntryTransfer::Effect {
            effect: doc.copy_effect(&entry.id).unwrap(),
        };
        let edit = MixerEdit::PasteChainEntries {
            channel: initial.channels[0].id.clone(),
            tap,
            after: Some(gain.id.clone()),
            entries: vec![
                effect(master),
                MixerEntryTransfer::Send {
                    send: doc.copy_send(&send.id).unwrap(),
                },
                effect(gain),
            ],
        };
        (doc.revision(), doc.mixer_patch(edit))
    });
    assert_history(cx, &project, false, None);
    if let Some(pass) = &playing {
        pass.assert_unpublished(&mut view);
    }
    view.update(|window, cx| {
        assert!(shell.update(cx, |shell, cx| {
            shell.apply_project_command(ProjectOperation::Mixer(patch).into(), window, cx)
        }));
    });
    view.run_until_parked();
    let pasted = mixer(cx, &project);
    let [anchor, delay, tap_copy, trim_copy, successor] = chain(&pasted, tap) else {
        panic!("expected one contiguous three-entry paste")
    };
    assert_eq!((anchor, successor), (gain, send));
    assert_eq!(&pasted.channels[1..], &initial.channels[1..]);
    let mut ids = std::collections::HashSet::from([&gain.id, &send.id, &master.id]);
    for (copy, original) in [(delay, master), (tap_copy, send), (trim_copy, gain)] {
        assert!(ids.insert(&copy.id));
        let mut expected = original.clone();
        expected.id.clone_from(&copy.id);
        if let Some(info) = &mut expected.send {
            let binding = &copy.send.as_ref().unwrap().parameter_id;
            assert_ne!(&info.parameter_id, binding);
            info.parameter_id.clone_from(binding);
        }
        assert_eq!(copy, &expected);
    }

    let mut frames = [0; 3];
    for (index, frame) in frames.iter_mut().enumerate() {
        let installed = index != 1;
        if index > 0 {
            project_key(&mut view, if installed { "shift-z" } else { "z" });
        }
        let step = index as u32 + 1;
        let expected = if installed { &pasted } else { &initial };
        assert_eq!(&mixer(cx, &project), expected);
        assert_history(
            cx,
            &project,
            installed,
            installed.then_some("Paste Mixer Entries"),
        );
        cx.read(|cx| {
            let position = project.read(cx).history().unwrap().position();
            assert_eq!(position.revision, base + step);
            assert_eq!(position.cursor, usize::from(installed));
            assert_eq!(position.len, 1);
        });
        if let Some(pass) = &playing {
            *frame = settled_frame(pass, &mut view, base + step, step);
        }
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 10.1);
        reference::grouped::verify(&path, tap == MixerTap::Pre, frames);
    }
    let (disk, _) = save_reopen_disk(cx, &project, &mut view, dir.path(), "Paste Mixer Entries");
    if play {
        reference::grouped::verify_disk(&disk, tap == MixerTap::Pre);
    }
}
