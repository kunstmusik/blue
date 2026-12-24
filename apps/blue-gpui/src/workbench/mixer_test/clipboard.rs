//! Exercise the real chain list in both frame types. No system clipboard
//! content participates in transfer of an effect.
use super::*;
use crate::workbench::PanelKey;
use gpui_kit::{component::input, px, size};

const BUS_PRE: &str = "mixer-chain-1-pre";
const SOURCE_POST: &str = "mixer-chain-0-post";

fn clipboard(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> serde_json::Value {
    cx.read(|cx| serde_json::to_value(project.read(cx).effect_clipboard()).unwrap())
}

#[gpui::test]
fn chain_transfer_moves_across_frames_and_keeps_a_detached_snapshot(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx);
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });
    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-copy");
    let copied = clipboard(cx, &project);
    assert!(copied["effectXml"].as_str().unwrap().contains("Master Pre"));
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    menu(&mut main, PRE_GAIN);
    click(&mut main, "mixer-toggle-entry");
    assert!(run.load(Ordering::Acquire));
    assert!(!mixer(cx, &project).channels[2].pre[0].enabled);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, window, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();

    menu(&mut child, BUS_PRE);
    click(&mut child, "mixer-paste");
    let first = mixer(cx, &project);
    assert_eq!(first.channels[1].pre.len(), 1);
    assert!(first.channels[1].pre[0].enabled);
    assert_ne!(first.channels[1].pre[0].id, before.channels[2].pre[0].id);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut child, "v");
    let twice = mixer(cx, &project);
    assert_eq!(twice.channels[1].pre.len(), 2);
    assert_eq!(twice.channels[1].pre[0], first.channels[1].pre[0]);
    assert_ne!(twice.channels[1].pre[1].id, first.channels[1].pre[0].id);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-1").is_some());
    key(&mut child, "up");
    project_key(&mut child, "d");
    let third = mixer(cx, &project);
    assert_eq!(third.channels[1].pre.len(), 3);
    assert_eq!(third.channels[1].pre[2], twice.channels[1].pre[1]);
    assert!(child.debug_bounds("mixer-entry-selected-1-pre-1").is_some());
    assert_history(cx, &project, true, Some("Duplicate Project Effect"));
    project_key(&mut child, "alt-z");
    assert_eq!(mixer(cx, &project), twice);
    project_key(&mut child, "alt-shift-z");
    assert_eq!(mixer(cx, &project), third);

    click(&mut child, SOURCE_POST);
    child.dispatch_action(input::Paste);
    child.run_until_parked();
    assert!(
        child
            .debug_bounds("mixer-entry-selected-0-post-0")
            .is_some()
    );
    assert_eq!(mixer(cx, &project).channels[0].post.len(), 1);
    assert_eq!(clipboard(cx, &project), copied);
}

#[gpui::test]
fn cut_retires_only_the_removed_window_and_history_restores_the_entry(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let initial = mixer(cx, &project);
    let target = &initial.channels[2].pre[0].id;
    windows::double_click(&mut view, PRE_GAIN);
    let frame = cx.read(|cx| shell.read(cx).effect_handle(target)).unwrap();
    view.update(|window, _| window.activate_window());
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "x");
    let after = mixer(cx, &project);
    assert!(after.channels[2].pre.is_empty());
    assert_eq!(after.channels[2].post, initial.channels[2].post);
    assert_history(cx, &project, true, Some("Cut Project Effect"));
    cx.read(|cx| {
        assert!(shell.read(cx).effect_handle(target).is_none());
        assert!(!cx.windows().contains(&frame));
    });
    let cut = clipboard(cx, &project);
    assert!(cut["effectXml"].as_str().unwrap().contains("Master Pre"));
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Cut Project Effect"));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert!(reopened.effect_clipboard().is_none());
    assert!(
        reopened
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels[2]
            .pre
            .is_empty()
    );
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), initial);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    assert_history(cx, &project, true, None);
    assert!(cx.read(|cx| shell.read(cx).effect_handle(target).is_none()));
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), after);
    assert_history(cx, &project, false, Some("Cut Project Effect"));
    project_key(&mut view, "alt-z");
    click(&mut view, POST_GAIN);
    project_key(&mut view, "v");
    let branched = mixer(cx, &project);
    assert_eq!(branched.channels[2].post.len(), 2);
    assert_ne!(&branched.channels[2].post[1].id, target);
    assert_eq!(clipboard(cx, &project), cut);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
}

