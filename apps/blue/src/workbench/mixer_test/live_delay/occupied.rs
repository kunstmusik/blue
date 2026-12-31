//! Drive the same local clipboard commands before and during ordinary Score playback.
mod creation;
mod dependent;
mod grouped;
pub(super) mod reference;
mod superseded;

use super::*;
use blue_data::project::{
    MixerEdit, MixerEntry, MixerSnapshot, MixerTap, ProjectDocument, ProjectOperation,
};

const MASTER_DELAY: &str = "mixer-entry-2-post-0";
const PASTE: &str = "Paste Project Effect";

fn chain(snapshot: &MixerSnapshot, tap: MixerTap) -> &[MixerEntry] {
    match tap {
        MixerTap::Pre => &snapshot.channels[0].pre,
        MixerTap::Post => &snapshot.channels[0].post,
    }
}

pub(super) fn study(tap: MixerTap) -> String {
    // Use the first delay and trim. Allow plenty of transport time between
    // receipts and preserve two seconds of silence to measure the final tail.
    let (start, rest) = STUDY.rsplit_once("<effect>").unwrap();
    let (_, end) = rest.split_once("</effect>").unwrap();
    let xml = format!("{start}{end}")
        .replace(">6</csoundBeats>", ">10</csoundBeats>")
        .replace("i1 0 4 ", "i1 0 8 ")
        .replace("i1 4 2 ", "i1 8 2 ");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "paste.blue", "study").ok);
    let edit = |doc: &mut ProjectDocument, action| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(action)))
            .unwrap()
            .unwrap();
    };
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (target, level) in [(source.id.clone(), -6.), (room.id.clone(), -9.)] {
        edit(&mut doc, MixerEdit::SetChannelLevel { target, level });
    }
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: master.post[1].id.clone(),
            channel: source.id.clone(),
            tap,
            index: 0,
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap,
            destination: room.id,
        },
    );
    let snapshot = doc.mixer_snapshot();
    let send = &chain(&snapshot, tap)[1];
    if send.send.as_ref().unwrap().amount != 0.5 {
        edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount: 0.5,
            },
        );
    }
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn trim(tap: MixerTap) -> &'static str {
    match tap {
        MixerTap::Pre => "mixer-entry-0-pre-0",
        MixerTap::Post => "mixer-entry-0-post-0",
    }
}

// Observe at least three 40 ms echo taps before the next publication.
pub(super) fn settled_frame(
    pass: &Performance,
    view: &mut VisualTestContext,
    revision: u32,
    step: u32,
) -> usize {
    let frame = pass.wait(view, revision, step);
    let until = frame as f64 / 48_000. + 0.15;
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.update(|_, cx| {
        let player = pass.player.read(cx);
        assert!(player.runs_score(&pass.token) && Instant::now() < deadline);
        player.elapsed().is_none_or(|t| t < until)
    }) {
        drive(view);
    }
    frame
}

