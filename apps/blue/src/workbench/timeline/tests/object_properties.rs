use super::*;
use blue_data::project::{ObjectPropertyEdit, PlacementKey, ProjectOperation, StructureEdit};
use std::sync::atomic::Ordering;

const NAME: &str = "score-properties-name";
const DURATION: &str = "score-properties-duration";
const ERROR: &str = "score-properties-error";

fn group(editor: &Entity<ProjectEditor>, cx: &App) -> PlacementKey {
    editor
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()[0]
        .layers[0]
        .objects[1]
        .key
        .clone()
}

#[gpui::test]
fn detached_inspector_commits_on_local_blur_and_preserves_conflicting_drafts(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, editor, mut main) = setup(cx, TARGETS);
    click(&mut main, SECOND);
    let (panel, target) = cx.read(|cx| {
        let inspector = shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Properties, cx)
            .unwrap();
        (
            inspector.entity_id().into(),
            group(&editor, cx).to_opaque_id(),
        )
    });
    let properties = |cx: &App| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .object_properties(&target)
            .unwrap()
    };
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.run_until_parked();

    replace_field(&mut child, NAME, "Committed on blur");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    click(&mut child, DURATION);
    assert_eq!(cx.read(properties).name, "Committed on blur");
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));

    main.dispatch_action(crate::ShowProjectProperties);
    main.run_until_parked();
    let original_duration = cx.read(properties).duration;
    replace_field(&mut child, NAME, "Held name");
    replace_field(
        &mut main,
        "project-properties-title",
        "Unsaved project title",
    );
    assert_eq!(cx.read(properties).name, "Held name");
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    main.dispatch_action(crate::SaveProject);
    main.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    assert_eq!(cx.read(properties).name, "Held name");
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    assert_eq!(cx.read(properties).name, "Committed on blur");

    replace_field(&mut child, DURATION, "0");
    replace_field(&mut main, "project-properties-title", "Another title");
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    assert!(child.debug_bounds("score-properties-suspended").is_some());
    child.simulate_keystrokes("enter");
    child.run_until_parked();
    assert_eq!(cx.read(properties).duration, original_duration);
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    child.simulate_keystrokes("escape");
    child.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
}

#[gpui::test]
fn inspect_group_then_edit_children_and_restore_keys(cx: &mut TestAppContext) {
    let (dir, shell, editor, mut view) = setup(cx, TARGETS);
    let original = cx.read(|cx| group(&editor, cx));
    let name = |cx: &App| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .object_properties(&original.to_opaque_id())
            .unwrap()
            .name
    };
    let objects = |cx: &App| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()
    };
    let initial = cx.read(objects);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    click(&mut view, SECOND);
    assert!(view.debug_bounds("timeline-back").is_none());
    assert!(view.debug_bounds(NAME).is_some());
    assert_eq!(
        cx.read(|cx| editor.read(cx).score_selection().to_vec()),
        [original.to_opaque_id()]
    );
    assert_eq!(cx.read(name), "Nested");
    replace_field(&mut view, NAME, "Variation");
    assert!(!token.load(Ordering::Acquire));
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(name), "Variation");
    assert!(token.load(Ordering::Acquire));
    assert_eq!(cx.read(objects), initial);
    assert_eq!(cx.read(|cx| group(&editor, cx)), original);

    open_group(&mut view, SECOND);
    assert!(view.debug_bounds("timeline-back").is_some());
    click(&mut view, FIRST);
    assert_eq!(
        cx.read(|cx| editor.read(cx).selected_score().unwrap().to_string()),
        initial[1].id
    );
    replace_field(&mut view, NAME, "Inner variation");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(cx.read(objects)[1].name, "Inner variation");
    assert_eq!(cx.read(objects)[0], initial[0]);
    assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let restored = reopened
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline();
    let parent = &restored[0].layers[0].objects[1];
    assert_eq!(parent.name, "Variation");
    assert_eq!(parent.layers[0].objects[0].name, "Inner variation");

    view.update(|window, cx| {
        let doc = editor.read(cx).history().unwrap().document();
        let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::Duplicate {
            target: initial[1].id.clone(),
        }));
        shell.update(cx, |shell, cx| shell.project_command(op.into(), window, cx));
    });
    view.run_until_parked();
    assert_eq!(cx.read(objects).len(), 3);
    assert!(view.debug_bounds("timeline-back").is_some());
    click(&mut view, "timeline-back");
    click(&mut view, SECOND);
    assert_eq!(cx.read(|cx| group(&editor, cx)), original);
    assert_eq!(cx.read(name), "Variation");
    for _ in 0..3 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(objects), initial);
    assert_eq!(cx.read(name), "Nested");
    assert_eq!(cx.read(|cx| group(&editor, cx)), original);
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(name), "Variation");
    assert_eq!(cx.read(objects)[1].id, initial[1].id);
    assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn inspector_retains_its_tab_and_never_redirects_an_old_property_command(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    let operation = cx.read(|cx| {
        let doc = editor.read(cx).history().unwrap().document();
        ProjectOperation::ObjectProperties(doc.object_properties_patch(
            group(&editor, cx).to_opaque_id(),
            ObjectPropertyEdit::Rename {
                name: "Stale".into(),
            },
        ))
    });
    click(&mut view, FIRST);
    assert!(view.debug_bounds(NAME).is_some());
    view.update(|window, cx| {
        assert!(!shell.update(cx, |s, cx| s.property_current(&operation, window, cx)))
    });
    let before = cx.read(|cx| editor.read(cx).csd().unwrap());
    replace_field(&mut view, "score-properties-start", "1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let after = cx.read(|cx| editor.read(cx).csd().unwrap());
    assert_ne!(before, after);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| editor.read(cx).csd().unwrap()), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| editor.read(cx).csd().unwrap()), after);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let panel = view.debug_bounds("score-properties").unwrap();
    let control = view.debug_bounds(NAME).unwrap();
    assert!(panel.contains(&control.center()));
}