#[gpui::test]
fn referenced_cut_preserves_previous_buffer_playback_and_redo(cx: &mut TestAppContext) {
    let xml = STUDY.replace(
        r#"uniqueId="master-pre-gain""#,
        r#"uniqueId="master-pre-gain" automationEnabled="true""#,
    );
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let before = mixer(cx, &project);
    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-duplicate");
    let twice = mixer(cx, &project);
    assert_eq!(twice.channels[2].post.len(), 2);
    project_key(&mut view, "alt-z");
    click(&mut view, POST_GAIN);
    project_key(&mut view, "c");
    let saved = clipboard(cx, &project);
    assert!(saved["effectXml"].as_str().unwrap().contains("Master Post"));
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.watch_edits())
    });
    menu(&mut view, PRE_GAIN);
    click(&mut view, "mixer-cut");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(!run.load(Ordering::Acquire));
    assert_eq!(clipboard(cx, &project), saved);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), twice);
}

#[gpui::test]
fn transfer_actions_are_private_to_the_project_and_let_text_own_input(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut main) = setup(cx);
    click(&mut main, PRE_GAIN);
    main.dispatch_action(input::Copy);
    main.run_until_parked();
    let saved = clipboard(cx, &project);
    assert!(!saved.is_null());
    let (_other_dir, _other_shell, other, mut other_view) = setup(cx);
    click(&mut other_view, BUS_PRE);
    project_key(&mut other_view, "v");
    assert!(clipboard(cx, &other).is_null());
    assert_history(cx, &other, false, None);
    main.update(|window, _| window.activate_window());
    windows::double_click(&mut main, "mixer-level-value-1");
    main.simulate_input("3");
    project_key(&mut main, "a");
    main.dispatch_action(input::Cut);
    main.run_until_parked();
    main.dispatch_action(input::Paste);
    main.run_until_parked();
    assert!(main.debug_bounds("mixer-level-input-1").is_some());
    assert_eq!(clipboard(cx, &project), saved);
    assert_history(cx, &project, false, None);
    key(&mut main, "enter");
    assert_eq!(mixer(cx, &project).channels[1].level, 3.);
}
#[gpui::test]
fn blank_chain_menu_keeps_only_a_local_anchor(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "c");
    for (chain, expected) in [("mixer-chain-2-pre", true), (BUS_PRE, false)] {
        // Choose the blank area below the first (24 px high) row.
        let list = view.debug_bounds(chain).unwrap();
        let at = list.center() + gpui::point(px(0.), px(12.));
        view.simulate_mouse_move(at, None, Modifiers::default());
        view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        assert_eq!(
            view.debug_bounds("mixer-entry-selected-2-pre-0").is_some(),
            expected
        );
        if expected {
            click(&mut view, "mixer-duplicate");
            assert_eq!(mixer(cx, &project).channels[2].pre.len(), 2);
        } else {
            click(&mut view, "mixer-paste");
            assert_eq!(mixer(cx, &project).channels[1].pre.len(), 1);
        }
    }
}

