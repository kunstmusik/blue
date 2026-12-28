//! Typed ProjectHistory commands. No renderer multi-row selection is implied.
use super::*;
use blue_data::project::{EffectEdit, MixerEntryTransfer};

fn initial_xml() -> String {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&study(MixerTap::Post), "dependent.blue", "study")
            .ok
    );
    let edit = MixerEdit::AddEffect {
        channel: doc.mixer_snapshot().channels[1].id.clone(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Side trim".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5".into(),
            comments: String::new(),
        }],
    };
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap();
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[gpui::test]
fn dependent_score_post_history(cx: &mut TestAppContext) {
    exercise(cx, false, Resolution::Remove);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn dependent_score_post_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Resolution::Remove);
}

#[gpui::test]
fn dependent_score_post_correction_history(cx: &mut TestAppContext) {
    exercise(cx, false, Resolution::Correct);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn dependent_score_post_correction_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Resolution::Correct);
}

enum Resolution {
    Remove,
    Correct,
}

fn exercise(cx: &mut TestAppContext, play: bool, resolution: Resolution) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &initial_xml(), MASTER_DELAY);
    let initial = mixer(cx, &project);
    let [source, room, master] = initial.channels.as_slice() else {
        panic!("expected three strips")
    };
    let [a, send] = source.post.as_slice() else {
        panic!("expected trim and Send")
    };
    let binding = send.send.as_ref().unwrap();
    assert_eq!(binding.amount, 0.5);
    assert_eq!(binding.destination.as_ref(), Some(&room.id));
    assert!(send.enabled && binding.issue.is_none() && !binding.amount_automated);
    let c = &room.pre[0];
    let last = &master.post[0];
    let (base, unavailable, entries) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        // Prepare valid detached XML in this document's namespace. The blank
        // effect has no ordered processor and is never sent to the compiler.
        let mut scratch = doc.clone();
        let blank = MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        };
        scratch
            .submit(ProjectOperation::Mixer(scratch.mixer_patch(blank)))
            .unwrap()
            .unwrap();
        let unavailable = scratch
            .copy_effect(&scratch.mixer_snapshot().channels[0].pre[0].id)
            .unwrap();
        let entries = [last, a].map(|e| MixerEntryTransfer::Effect {
            effect: doc.copy_effect(&e.id).unwrap(),
        });
        (doc.revision(), unavailable, entries)
    });
    let path = dir.path().join("dependent.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    let receipts = playing
        .as_ref()
        .map(|pass| view.update(|_, cx| pass.player.read(cx).watch_mixer_adoptions()));
    let check = |step: u32, cursor: usize, label: &str| {
        assert_history(cx, &project, true, Some(label));
        let position = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!(position.cursor, cursor);
        assert_eq!(position.revision, base + step);
        assert_eq!(position.len, step.min(4) as usize);
        position.revision
    };
    let submit = |view: &mut VisualTestContext, edit: MixerEdit, step: u32, label: &str| {
        view.update(|window, cx| {
            let patch = project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_patch(edit);
            assert!(shell.update(cx, |shell, cx| shell.apply_project_command(
                ProjectOperation::Mixer(patch).into(),
                window,
                cx
            )));
        });
        view.run_until_parked();
        check(step, step as usize, label)
    };
    let pending = |view: &mut VisualTestContext| {
        if let Some(pass) = &playing {
            pass.assert_unpublished(view);
            assert_eq!(
                receipts.as_ref().unwrap().try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            );
        }
    };
    let insertion = submit(
        &mut view,
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(a.id.clone()),
            effect: unavailable,
        },
        1,
        PASTE,
    );
    let x = mixer(cx, &project).channels[0].post[1].clone();
    pending(&mut view);
    let movement = submit(
        &mut view,
        MixerEdit::MoveEntryTo {
            target: c.id.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
        2,
        MOVE,
    );
    let moved = mixer(cx, &project);
    assert_eq!(
        moved.channels[0].post,
        [a.clone(), c.clone(), x.clone(), send.clone()]
    );
    assert!(moved.channels[1].pre.is_empty());
    pending(&mut view);
    submit(
        &mut view,
        MixerEdit::PasteChainEntries {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(a.id.clone()),
            entries: entries.into(),
        },
        3,
        "Paste Mixer Entries",
    );
    let blocked = mixer(cx, &project);
    let [first, r, t, mover, anchor, successor] = blocked.channels[0].post.as_slice() else {
        panic!("expected A R T C X S")
    };
    assert_eq!((first, mover, anchor, successor), (a, c, &x, send));
    assert_eq!(&blocked.channels[1..], &moved.channels[1..]);
    for (copy, original) in [(r, last), (t, a)] {
        let mut expected = original.clone();
        assert_ne!(expected.id, copy.id);
        expected.id.clone_from(&copy.id);
        assert_eq!(copy, &expected);
    }
    pending(&mut view);
    assert_ne!(r.id, t.id);
    let definition = |cx: &TestAppContext| {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .effect_snapshot(&x.id)
                .ok()
        })
    };
    let before = definition(cx).unwrap();
    let mut released = blocked.clone();
    let mut revisions = Vec::new();
    let (edit, label) = match resolution {
        Resolution::Remove => {
            assert_eq!(released.channels[0].post.remove(4), x);
            (
                MixerEdit::RemoveEntry {
                    target: x.id.clone(),
                },
                "Remove Mixer Chain Entry",
            )
        }
        Resolution::Correct => {
            // X's original revision identifies its place in the queue.
            // The new definition can sound only after this fourth command.
            revisions.push(insertion);
            let name = "Corrected trim";
            released.channels[0].post[4].name = name.into();
            (
                MixerEdit::EditEffect {
                    target: x.id.clone(),
                    edits: vec![EffectEdit::Definition {
                        name: name.into(),
                        inputs: 2,
                        outputs: 2,
                        modern: true,
                        code: "aout1 = ain2 * 0.75\naout2 = ain1 * 0.625".into(),
                        comments: String::new(),
                    }],
                },
                "Edit Project Effect",
            )
        }
    };
    let resolved = submit(&mut view, edit, 4, label);
    assert_eq!(mixer(cx, &project), released);
    let after = definition(cx);
    if let Some(corrected) = &after {
        assert_ne!(corrected.code, before.code);
    }
    revisions.extend([movement, resolved]);
    let mut frames = Vec::new();
    if let (Some(pass), Some(rx)) = (&playing, &receipts) {
        // Only the last notice is guaranteed to remain visible. Record
        // each confirmation, even when consecutive blocks are adopted.
        let complete = settled_frame(pass, &mut view, resolved, revisions.len() as u32);
        for (i, revision) in revisions.into_iter().enumerate() {
            let (at, audible, frame) = rx.try_recv().unwrap();
            assert_eq!((at, audible), (revision, i as u64 + 1));
            frames.push(usize::try_from(frame).unwrap());
        }
        assert_eq!(frames.last(), Some(&complete));
        check(4, 4, label);
    }
    for (step, key, cursor, title, expected) in [
        (5, "z", 3, "Paste Mixer Entries", &blocked),
        (6, "shift-z", 4, label, &released),
    ] {
        project_key(&mut view, key);
        check(step, cursor, title);
        assert_eq!(&mixer(cx, &project), expected);
        assert_eq!(
            definition(cx).as_ref(),
            if step == 5 {
                Some(&before)
            } else {
                after.as_ref()
            }
        );
        if let Some(pass) = &playing {
            let until = view.update(|_, cx| pass.player.read(cx).elapsed().unwrap()) + 0.2;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                drive(&mut view);
                if view.update(|_, cx| {
                    let player = pass.player.read(cx);
                    assert!(
                        player.active()
                            && player.runs_score(&pass.token)
                            && Instant::now() < deadline,
                        "{}",
                        player.messages()
                    );
                    player.elapsed().is_some_and(|t| t >= until)
                }) {
                    break;
                }
            }
        }
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 10.1);
        assert!(
            receipts.unwrap().try_recv().is_err(),
            "unexpected additional adoption"
        );
        reference::dependent::verify(&path, &frames);
    }
    let (disk, _) = save_reopen_disk(cx, &project, &mut view, dir.path(), label);
    if play {
        reference::dependent::verify_disk(&disk, matches!(resolution, Resolution::Correct));
    }
}
