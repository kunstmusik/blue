//! Authored keys and project history come from the real Mixer commands. The
//! host's cold-delay test separately measures the samples around adoption.
use super::*;
use blue_host::libraries::{Client, LibraryType, Profile};
use gpui_kit::{ClipboardItem, Modifiers, MouseButton, component::input::Paste, point, px};

const POST: &str = "mixer-chain-1-post";
const PASTE: &str = "Paste Project Effect";

pub(super) fn empty_study() -> String {
    let mut xml = STUDY.replace("i1 0 4 1 0", "i1 0 4 0.5 0");
    let start = xml.find("<effect>").unwrap();
    let end = xml[start..].find("</effectsChain>").unwrap() + start;
    xml.replace_range(start..end, "");
    xml
}

pub(super) fn command(view: &mut VisualTestContext, row: &'static str, action: &'static str) {
    menu(view, row);
    click(view, action);
}

pub(super) fn replace(view: &mut VisualTestContext, field: &'static str, value: &str) {
    click(view, field);
    project_key(view, "a");
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(value.into())));
    view.dispatch_action(Paste);
    view.run_until_parked();
}

#[gpui::test]
fn cold_delay_mixer_commands(cx: &mut TestAppContext) {
    exercise_insertions(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn cold_delay_mixer_commands_during_playback(cx: &mut TestAppContext) {
    exercise_insertions(cx, true);
}

fn exercise_insertions(cx: &mut TestAppContext, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &empty_study(), POST);
    let initial = mixer(cx, &project);
    assert!(initial.channels[1].post.is_empty());
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let playing = play.then(|| Performance::start(&shell, &mut view, &dir.path().join("cold.pcm")));
    let mut step = 0;
    let mut check = |cx: &TestAppContext, view: &mut VisualTestContext, label: &str, cursor| {
        step += 1;
        assert_history(cx, &project, true, Some(label));
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.position().cursor, cursor);
            assert_eq!(history.document().revision(), base + step);
        });
        if let Some(performance) = &playing {
            performance.wait(view, base + step, step);
        }
        mixer(cx, &project)
    };
    command(&mut view, POST, "mixer-add-effect");
    click(&mut view, "effect-definition-cancel");
    assert_history(cx, &project, false, None);
    assert_eq!(mixer(cx, &project), initial);

    command(&mut view, POST, "mixer-add-effect");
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
    let one = check(cx, &mut view, "Add Project Effect", 1);
    let first = &one.channels[1].post[0];
    assert_eq!(first.name, "Delay");
    assert!(first.enabled);

    command(&mut view, FIRST, "mixer-duplicate");
    let pair = check(cx, &mut view, "Duplicate Project Effect", 2);
    let duplicate = &pair.channels[1].post[1];
    assert_ne!(duplicate.id, first.id);
    command(&mut view, FIRST, "mixer-toggle-entry");
    let bypass = check(cx, &mut view, "Bypass Mixer Entry", 3);
    assert!(!bypass.channels[1].post[0].enabled);
    assert_eq!(&bypass.channels[1].post[1], duplicate);
    command(&mut view, FIRST, "mixer-toggle-entry");
    assert_eq!(check(cx, &mut view, "Enable Mixer Entry", 4), pair);

    command(&mut view, SECOND, "mixer-cut");
    assert_eq!(check(cx, &mut view, "Cut Project Effect", 5), one);
    command(&mut view, FIRST, "mixer-paste");
    let pasted = check(cx, &mut view, PASTE, 6);
    let copy = &pasted.channels[1].post[1];
    assert_ne!(copy.id, duplicate.id);
    assert_ne!(copy.id, first.id);
    assert_eq!(&pasted.channels[1].post[0], first);

    command(&mut view, FIRST, "mixer-remove");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), pasted);
    click(&mut view, FIRST);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    let remaining = check(cx, &mut view, "Remove Mixer Chain Entry", 7);
    assert_eq!(
        remaining.channels[1].post.as_slice(),
        std::slice::from_ref(copy)
    );
    project_key(&mut view, "z");
    assert_eq!(check(cx, &mut view, PASTE, 6), pasted);
    if let Some(performance) = playing {
        let (status, log, _) = finish(&performance.player, &mut view, 6.1);
        assert_eq!(status, "Finished", "{log}");
    }

    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some(PASTE));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let saved = reopened.history().unwrap().document();
    let rack = saved.live_master_rack().unwrap();
    assert_eq!(rack.processors.len(), 2);
    assert!(
        rack.processors
            .iter()
            .all(|p| p.enabled && p.stateful.is_some())
    );
    assert_ne!(rack.processors[0].key, rack.processors[1].key);
    assert_eq!(
        saved.to_disk_csd().unwrap(),
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap())
    );
}