#[gpui::test]
fn library_effect_paste_rejects_ineligible_and_stale_clipboards(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let effect = Transfer::detached(
        LibraryType::Effect,
        "Library Gain".into(),
        "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>".into(),
    );
    let incompatible = Transfer::detached(
        LibraryType::Udo,
        "Wrong resource type".into(),
        "<udo/>".into(),
    );
    view.update(|_, cx| library_transfer::copy(effect.clone(), cx));
    menu(&mut view, BUS_PRE);
    view.update(|_, cx| library_transfer::copy(incompatible, cx));
    click(&mut view, "mixer-paste");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    view.update(|_, cx| library_transfer::copy(effect, cx));
    menu(&mut view, BUS_PRE);
    click(&mut view, "mixer-paste");
    let after = mixer(cx, &project);
    assert_eq!(after.channels[2].pre, before.channels[2].pre);
    assert_eq!(after.channels[1].pre.len(), 1);
    assert_eq!(after.channels[1].pre[0].name, "Library Gain");
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), after);
}

#[gpui::test]
fn dragging_a_project_effect_copies_to_the_hovered_chain(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let from = view.debug_bounds(PRE_GAIN).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();

    let after = mixer(cx, &project);
    assert_eq!(after.channels[2].pre, before.channels[2].pre);
    assert_eq!(after.channels[1].pre.len(), 1);
    assert_eq!(
        after.channels[1].pre[0].name,
        before.channels[2].pre[0].name
    );
    assert_ne!(after.channels[1].pre[0].id, before.channels[2].pre[0].id);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
}

#[gpui::test]
fn changing_the_project_during_an_effect_drag_rejects_the_drop(cx: &mut TestAppContext) {
    use blue_data::project::{MixerEdit, ProjectOperation};

    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let from = view.debug_bounds(PRE_GAIN).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(from + gpui::point(px(10.), px(0.)), MouseButton::Left, mods);
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.update(|window, cx| {
        let operation = project.read(cx).history().unwrap().document().mixer_patch(
            MixerEdit::SetEntryEnabled {
                target: before.channels[2].pre[0].id.clone(),
                enabled: false,
            },
        );
        assert!(shell.update(cx, |shell, cx| {
            shell.apply_project_command(ProjectOperation::Mixer(operation).into(), window, cx)
        }));
    });
    view.run_until_parked();
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();

    let after = mixer(cx, &project);
    assert!(!after.channels[2].pre[0].enabled);
    assert_eq!(after.channels[1].pre, before.channels[1].pre);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
}

#[gpui::test]
fn effect_files_dropped_on_a_chain_paste_a_copy_or_change_nothing(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let folder = tempfile::tempdir().unwrap();
    let effect = folder.path().join("gain.effect");
    std::fs::write(
        &effect,
        "<effect><name>Library Gain</name><code>aout1 = ain1</code></effect>",
    )
    .unwrap();
    let before = mixer(cx, &project);
    use crate::workbench::file_drop::{
        CHANGED,
        tests::{drop_files_then_edit, said},
    };
    for (name, content, message) in [
        ("broken.xml", "<effect>", ""),
        ("other.xml", "<udo/>", ""),
        ("empty.xml", "", "holds no effect"),
        ("gain.txt", "<effect/>", "Drop a .xml or .effect file"),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        crate::test_support::drop_files(&mut view, BUS_PRE, &[path]);
        assert_eq!(mixer(cx, &project), before, "{name}");
        assert_history(cx, &project, false, None);
        said(&mut view, cx, message);
    }
    drop_files_then_edit(&mut view, &_shell, BUS_PRE, std::slice::from_ref(&effect));
    said(&mut view, cx, CHANGED);
    assert_eq!(mixer(cx, &project).channels[1].pre.len(), 0);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    crate::test_support::drop_files(&mut view, BUS_PRE, std::slice::from_ref(&effect));
    assert_eq!(mixer(cx, &project).channels[1].pre.len(), 1);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    // A project prompt blocks the edit although nothing changed.
    let kept = mixer(cx, &project);
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            project.begin_prompt(cx).unwrap();
        })
    });
    crate::test_support::drop_files(&mut view, BUS_PRE, std::slice::from_ref(&effect));
    said(&mut view, cx, crate::workbench::file_drop::PENDING);
    assert_eq!(mixer(cx, &project), kept);
}
