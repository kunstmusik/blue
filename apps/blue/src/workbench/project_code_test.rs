use super::{PanelKey, Playback, Workbench};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
};
use blue_data::project::ProjectCodeField::{self, GlobalOrchestra, GlobalScore, Tables};
use gpui_kit::{
    self as gpui, App, Entity, Focusable, TestAppContext, VisualTestContext,
    component::dock::PanelId,
    component::input::{EditorState, Position},
};

const FIELDS: [(PanelKey, ProjectCodeField, &str, &str); 3] = [
    (
        PanelKey::Tables,
        Tables,
        "project-code-tables",
        "f 21 0 1024 10 1\n\t; tables <&>\n",
    ),
    (
        PanelKey::GlobalOrchestra,
        GlobalOrchestra,
        "project-code-global-orchestra",
        "giProjectGain init 0.125\n\t; orc <&>\n",
    ),
    (
        PanelKey::GlobalScore,
        GlobalScore,
        "project-code-global-score",
        "f 0 8\n\t; score <&>\n",
    ),
];

fn editor_for(shell: &Entity<Workbench>, cx: &App) -> Entity<ProjectEditor> {
    let Playback::Project(project) = &shell.read(cx).playback else {
        unreachable!()
    };
    project.clone()
}

fn panel(shell: &Entity<Workbench>, key: PanelKey, cx: &App) -> PanelId {
    shell.read(cx).pane_for(key, cx).unwrap().entity_id().into()
}

fn input(
    project: &Entity<ProjectEditor>,
    field: ProjectCodeField,
    cx: &App,
) -> Entity<EditorState> {
    project.read(cx).project_code_editor(field).unwrap().clone()
}

fn enter(
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    field: ProjectCodeField,
    text: &str,
) -> Entity<EditorState> {
    let input = view.update(|window, cx| {
        let input = input(project, field, cx);
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        input
    });
    view.run_until_parked();
    input
}

fn canonical(project: &ProjectEditor, field: ProjectCodeField) -> &str {
    project
        .history()
        .unwrap()
        .document()
        .project_code(field)
        .unwrap()
}

#[gpui::test]
fn focused_project_text_history_after_idle(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.update(|window, _| window.activate_window());
    let project = cx.read(|cx| editor_for(&shell, cx));
    let (undo, redo, select_all) = if cfg!(target_os = "macos") {
        ("cmd-z", "cmd-shift-z", "cmd-a")
    } else {
        ("ctrl-z", "ctrl-shift-z", "ctrl-a")
    };
    let idle = |view: &mut VisualTestContext| {
        view.run_until_parked();
        view.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        view.run_until_parked();
    };
    for key in [
        PanelKey::ProjectProperties,
        PanelKey::GlobalOrchestra,
        PanelKey::GlobalScore,
        PanelKey::Tables,
    ] {
        view.simulate_keystrokes(key.shortcut().unwrap());
        view.run_until_parked();
        if key == PanelKey::ProjectProperties {
            let point = view
                .debug_bounds("project-properties-title")
                .unwrap()
                .center();
            view.simulate_click(point, gpui::Modifiers::default());
            view.run_until_parked();
        }
        let editor = |cx: &App| match key.project_code() {
            Some(field) => input(&project, field, cx),
            None => project.read(cx).draft.as_ref().unwrap().title.clone(),
        };
        let original = cx.read(|cx| editor(cx).read(cx).value().to_string());
        let check = |view: &mut VisualTestContext, edited: bool| {
            idle(view);
            view.update(|window, cx| {
                let buffer = editor(cx);
                let project = project.read(cx);
                let history = project.history().unwrap();
                let expected = if edited {
                    "; change"
                } else {
                    original.as_str()
                };
                let current = match key.project_code() {
                    Some(field) => canonical(project, field),
                    None => history.document().project().unwrap().view().title,
                };
                assert_eq!(current, expected, "{key:?}");
                assert_eq!(buffer.read(cx).text(), expected);
                assert!(buffer.focus_handle(cx).is_focused(window));
                assert!(!project.pending(cx));
                assert_eq!(history.position().len, 1);
                assert_eq!(history.dirty(), edited);
                assert_eq!(history.redo_label().is_some(), !edited);
            });
        };
        view.simulate_keystrokes(select_all);
        view.simulate_input("; change");
        check(&mut view, true);
        view.simulate_keystrokes(undo);
        check(&mut view, false);
        view.simulate_keystrokes(redo);
        check(&mut view, true);
        // A new local edit consumes the first Undo. The next one belongs
        // to the project and must survive a subsequent blur and timer.
        view.simulate_input("x");
        view.simulate_keystrokes(undo);
        view.simulate_keystrokes(redo);
        cx.read(|cx| {
            assert!(editor(cx).read(cx).value().contains('x'));
            assert!(project.read(cx).pending(cx));
        });
        view.simulate_keystrokes(undo);
        check(&mut view, true);
        view.simulate_keystrokes(undo);
        check(&mut view, false);
        view.update(|window, cx| window.blur(cx));
        idle(&mut view);
        cx.read(|cx| {
            let project = project.read(cx);
            assert!(!project.pending(cx));
            assert!(!project.history().unwrap().dirty());
            assert!(project.history().unwrap().redo_label().is_some());
        });
    }
}

