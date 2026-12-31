//! Two typed moves before X followed by a real Cut or a typed removal.
//! Only C disappears from playback while B still waits in its original slot.
use super::super::insertion::command;
use super::*;
use blue_data::project::EffectEdit;

#[gpui::test]
fn superseded_score_cut_delete_history(cx: &mut TestAppContext) {
    exercise(cx, false, Resolution::CutDelete);
}

#[gpui::test]
fn superseded_score_remove_correct_history(cx: &mut TestAppContext) {
    exercise(cx, false, Resolution::RemoveCorrect);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn superseded_score_cut_delete_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Resolution::CutDelete);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn superseded_score_remove_correct_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Resolution::RemoveCorrect);
}

#[gpui::test]
fn mixer_delivery_keeps_the_chain_available_until_stop(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_with_xml_focus(cx, &initial_xml(), MASTER_DELAY);
    let player = super::super::super::start_live_preview_test(cx, &shell, &project);
    click(&mut view, "mixer-entry-0-post-0");
    let notice = "Mixer effect removal applied. Other Mixer placements are still waiting.";
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.preview_mixer_warning(notice);
            assert!(player.messages().contains(notice));
            assert!(!player.new_notice);
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-status").is_some());
    key(&mut view, "down");
    assert!(view.debug_bounds("mixer-entry-selected-0-post-1").is_some());
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.stop();
            assert!(player.messages().contains(notice));
            assert!(player.mixer_warning().is_none());
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-status").is_none());
}

