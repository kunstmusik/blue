//! Exercise real Kit roots and separate window dispatch on the GPUI test platform.
use super::{
    Playback, Workbench,
    locations::{locate, selected},
    registry::PanelKey,
};
use crate::{
    Input,
    project::ProjectEditor,
    test_support::{TARGETS, open, open_score},
};
use gpui_kit::AppContext as _;
use gpui_kit::{
    self as gpui, App, Entity, Focusable, TestAppContext, VisualTestContext,
    component::dock::PanelId,
};
use std::sync::atomic::Ordering;

fn panel(shell: &Entity<Workbench>, key: PanelKey, cx: &App) -> PanelId {
    shell.read(cx).pane_for(key, cx).unwrap().entity_id().into()
}

fn float(shell: &Entity<Workbench>, view: &mut VisualTestContext, id: PanelId, group: bool) {
    view.update(|w, cx| shell.update(cx, |s, cx| s.float_panels(id, group, w, cx)));
    view.run_until_parked();
}

fn detached(shell: &Entity<Workbench>, id: PanelId, cx: &TestAppContext) -> VisualTestContext {
    let h = cx.read(|cx| {
        let s = shell.read(cx);
        assert!(locate(s.area.read(cx), id).is_none());
        let (h, area) = s.frames.host(id).expect("expected a native frame");
        assert!(locate(area.read(cx), id).is_some());
        h
    });
    VisualTestContext::from_window(h, cx)
}

#[gpui::test]
fn group_returns_one_at_a_time_without_restarting_the_player(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    crate::test_support::open_editor_and_output(&mut main);
    let (editor, output, player) = cx.read(|cx| {
        (
            panel(&shell, PanelKey::ScoreEditor, cx),
            shell.read(cx).output,
            shell.read(cx).player.clone(),
        )
    });
    let token = main.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    float(&shell, &mut main, editor, true);
    let mut child = detached(&shell, editor, cx);
    child.simulate_keystrokes(PanelKey::Output.shortcut().unwrap());
    child.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        let (host, area) = s.frames.host(output).unwrap();
        assert_eq!(host, s.frames.host(editor).unwrap().0);
        assert!(selected(area.read(cx), output));
        assert_eq!(cx.windows().len(), 2);
    });
    main.update(|w, cx| shell.update(cx, |s, cx| s.dock_floating(output, false, w, cx)));
    main.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        assert!(s.frames.host(editor).is_some());
        assert!(s.frames.host(output).is_none());
        assert!(selected(s.area.read(cx), output));
    });
    main.update(|w, cx| shell.update(cx, |s, cx| s.dock_floating(editor, true, w, cx)));
    main.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        let a = locate(area, editor).unwrap();
        let b = locate(area, output).unwrap();
        assert_eq!(a.node, b.node);
        assert_eq!((a.index, b.index), (0, 1));
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(s.player, player);
        assert!(!token.load(Ordering::Acquire));
    });
}

#[gpui::test]
fn dock_remaining_member_reveals_it_even_if_original_active_already_returned(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    crate::test_support::open_editor_and_output(&mut main);
    let (editor, output) = cx.read(|cx| {
        (
            panel(&shell, PanelKey::ScoreEditor, cx),
            shell.read(cx).output,
        )
    });
    float(&shell, &mut main, editor, true);
    detached(&shell, output, cx);
    for (id, group) in [(editor, false), (output, true)] {
        main.update(|w, cx| shell.update(cx, |s, cx| s.dock_floating(id, group, w, cx)));
        main.run_until_parked();
        assert!(cx.read(|cx| selected(shell.read(cx).area.read(cx), id)));
    }
}

