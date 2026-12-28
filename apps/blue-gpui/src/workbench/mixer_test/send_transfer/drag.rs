//! Send rows carry project identity during a drag, never a library transfer.
use super::super::clipboard::{release, start_drag};
use super::*;
use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};

const SELECTED: &str = "mixer-entry-selected-0-pre-0";

#[gpui::test]
fn interrupted_send_moves_keep_redo(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &study("Master"));
    let original = mixer(cx, &project);
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "c");
    let copied = buffer(cx, &project);
    assert!(copied["effectXml"].is_string());
    click(&mut view, SOURCE_PRE);
    key(&mut view, "space");
    let bypassed = mixer(cx, &project);
    assert!(!bypassed.channels[0].pre[0].enabled);
    project_key(&mut view, "z");

    enum Cancel {
        Escape,
        Deactivate,
        LostButton,
    }
    for cancel in [Cancel::Escape, Cancel::Deactivate, Cancel::LostButton] {
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        assert!(view.debug_bounds(SELECTED).is_some());
        let to = view.debug_bounds(BUS_PRE).unwrap().center();
        start_drag(&mut view, SOURCE_PRE, to);
        match cancel {
            Cancel::Escape => key(&mut view, "escape"),
            Cancel::LostButton => {
                view.simulate_mouse_move(to, None, gpui_kit::Modifiers::default());
                view.run_until_parked();
            }
            Cancel::Deactivate => {
                view.deactivate_window();
                view.run_until_parked();
                view.update(|window, _| window.activate_window());
                view.run_until_parked();
            }
        }
        view.update(|_, cx| assert!(!cx.has_active_drag()));
        release(&mut view, to);
        assert_eq!(mixer(cx, &project), original);
        assert_history(cx, &project, false, None);
        assert_eq!(buffer(cx, &project), copied);
        assert!(view.debug_bounds(SELECTED).is_some());
    }
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), bypassed);

    // Exactly the same destination accepts a fresh gesture.
    project_key(&mut view, "z");
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut view, SOURCE_PRE, to);
    release(&mut view, to);
    let moved = mixer(cx, &project);
    assert!(moved.channels[0].pre.is_empty());
    assert_eq!(moved.channels[1].pre, original.channels[0].pre);
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));
    assert_eq!(buffer(cx, &project), copied);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn a_send_drag_does_not_bypass_the_focused_send_until_keyboard_control_returns(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &study("Master"));
    let original = mixer(cx, &project);
    click(&mut view, SOURCE_PRE);
    let to = view.debug_bounds(SOURCE_POST).unwrap().center();
    start_drag(&mut view, SOURCE_PRE, to);
    assert!(buffer(cx, &project).is_null());
    project_key(&mut view, "c");
    view.dispatch_action(gpui_kit::component::input::Copy);
    view.run_until_parked();
    assert!(buffer(cx, &project).is_null());
    project_key(&mut view, "d");
    activate_control(&mut view, "space");
    assert!(view.debug_bounds(SELECTED).is_some());
    activate_control(&mut view, "enter");
    assert!(view.debug_bounds(SELECTED).is_some());
    key(&mut view, "delete");
    assert!(!cx.has_pending_prompt());
    view.update(|_, cx| assert!(cx.has_active_drag()));
    key(&mut view, "escape");
    release(&mut view, to);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    assert!(view.debug_bounds(SELECTED).is_some());
    activate_control(&mut view, "space");
    assert!(view.debug_bounds(SELECTED).is_some());
    assert!(!mixer(cx, &project).channels[0].pre[0].enabled);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
}