#[gpui::test]
fn reveal_inspector_after_phrase_click(cx: &mut TestAppContext) {
    let (_dir, _shell, editor, mut view) = setup(cx, crate::test_support::UNTITLED);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).inspected_placement().is_some()));
    assert!(view.debug_bounds(NAME).is_some());
    replace_field(&mut view, NAME, "Revised");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| editor.read(cx).history().unwrap().redo_label()),
        Some("Rename Score Object")
    );
}

#[gpui::test]
fn stop_cancels_preparation_even_with_an_invalid_duration(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.prepare()));
    replace_field(&mut view, "score-properties-duration", "0");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    view.dispatch_action(crate::ToggleCsd);
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    assert!(!cx.has_pending_prompt());
    assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
    view.simulate_keystrokes("escape");
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    assert!(!cx.read(|cx| {
        shell
            .read(cx)
            .project_panels
            .as_ref()
            .unwrap()
            .inspector
            .as_ref()
            .unwrap()
            .active
    }));
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
}

#[gpui::test]
fn invalid_property_survives_tab_switch_and_close_until_cancelled(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    let (area, pane) = view.update(|_, cx| {
        let shell = shell.read(cx);
        let pane = shell
            .pane_for(crate::workbench::registry::PanelKey::Properties, cx)
            .unwrap();
        (shell.area.clone(), pane)
    });
    for close in [false, true] {
        replace_field(&mut view, DURATION, "0");
        let focus = view.update(|window, cx| window.focused(cx).unwrap());
        for zoomed in [true, false] {
            view.simulate_keystrokes("shift-escape");
            view.run_until_parked();
            view.update(|window, cx| {
                assert_eq!(area.read(cx).is_zoomed(), zoomed);
                assert!(shell.read(cx).property_draft(cx));
                assert!(focus.is_focused(window));
            });
        }
        if close {
            view.update(|window, cx| {
                area.update(cx, |area, cx| area.remove_panel(pane.clone(), window, cx));
            });
        } else {
            view.dispatch_action(crate::ShowLibraries);
        }
        view.run_until_parked();
        assert!(!cx.has_pending_prompt());
        assert!(view.debug_bounds(ERROR).is_some());
        view.update(|window, cx| {
            assert!(shell.read(cx).property_draft(cx));
            assert!(focus.is_focused(window));
        });

        view.simulate_keystrokes("f3");
        view.run_until_parked();
        assert!(view.debug_bounds(ERROR).is_some());
        click(&mut view, DURATION);
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        assert!(view.debug_bounds(ERROR).is_none());
        assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
        assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));

        view.dispatch_action(crate::ShowLibraries);
        view.run_until_parked();
        assert!(view.debug_bounds(DURATION).is_none());
        view.simulate_keystrokes("f3");
        view.run_until_parked();
        assert!(view.debug_bounds(DURATION).is_some());
    }
}