#[gpui::test]
fn minimized_and_floating_siblings_rejoin_the_same_right_split(cx: &mut TestAppContext) {
    use gpui::component::dock::DockPlacement;
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    crate::test_support::open_editor_and_output(&mut main);
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();
    let [editor, output, properties] = cx.read(|cx| {
        [
            PanelKey::ScoreEditor,
            PanelKey::Output,
            PanelKey::Properties,
        ]
        .map(|k| panel(&shell, k, cx))
    });
    main.update(|w, cx| {
        shell.update(cx, |s, cx| {
            s.move_panels(output, true, DockPlacement::Right, w, cx)
        })
    });
    main.run_until_parked();
    for first_rail in [true, false] {
        let minimize = |main: &mut VisualTestContext| {
            main.update(|w, cx| shell.update(cx, |s, cx| s.minimize(output, false, w, cx)));
            main.run_until_parked();
        };
        if first_rail {
            minimize(&mut main);
        }
        float(&shell, &mut main, editor, false);
        detached(&shell, editor, cx);
        if !first_rail {
            minimize(&mut main);
        }
        for rail in [first_rail, !first_rail] {
            main.update(|w, cx| {
                shell.update(cx, |s, cx| {
                    if rail {
                        s.show_panel(output, w, cx)
                    } else {
                        s.dock_floating(editor, false, w, cx)
                    }
                })
            });
            main.run_until_parked();
        }
        cx.read(|cx| {
            let area = shell.read(cx).area.read(cx);
            let a = locate(area, editor).unwrap();
            let b = locate(area, output).unwrap();
            assert_eq!(a.node, b.node);
            assert_ne!(a.node, locate(area, properties).unwrap().node);
            assert_eq!((a.index, b.index), (0, 1));
        });
    }
}

#[gpui::test]
fn detached_code_editor_routes_shortcuts_and_save_to_only_its_project(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let (other, _other_view) = open(cx, Input::from(ProjectEditor::untitled()));
    let (id, project) = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            unreachable!()
        };
        (panel(&shell, PanelKey::ScoreEditor, cx), p.clone())
    });
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    main.simulate_keystrokes(PanelKey::ScoreEditor.shortcut().unwrap());
    main.run_until_parked();
    assert!(child.debug_bounds("project-score").is_some());
    let draft = child.update(|w, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        assert!(draft.focus_handle(cx).is_focused(w));
        draft.update(cx, |e, cx| e.set_value("i1 0 2 831.12 0.2", w, cx));
        draft
    });
    child.run_until_parked();
    child.simulate_keystrokes(PanelKey::Orchestra.shortcut().unwrap());
    child.run_until_parked();
    cx.read(|cx| {
        assert!(selected(
            shell.read(cx).area.read(cx),
            panel(&shell, PanelKey::Orchestra, cx)
        ));
        assert!(
            locate(
                other.read(cx).area.read(cx),
                panel(&other, PanelKey::Orchestra, cx)
            )
            .is_none()
        );
        assert!(project.read(cx).pending(cx));
        assert_eq!(project.read(cx).draft.as_ref().unwrap().score, draft);
    });
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    assert!(
        std::fs::read_to_string(dir.path().join("score.blue"))
            .unwrap()
            .contains("831.12")
    );
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        assert!(!p.history().unwrap().dirty());
        assert_eq!(
            p.draft.as_ref().unwrap().score.read(cx).value().as_ref(),
            "i1 0 2 831.12 0.2"
        );
    });
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    child.dispatch_action(crate::RedoProject);
    child.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn child_close_reveals_the_same_draft_and_cancelled_parent_close_keeps_frames(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let draft = child.update(|w, cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            unreachable!()
        };
        let draft = p.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| e.set_value("unsaved draft", w, cx));
        draft
    });
    child.run_until_parked();
    main.dispatch_action(crate::CloseWindow);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    child.simulate_close();
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    main.update(|w, cx| {
        assert!(draft.focus_handle(cx).is_focused(w));
        assert_eq!(draft.read(cx).value().as_ref(), "unsaved draft");
    });
    float(&shell, &mut main, id, false);
    main.dispatch_action(crate::CloseWindow);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
}

#[gpui::test]
fn close_project_from_floating_code_keeps_other_project_and_honors_cancel(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let (other, _other_view) = open(cx, Input::from(ProjectEditor::untitled()));
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let (draft, other_window) = child.update(|w, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |editor, cx| {
            editor.set_value("", w, cx);
            editor.focus(w, cx);
        });
        (draft, other.read(cx).main_window)
    });
    child.run_until_parked();
    let close_project = if cfg!(target_os = "macos") {
        "cmd-shift-w"
    } else {
        "ctrl-shift-w"
    };
    child.simulate_keystrokes("[ ]");
    assert_eq!(cx.read(|cx| draft.read(cx).value().to_string()), "[]");
    child.simulate_keystrokes(close_project);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 3);
        assert_eq!(draft.read(cx).value().as_ref(), "[]");
    });
    child.simulate_keystrokes(close_project);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows()), vec![other_window]);
}

