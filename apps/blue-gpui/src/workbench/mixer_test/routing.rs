use super::{
    STUDY, assert_history, click, key, menu, mixer, project_key, setup, setup_with_xml,
    setup_with_xml_focus,
};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext, px, size};
use std::sync::atomic::Ordering;

const BUS: &str = "mixer-strip-name-1";
const RETURN: &str = "mixer-strip-name-2";
const RETURN_INPUT: &str = "mixer-subchannel-name-input-2";
const ADD: &str = "mixer-add-subchannel";
const SOURCE_OUTPUT: &str = "mixer-output-0";

fn enter_return_name(view: &mut VisualTestContext, name: &str) {
    key(view, "f2");
    assert!(view.debug_bounds(RETURN_INPUT).is_some());
    view.simulate_input(name);
    view.run_until_parked();
}

#[gpui::test]
fn subchannel_keyboard_and_context_actions_follow_stable_strips(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    view.simulate_resize(size(px(900.), px(650.)));
    view.dispatch_action(crate::zoom::ZoomIn);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 120);
    click(&mut view, ADD);
    let added = mixer(cx, &project);
    assert_eq!(added.channels[2].name, "SubChannel2");
    assert_eq!(added.channels[2].output, "Master");
    assert_eq!(added.channels[3].id, original.channels[2].id);
    assert_history(cx, &project, true, Some("Add Subchannel"));

    click(&mut view, RETURN);
    enter_return_name(&mut view, "Cancelled");
    key(&mut view, "escape");
    assert_eq!(mixer(cx, &project), added);
    enter_return_name(&mut view, "Reverb");
    key(&mut view, "enter");
    let renamed = mixer(cx, &project);
    assert_eq!(renamed.channels[2].name, "Reverb");
    assert_eq!(renamed.channels[2].id, added.channels[2].id);
    assert_history(cx, &project, true, Some("Rename Subchannel"));

    menu(&mut view, RETURN);
    click(&mut view, "mixer-remove-subchannel");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), renamed);
    click(&mut view, RETURN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, true, Some("Remove Subchannel"));
    key(&mut view, "f2");
    assert!(view.debug_bounds("mixer-subchannel-name-input-1").is_some());
    key(&mut view, "escape");

    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), renamed);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), added);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    project_key(&mut view, "shift-z");
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, true, Some("Remove Subchannel"));
}

#[gpui::test]
fn output_menu_repairs_a_missing_destination_and_leaves_playback_on_no_op(cx: &mut TestAppContext) {
    let xml = STUDY.replacen(
        "<outChannel>Master</outChannel>",
        "<outChannel>MissingBus</outChannel>",
        1,
    );
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let original = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    assert_eq!(original.channels[0].output, "MissingBus");
    assert!(view.debug_bounds("mixer-output-warning-0").is_some());
    assert!(view.debug_bounds("mixer-output-2").is_none());
    click(&mut view, SOURCE_OUTPUT);
    let menu = view.debug_bounds("mixer-output-menu").unwrap();
    let trigger = view.debug_bounds(SOURCE_OUTPUT).unwrap();
    assert!(menu.bottom() <= trigger.top());
    key(&mut view, "escape");
    assert!(view.debug_bounds("mixer-output-menu").is_none());
    assert!(!run.load(Ordering::Acquire));

    key(&mut view, "enter");
    key(&mut view, "b");
    key(&mut view, "enter");
    assert!(run.load(Ordering::Acquire));
    let repaired = mixer(cx, &project);
    assert_eq!(repaired.channels[0].output, "Bus");
    assert_eq!(
        repaired.channels[0].output_target.as_ref(),
        Some(&repaired.channels[1].id)
    );
    assert!(view.debug_bounds("mixer-output-warning-0").is_none());
    assert_history(cx, &project, true, Some("Set Channel Output"));

    let new_run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    key(&mut view, "enter");
    key(&mut view, "enter");
    assert!(!new_run.load(Ordering::Acquire));
    assert_eq!(mixer(cx, &project), repaired);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), repaired);
}

#[gpui::test]
fn invalid_return_name_and_feedback_leave_the_document_and_history_unchanged(
    cx: &mut TestAppContext,
) {
    let (_dir, _, project, mut view) = setup(cx);
    click(&mut view, ADD);
    let added = mixer(cx, &project);
    click(&mut view, RETURN);
    enter_return_name(&mut view, "Bus");
    key(&mut view, "enter");
    assert!(view.debug_bounds(RETURN_INPUT).is_some());
    assert_eq!(mixer(cx, &project), added);
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    key(&mut view, "escape");

    click(&mut view, "mixer-output-1");
    key(&mut view, "s");
    key(&mut view, "enter");
    let routed = mixer(cx, &project);
    assert_eq!(routed.channels[1].output, "SubChannel2");
    click(&mut view, "mixer-output-2");
    key(&mut view, "b");
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project), routed);
    assert_history(cx, &project, true, Some("Set Channel Output"));
    click(&mut view, BUS);
}

#[gpui::test]
fn selecting_the_current_alias_repairs_the_authored_destination_in_one_edit(
    cx: &mut TestAppContext,
) {
    let xml = STUDY
        .replacen(
            "<outChannel>Master</outChannel>",
            "<outChannel>A_B</outChannel>",
            1,
        )
        .replace("<name>Bus</name>", "<name>A B</name>");
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    let original = mixer(cx, &project);
    assert_eq!(original.channels[0].output, "A_B");
    assert_eq!(
        original.channels[0].output_target.as_deref(),
        Some(original.channels[1].id.as_str())
    );
    assert!(view.debug_bounds("mixer-output-warning-0").is_some());

    click(&mut view, SOURCE_OUTPUT);
    key(&mut view, "enter");
    let repaired = mixer(cx, &project);
    assert_eq!(repaired.channels[0].output, "A B");
    assert_eq!(
        repaired.channels[0].output_target,
        original.channels[0].output_target
    );
    assert!(view.debug_bounds("mixer-output-warning-0").is_none());
    assert_history(cx, &project, true, Some("Set Channel Output"));

    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
}