#[gpui::test]
fn superseded_score_remove_undo_redo_correct_history(cx: &mut TestAppContext) {
    exercise(cx, false, Resolution::RemoveUndoRedoCorrect);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn superseded_score_remove_undo_redo_correct_playback(cx: &mut TestAppContext) {
    exercise(cx, true, Resolution::RemoveUndoRedoCorrect);
}

enum Resolution {
    CutDelete,
    RemoveCorrect,
    RemoveUndoRedoCorrect,
}

fn definition(name: &str, code: &str) -> Vec<EffectEdit> {
    vec![EffectEdit::Definition {
        name: name.into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }]
}

fn initial_xml() -> String {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&study(MixerTap::Pre), "superseded.blue", "study")
            .ok
    );
    let source = &doc.mixer_snapshot().channels[0];
    let mut edit = |action| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(action)))
            .unwrap()
            .unwrap();
    };
    // Keep A and the Master delay. B's exchange does not commute with D.
    edit(MixerEdit::RemoveEntry {
        target: source.pre[1].id.clone(),
    });
    for (tap, name, code) in [
        (
            MixerTap::Pre,
            "B",
            "aout1 = ain2 * 0.75\naout2 = ain1 * 0.625",
        ),
        (
            MixerTap::Pre,
            "C",
            "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5",
        ),
        (
            MixerTap::Post,
            "D",
            "aout1 = ain1 * 0.875\naout2 = ain2 * 0.5",
        ),
        (
            MixerTap::Post,
            "E",
            "aout1 = ain2 * 0.5\naout2 = ain1 * 0.875",
        ),
    ] {
        edit(MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap,
            edits: definition(name, code),
        });
    }
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn exercise(cx: &mut TestAppContext, play: bool, resolution: Resolution) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &initial_xml(), MASTER_DELAY);
    let initial = mixer(cx, &project);
    let source = &initial.channels[0];
    let [a, b, c] = source.pre.as_slice() else {
        panic!("expected A B C")
    };
    let [d, e] = source.post.as_slice() else {
        panic!("expected D E")
    };
    let (base, unavailable, copied) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let mut scratch = doc.clone();
        let blank = MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            edits: vec![],
        };
        scratch
            .submit(ProjectOperation::Mixer(scratch.mixer_patch(blank)))
            .unwrap()
            .unwrap();
        let unavailable = scratch
            .copy_effect(&scratch.mixer_snapshot().channels[0].post[2].id)
            .unwrap();
        (
            doc.revision(),
            unavailable,
            doc.copy_effect(&c.id).unwrap().xml(),
        )
    });
    let path = dir.path().join("superseded.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    assert!(view.debug_bounds("mixer-panel").is_some());
    let receipts = playing
        .as_ref()
        .map(|pass| view.update(|_, cx| pass.player.read(cx).watch_mixer_adoptions()));
    let replay = matches!(resolution, Resolution::RemoveUndoRedoCorrect);
    let final_step = if replay { 7 } else { 5 };
    let check = |step: u32, cursor: usize, label: &str| {
        assert_history(cx, &project, true, Some(label));
        let position = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!(position.cursor, cursor);
        assert_eq!(position.revision, base + step);
        assert_eq!(
            position.len,
            if step < final_step {
                step.min(4) as usize
            } else {
                5
            }
        );
    };
    let submit = |view: &mut VisualTestContext, edit: MixerEdit| {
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
    };
    let pending = |view: &mut VisualTestContext| {
        if let Some(pass) = &playing {
            pass.assert_unpublished(view);
            assert!(view.debug_bounds("mixer-status").is_some());
            assert_eq!(
                receipts.as_ref().unwrap().try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            );
        }
    };
    submit(
        &mut view,
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(e.id.clone()),
            effect: unavailable,
        },
    );
    let x = mixer(cx, &project).channels[0].post[2].clone();
    let mut waiting = initial.clone();
    waiting.channels[0].post.push(x.clone());
    assert_eq!(mixer(cx, &project), waiting);
    check(1, 1, PASTE);
    pending(&mut view);
    for (index, entry) in [(2, c), (3, b)] {
        submit(
            &mut view,
            MixerEdit::MoveEntryTo {
                target: entry.id.clone(),
                channel: source.id.clone(),
                tap: MixerTap::Post,
                index,
            },
        );
        assert_eq!(waiting.channels[0].pre.pop().as_ref(), Some(entry));
        waiting.channels[0].post.insert(index, entry.clone());
        assert_eq!(mixer(cx, &project), waiting);
        check(index as u32, index, MOVE);
        pending(&mut view);
    }
    let moved = waiting.clone();
    let removal = match resolution {
        Resolution::CutDelete => {
            // The third row may be clipped by the scrollable Post list.
            // Navigate from its first entry and check the actual hit target.
            click(&mut view, "mixer-entry-0-post-0");
            key(&mut view, "down");
            key(&mut view, "down");
            let row = view.debug_bounds("mixer-entry-0-post-2").unwrap();
            let list = view.debug_bounds("mixer-chain-0-post").unwrap();
            assert!(list.contains(&row.center()), "{row:?} outside {list:?}");
            assert!(view.debug_bounds("mixer-entry-selected-0-post-2").is_some());
            command(&mut view, "mixer-entry-0-post-2", "mixer-cut");
            cx.read(|cx| assert_eq!(project.read(cx).effect_clipboard().unwrap().xml(), copied));
            "Cut Project Effect"
        }
        Resolution::RemoveCorrect | Resolution::RemoveUndoRedoCorrect => {
            submit(
                &mut view,
                MixerEdit::RemoveEntry {
                    target: c.id.clone(),
                },
            );
            "Remove Mixer Chain Entry"
        }
    };
    assert_eq!(waiting.channels[0].post.remove(2), *c);
    assert_eq!(waiting.channels[0].pre, std::slice::from_ref(a));
    assert_eq!(
        waiting.channels[0].post,
        [d.clone(), e.clone(), b.clone(), x.clone()]
    );
    assert_eq!(mixer(cx, &project), waiting);
    check(4, 4, removal);
    let mut frames = vec![];
    // Scalar stages can commute across the fader. Check the host's adopted
    // identities as well as comparing the independently captured stereo file.
    let confirmed = |pass: &Performance,
                     view: &mut VisualTestContext,
                     pre: &[&MixerEntry],
                     post: &[&MixerEntry]| {
        let actual = view.update(|_, cx| pass.player.read(cx).confirmed_mixer_placements());
        let expected: Vec<_> = pre
            .iter()
            .map(|entry| (entry.id.clone(), 0, 0))
            .chain(post.iter().map(|entry| (entry.id.clone(), 1, 0)))
            .collect();
        assert_eq!(
            actual
                .into_iter()
                .filter(|(_, site, _)| *site < 2)
                .collect::<Vec<_>>(),
            expected
        );
    };
    let mut partial = |view: &mut VisualTestContext, step: u32, notice: &str| {
        if let (Some(pass), Some(rx)) = (&playing, &receipts) {
            // X and the moves are pending. Each partial receipt advances the
            // delivered and audible revisions once, independent of the cursor.
            frames.push(partial_frame(
                pass,
                view,
                rx,
                (base + step, u64::from(step)),
                notice,
            ));
            if step == 2 {
                confirmed(pass, view, &[a, b, c], &[d, e]);
            } else {
                confirmed(pass, view, &[a, b], &[d, e]);
            }
            assert!(view.debug_bounds("mixer-status").is_some());
        }
    };
    let removed = "Mixer effect removal applied. Other Mixer placements are still waiting.";
    partial(&mut view, 1, removed);
    if replay {
        // The document restores C in Post before B. The running pass must
        // restore C in Pre after B until X becomes available.
        click(&mut view, "mixer-entry-0-post-0");
        project_key(&mut view, "z");
        check(5, 3, MOVE);
        assert_eq!(mixer(cx, &project), moved);
        cx.read(|cx| {
            assert_eq!(
                project.read(cx).history().unwrap().redo_label(),
                Some(removal)
            )
        });
        partial(
            &mut view,
            2,
            "Mixer effect restoration applied. Other Mixer placements are still waiting.",
        );
        project_key(&mut view, "shift-z");
        check(6, 4, removal);
        assert_eq!(mixer(cx, &project), waiting);
        cx.read(|cx| assert_eq!(project.read(cx).history().unwrap().redo_label(), None));
        partial(&mut view, 3, removed);
    }
    let mut released = waiting.clone();
    let corrected = !matches!(resolution, Resolution::CutDelete);
    let (edit, label) = match resolution {
        Resolution::CutDelete => {
            assert_eq!(released.channels[0].post.pop(), Some(x.clone()));
            (
                MixerEdit::RemoveEntry {
                    target: x.id.clone(),
                },
                "Remove Mixer Chain Entry",
            )
        }
        Resolution::RemoveCorrect | Resolution::RemoveUndoRedoCorrect => {
            released.channels[0].post[3].name = "X".into();
            (
                MixerEdit::EditEffect {
                    target: x.id.clone(),
                    edits: definition("X", "aout1 = ain2 * 0.375\naout2 = ain1 * 0.75"),
                },
                "Edit Project Effect",
            )
        }
    };
    submit(&mut view, edit);
    check(final_step, 5, label);
    assert_eq!(mixer(cx, &project), released);
    if let (Some(pass), Some(rx)) = (&playing, &receipts) {
        let next = frames.len() as u32 + 1;
        let complete = settled_frame(
            pass,
            &mut view,
            base + final_step,
            next + u32::from(corrected),
        );
        if corrected {
            confirmed(pass, &mut view, &[a], &[d, e, b, &x]);
        } else {
            confirmed(pass, &mut view, &[a], &[d, e, b]);
        }
        if corrected {
            let (revision, audible, frame) = rx.try_recv().unwrap();
            assert_eq!((revision, audible), (base + next, u64::from(next)));
            frames.push(usize::try_from(frame).unwrap());
        }
        assert!(view.debug_bounds("mixer-status").is_none());
        let (revision, audible, frame) = rx.try_recv().unwrap();
        assert_eq!(
            (revision, audible),
            (base + final_step, frames.len() as u64 + 1)
        );
        assert_eq!(usize::try_from(frame).unwrap(), complete);
        frames.push(complete);
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 10.1);
        assert!(receipts.unwrap().try_recv().is_err(), "unexpected adoption");
        reference::superseded::verify(&path, &frames);
    }
    // Exercise the completed edit and its predecessor again after Stop.
    for (offset, key, cursor, title, expected) in [
        (1, "z", 4, removal, &waiting),
        (2, "z", 3, MOVE, &moved),
        (3, "shift-z", 4, removal, &waiting),
        (4, "shift-z", 5, label, &released),
    ] {
        project_key(&mut view, key);
        check(final_step + offset, cursor, title);
        assert_eq!(&mixer(cx, &project), expected);
    }
    let (disk, restored) = save_reopen_disk(cx, &project, &mut view, dir.path(), label);
    assert_eq!(mixer(cx, &project), released);
    let names = |entries: &[MixerEntry]| {
        entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&restored.channels[0].pre),
        names(&released.channels[0].pre)
    );
    assert_eq!(
        names(&restored.channels[0].post),
        names(&released.channels[0].post)
    );
    if play {
        reference::superseded::verify_disk(&disk, corrected);
    }
}