#[gpui::test]
fn detached_shortcuts_respect_the_owning_project_modal(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let modal = main.update(|window, cx| {
        let input = cx
            .new(|cx| gpui::component::input::InputState::new(window, cx).default_value("i1 0 1"));
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            use gpui::ParentElement;
            dialog
                .title("Unsaved snippet")
                .child(gpui::component::input::Input::new(&field))
        });
        input
    });
    let range = |cx: &App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.read(cx).transport().unwrap().patch.clone()
    };
    let before = cx.read(range);
    main.run_until_parked();
    let initial = cx.read(|cx| shell.read(cx).render_stop_request(cx).unwrap());
    child.simulate_keystrokes("f9");
    child.dispatch_action(crate::ToggleLoop);
    child.dispatch_action(crate::CloseProject);
    child.run_until_parked();
    assert!(!cx.has_pending_prompt());
    main.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert_eq!(modal.read(cx).value().as_ref(), "i1 0 1");
        assert_eq!(range(cx), before);
        assert!(shell.read(cx).render_stop_request(cx) == Some(initial));
        window.close_dialog(cx);
    });
    main.run_until_parked();
    child.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog.title("Draft")));
    main.dispatch_action(crate::CloseProject);
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

#[gpui::test]
fn detached_modal_survives_parent_discard_reply_and_child_close(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    child.update(|w, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| e.set_value("i1 0 1", w, cx));
    });
    child.run_until_parked();
    main.dispatch_action(crate::CloseWindow);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    child.update(|window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("Unsaved snippet"))
    });
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    main.dispatch_action(crate::CloseWindow);
    main.dispatch_action(crate::ResetLayout);
    child.dispatch_action(crate::CloseWindow);
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    child.update(|window, cx| assert!(window.has_active_dialog(cx)));
}

#[gpui::test]
fn render_stop_project_excludes_standalone_csd(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let (shell, _view) = open(
        cx,
        Input::Editor {
            name: "Standalone.csd".into(),
            text: String::new(),
            directory: None,
        },
    );
    cx.read(|cx| {
        assert!(shell.read(cx).can_toggle_playback(cx));
        assert!(shell.read(cx).render_stop_request(cx).is_none());
    });
}

#[gpui::test]
fn queued_f9_from_floating_code_cannot_replace_a_new_transport(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let (player, token) = child.update(|window, cx| {
        assert!(window.is_action_available(&crate::RenderStopProject, cx));
        assert!(window.dispatch_keystroke(gpui::Keystroke::parse("f9").unwrap(), cx));
        let player = shell.read(cx).player.clone();
        let pending = player.update(cx, |player, cx| {
            cx.notify();
            player.watch_edits()
        });
        (player, pending)
    });
    child.run_until_parked();
    assert!(cx.read(|cx| player.read(cx).preparing()));
    assert!(!token.load(Ordering::Acquire));
}

#[gpui::test]
fn save_keeps_the_caret_in_the_replaced_floating_score_buffer(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let project = child.update(|w, cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            unreachable!()
        };
        let p = p.clone();
        let draft = p.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| {
            e.set_value("i1 0 2 333 0.2", w, cx);
            e.focus(w, cx);
        });
        p
    });
    child.run_until_parked();
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    child.update(|w, cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        assert!(
            p.draft
                .as_ref()
                .unwrap()
                .score
                .focus_handle(cx)
                .is_focused(w)
        );
    });
    child.simulate_keystrokes("4");
    child.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
}

#[gpui::test]
fn replacing_a_retained_shell_retires_only_its_children(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    let output = cx.read(|cx| shell.read(cx).output);
    float(&shell, &mut main, output, false);
    detached(&shell, output, cx);
    main.update(|w, cx| {
        w.replace_root(cx, |w, cx| {
            let view = cx.new(|cx| crate::welcome::Welcome::new(w, cx));
            gpui::component::Root::new(view, w, cx)
        });
    });
    main.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        assert!(shell.read(cx).frames.host(output).is_none());
    });
}

