//! Project-owned insert clipboard and send moves through the real chain list.
use super::*;
use crate::project::MixerClipboard;
use crate::workbench::PanelKey;
use gpui_kit::{px, size};

const SOURCE_PRE: &str = "mixer-entry-0-pre-0";
const SOURCE_POST: &str = "mixer-chain-0-post";
const BUS_PRE: &str = "mixer-chain-1-pre";
const BUS_POST_SEND: &str = "mixer-entry-selected-1-post-0";

fn study(destination: &str) -> String {
    STUDY.replacen(r#"<effectsChain bin="pre"/>"#,
        &format!(r#"<effectsChain bin="pre"><send><sendChannel>{destination}</sendChannel><enabled>true</enabled><level>0.27</level></send></effectsChain>"#), 1)
}

fn buffer(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> serde_json::Value {
    cx.read(|cx| match project.read(cx).mixer_clipboard() {
        Some(MixerClipboard::Effect(effect)) => serde_json::to_value(effect).unwrap(),
        Some(MixerClipboard::Send(send)) => serde_json::to_value(send).unwrap(),
        None => serde_json::Value::Null,
    })
}

#[gpui::test]
fn moving_a_send_in_a_detached_mixer_keeps_its_key_parameter_and_selection(
    cx: &mut TestAppContext,
) {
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
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, SOURCE_PRE);
    key(&mut child, "alt-m");
    click(&mut child, "mixer-send-choice-2");
    let moved = mixer(cx, &project);
    let entry = &moved.channels[1].post[0];
    let previous = &original.channels[0].pre[0];
    assert_eq!(entry.id, previous.id);
    assert_eq!(
        entry.send.as_ref().unwrap().parameter_id,
        previous.send.as_ref().unwrap().parameter_id
    );
    assert!(moved.channels[0].pre.is_empty());
    assert!(child.debug_bounds(BUS_POST_SEND).is_some());
    assert_history(cx, &project, true, Some("Move Send"));
    project_key(&mut child, "alt-z");
    assert_eq!(mixer(cx, &project), original);
    project_key(&mut child, "alt-shift-z");
    assert_eq!(mixer(cx, &project), moved);
    assert!(child.debug_bounds(BUS_POST_SEND).is_some());
}

#[gpui::test]
fn a_send_copy_replaces_an_effect_only_after_success_and_cut_is_unavailable(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &study("Bus"));
    let before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "c");
    let previous = buffer(cx, &project);
    assert!(previous["effectXml"].is_string());
    click(&mut view, SOURCE_PRE);
    project_key(&mut view, "x");
    assert_eq!(buffer(cx, &project), previous);
    menu(&mut view, SOURCE_PRE);
    click(&mut view, "mixer-copy");
    let send = buffer(cx, &project);
    assert!(send["sendXml"].is_string());
    assert_eq!(send["destination"], before.channels[1].id);
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));
    click(&mut view, SOURCE_POST);
    project_key(&mut view, "v");
    assert!(run.load(Ordering::Acquire));
    let pasted = mixer(cx, &project);
    assert_ne!(pasted.channels[0].post[0].id, before.channels[0].pre[0].id);
    assert_eq!(
        pasted.channels[0].post[0].send.as_ref().unwrap().amount,
        0.27
    );
    assert_history(cx, &project, true, Some("Paste Send"));
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), before);
    for target in [BUS_PRE, PRE_GAIN] {
        click(&mut view, target);
        project_key(&mut view, "v");
        if cx.has_pending_prompt() {
            cx.simulate_prompt_answer("OK");
            view.run_until_parked();
        }
        assert_eq!(mixer(cx, &project), before);
        assert_eq!(buffer(cx, &project), send);
    }
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), pasted);
    click(&mut view, SOURCE_PRE);
    project_key(&mut view, "d");
    assert_eq!(mixer(cx, &project).channels[0].pre.len(), 2);
    assert_history(cx, &project, true, Some("Duplicate Send"));
}
#[gpui::test]
fn send_shortcuts_respect_empty_chains_master_and_unchanged_cancellation(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup_with_xml(cx, &study("Bus"));
    let before = mixer(cx, &project);
    for target in [SOURCE_PRE, SOURCE_POST, PRE_GAIN] {
        for shortcut in ["insert", "alt-enter"] {
            click(&mut view, target);
            key(&mut view, shortcut);
            assert_eq!(
                view.debug_bounds("mixer-send-chooser").is_some(),
                target != PRE_GAIN
            );
            if target != PRE_GAIN {
                key(&mut view, "escape");
            }
        }
    }
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn invalid_send_copy_preserves_the_good_buffer_and_a_failed_save_can_be_undone(
    cx: &mut TestAppContext,
) {
    let xml = study("Master").replace("<level>0.27</level>", "<level>1.25</level>");
    let (dir, _, project, mut view) = setup_with_xml(cx, &xml);
    let original = mixer(cx, &project);
    click(&mut view, PRE_GAIN);
    project_key(&mut view, "c");
    let effect = buffer(cx, &project);
    click(&mut view, SOURCE_PRE);
    project_key(&mut view, "c");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(buffer(cx, &project), effect);
    assert_eq!(mixer(cx, &project), original);
    menu(&mut view, SOURCE_PRE);
    click(&mut view, "mixer-open-send");
    let bounds = view.debug_bounds("mixer-send-amount").unwrap();
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
    click(&mut view, "mixer-send-close");
    let repaired = mixer(cx, &project);
    assert_eq!(
        repaired.channels[0].pre[0].send.as_ref().unwrap().amount,
        0.5
    );
    assert_history(cx, &project, true, Some("Set Send Amount"));
    let file = dir.path().join("score.blue");
    std::fs::write(&file, b"external change").unwrap();
    project_key(&mut view, "s");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(std::fs::read(&file).unwrap(), b"external change");
    assert_eq!(mixer(cx, &project), repaired);
    project_key(&mut view, "alt-z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);
    click(&mut view, SOURCE_PRE);
    key(&mut view, "space");
    let branched = mixer(cx, &project);
    assert!(!branched.channels[0].pre[0].enabled);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(mixer(cx, &project), branched);
}
#[gpui::test]
fn a_cross_strip_move_scrolls_the_selected_chain_into_view_on_replay(cx: &mut TestAppContext) {
    let xml = study("Master").replacen("</channelList>",
        "<channel><name>2</name></channel><channel><name>3</name></channel><channel><name>4</name></channel></channelList>",1);
    let (_dir, _, project, mut view) = setup_with_xml_focus(cx, &xml, "mixer-entry-5-pre-0");
    view.simulate_resize(size(px(372.), px(760.)));
    view.run_until_parked();
    let viewport = view.debug_bounds("mixer-channels-scroll").unwrap();
    assert!(view.debug_bounds("mixer-chain-3-pre").unwrap().right() > viewport.right());
    click(&mut view, SOURCE_PRE);
    key(&mut view, "alt-m");
    click(&mut view, "mixer-send-choice-5");
    for (operation, selector) in [
        (None, "mixer-entry-selected-3-pre-0"),
        (Some("alt-z"), "mixer-entry-selected-0-pre-0"),
        (Some("alt-shift-z"), "mixer-entry-selected-3-pre-0"),
    ] {
        if let Some(op) = operation {
            project_key(&mut view, op);
        }
        let bounds = view.debug_bounds(selector).unwrap();
        assert!(
            bounds.left() >= viewport.left() && bounds.right() <= viewport.right(),
            "{selector} {bounds:?} in {viewport:?}"
        );
    }
    assert_history(cx, &project, true, Some("Move Send"));
}

#[gpui::test]
fn mixer_publication_closes_pristine_fields_and_protects_competing_orchestra_text(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup_with_xml(cx, &study("Bus"));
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
    let table = cx.read(|cx| shell.read(cx).orchestra.clone().unwrap());
    assert!(cx.read(|cx| table.read(cx).current_field().is_some()));
    click(&mut child, SOURCE_PRE);
    key(&mut child, "space");
    assert!(cx.read(|cx| table.read(cx).current_field().is_none()));
    let disabled = mixer(cx, &project);
    assert!(!disabled.channels[0].pre[0].enabled);
    click(&mut main, "instrument-name-0");
    main.simulate_input("Keep this change");
    main.run_until_parked();
    assert!(cx.read(|cx| table.read(cx).field_dirty(cx)));
    click(&mut child, SOURCE_PRE);
    key(&mut child, "space");
    assert_eq!(mixer(cx, &project), disabled);
    assert!(cx.read(|cx| table.read(cx).field_dirty(cx)));
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        main.run_until_parked();
    }
    key(&mut main, "enter");
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[0].name, "Keep this change"));
}