#[gpui::test]
fn idle_code_publication_keeps_folds_and_respects_other_fields(cx: &mut TestAppContext) {
    use gpui_kit::component::input::FoldRange;
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    view.update(|window, _| window.activate_window());
    view.dispatch_action(crate::ShowGlobalOrchestra);
    view.run_until_parked();
    let orc = enter(
        &mut view,
        &project,
        GlobalOrchestra,
        "instr 5\n; body\nendin\n",
    );
    let fold = FoldRange::new(0, 2);
    view.update(|window, cx| {
        orc.update(cx, |e, cx| {
            e.set_cursor_position(Position::new(3, 0), window, cx);
            e.apply_highlighter_fold_candidates(vec![fold], cx);
            assert!(e.set_folded(0, true, cx));
        });
    });
    view.simulate_input("; next");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| orc.read(cx).display_map().folded_ranges().to_vec()),
        vec![fold]
    );
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(!project.read(cx).pending(cx));
        orc.update(cx, |e, cx| {
            e.apply_highlighter_fold_candidates(vec![fold], cx);
            assert_eq!(e.display_map().folded_ranges(), &[fold]);
        });
    });
    view.dispatch_action(crate::ShowGlobalScore);
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(
            input(&project, GlobalScore, cx)
                .focus_handle(cx)
                .is_focused(window)
        )
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    view.run_until_parked();
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(history.dirty());
        assert!(history.redo_label().is_none());
        assert!(canonical(project.read(cx), GlobalOrchestra).ends_with("; next"));
    });
}

#[gpui::test]
fn project_code_shortcuts_edit_three_fields_and_restore_the_savepoint(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    let initial = cx.read(|cx| {
        let project = project.read(cx);
        FIELDS.map(|(key, field, _, _)| {
            let shell = shell.read(cx);
            let tab = shell.pane_for(key, cx).unwrap();
            assert!(shell.area.read(cx).panel(tab.entity_id().into()).is_none());
            canonical(project, field).to_owned()
        })
    });
    for (key, field, selector, text) in FIELDS {
        view.simulate_keystrokes(key.shortcut().unwrap());
        view.run_until_parked();
        assert!(view.debug_bounds(selector).is_some());
        view.update(|window, cx| {
            assert_eq!(
                input(&project, field, cx).read(cx).line_height(),
                Some(gpui::px(16.))
            );
            assert!(
                input(&project, field, cx)
                    .focus_handle(cx)
                    .is_focused(window)
            )
        });
        let editor = cx.read(|cx| input(&project, field, cx));
        view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        view.simulate_input(text);
        view.run_until_parked();
        view.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        view.run_until_parked();
        view.update(|window, cx| {
            assert_eq!(input(&project, field, cx), editor);
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(canonical(project.read(cx), field), text);
            assert!(project.read(cx).history().unwrap().dirty());
        });
    }

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reloaded = ProjectEditor::open(dir.path().join("score.blue"), true);
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.pending(cx));
        assert!(!project.history().unwrap().dirty());
        let csd = project.csd().unwrap();
        assert!(csd.contains("f 21 0 1024 10 1"));
        assert!(csd.contains("giProjectGain init 0.125"));
        assert!(csd.contains("f 0 8"));
        for (_, field, _, text) in FIELDS {
            assert_eq!(canonical(project, field), text);
            assert_eq!(canonical(&reloaded, field), text);
        }
        assert_eq!(project.csd(), reloaded.csd());
    });

    for ((_, field, _, _), original) in FIELDS.iter().zip(&initial).rev() {
        cx.read(|cx| {
            assert_eq!(
                project.read(cx).history().unwrap().undo_label(),
                Some(field.label())
            );
        });
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(canonical(project.read(cx), *field), original);
            assert!(project.read(cx).history().unwrap().dirty());
        });
    }
    for _ in FIELDS {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let project = project.read(cx);
        for (_, field, _, text) in FIELDS {
            assert_eq!(canonical(project, field), text);
        }
        assert!(!project.history().unwrap().dirty());
    });
}