#[gpui::test]
fn removing_and_revealing_selected_inspector_in_one_turn_keeps_the_binding(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, _editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    assert!(view.debug_bounds(DURATION).is_some());
    view.update(|window, cx| {
        let workbench = shell.read(cx);
        let pane = workbench
            .pane_for(crate::workbench::registry::PanelKey::Properties, cx)
            .unwrap();
        let panel = pane.entity_id().into();
        let area = workbench.area.clone();
        area.update(cx, |area, cx| area.remove_panel(pane, window, cx));
        shell.update(cx, |workbench, cx| workbench.show_panel(panel, window, cx));
    });
    view.run_until_parked();
    assert!(view.debug_bounds(DURATION).is_some());
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn inspect_group_settles_the_previous_name_and_releases_text_focus(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    click(&mut view, FIRST);
    let score = cx.read(|cx| editor.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| assert!(score.focus_handle(cx).is_focused(window)));
    replace_field(&mut view, NAME, "New title");
    click(&mut view, SECOND);
    assert_eq!(
        cx.read(|cx| editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .name
            .clone()),
        "New title"
    );
    assert!(cx.read(|cx| editor.read(cx).inspected_object().is_some()));
    view.update(|window, cx| {
        assert!(!score.focus_handle(cx).is_focused(window));
        assert!(
            shell
                .read(cx)
                .timeline
                .as_ref()
                .unwrap()
                .read(cx)
                .surface_focus()
                .is_focused(window)
        );
    });
    open_group(&mut view, SECOND);
    assert!(view.debug_bounds("timeline-back").is_some());
    assert!(cx.read(|cx| editor.read(cx).inspected_object().is_none()));
}

#[gpui::test]
fn project_redo_keeps_the_inspector_draft_and_existing_history_branch(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    let target = cx.read(|cx| group(&editor, cx).to_opaque_id());
    let saved = |cx: &App| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .object_properties(&target)
            .unwrap()
            .name
    };
    replace_field(&mut view, NAME, "Saved rename");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(saved), "Saved rename");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(saved), "Nested");

    replace_field(&mut view, NAME, "Uncommitted");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert_eq!(cx.read(saved), "Nested");
    cx.read(|cx| {
        let history = editor.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        assert_eq!(history.redo_label(), Some("Rename Score Object"));
    });

    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(saved), "Saved rename");
    cx.read(|cx| {
        let history = editor.read(cx).history().unwrap();
        assert!(history.dirty());
        assert!(history.redo_label().is_none());
    });
}

#[gpui::test]
fn cancelled_open_keeps_the_detached_property_draft(cx: &mut TestAppContext) {
    let (dir, shell, editor, mut main) = setup(cx, TARGETS);
    let next = dir.path().join("next.blue");
    std::fs::write(&next, TARGETS).unwrap();
    click(&mut main, SECOND);
    let panel = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Properties, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |s, cx| s.float_panels(panel, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.run_until_parked();
    replace_field(&mut child, NAME, "Keep this name");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    main.dispatch_action(crate::OpenProject);
    main.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![next]));
    main.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    cx.simulate_prompt_answer("Cancel");
    main.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    click(&mut child, DURATION);
    cx.read(|cx| {
        let key = group(&editor, cx).to_opaque_id();
        let properties = editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .object_properties(&key)
            .unwrap();
        assert_eq!(properties.name, "Keep this name");
    });
}

