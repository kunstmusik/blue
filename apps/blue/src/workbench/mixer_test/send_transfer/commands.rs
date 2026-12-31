//! Send commands through the focused Mixer lists and their popups.
use super::*;
use blue_data::project::{MixerEntry, MixerTap};

const PRE_FIRST: &str = "mixer-entry-0-pre-0";
const POST_FIRST: &str = "mixer-entry-0-post-0";
const BUS_SEND: &str = "mixer-entry-1-pre-0";

fn source_rows(mixer: &mut MixerSnapshot, tap: MixerTap) -> &mut Vec<MixerEntry> {
    let strip = &mut mixer.channels[0];
    match tap {
        MixerTap::Pre => &mut strip.pre,
        MixerTap::Post => &mut strip.post,
    }
}

fn populated_taps() -> String {
    // Equal labels but distinct owners and levels on each destination tap.
    let pair = "<send><sendChannel>Master</sendChannel><level>0.2</level></send>\
                <send><sendChannel>Master</sendChannel><level>0.8</level></send>";
    STUDY
        .replacen(
            r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
            &format!(r#"<effectsChain bin="pre">{pair}</effectsChain><effectsChain bin="post">{pair}</effectsChain>"#),
            1,
        )
        .replacen(
            r#"<effectsChain bin="pre"/>"#,
            r#"<effectsChain bin="pre"><send><sendChannel>Master</sendChannel><level>0.45</level><parameter name="Send Amount" uniqueId="bus-send"/></send></effectsChain>"#,
            1,
        )
}

#[gpui::test]
fn add_send_appends_on_both_taps_and_keeps_the_new_row_keyboard_active(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &populated_taps());
    let before = mixer(cx, &project);
    view.simulate_accessibility_activation();
    for (row, shortcut, selected, tap) in [
        (
            PRE_FIRST,
            "insert",
            "mixer-entry-selected-0-pre-2",
            MixerTap::Pre,
        ),
        (
            POST_FIRST,
            "alt-enter",
            "mixer-entry-selected-0-post-2",
            MixerTap::Post,
        ),
    ] {
        click(&mut view, row);
        key(&mut view, shortcut);
        assert!(view.debug_bounds("mixer-send-chooser").is_some());
        key(&mut view, "escape");
        assert!(view.debug_bounds("mixer-send-chooser").is_none());
        assert_eq!(mixer(cx, &project), before);
        assert_history(cx, &project, false, None);
        if tap == MixerTap::Post {
            assert_eq!(
                cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
                Some("Add Send")
            );
        }
        key(&mut view, shortcut);
        click(&mut view, "mixer-send-choice-0");
        let added = mixer(cx, &project);
        let mut expected = added.clone();
        let mut new = source_rows(&mut expected, tap).pop().unwrap();
        assert_eq!(new.name, "Bus");
        assert_eq!(new.send.as_ref().unwrap().amount, 1.);
        assert_eq!(expected, before);
        assert!(view.debug_bounds(selected).is_some());
        assert_history(cx, &project, true, Some("Add Send"));
        assert_active_send(&mut view, tap, "send to Bus");
        key(&mut view, "space");
        assert_active_send(&mut view, tap, "Bypassed send to Bus");
        new.enabled = false;
        source_rows(&mut expected, tap).push(new);
        assert_eq!(mixer(cx, &project), expected);
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), added);
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), before);
        assert_history(cx, &project, false, None);
    }
}