fn partial_frame(
    pass: &Performance,
    view: &mut VisualTestContext,
    rx: &std::sync::mpsc::Receiver<(u32, u64, u64)>,
    expected: (u32, u64),
    notice: &str,
) -> usize {
    // Partial progress has a dedicated notice, not a revision label.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut adoption = None;
    loop {
        drive(view);
        let settled = view.update(|_, cx| {
            let player = pass.player.read(cx);
            assert!(
                player.active() && player.runs_score(&pass.token) && Instant::now() < deadline,
                "{}",
                player.messages()
            );
            match rx.try_recv() {
                Ok((revision, audible, frame)) => {
                    assert_eq!((revision, audible), expected);
                    assert!(adoption.is_none());
                    let frame = usize::try_from(frame).unwrap();
                    let until = player.elapsed().unwrap().max(frame as f64 / 48_000.) + 0.15;
                    adoption = Some((frame, until));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(error) => panic!("lost Mixer observer: {error}"),
            }
            adoption.is_some_and(|(_, until)| {
                player.elapsed().is_some_and(|t| t >= until)
                    && player.mixer_warning().as_deref() == Some(notice)
            })
        });
        if settled {
            break;
        }
    }
    adoption.unwrap().0
}

#[gpui::test]
fn occupied_score_paste_pre(cx: &mut TestAppContext) {
    exercise_paste(cx, MixerTap::Pre, false);
}

#[gpui::test]
fn occupied_score_paste_post(cx: &mut TestAppContext) {
    exercise_paste(cx, MixerTap::Post, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_paste_pre_playback(cx: &mut TestAppContext) {
    exercise_paste(cx, MixerTap::Pre, true);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_paste_post_playback(cx: &mut TestAppContext) {
    exercise_paste(cx, MixerTap::Post, true);
}

fn exercise_paste(cx: &mut TestAppContext, tap: MixerTap, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &study(tap), MASTER_DELAY);
    let initial = mixer(cx, &project);
    let saved = &initial.channels[2].post[0];
    let [gain, send] = chain(&initial, tap) else {
        panic!("expected trim and Send")
    };
    assert_eq!(send.send.as_ref().unwrap().amount, 0.5);
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let path = dir.path().join("occupied.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    menu(&mut view, MASTER_DELAY);
    click(&mut view, "mixer-copy");
    assert_history(cx, &project, false, None);
    assert_eq!(mixer(cx, &project), initial);
    if let Some(pass) = &playing {
        pass.assert_unpublished(&mut view);
    }

    menu(&mut view, trim(tap));
    click(&mut view, "mixer-paste");
    let pasted = mixer(cx, &project);
    let copy = &chain(&pasted, tap)[1];
    assert_eq!(copy.name, saved.name);
    assert_ne!(copy.id, saved.id);
    assert_ne!(copy.id, gain.id);
    assert!(copy.enabled);
    let selectors = match tap {
        MixerTap::Pre => [
            "mixer-entry-selected-0-pre-0",
            "mixer-entry-selected-0-pre-1",
            "mixer-entry-selected-0-pre-2",
        ],
        MixerTap::Post => [
            "mixer-entry-selected-0-post-0",
            "mixer-entry-selected-0-post-1",
            "mixer-entry-selected-0-post-2",
        ],
    };
    let mut frames = Vec::new();
    let mut check = |view: &mut VisualTestContext, cursor: usize| {
        let expected: &[&MixerEntry] = match cursor {
            0 => &[gain, send],
            1 | 3 => &[gain, copy, send],
            2 => &[copy, gain, send],
            4 => &[gain, send, copy],
            _ => unreachable!(),
        };
        let mut image = initial.clone();
        let strip = &mut image.channels[0];
        let entries = match tap {
            MixerTap::Pre => &mut strip.pre,
            MixerTap::Post => &mut strip.post,
        };
        *entries = expected.iter().copied().cloned().collect();
        assert_eq!(mixer(cx, &project), image);
        let label = match cursor {
            0 => None,
            1 => Some(PASTE),
            _ => Some(MOVE),
        };
        assert_history(cx, &project, cursor != 0, label);
        let step = frames.len() as u32 + 1;
        cx.read(|cx| {
            let position = project.read(cx).history().unwrap().position();
            assert_eq!(position.cursor, cursor);
            assert_eq!(position.revision, base + step);
        });
        if step <= 4 {
            let index = expected
                .iter()
                .position(|entry| entry.id == copy.id)
                .unwrap();
            assert!(view.debug_bounds(selectors[index]).is_some());
        }
        frames.push(
            playing
                .as_ref()
                .map_or(0, |pass| settled_frame(pass, view, base + step, step)),
        );
    };
    check(&mut view, 1);
    for (shortcut, cursor) in [("alt-up", 2), ("alt-down", 3), ("alt-down", 4)] {
        key(&mut view, shortcut);
        check(&mut view, cursor);
    }
    for cursor in (0..4).rev() {
        project_key(&mut view, "z");
        check(&mut view, cursor);
    }
    for cursor in 1..=4 {
        project_key(&mut view, "shift-z");
        check(&mut view, cursor);
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 10.1);
        reference::verify(&path, tap == MixerTap::Pre, &frames);
    }
    let (disk, _) = save_reopen_disk(cx, &project, &mut view, dir.path(), MOVE);
    if play {
        // The final move leaves the copied delay after the saved Send.
        reference::disk::chain(&disk, tap == MixerTap::Pre, 4);
    }
}

pub(super) fn save_reopen_disk(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    view: &mut VisualTestContext,
    dir: &Path,
    label: &str,
) -> (String, blue_data::project::MixerSnapshot) {
    // Disk CSD alone cannot detect a dropped or exchanged bypassed sibling.
    let canonical = |doc: &ProjectDocument| doc.project().unwrap().checked_save_xml().unwrap();
    let before = cx.read(|cx| canonical(project.read(cx).history().unwrap().document()));
    project_key(view, "s");
    assert_history(cx, project, false, Some(label));
    let reopened = ProjectEditor::open(dir.join("score.blue"), true);
    let restored = reopened.history().unwrap().document();
    assert_eq!(canonical(restored), before);
    let disk = restored.to_disk_csd().unwrap();
    assert_eq!(
        disk,
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap())
    );
    (disk, restored.mixer_snapshot())
}

#[gpui::test]
fn occupied_score_paste_cannot_append_after_its_anchor_disappears(cx: &mut TestAppContext) {
    let tap = MixerTap::Pre;
    let (_dir, shell, project, mut view) = setup_with_xml_focus(cx, &study(tap), MASTER_DELAY);
    menu(&mut view, MASTER_DELAY);
    click(&mut view, "mixer-copy");
    menu(&mut view, trim(tap));
    assert!(view.debug_bounds("mixer-paste").is_some());
    let initial = mixer(cx, &project);
    let target = chain(&initial, tap)[0].id.clone();
    // Another command removes the selected trim while the menu is open.
    view.update(|window, cx| {
        let patch = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_patch(MixerEdit::RemoveEntry { target });
        assert!(shell.update(cx, |shell, cx| {
            shell.apply_project_command(ProjectOperation::Mixer(patch).into(), window, cx)
        }));
    });
    view.run_until_parked();
    let removed = mixer(cx, &project);
    assert_eq!(chain(&removed, tap), &chain(&initial, tap)[1..]);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    let position = || cx.read(|cx| project.read(cx).history().unwrap().position());
    let before = position();
    // Closing the obsolete menu is also a safe rejection.
    if view.debug_bounds("mixer-paste").is_some() {
        click(&mut view, "mixer-paste");
    }
    assert!(position() == before);
    assert_eq!(mixer(cx, &project), removed);
    assert!(!run.load(std::sync::atomic::Ordering::Acquire));

    // Explicitly clearing the selection on this same populated
    // chain requests append. Focus the Send first so the distinction is observable.
    click(&mut view, "mixer-entry-0-pre-0");
    assert!(view.debug_bounds("mixer-entry-selected-0-pre-0").is_some());
    let list = view.debug_bounds("mixer-chain-0-pre").unwrap();
    view.simulate_click(
        list.center() + gpui::point(gpui::px(0.), gpui::px(12.)),
        gpui::Modifiers::default(),
    );
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-entry-selected-0-pre-0").is_none());
    project_key(&mut view, "v");
    let appended = mixer(cx, &project);
    let [send, copy] = chain(&appended, tap) else {
        panic!("expected Send and copied delay")
    };
    assert_eq!(send, &chain(&removed, tap)[0]);
    let saved = &initial.channels[2].post[0];
    assert_eq!(copy.name, saved.name);
    assert_ne!(copy.id, saved.id);
    assert!(view.debug_bounds("mixer-entry-selected-0-pre-1").is_some());
    let after = position();
    assert_eq!(after.cursor, before.cursor + 1);
    assert_eq!(after.len, before.len + 1);
    assert_eq!(after.revision, before.revision + 1);
    assert_history(cx, &project, true, Some(PASTE));
    assert!(run.load(std::sync::atomic::Ordering::Acquire));

    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), removed);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), initial);
    assert_history(cx, &project, false, None);
}