#[gpui::test]
fn invalid_project_code_retains_all_drafts_and_existing_redo(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    view.dispatch_action(crate::ShowTables);
    view.run_until_parked();
    let initial = cx.read(|cx| canonical(project.read(cx), Tables).to_owned());
    enter(&mut view, &project, Tables, "f 2 0 1024 10 1");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();

    let tables = enter(&mut view, &project, Tables, "f 9 0 1024 10 1");
    let score = enter(&mut view, &project, GlobalScore, "f 0 9\0");
    let title = view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |title, cx| {
            title.set_value("Unpublished title", window, cx)
        });
        title
    });
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("XML"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(canonical(project, Tables), initial);
        assert_eq!(tables.read(cx).text(), "f 9 0 1024 10 1");
        assert_eq!(score.read(cx).text(), "f 0 9\0");
        assert_eq!(title.read(cx).text(), "Unpublished title");
        let history = project.history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.redo_label(), Some("Edit Tables"));
    });

    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.pending(cx));
        assert_eq!(canonical(project, Tables), "f 2 0 1024 10 1");
    });
}

#[gpui::test]
fn floating_project_code_keeps_focus_and_scope_after_replay(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, SINE, true);
    let (_other, other_shell, mut other) = open_score(cx, SINE, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    let other_project = cx.read(|cx| editor_for(&other_shell, cx));
    main.dispatch_action(crate::ShowGlobalOrchestra);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::GlobalOrchestra, cx));
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    main.dispatch_action(crate::ShowGlobalOrchestra);
    main.run_until_parked();
    child.run_until_parked();
    child.update(|window, cx| {
        assert!(
            input(&project, GlobalOrchestra, cx)
                .focus_handle(cx)
                .is_focused(window)
        )
    });
    enter(&mut child, &project, GlobalOrchestra, "giGlobal init 21");
    child.dispatch_action(crate::ApplyProject);
    child.run_until_parked();
    let committed = cx.read(|cx| input(&project, GlobalOrchestra, cx));
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    child.run_until_parked();
    child.update(|window, cx| {
        let next = input(&project, GlobalOrchestra, cx);
        assert_ne!(next, committed);
        assert!(next.focus_handle(cx).is_focused(window));
        assert_ne!(
            canonical(project.read(cx), GlobalOrchestra),
            "giGlobal init 21"
        );
    });

    child.update(|window, _| window.activate_window());
    child.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-z"
    } else {
        "ctrl-shift-z"
    });
    child.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            canonical(project.read(cx), GlobalOrchestra),
            "giGlobal init 21"
        )
    });
    child.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    child.run_until_parked();
    other.dispatch_action(crate::ShowGlobalOrchestra);
    other.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            canonical(project.read(cx), GlobalOrchestra),
            canonical(other_project.read(cx), GlobalOrchestra)
        );
        assert!(!other_project.read(cx).history().unwrap().dirty());
        assert_eq!(shell.read(cx).frames.host(id).unwrap().0, host);
    });
}

#[gpui::test]
fn idle_orchestra_edit_keeps_open_completions(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/instrument-udos.blue");
    let xml = xml.replacen("</opcodeList>", "<udo><style>CLASSIC</style><opcodeName>ToneGate</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes></udo></opcodeList>", 1);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    view.update(|window, _| window.activate_window());
    view.dispatch_action(crate::ShowGlobalOrchestra);
    view.run_until_parked();
    let editor = cx.read(|cx| input(&project, GlobalOrchestra, cx));
    view.simulate_input("ToneGa");
    view.update(|window, cx| editor.update(cx, |e, cx| e.show_completions(window, cx)));
    view.run_until_parked();
    let second = cx.read(|cx| {
        editor.read(cx).completion_menu_state().items[1]
            .label
            .clone()
    });
    view.simulate_keystrokes("down");
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).pending(cx));
        assert!(editor.read(cx).completion_menu_state().open);
    });
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(editor.read(cx).value().contains(&second));
        assert!(project.read(cx).pending(cx));
        assert_eq!(project.read(cx).history().unwrap().position().len, 0);
    });
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).history().unwrap().position().len, 1);
        assert!(canonical(project.read(cx), GlobalOrchestra).contains(&second));
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("ToneGa");
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).completion_menu_state().open));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(canonical(project.read(cx), GlobalOrchestra), "ToneGa");
        assert_eq!(project.read(cx).history().unwrap().position().len, 2);
    });
}

