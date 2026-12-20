use super::super::tests::{click, setup};
use crate::{project::Command, test_support::TARGETS};
use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext};

fn open_manager(view: &mut VisualTestContext) {
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    assert!(view.update(|window, _| window.is_window_active()));
    click(view, "score-manager-open");
}

fn open_name(view: &mut VisualTestContext, id: &'static str) {
    let row = view.debug_bounds(id).unwrap().center();
    view.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: row,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: row,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    view.run_until_parked();
    click(view, "score-manager-name");
}

#[gpui::test]
fn manager_edits_keyed_layers_and_cancels_removal(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let groups = |view: &mut gpui::VisualTestContext| {
        view.update(|_, cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .keyed_score_timeline()
        })
    };
    let original = groups(&mut view);
    open_manager(&mut view);
    click(&mut view, "score-manager-group-add");
    click(&mut view, "score-manager-add-sound-object");
    let created = groups(&mut view);
    let group = &created[1];
    assert_eq!(created.len(), original.len() + 1);
    assert_ne!(group.key, original[0].key);
    assert_eq!(group.layers.len(), 1);
    click(&mut view, "score-manager-group-up");
    assert_eq!(groups(&mut view)[0].key, group.key);

    click(&mut view, "score-manager-layer-add");
    let added = groups(&mut view)[0].layers[1].key.clone();
    click(&mut view, "score-manager-layer-up");
    assert_eq!(groups(&mut view)[0].layers[0].key, added);
    assert_eq!(groups(&mut view)[0].layers[1].key, group.layers[0].key);

    open_name(&mut view, "score-manager-layer-0");
    view.simulate_input("Sketch");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(groups(&mut view)[0].layers[0].name, "Sketch");

    let current = groups(&mut view);
    click(&mut view, "score-manager-layer-remove");
    click(&mut view, "score-manager-removal-cancel");
    assert_eq!(groups(&mut view), current);
    click(&mut view, "score-manager-layer-remove");
    click(&mut view, "score-manager-removal-confirm");
    assert_eq!(groups(&mut view)[0].layers.len(), 1);

    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(Command::Undo, w, cx))
        })
    });
    view.run_until_parked();
    assert_eq!(groups(&mut view), current);
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(Command::Redo, w, cx))
        })
    });
    view.run_until_parked();
    assert_eq!(groups(&mut view)[0].layers[0].key, group.layers[0].key);
}

#[gpui::test]
fn manager_revokes_confirmation_after_another_project_edit(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    open_manager(&mut view);
    click(&mut view, "score-manager-group-add");
    click(&mut view, "score-manager-add-patterns");
    assert!(view.debug_bounds("score-manager-group-1").is_some());
    click(&mut view, "score-manager-group-remove");
    assert!(view.debug_bounds("score-manager-removal").is_some());
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(Command::Undo, w, cx))
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("score-manager-removal").is_none());
    assert!(view.debug_bounds("score-manager").is_some());
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
}

#[gpui::test]
fn manager_rejects_removal_while_a_project_text_draft_is_pending(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    open_manager(&mut view);
    click(&mut view, "score-manager-group-add");
    click(&mut view, "score-manager-add-sound-object");
    click(&mut view, "score-manager-group-remove");
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |input, cx| input.set_value("Pending title", window, cx));
    });
    view.run_until_parked();
    click(&mut view, "score-manager-removal-confirm");
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(
            project
                .draft
                .as_ref()
                .unwrap()
                .title
                .read(cx)
                .value()
                .as_ref(),
            "Pending title"
        );
        let document = project.history().unwrap().document();
        assert_eq!(document.revision(), before);
        assert_eq!(document.keyed_score_timeline().len(), 2);
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.apply_project_command(Command::Discard, window, cx);
        });
    });
    view.run_until_parked();
    click(&mut view, "score-manager-group-remove");
    click(&mut view, "score-manager-removal-confirm");
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
            .len()),
        1
    );
}

#[gpui::test]
fn manager_can_keep_an_empty_group_or_remove_it_with_its_last_layer(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    open_manager(&mut view);
    click(&mut view, "score-manager-group-add");
    click(&mut view, "score-manager-add-sound-object");
    click(&mut view, "score-manager-layer-0");
    click(&mut view, "score-manager-layer-remove");
    click(&mut view, "score-manager-delete-empty");
    click(&mut view, "score-manager-removal-confirm");
    let groups = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let empty = cx.read(groups);
    assert_eq!(empty.len(), 2);
    assert!(empty[1].layers.is_empty());
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(Command::Undo, w, cx))
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(groups)[1].key, empty[1].key);
    click(&mut view, "score-manager-layer-0");
    click(&mut view, "score-manager-layer-remove");
    click(&mut view, "score-manager-removal-confirm");
    assert_eq!(cx.read(groups).len(), 1);
}

#[gpui::test]
fn manager_keeps_a_rejected_name_open_and_commits_it_before_close(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    open_manager(&mut view);
    open_name(&mut view, "score-manager-layer-0");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("Sketch");
    view.run_until_parked();
    let pending = |cx: &gpui::App| {
        shell
            .read(cx)
            .timeline
            .as_ref()
            .unwrap()
            .read(cx)
            .manager_rename_pending(cx)
    };
    assert!(cx.read(pending));
    let revision = |cx: &gpui::App| project.read(cx).history().unwrap().document().revision();
    let before = cx.read(revision);
    let competing = cx.read(|cx| {
        let edit = blue_data::project::StructureEdit::AddGroup {
            group_type: blue_data::project::ScoreGroupType::Patterns,
            index: 0,
        };
        let doc = project.read(cx).history().unwrap().document();
        blue_data::project::ProjectOperation::Structure(doc.structure_patch(edit))
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(!shell.apply_project_command(competing.into(), window, cx));
        });
    });
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| assert!(!shell.should_close(window, cx)));
    });
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(cx.read(pending));
    assert_eq!(cx.read(revision), before);

    let original = view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |input, cx| {
            let original = input.value();
            input.set_value("Pending title", window, cx);
            original
        })
    });
    view.run_until_parked();
    click(&mut view, "score-manager-close");
    assert!(view.debug_bounds("score-manager-name").is_some());
    assert!(cx.read(pending));
    assert_eq!(cx.read(revision), before);

    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |input, cx| input.set_value(original, window, cx));
    });
    view.run_until_parked();
    click(&mut view, "score-manager-close");
    assert!(view.debug_bounds("score-manager").is_none());
    assert!(!cx.read(pending));
    assert_eq!(cx.read(revision), before + 1);
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .name
            .clone()),
        "Sketch"
    );
}
