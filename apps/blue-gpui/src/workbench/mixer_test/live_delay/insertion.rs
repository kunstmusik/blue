//! Authored keys and project history come from the real Mixer commands. The
//! host's cold-delay test separately measures the samples around adoption.
use super::*;
use blue_host::libraries::{Client, LibraryType, Profile};
use gpui_kit::{ClipboardItem, Modifiers, MouseButton, component::input::Paste, point, px};

const POST: &str = "mixer-chain-1-post";
const PASTE: &str = "Paste Project Effect";

fn empty_study() -> String {
    let mut xml = STUDY.replace("i1 0 4 1 0", "i1 0 4 0.5 0");
    let start = xml.find("<effect>").unwrap();
    let end = xml[start..].find("</effectsChain>").unwrap() + start;
    xml.replace_range(start..end, "");
    xml
}

fn command(view: &mut VisualTestContext, row: &'static str, action: &'static str) {
    menu(view, row);
    click(view, action);
}

fn replace(view: &mut VisualTestContext, field: &'static str, value: &str) {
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
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &empty_study(), POST);
    let before = mixer(cx, &project);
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
    key(&mut view, "shift-escape");
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    click(&mut view, format!("library-row-{}", root.id).leak());
    let row: &'static str = format!("library-row-{}", node.id).leak();
    // Restoring the dock to show Libraries can put Post below its clip.
    // Scroll the actual Mixer first, then locate both ends of the drag.
    let viewport = view.debug_bounds("mixer-main").unwrap();
    if !viewport.contains(&view.debug_bounds(POST).unwrap().center()) {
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
    let to = view.debug_bounds(POST).unwrap().center();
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
    assert_history(cx, &project, true, Some(PASTE));
    let after = mixer(cx, &project);
    assert_eq!(after.channels[1].post.len(), 1);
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
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), after);
}