#[gpui::test]
fn only_global_orchestra_completes_project_udos(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/instrument-udos.blue");
    let (_dir, shell, mut view) = open_score(cx, xml, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    view.dispatch_action(crate::ShowGlobalOrchestra);
    view.run_until_parked();
    enter(&mut view, &project, Tables, "; independent revision");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    let orchestra = view.update(|window, cx| {
        let editor = input(&project, GlobalOrchestra, cx);
        editor.update(cx, |editor, cx| {
            editor.set_cursor_position(Position::new(0, 0), window, cx);
            editor.show_completions(window, cx);
        });
        editor
    });
    view.run_until_parked();
    cx.read(|cx| {
        let menu = orchestra.read(cx).completion_menu_state();
        let udos = menu
            .items
            .iter()
            .filter(|item| {
                item.detail
                    .as_deref()
                    .is_some_and(|detail| detail.contains(" UDO"))
            })
            .collect::<Vec<_>>();
        let [udo] = udos.as_slice() else {
            panic!("expected one project definition among the completion rows")
        };
        assert_eq!(udo.label, "ToneGain");
        assert!(udo.detail.as_deref().unwrap().ends_with("Project UDO"));
        assert!(
            input(&project, Tables, cx)
                .read(cx)
                .lsp()
                .completion_provider
                .is_none()
        );
        assert!(menu.open);
    });
    // Undo a different editor while retaining the Global Orchestra input.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(input(&project, GlobalOrchestra, cx), orchestra);
        assert!(!orchestra.read(cx).completion_menu_state().open);
    });

    view.dispatch_action(crate::ShowGlobalScore);
    view.run_until_parked();
    let score = enter(&mut view, &project, GlobalScore, "Tone");
    view.update(|window, cx| {
        score.update(cx, |editor, cx| {
            assert!(editor.lsp().completion_provider.is_some());
            editor.set_cursor_position(Position::new(0, 4), window, cx);
            editor.show_completions(window, cx);
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let menu = score.read(cx).completion_menu_state();
        assert!(!menu.open);
        assert!(menu.items.is_empty());
    });
}

#[gpui::test]
fn focused_editor_evaluation_uses_the_ready_owner_and_never_applies_a_draft(
    cx: &mut TestAppContext,
) {
    use crate::engine::input::{Performer, Port};
    use blue_host::engine::EvaluationLanguage::{Orchestra, Score};
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| editor_for(&shell, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let port = Port::default();
    let _performer = Performer::new(port.clone());
    view.dispatch_action(crate::ShowGlobalOrchestra);
    view.run_until_parked();
    let draft = "; λ\ninstr 87\n kA init 1\nendin\n";
    let editor = enter(&mut view, &project, GlobalOrchestra, draft);
    view.update(|window, cx| {
        editor.focus_handle(cx).focus(window, cx);
        editor.update(cx, |state, cx| state.set_selected_range(17..17, cx));
    });
    let evaluate = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    view.simulate_keystrokes(evaluate);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(player.read(cx).messages().contains("Turn Project Audio on"));
        assert!(project.read(cx).pending(cx));
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    view.update(|window, cx| {
        player.update(cx, |p, _| p.set_test_input_port(Some(port.clone())));
        editor.focus_handle(cx).focus(window, cx);
    });
    view.simulate_keystrokes(evaluate);
    view.run_until_parked();
    assert_eq!(
        port.take_test_evaluation(),
        Some((Orchestra, "instr 87\n kA init 1\nendin".into()))
    );
    view.simulate_keystrokes("ctrl-enter");
    view.run_until_parked();
    enter(&mut view, &project, GlobalOrchestra, "; superseded");
    assert!(port.take_test_evaluation().is_none());
    view.dispatch_action(crate::ShowGlobalScore);
    view.run_until_parked();
    let before_score = cx.read(|cx| project.read(cx).document().unwrap().revision());
    let score = enter(&mut view, &project, GlobalScore, "i1 0 1\ni2 1 2");
    view.update(|window, cx| {
        score.focus_handle(cx).focus(window, cx);
        score.update(cx, |s, cx| s.set_selected_range(7..13, cx));
    });
    view.simulate_keystrokes(evaluate);
    view.run_until_parked();
    assert_eq!(port.take_test_evaluation(), Some((Score, "i2 1 2".into())));
    view.simulate_keystrokes(evaluate);
    view.run_until_parked();
    view.update(|window, cx| {
        use gpui::EntityInputHandler as _;
        score.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "試", None, window, cx)
        });
    });
    view.run_until_parked();
    assert!(port.take_test_evaluation().is_none());
    view.simulate_keystrokes(evaluate);
    view.run_until_parked();
    assert!(port.take_test_evaluation().is_none());
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(score.read(cx).is_composing());
        assert_eq!(
            project.read(cx).document().unwrap().revision(),
            before_score
        );
    });
}