#[gpui::test]
fn move_send_targets_every_gap_in_pre_and_post_with_history_and_focus(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &populated_taps());
    view.simulate_resize(size(px(1200.), px(1200.)));
    view.run_until_parked();
    let before = mixer(cx, &project);
    click(&mut view, BUS_SEND);
    key(&mut view, "alt-m");
    assert!(view.debug_bounds("mixer-send-chooser").is_some());
    key(&mut view, "escape");
    assert!(view.debug_bounds("mixer-send-chooser").is_none());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    // Five chain ends (including unavailable Master), then two Pre
    // positions and two Post positions. Neither adjacent source gap is useful.
    for (tap, slot, choice, selected) in [
        (
            MixerTap::Pre,
            0,
            "mixer-send-choice-5",
            "mixer-entry-selected-0-pre-0",
        ),
        (
            MixerTap::Pre,
            1,
            "mixer-send-choice-6",
            "mixer-entry-selected-0-pre-1",
        ),
        (
            MixerTap::Pre,
            2,
            "mixer-send-choice-0",
            "mixer-entry-selected-0-pre-2",
        ),
        (
            MixerTap::Post,
            0,
            "mixer-send-choice-7",
            "mixer-entry-selected-0-post-0",
        ),
        (
            MixerTap::Post,
            1,
            "mixer-send-choice-8",
            "mixer-entry-selected-0-post-1",
        ),
        (
            MixerTap::Post,
            2,
            "mixer-send-choice-1",
            "mixer-entry-selected-0-post-2",
        ),
    ] {
        key(&mut view, "alt-m");
        click(&mut view, choice);
        let mut expected = before.clone();
        let send = expected.channels[1].pre.remove(0);
        // This was the only Send on Bus. Its main output remains audible.
        expected.channels[1].has_included_send = false;
        source_rows(&mut expected, tap).insert(slot, send);
        assert_eq!(mixer(cx, &project), expected, "{tap:?} gap {slot}");
        assert!(view.debug_bounds(selected).is_some());
        let label = if slot == 2 {
            "Move Send"
        } else {
            "Move Mixer Chain Entry"
        };
        assert_history(cx, &project, true, Some(label));
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), before);
        assert_history(cx, &project, false, None);
        project_key(&mut view, "shift-z");
        assert_eq!(mixer(cx, &project), expected);
        assert!(view.debug_bounds(selected).is_some());
        // Without a click the destination must receive the next command.
        key(&mut view, "space");
        source_rows(&mut expected, tap)[slot].enabled = false;
        assert_eq!(mixer(cx, &project), expected);
        project_key(&mut view, "z");
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), before);
        assert!(view.debug_bounds("mixer-entry-selected-1-pre-0").is_some());
    }
}

#[gpui::test]
fn send_keyboard_reorder_bypass_and_confirmed_delete_reverse_individually(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &populated_taps());
    let before = mixer(cx, &project);
    click(&mut view, POST_FIRST);
    key(&mut view, "alt-up");
    assert_history(cx, &project, false, None);
    key(&mut view, "alt-down");
    let mut moved = before.clone();
    moved.channels[0].post.swap(0, 1);
    assert_eq!(mixer(cx, &project), moved);
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));
    assert!(view.debug_bounds("mixer-entry-selected-0-post-1").is_some());
    key(&mut view, "space");
    let mut bypassed = moved.clone();
    bypassed.channels[0].post[1].enabled = false;
    assert_eq!(mixer(cx, &project), bypassed);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
    for answer in ["Cancel", "Remove"] {
        key(&mut view, "delete");
        assert!(cx.has_pending_prompt());
        assert_eq!(mixer(cx, &project), bypassed);
        cx.simulate_prompt_answer(answer);
        view.run_until_parked();
        if answer == "Cancel" {
            assert_eq!(mixer(cx, &project), bypassed);
        }
    }
    let mut removed = bypassed.clone();
    removed.channels[0].post.remove(1);
    assert_eq!(mixer(cx, &project), removed);
    assert_history(cx, &project, true, Some("Remove Mixer Chain Entry"));
    for state in [&bypassed, &moved, &before] {
        project_key(&mut view, "z");
        assert_eq!(&mixer(cx, &project), state);
    }
    assert_history(cx, &project, false, None);
    for state in [&moved, &bypassed, &removed] {
        project_key(&mut view, "shift-z");
        assert_eq!(&mixer(cx, &project), state);
    }
}