#[gpui::test]
fn cold_delay_drops_from_a_disposable_library_into_master_post(cx: &mut TestAppContext) {
    exercise_library_drop(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio and disposable library only"]
fn cold_delay_library_drop_during_score_playback(cx: &mut TestAppContext) {
    exercise_library_drop(cx, true);
}

fn exercise_library_drop(cx: &mut TestAppContext, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &empty_study(), POST);
    let before = mixer(cx, &project);
    let (row, library_id) = open_delay_library(&dir, &shell, &mut view);
    let path = dir.path().join("library-drop.pcm");
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    let mut observed = Vec::new();
    let mut check = |view: &mut VisualTestContext, step: u32, wet: bool| {
        let revision = base + step;
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
            revision
        );
        if let Some(performance) = &playing {
            let frame = performance.wait(view, revision, step);
            assert_eq!(frame % 64, 0);
            // Keep the next gesture out of the first echo window.
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                drive(view);
                let ready = view.update(|_, cx| {
                    let player = performance.player.read(cx);
                    assert!(
                        player.active()
                            && player.runs_score(&performance.token)
                            && Instant::now() < deadline,
                        "{}",
                        player.messages()
                    );
                    player
                        .elapsed()
                        .is_some_and(|t| t * 48_000. > (frame + 4800) as f64)
                });
                if ready {
                    break;
                }
            }
            observed.push((frame, wet));
        }
    };
    drag_delay(&mut view, row, POST);
    check(&mut view, 1, true);
    assert_history(cx, &project, true, Some(PASTE));
    let after = mixer(cx, &project);
    assert_eq!(after.channels[1].post.len(), 1);
    let first = &after.channels[1].post[0];
    assert_ne!(first.id, library_id);
    cx.read(|cx| {
        let rack = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .live_master_rack()
            .unwrap();
        assert!(rack.processors[0].stateful.is_some());
    });
    project_key(&mut view, "z");
    check(&mut view, 2, false);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    check(&mut view, 3, true);
    assert_eq!(mixer(cx, &project), after);
    // Redo restores the original owner. A fresh drag after Undo must
    // instead allocate a new one, even with identical library content.
    project_key(&mut view, "z");
    check(&mut view, 4, false);
    assert_eq!(mixer(cx, &project), before);
    drag_delay(&mut view, row, POST);
    check(&mut view, 5, true);
    assert_history(cx, &project, true, Some(PASTE));
    let copied = mixer(cx, &project);
    assert_eq!(copied.channels[1].post.len(), 1);
    let copy = &copied.channels[1].post[0];
    assert_eq!(copy.name, first.name);
    assert_ne!(copy.id, first.id);
    assert_ne!(copy.id, library_id);
    if let Some(performance) = playing {
        performance.finish(&mut view, 6.1);
        check_library_echo(&std::fs::read(path).unwrap(), &observed);
    }
    // Release the SQLite lease before deleting the disposable profile, even
    // on platforms that cannot unlink an open database.
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    dir.close().unwrap();
}

pub(super) fn open_delay_library(
    dir: &tempfile::TempDir,
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
) -> (&'static str, String) {
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Effect).unwrap();
    let start = STUDY.find("<effect>").unwrap();
    let end = STUDY.find("</effect>").unwrap() + "</effect>".len();
    let node = client
        .create_item(LibraryType::Effect, &root.id, "Delay", &STUDY[start..end])
        .unwrap();
    client.close().unwrap();
    view.update(|_, cx| {
        let panel = shell.read(cx).library_panels().unwrap().user.clone();
        panel.update(cx, |panel, _| panel.use_disposable(profile));
    });
    key(view, "shift-escape");
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    click(view, format!("library-row-{}", root.id).leak());
    let row: &'static str = format!("library-row-{}", node.id).leak();
    (row, node.id)
}

pub(super) fn drag_delay(view: &mut VisualTestContext, row: &'static str, target: &'static str) {
    // Restoring the dock to show Libraries can put Post below its clip.
    // Scroll the actual Mixer first, then locate both ends of the drag.
    let viewport = view.debug_bounds("mixer-main").unwrap();
    if !viewport.contains(&view.debug_bounds(target).unwrap().center()) {
        let position = viewport.center();
        view.simulate_mouse_move(position, None, Modifiers::default());
        view.update(|window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                    position,
                    delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-1200.))),
                    ..Default::default()
                }),
                cx,
            );
        });
        view.run_until_parked();
    }
    let from = view.debug_bounds(row).unwrap().center();
    let to = view.debug_bounds(target).unwrap().center();
    assert!(viewport.contains(&to), "{to:?} outside {viewport:?}");
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.run_until_parked();
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + point(px(10.), px(0.)), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
}

// The dry pulses and phase witness repeat every 1024 frames. Compare
// both lanes with the captured pre-edit period, after the 10 ms fade
// and before the first cross-feedback can return.
fn check_library_echo(pcm: &[u8], observed: &[(usize, bool)]) {
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(pcm[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    assert_eq!(observed.len(), 5);
    let frames = pcm[16..].as_chunks::<16>().0;
    let sample = |frame: usize, lane: usize| {
        let at = lane * 8;
        f64::from_le_bytes(frames[frame][at..at + 8].try_into().unwrap())
    };
    let mut previous = 0;
    for &(frame, wet) in observed {
        assert!(frame >= previous + 3840 && frame + 3840 < 4 * 48_000);
        previous = frame;
        for lane in 0..2 {
            let dry = |n: usize| sample(1024 + n % 1024, lane);
            assert!(dry(0) > 0.03);
            for i in frame + 512..frame + 3840 {
                let tap = if wet && i >= frame + 1920 {
                    dry(i - 1920)
                } else {
                    0.
                };
                let actual = sample(i, lane);
                let expected = dry(i) + tap;
                assert!(
                    (actual - expected).abs() < 1e-8,
                    "adopted at {frame}, wet={wet}, lane {lane}, frame {i}: {actual} vs {expected}"
                );
            }
        }
    }
}
