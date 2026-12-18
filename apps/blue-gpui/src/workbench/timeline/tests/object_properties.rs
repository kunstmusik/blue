use super::*;
use blue_data::project::{ObjectPropertyEdit, PlacementKey, ProjectOperation, StructureEdit};
use std::sync::atomic::Ordering;

const NAME: &str = "score-properties-name";

fn text(view: &mut VisualTestContext, field: &'static str, value: &'static str) {
    click(view, field);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(value);
    view.run_until_parked();
}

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
    let token = view.update(|_, cx| player.update(cx, |p, _| p.prepare()));
    click(&mut view, SECOND);
    assert!(view.debug_bounds("timeline-back").is_none());
    assert!(view.debug_bounds(NAME).is_some());
    assert!(cx.read(|cx| editor.read(cx).score_selection().is_empty()));
    assert_eq!(cx.read(name), "Nested");
    text(&mut view, NAME, "Variation");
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
    text(&mut view, NAME, "Inner variation");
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
    text(&mut view, "score-properties-start", "1");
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
    let (_dir, shell, editor, mut view) = setup(cx, crate::test_support::UNTITLED);
    click(&mut view, FIRST);
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let id = shell
                .project_panels
                .as_ref()
                .unwrap()
                .inspector
                .as_ref()
                .unwrap()
                .id;
            shell.show_panel(id, window, cx);
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).inspected_placement().is_some()));
    assert!(view.debug_bounds(NAME).is_some());
    text(&mut view, NAME, "Revised");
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
    text(&mut view, "score-properties-duration", "0");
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
fn inspect_group_settles_the_previous_name_and_releases_text_focus(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    click(&mut view, FIRST);
    let score = cx.read(|cx| editor.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| assert!(score.focus_handle(cx).is_focused(window)));
    text(&mut view, NAME, "New title");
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