#[gpui::test]
fn changing_the_send_or_filling_its_destination_invalidates_the_armed_move(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &study("Master"));
    let original = mixer(cx, &project);
    let source = &original.channels[0];
    click(&mut view, SOURCE_PRE);
    project_key(&mut view, "c");
    let copied = buffer(cx, &project);
    assert!(copied["sendXml"].is_string());
    for (edit, label) in [
        (
            MixerEdit::SetSendAmount {
                target: source.pre[0].id.clone(),
                amount: 0.63,
            },
            "Set Send Amount",
        ),
        (
            MixerEdit::AddSend {
                channel: source.id.clone(),
                tap: MixerTap::Post,
                destination: original.channels[1].id.clone(),
            },
            "Add Send",
        ),
    ] {
        let to = view.debug_bounds(SOURCE_POST).unwrap().center();
        start_drag(&mut view, SOURCE_PRE, to);
        view.update(|window, cx| {
            let doc = project.read(cx).history().unwrap().document();
            let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
            assert!(shell.update(cx, |shell, cx| shell.apply_project_command(
                op.into(),
                window,
                cx
            )));
        });
        view.run_until_parked();
        let changed = mixer(cx, &project);
        assert_ne!(changed, original);
        release(&mut view, to);
        assert_eq!(mixer(cx, &project), changed);
        assert_history(cx, &project, true, Some(label));
        assert_eq!(buffer(cx, &project), copied);
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), original);
        assert_history(cx, &project, false, None);
    }
}

#[gpui::test]
fn a_detached_send_drop_preserves_competing_orchestra_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_with_xml(cx, &study("Master"));
    let original = mixer(cx, &project);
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
    child.run_until_parked();
    main.update(|window, _| window.activate_window());
    main.dispatch_action(crate::ShowOrchestra);
    main.run_until_parked();
    click(&mut main, "instrument-name-0");
    main.simulate_input("Pending name");
    main.run_until_parked();
    let table = cx.read(|cx| shell.read(cx).orchestra.clone().unwrap());
    assert!(cx.read(|cx| table.read(cx).field_dirty(cx)));

    let to = child.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut child, SOURCE_PRE, to);
    release(&mut child, to);
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    assert!(cx.read(|cx| table.read(cx).field_dirty(cx)));
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        main.run_until_parked();
    }
    key(&mut main, "enter");
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[0].name, "Pending name"));
    // Committing the name also resolves the legacy numeric strip link.
    let mut renamed = original.clone();
    renamed.channels[0].association = "1".into();
    assert_eq!(mixer(cx, &project), renamed);
    let to = child.debug_bounds(BUS_PRE).unwrap().center();
    start_drag(&mut child, SOURCE_PRE, to);
    release(&mut child, to);
    let moved = mixer(cx, &project);
    assert!(moved.channels[0].pre.is_empty());
    assert_eq!(moved.channels[1].pre, renamed.channels[0].pre);
    project_key(&mut child, "z");
    assert_eq!(mixer(cx, &project), renamed);
    project_key(&mut main, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn an_unrelated_file_drag_does_not_suppress_mixer_copy(cx: &mut TestAppContext) {
    let (dir, _shell, project, mut view) = setup_with_xml(cx, &study("Master"));
    click(&mut view, SOURCE_PRE);
    let position = view.debug_bounds(SOURCE_PRE).unwrap().center();
    view.simulate_event(gpui_kit::FileDropEvent::Entered {
        position,
        paths: gpui_kit::ExternalPaths([dir.path().join("other.blue")].into_iter().collect()),
    });
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.dispatch_action(gpui_kit::component::input::Copy);
    view.run_until_parked();
    assert!(buffer(cx, &project)["sendXml"].is_string());
    view.update(|window, cx| assert!(cx.stop_active_drag(window)));
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn losing_the_button_before_the_first_move_cannot_arm_a_send(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &study("Master"));
    let before = mixer(cx, &project);
    click(&mut view, SOURCE_PRE);
    let from = view.debug_bounds(SOURCE_PRE).unwrap().center();
    let to = view.debug_bounds(BUS_PRE).unwrap().center();
    let mods = gpui_kit::Modifiers::default();
    view.simulate_mouse_down(from, gpui_kit::MouseButton::Left, mods);
    view.simulate_mouse_move(to, None, mods);
    view.run_until_parked();
    view.update(|_, cx| assert!(!cx.has_active_drag()));
    release(&mut view, to);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(view.debug_bounds(SELECTED).is_some());
}