#[gpui::test]
fn reading_the_workbench_in_a_child_cannot_redirect_score_selection(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let score = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, score, false);
    let mut child = detached(&shell, score, cx);
    child.update(|w, _| w.refresh());
    child.run_until_parked();
    let block = child.debug_bounds("timeline-block-0-0-1").unwrap();
    child.simulate_click(block.center(), gpui::Modifiers::default());
    child.run_until_parked();
    assert!(main.debug_bounds("score-properties-name").is_some());
    child.dispatch_action(crate::ShowProjectProperties);
    child.run_until_parked();
    assert!(main.debug_bounds("project-properties-title").is_some());
    assert!(child.debug_bounds("project-properties-title").is_none());
}

#[gpui::test]
fn layout_commands_cannot_orphan_a_child_selection_prompt(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let id = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let project = main.update(|w, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let project = project.clone();
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| e.set_value("keep my edit", w, cx));
        project
    });
    main.run_until_parked();
    super::docking_test::open_nested_timeline(&mut child);
    super::docking_test::click_first_phrase(&mut child);
    assert!(cx.has_pending_prompt());
    main.dispatch_action(crate::ResetLayout);
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    cx.simulate_prompt_answer("Cancel");
    child.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).prompt_active()));
    main.dispatch_action(crate::ResetLayout);
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
}

#[gpui::test]
fn floating_a_whole_editor_group_and_reset_reuses_each_pane(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowGenerated);
    main.run_until_parked();
    main.dispatch_action(crate::ShowScore);
    main.run_until_parked();
    let ids =
        cx.read(|cx| [PanelKey::Score, PanelKey::Generated].map(|key| panel(&shell, key, cx)));
    float(&shell, &mut main, ids[0], true);
    let mut child = detached(&shell, ids[0], cx);
    detached(&shell, ids[1], cx);
    let (project, revision, area) = cx.read(|cx| {
        let s = shell.read(cx);
        let Playback::Project(project) = &s.playback else {
            unreachable!()
        };
        (
            project.clone(),
            project.read(cx).editor_revision(),
            s.frames.host(ids[0]).unwrap().1,
        )
    });
    main.dispatch_action(crate::ShowGenerated);
    main.run_until_parked();
    for zoomed in [true, false] {
        child.dispatch_action(crate::ToggleGroupZoom);
        child.run_until_parked();
        cx.read(|cx| {
            assert_eq!(cx.windows().len(), 2);
            assert_eq!(area.read(cx).is_zoomed(), zoomed);
            assert!(!shell.read(cx).area.read(cx).is_zoomed());
            assert!(selected(area.read(cx), ids[1]));
            for id in ids {
                assert_eq!(shell.read(cx).frames.host(id).unwrap().1, area);
            }
        });
    }
    child.dispatch_action(crate::ResetLayout);
    main.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        assert_eq!(cx.windows().len(), 1);
        for id in ids {
            assert!(s.frames.host(id).is_none());
            assert!(!s.pane_by_id(id).unwrap().read(cx).floating);
        }
        assert!(locate(s.area.read(cx), ids[0]).is_some());
        assert!(locate(s.area.read(cx), ids[1]).is_none());
    });
    main.dispatch_action(crate::ShowGenerated);
    main.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).editor_revision(), revision);
        assert!(!project.read(cx).history().unwrap().dirty());
        assert!(selected(shell.read(cx).area.read(cx), ids[1]));
    });
}

