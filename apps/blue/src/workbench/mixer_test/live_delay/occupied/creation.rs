//! New always appends. A Library drop at or below the row midpoint follows that row regardless of selection.
use super::super::insertion::{command, drag_delay, open_delay_library, replace};
use super::*;

const ADD: &str = "Add Project Effect";
const DUPLICATE: &str = "Duplicate Project Effect";
const CUT: &str = "Cut Project Effect";

#[gpui::test]
fn occupied_score_creation_pre(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, false);
}

#[gpui::test]
fn occupied_score_creation_post(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_creation_pre_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, true);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn occupied_score_creation_post_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, true);
}

fn exercise(cx: &mut TestAppContext, tap: MixerTap, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &study(tap), trim(tap));
    let initial = mixer(cx, &project);
    let [gain, send] = chain(&initial, tap) else {
        panic!("expected trim and Send")
    };
    let saved = &initial.channels[2].post[0];
    let (second, third, selected_second, selected_third) = match tap {
        MixerTap::Pre => (
            "mixer-entry-0-pre-1",
            "mixer-entry-0-pre-2",
            "mixer-entry-selected-0-pre-1",
            "mixer-entry-selected-0-pre-2",
        ),
        MixerTap::Post => (
            "mixer-entry-0-post-1",
            "mixer-entry-0-post-2",
            "mixer-entry-selected-0-post-1",
            "mixer-entry-selected-0-post-2",
        ),
    };
    let position = || cx.read(|cx| project.read(cx).history().unwrap().position());
    let before = position();
    let path = dir.path().join("creation.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    command(&mut view, trim(tap), "mixer-add-effect");
    replace(&mut view, "effect-definition-name", "Discard me");
    click(&mut view, "effect-definition-cancel");
    click(&mut view, "draft-discard");
    assert!(position() == before);
    assert_history(cx, &project, false, None);
    assert_eq!(mixer(cx, &project), initial);
    if let Some(pass) = &playing {
        pass.assert_unpublished(&mut view);
    }

    let mut frames = Vec::new();
    let mut check =
        |view: &mut VisualTestContext, cursor: usize, label, expected: &[&MixerEntry]| {
            let mut image = initial.clone();
            let strip = &mut image.channels[0];
            let entries = match tap {
                MixerTap::Pre => &mut strip.pre,
                MixerTap::Post => &mut strip.post,
            };
            *entries = expected.iter().copied().cloned().collect();
            assert_eq!(mixer(cx, &project), image);
            assert_history(cx, &project, cursor != 0, label);
            let step = frames.len() as u32 + 1;
            let at = position();
            assert_eq!(at.cursor, cursor);
            assert_eq!(at.revision, before.revision + step);
            frames.push(
                playing
                    .as_ref()
                    .map_or(0, |pass| settled_frame(pass, view, at.revision, step)),
            );
        };

    command(&mut view, trim(tap), "mixer-add-effect");
    replace(&mut view, "effect-definition-name", "Delay");
    click(&mut view, "effect-definition-tab-code");
    let code = STUDY
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    replace(&mut view, "effect-definition-code", code);
    click(&mut view, "effect-definition-ok");
    let appended = mixer(cx, &project);
    let new = &chain(&appended, tap)[2];
    assert!(new.enabled && new.name == saved.name && new.id != saved.id);
    assert!(view.debug_bounds(selected_third).is_some());
    check(&mut view, 1, Some(ADD), &[gain, send, new]);
    project_key(&mut view, "z");
    check(&mut view, 0, None, &[gain, send]);

    // Select the Send first. Dropping at the trim midpoint must still precede that Send.
    click(&mut view, second);
    let (row, node) = open_delay_library(&dir, &shell, &mut view);
    assert!(view.debug_bounds(selected_second).is_some());
    drag_delay(&mut view, row, trim(tap));
    let dropped = mixer(cx, &project);
    let first = &chain(&dropped, tap)[1];
    assert!(first.enabled && first.name == saved.name);
    assert_ne!(first.id, node);
    assert_ne!(first.id, saved.id);
    assert_ne!(first.id, new.id);
    assert!(view.debug_bounds(selected_second).is_some());
    assert_eq!(position().len, 1, "drop should replace the New redo branch");
    check(&mut view, 1, Some(PASTE), &[gain, first, send]);

    // Return focus to Mixer before opening the row menu.
    click(&mut view, second);
    key(&mut view, "shift-escape");
    command(&mut view, second, "mixer-duplicate");
    let pair = mixer(cx, &project);
    let duplicate = &chain(&pair, tap)[2];
    assert!(duplicate.enabled && duplicate.name == first.name);
    assert_ne!(duplicate.id, first.id);
    assert_ne!(duplicate.id, saved.id);
    assert!(view.debug_bounds(selected_third).is_some());
    let both = &[gain, first, duplicate, send];
    check(&mut view, 2, Some(DUPLICATE), both);
    let copied = cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.effect_clipboard().is_none());
        p.history()
            .unwrap()
            .document()
            .copy_effect(&duplicate.id)
            .unwrap()
            .xml()
    });
    command(&mut view, third, "mixer-cut");
    check(&mut view, 3, Some(CUT), &[gain, first, send]);
    cx.read(|cx| assert_eq!(project.read(cx).effect_clipboard().unwrap().xml(), copied));

    for (shortcut, cursor, label, expected) in [
        ("z", 2, Some(DUPLICATE), both.as_slice()),
        ("z", 1, Some(PASTE), &[gain, first, send]),
        ("z", 0, None, &[gain, send]),
        ("shift-z", 1, Some(PASTE), &[gain, first, send]),
        ("shift-z", 2, Some(DUPLICATE), both),
        ("shift-z", 3, Some(CUT), &[gain, first, send]),
    ] {
        project_key(&mut view, shortcut);
        check(&mut view, cursor, label, expected);
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 10.1);
        reference::creation::verify(&path, tap == MixerTap::Pre, &frames);
    }
    let (disk, _) = save_reopen_disk(cx, &project, &mut view, dir.path(), CUT);
    if play {
        // The final Cut leaves trim, one delay and Send on the source.
        reference::disk::chain(&disk, tap == MixerTap::Pre, 1);
    }
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    dir.close().unwrap();
}