#[gpui::test]
fn send_clipboard_and_duplicate_insert_independent_copies_after_selection(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &populated_taps());
    let before = mixer(cx, &project);
    click(&mut view, BUS_SEND);
    project_key(&mut view, "c");
    let copied = buffer(cx, &project);
    assert!(copied["sendXml"].is_string());
    assert_history(cx, &project, false, None);
    menu(&mut view, PRE_FIRST);
    click(&mut view, "mixer-paste");
    let pasted = mixer(cx, &project);
    assert_history(cx, &project, true, Some("Paste Send"));
    assert!(view.debug_bounds("mixer-entry-selected-0-pre-1").is_some());
    project_key(&mut view, "d");
    let duplicated = mixer(cx, &project);
    assert_history(cx, &project, true, Some("Duplicate Send"));
    assert!(view.debug_bounds("mixer-entry-selected-0-pre-2").is_some());
    let original = &before.channels[1].pre[0];
    let paste = &pasted.channels[0].pre[1];
    let duplicate = &duplicated.channels[0].pre[2];
    let mut expected = before.clone();
    for (index, entry, actual) in [(1, paste, &pasted), (2, duplicate, &duplicated)] {
        let send = entry.send.as_ref().unwrap();
        let source = original.send.as_ref().unwrap();
        assert!(!entry.id.is_empty() && !send.parameter_id.is_empty());
        let mut copy = original.clone();
        copy.id.clone_from(&entry.id);
        copy.send
            .as_mut()
            .unwrap()
            .parameter_id
            .clone_from(&send.parameter_id);
        assert_eq!(entry, &copy);
        for other in &expected.channels[0].pre {
            assert_ne!(other.id, entry.id);
            assert_ne!(other.send.as_ref().unwrap().parameter_id, send.parameter_id);
        }
        assert_ne!(original.id, entry.id);
        assert_ne!(source.parameter_id, send.parameter_id);
        expected.channels[0].pre.insert(index, entry.clone());
        assert_eq!(actual, &expected);
    }
    assert_eq!(buffer(cx, &project), copied);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), pasted);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), duplicated);
}

fn assert_active_send(view: &mut VisualTestContext, tap: MixerTap, label: &str) {
    let tree = accessibility_tree(view);
    let focused = &tree["nodes"][tree["gpui_focus"].as_str().unwrap()]["aria"];
    assert_eq!(focused["role"], "ListBox");
    assert_eq!(focused["label"], format!("{tap:?} chain for 1"));
    assert!(
        tree["nodes"].as_object().unwrap().values().any(|node| {
            let row = &node["aria"];
            row["role"] == "ListBoxOption" && row["label"] == label && row["selected"] == true
        }),
        "no selected option {label}"
    );
}

#[gpui::test]
fn editing_the_level_does_not_dispatch_chain_shortcuts(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &populated_taps());
    let before = mixer(cx, &project);
    click(&mut view, BUS_SEND);
    project_key(&mut view, "c");
    let copied = buffer(cx, &project);
    click(&mut view, POST_FIRST);
    windows::double_click(&mut view, "mixer-level-value-0");
    view.simulate_input("-12");
    view.run_until_parked();
    project_key(&mut view, "a");
    project_key(&mut view, "c");
    assert_eq!(
        cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "-12"
    );
    key(&mut view, "delete");
    key(&mut view, "alt-m");
    assert!(view.debug_bounds("mixer-level-input-0").is_some());
    assert!(view.debug_bounds("mixer-send-chooser").is_none());
    assert!(!cx.has_pending_prompt());
    assert!(copied["sendXml"].is_string());
    assert_eq!(buffer(cx, &project), copied);
    view.simulate_input("-3");
    key(&mut view, "enter");
    let mut edited = before.clone();
    edited.channels[0].level = -3.;
    assert_eq!(mixer(cx, &project), edited);
    assert_history(cx, &project, true, Some("Set Channel Level"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}