#[gpui::test]
fn detached_save_as_owns_the_origin_draft_and_rejects_retired_replies(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    let (other_dir, other, _other_main) = open_score(cx, TARGETS, true);
    let owner = |s: &Entity<Workbench>| {
        cx.read(|cx| {
            let Playback::Project(p) = &s.read(cx).playback else {
                unreachable!()
            };
            p.clone()
        })
    };
    let project = owner(&shell);
    let peer = owner(&other);
    let before = cx.read(|cx| peer.read(cx).editor_revision());
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let text = "i1 0 2 333 0.2";
    let draft = child.update(|w, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| {
            e.set_value(text, w, cx);
            e.focus(w, cx);
        });
        draft
    });
    child.run_until_parked();
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.read(|cx| {
        assert!(shell.read(cx).picking);
        assert!(!other.read(cx).picking);
    });
    cx.simulate_new_path_selection(|_| None);
    child.run_until_parked();
    child.update(|w, cx| {
        assert!(!shell.read(cx).picking);
        assert!(!project.read(cx).prompt_active());
        assert!(project.read(cx).pending(cx));
        assert_eq!(draft.read(cx).value().as_ref(), text);
        assert!(draft.focus_handle(cx).is_focused(w));
    });
    child.dispatch_action(crate::CloseProject);
    child.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    child.run_until_parked();
    child.update(|w, cx| {
        assert_eq!(draft.read(cx).value().as_ref(), text);
        assert!(project.read(cx).pending(cx));
        assert!(draft.focus_handle(cx).is_focused(w));
    });
    let copy = dir.path().join("edited.blue");
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    refresh_detached(&mut child);
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    child.run_until_parked();
    assert!(!cx.has_pending_prompt(), "{:?}", cx.pending_prompt());
    assert!(std::fs::read_to_string(&copy).unwrap().contains(text));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        TARGETS
    );
    cx.read(|cx| {
        assert_eq!(project.read(cx).path(), Some(copy.as_path()));
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    main.update(|w, cx| {
        w.replace_root(cx, |w, cx| {
            let view = cx.new(|cx| crate::welcome::Welcome::new(w, cx));
            gpui::component::Root::new(view, w, cx)
        })
    });
    main.run_until_parked();
    let late = dir.path().join("late.blue");
    cx.simulate_new_path_selection(|_| Some(late.clone()));
    main.run_until_parked();
    assert!(!late.exists());
    cx.read(|cx| {
        assert!(shell.read(cx).frames.host(id).is_none());
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(project.read(cx).path(), Some(copy.as_path()));
        assert_eq!(peer.read(cx).editor_revision(), before);
        assert_eq!(
            peer.read(cx).path(),
            Some(other_dir.path().join("score.blue").as_path())
        );
        assert!(!peer.read(cx).pending(cx));
        assert!(!peer.read(cx).history().unwrap().dirty());
    });
}

// Render the child while a reply is pending so the last window reading
// the workbench is not necessarily the window that opened the prompt.
fn refresh_detached(child: &mut VisualTestContext) {
    child.update(|window, _| window.refresh());
    child.run_until_parked();
}

fn current_editor(view: &mut VisualTestContext) -> Entity<ProjectEditor> {
    view.update(|window, cx| {
        let root = window.root::<gpui::component::Root>().flatten().unwrap();
        let shell = crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .ok()
            .unwrap();
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    })
}

#[gpui::test]
fn detached_open_uses_the_original_picker_after_child_refresh(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    let initial = current_editor(&mut main);
    let score = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, score, false);
    let mut child = detached(&shell, score, cx);
    let path =
        blue_host::conventional_path(&dir.path().canonicalize().unwrap()).join("opened.blue");
    std::fs::write(&path, TARGETS).unwrap();
    child.dispatch_action(crate::OpenProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    refresh_detached(&mut child);
    let prior = cx.read(|cx| cx.windows());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    main.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), prior.len());
    cx.simulate_prompt_answer("Open in New Window");
    main.run_until_parked();
    let opened = cx.read(|cx| {
        let windows = cx.windows();
        assert_eq!(windows.len(), 3);
        assert!(!shell.read(cx).picking);
        windows.into_iter().find(|h| !prior.contains(h)).unwrap()
    });
    let loaded = current_editor(&mut VisualTestContext::from_window(opened, cx));
    assert_eq!(current_editor(&mut main), initial);
    assert_ne!(initial, loaded);
    cx.read(|cx| assert_eq!(loaded.read(cx).path(), Some(path.as_path())));
}