fn long_output_menu_xml() -> String {
    let channels = (0..18)
        .map(|index| format!(
            "<channel><name>Return {index}</name><outChannel>Master</outChannel><level>0</level></channel>"
        ))
        .collect::<String>();
    STUDY.replace(
        r#"<channelList list="subChannels">"#,
        &format!(r#"<channelList list="subChannels">{channels}"#),
    )
}

#[gpui::test]
fn mixer_preview_owns_output_choices_above_the_panel(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) =
        crate::test_support::open_score(cx, &long_output_menu_xml(), true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "blue-rail-Mixer");
    let preview = view.debug_bounds("blue-slideout").unwrap();
    let strip = view.debug_bounds("mixer-main").unwrap();
    // The horizontally scrolling channel bank maps a vertical wheel to
    // horizontal movement. Scroll over the fixed Master strip instead.
    let master = view.debug_bounds("mixer-master").unwrap();
    let position = gpui::point(master.center().x, strip.top() + px(8.));
    assert!(strip.contains(&position) && master.contains(&position));
    view.simulate_mouse_move(position, None, gpui::Modifiers::default());
    view.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-600.))),
        ..Default::default()
    });
    view.run_until_parked();
    let source = view.debug_bounds(SOURCE_OUTPUT).unwrap();
    let channels = view.debug_bounds("mixer-channels-scroll").unwrap();
    assert!(
        strip.contains(&source.center()) && channels.contains(&source.center()),
        "source {source:?} clipped by {strip:?} or {channels:?}"
    );
    click(&mut view, SOURCE_OUTPUT);
    assert!(
        view.debug_bounds("mixer-output-menu").is_some(),
        "output menu missing after clicking {source:?}"
    );
    key(&mut view, "home");
    let choice = "mixer-output-choice-0";
    let at = view.debug_bounds(choice).unwrap().center();
    assert!(
        view.debug_bounds("mixer-output-menu")
            .unwrap()
            .contains(&at)
    );
    assert!(at.y < preview.top(), "{at:?} in {preview:?}");
    click(&mut view, choice);
    assert!(view.debug_bounds("blue-slideout").is_some());
    assert!(view.debug_bounds("mixer-output-menu").is_none());
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
    assert_history(cx, &project, true, Some("Set Channel Output"));
}

#[gpui::test]
fn opening_a_long_output_menu_scrolls_to_the_current_destination(cx: &mut TestAppContext) {
    let xml = long_output_menu_xml();
    let (_dir, _shell, project, mut view) = setup_with_xml_focus(cx, &xml, "mixer-entry-20-pre-0");
    let before = mixer(cx, &project);
    click(&mut view, SOURCE_OUTPUT);
    let menu = view.debug_bounds("mixer-output-menu").unwrap();
    let master = view.debug_bounds("mixer-output-choice-19").unwrap();
    assert!(
        menu.contains(&master.center()),
        "{master:?} outside {menu:?}"
    );
    click(&mut view, "mixer-output-choice-19");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn detached_routing_cannot_remove_from_an_obsolete_presentation(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|w, cx| shell.update(cx, |workbench, cx| workbench.float_panels(id, false, w, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    assert!(main.debug_bounds("mixer-panel").is_none());

    click(&mut child, SOURCE_OUTPUT);
    key(&mut child, "b");
    key(&mut child, "enter");
    let routed = mixer(cx, &project);
    assert_eq!(routed.channels[0].output, "Bus");

    click(&mut child, BUS);
    key(&mut child, "delete");
    assert!(cx.has_pending_prompt());
    child.update(|_, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |panel, cx| panel.test_invalidate_presentation(cx));
        shell.update(cx, |shell, cx| shell.mixer_layout_changed(cx));
    });
    cx.simulate_prompt_answer("Remove");
    child.run_until_parked();
    assert_eq!(mixer(cx, &project), routed);
    assert_history(cx, &project, true, Some("Set Channel Output"));

    click(&mut child, BUS);
    key(&mut child, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    child.run_until_parked();
    assert_eq!(mixer(cx, &project).channels[0].output, "Master");
    assert_history(cx, &project, true, Some("Remove Subchannel"));
    key(&mut child, "enter");
    child.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    child.run_until_parked();
    assert_eq!(
        mixer(cx, &project).channels.len(),
        3,
        "focus returns to Add"
    );
    assert_history(cx, &project, true, Some("Add Subchannel"));
}

#[gpui::test]
fn subchannel_rename_waits_for_ime_composition(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    click(&mut view, BUS);
    key(&mut view, "f2");
    view.update(|window, cx| {
        let panel = shell.read(cx).mixer.clone().unwrap();
        panel.update(cx, |panel, cx| panel.test_set_composing("残響", window, cx));
    });
    key(&mut view, "enter");
    assert!(view.debug_bounds("mixer-subchannel-name-input-1").is_some());
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);

    view.simulate_input("Reverb");
    key(&mut view, "enter");
    assert!(view.debug_bounds("mixer-subchannel-name-input-1").is_none());
    let renamed = mixer(cx, &project);
    assert_eq!(renamed.channels[1].name, "Reverb");
    assert_eq!(renamed.channels[1].id, original.channels[1].id);
    assert_history(cx, &project, true, Some("Rename Subchannel"));
}