#[gpui::test]
fn phrase_typing_keeps_properties_editable_and_records_separate_history(cx: &mut TestAppContext) {
    let (_dir, _shell, editor, mut view) = setup(cx, crate::test_support::SINE);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(view.debug_bounds(DURATION).is_some());
    click(&mut view, FIRST);
    let phrase = |cx: &App| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .clone()
    };
    let original = cx.read(phrase);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 2 441 0.2");
    view.run_until_parked();
    assert!(view.debug_bounds(DURATION).is_some());
    replace_field(&mut view, NAME, "Updated phrase");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(!view.has_pending_prompt());
    assert_eq!(cx.read(phrase).name, "Updated phrase");
    assert_eq!(cx.read(phrase).text, "i1 0 2 441 0.2");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(phrase).name, original.name);
    assert_eq!(cx.read(phrase).text, "i1 0 2 441 0.2");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(phrase).text, original.text);
    assert!(!cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(phrase).name, "Updated phrase");
    assert_eq!(cx.read(phrase).text, "i1 0 2 441 0.2");
}

#[gpui::test]
fn phrase_keys_after_return_in_name(cx: &mut TestAppContext) {
    phrase_history_keys(cx, None);
}

#[gpui::test]
fn phrase_keys_after_refocusing_score_text(cx: &mut TestAppContext) {
    phrase_history_keys(cx, Some("project-score"));
}

#[gpui::test]
fn phrase_keys_after_clicking_score_block(cx: &mut TestAppContext) {
    phrase_history_keys(cx, Some(FIRST));
}

fn phrase_history_keys(cx: &mut TestAppContext, refocus: Option<&'static str>) {
    let (_dir, _shell, editor, mut view) = setup(cx, crate::test_support::SINE);
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    click(&mut view, FIRST);
    let (undo, redo) = if cfg!(target_os = "macos") {
        ("cmd-z", "cmd-shift-z")
    } else {
        ("ctrl-z", "ctrl-shift-z")
    };
    view.simulate_keystrokes(
        "right right right right right right right right right right backspace",
    );
    view.simulate_input("1");
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| editor.read(cx).history().unwrap().position().len),
        1
    );
    replace_field(&mut view, NAME, "Sine Phrase 2");
    let name_focus = view.update(|window, cx| window.focused(cx).unwrap());
    let check = |name: &str, hz: u32, cursor: usize, view: &mut VisualTestContext| {
        view.run_until_parked();
        view.update(|window, cx| {
            let project = editor.read(cx);
            let history = project.history().unwrap();
            let phrase = &history.document().score_targets()[0];
            let buffer = &project.draft.as_ref().unwrap().score;
            assert_eq!(phrase.name, name);
            assert_eq!(phrase.text, format!("i1 0 2 {hz} 0.2"));
            assert_eq!(buffer.read(cx).text(), phrase.text.as_str());
            assert!(!project.pending(cx));
            if refocus == Some("project-score") {
                assert!(buffer.focus_handle(cx).is_focused(window));
            } else if refocus.is_none() {
                assert!(name_focus.is_focused(window));
            }
            assert_eq!(history.position().cursor, cursor);
            assert_eq!(history.position().len, 2);
            assert_eq!(history.dirty(), cursor != 0);
        });
    };

    if let Some(id) = refocus {
        click(&mut view, id);
    } else {
        view.simulate_keystrokes("enter");
    }
    check("Sine Phrase 2", 441, 2, &mut view);
    if refocus == Some("project-score") {
        // Local Undo should still work while typing. Its redo must not
        // overtake a later project Undo, even if only the name changed.
        view.simulate_input("9");
        view.run_until_parked();
        assert!(cx.read(|cx| editor.read(cx).pending(cx)));
        view.simulate_keystrokes(undo);
        check("Sine Phrase 2", 441, 2, &mut view);
        view.simulate_keystrokes(undo);
        check("Sine Phrase", 441, 1, &mut view);
        view.simulate_keystrokes(redo);
        check("Sine Phrase 2", 441, 2, &mut view);
    }
    for (keys, name, hz, cursor) in [
        (undo, "Sine Phrase", 441, 1),
        (undo, "Sine Phrase", 440, 0),
        (redo, "Sine Phrase", 441, 1),
        (redo, "Sine Phrase 2", 441, 2),
    ] {
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        view.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        check(name, hz, cursor, &mut view);
    }
}