#[gpui::test]
fn detached_revert_reloads_the_main_project_after_child_refresh(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    let initial = current_editor(&mut main);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    child.update(|w, cx| {
        let draft = initial.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| {
            e.set_value("i1 0 1 610", w, cx);
            e.focus(w, cx);
        });
    });
    child.run_until_parked();
    for answer in ["Cancel", "Revert"] {
        child.dispatch_action(crate::RevertProject);
        child.run_until_parked();
        assert!(main.update(|w, _| w.has_active_prompt()));
        refresh_detached(&mut child);
        crate::prompt::answer_revert(&mut main, answer == "Revert");
        if answer == "Cancel" {
            assert_eq!(current_editor(&mut main), initial);
            assert!(cx.read(|cx| initial.read(cx).pending(cx)));
        }
    }
    let loaded = current_editor(&mut main);
    assert_ne!(initial, loaded);
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(
            loaded.read(cx).path(),
            Some(dir.path().join("score.blue").as_path())
        );
        assert!(!loaded.read(cx).pending(cx));
        assert!(!loaded.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn detached_save_as_cannot_publish_to_a_replacement_workbench(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    let initial = current_editor(&mut main);
    let score = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, score, false);
    let mut child = detached(&shell, score, cx);
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    refresh_detached(&mut child);
    main.update(|window, cx| {
        shell.update(cx, |s, cx| s.reset_frames(cx));
        crate::replace_project(ProjectEditor::untitled(), window, cx);
    });
    main.run_until_parked();
    let replacement = current_editor(&mut main);
    assert_ne!(initial, replacement);
    let late = dir.path().join("late.blue");
    cx.simulate_new_path_selection(|_| Some(late.clone()));
    main.run_until_parked();
    assert!(!late.exists());
    assert_eq!(current_editor(&mut main), replacement);
    cx.read(|cx| {
        assert!(!initial.read(cx).prompt_active());
        assert_eq!(
            initial.read(cx).path(),
            Some(dir.path().join("score.blue").as_path())
        );
        assert!(replacement.read(cx).path().is_none());
        assert!(!replacement.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn detached_save_as_releases_the_retained_project_when_the_window_is_gone(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, TARGETS, true);
    let project = current_editor(&mut main);
    let score = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, score, false);
    let mut child = detached(&shell, score, cx);
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    refresh_detached(&mut child);
    assert!(cx.read(|cx| project.read(cx).prompt_active()));
    main.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));

    let late = dir.path().join("late.blue");
    cx.simulate_new_path_selection(|_| Some(late.clone()));
    cx.run_until_parked();
    assert!(!late.exists());
    cx.read(|cx| {
        assert!(!shell.read(cx).picking);
        assert!(!project.read(cx).prompt_active());
        assert_eq!(
            project.read(cx).path(),
            Some(dir.path().join("score.blue").as_path())
        );
    });
}

#[gpui::test]
fn detached_revert_releases_the_retained_draft_after_owner_removal(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let project = current_editor(&mut main);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let text = "i1 0 1 610";
    child.update(|w, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| {
            e.set_value(text, w, cx);
            e.focus(w, cx);
        });
    });
    child.run_until_parked();
    child.dispatch_action(crate::RevertProject);
    child.run_until_parked();
    assert!(main.update(|w, _| w.has_active_prompt()));
    refresh_detached(&mut child);
    assert!(cx.read(|cx| project.read(cx).prompt_active()));
    main.update(|window, _| window.remove_window());
    cx.run_until_parked();
    drop(shell);
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(cx.windows().is_empty());
        let editor = project.read(cx);
        assert!(!editor.prompt_active());
        assert!(editor.pending(cx));
        assert_eq!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .as_ref(),
            text
        );
    });
}

#[gpui::test]
fn markers_keep_one_subscription_owner_across_reveal_float_and_close(cx: &mut TestAppContext) {
    let xml = crate::test_support::SINE.replacen("<score>",r#"<markersList><marker name="First" time="2"/><marker name="Second" time="4"/></markersList><score>"#,1);
    let (_dir, shell, mut main) = open_score(cx, &xml, true);
    let key = PanelKey::Markers;
    let shortcut = key.shortcut().unwrap();
    main.simulate_keystrokes(shortcut);
    main.run_until_parked();
    let (id, editor, focus) = cx.read(|cx| {
        let owner = shell.read(cx);
        let pane = owner.pane_for(key, cx).unwrap();
        (
            pane.entity_id().into(),
            owner.markers.as_ref().unwrap().downgrade(),
            Focusable::focus_handle(&pane, cx),
        )
    });
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    for _ in 0..2 {
        main.simulate_keystrokes(shortcut);
        child.run_until_parked();
        child.update(|win, cx| {
            assert!(focus.contains_focused(win, cx));
            assert_eq!(shell.read(cx).markers, editor.upgrade());
            assert_eq!(panel(&shell, key, cx), id);
            assert_eq!(cx.windows().len(), 2);
        });
    }
    let marker_state = |cx: &App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.read(cx).marker_state().unwrap().clone()
    };
    let before = cx.read(marker_state);
    let button = child.debug_bounds("markers-Del-0").unwrap().center();
    child.simulate_click(button, gpui::Modifiers::default());
    child.run_until_parked();
    let after = cx.read(marker_state);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.markers.len(), 1);
    assert_eq!(after.markers[0].name, "Second");
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    assert_eq!(cx.read(marker_state).markers, before.markers);
    main.update(|window, cx| shell.update(cx, |w, cx| w.dock_floating(id, false, window, cx)));
    main.run_until_parked();
    assert!(main.debug_bounds("markers-panel").is_some());
    assert!(cx.read(|cx| selected(shell.read(cx).area.read(cx), id)));
    main.update(|window, _| window.remove_window());
    cx.update(|_| drop(shell));
    cx.run_until_parked();
    assert!(editor.upgrade().is_none());
}

#[gpui::test]
fn project_navigation_wraps_across_main_windows_from_a_detached_panel(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let (second, mut middle) = open(cx, Input::from(ProjectEditor::untitled()));
    let (third, mut last) = open(cx, Input::from(ProjectEditor::untitled()));
    let score = cx.read(|cx| panel(&shell, PanelKey::Score, cx));
    float(&shell, &mut main, score, false);
    let mut child = detached(&shell, score, cx);
    let active = |expected: &Entity<Workbench>| {
        cx.read(|cx| assert_eq!(cx.active_window(), Some(expected.read(cx).main_window)))
    };
    child.dispatch_action(crate::PreviousProject);
    child.run_until_parked();
    active(&third);
    last.dispatch_action(crate::NextProject);
    last.run_until_parked();
    active(&shell);
    main.dispatch_action(crate::NextProject);
    main.run_until_parked();
    active(&second);
    middle.dispatch_action(crate::PreviousProject);
    middle.run_until_parked();
    active(&shell);
}

#[gpui::test]
fn detached_switch_releases_prompt_when_its_window_disappears(cx: &mut TestAppContext) {
    use crate::project::Target;
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    let project = current_editor(&mut main);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id = cx.read(|cx| panel(&shell, PanelKey::ScoreEditor, cx));
    float(&shell, &mut main, id, false);
    let mut child = detached(&shell, id, cx);
    let text = "i1 0 1 610";
    let target = child.update(|window, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| e.set_value(text, window, cx));
        project.update(cx, |p, cx| {
            let next = p
                .document()
                .unwrap()
                .score_targets()
                .into_iter()
                .find(|t| Some(t.id.as_str()) != p.selected_score())
                .unwrap();
            p.request_switch(Target::Score(next.id.clone()), window, cx);
            next.id
        })
    });
    child.run_until_parked();
    assert!(cx.has_pending_prompt());
    child.update(|window, _| window.remove_window());
    cx.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    main.update(|window, cx| {
        project.update(cx, |p, cx| {
            assert!(!p.prompt_active());
            assert!(p.pending(cx));
            assert_ne!(p.selected_score(), Some(target.as_str()));
            assert_eq!(
                p.draft.as_ref().unwrap().score.read(cx).value().as_ref(),
                text
            );
            p.request_switch(Target::Score(target.clone()), window, cx);
        })
    });
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Discard");
    main.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).selected_score(), Some(target.as_str()));
        assert!(!project.read(cx).pending(cx));
    });
}
