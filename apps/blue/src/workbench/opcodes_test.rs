//! End-to-end editor actions in actual Kit roots, including a detached pane.
mod conversion;
mod definitions;

use super::{PanelKey, Playback, ProjectEditor, Workbench, opcodes::OpcodePanel};
use crate::test_support::open_score;
use blue_data::project::ProjectOpcodeState;
use gpui_kit::{
    self as gpui, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, px, size,
};

const XML: &str = include_str!("../../../../rust/fixtures/project-udos.blue");
const BODY: &str = "kAdjusted = kLevel - kOffset\n\txout kAdjusted";
const COMMENT: &str = "Offset <&> λ\n  Keep the spacing.";

struct Workspace {
    dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    project: Entity<ProjectEditor>,
    panel: Entity<OpcodePanel>,
}

#[gpui::test]
fn rendered_udo_column_headers_use_headline(cx: &mut TestAppContext) {
    let probe = crate::style::probe::Probe::start();
    let (_workspace, _view) = Workspace::open(cx);
    for heading in ["Name", "Style", "Out Types", "In Types / Input Args"] {
        probe.assert_label(
            heading,
            crate::style::TextRole::Headline,
            gpui::rgb(crate::style::palette::BRIGHT).into(),
        );
    }
}

impl Workspace {
    fn open(cx: &mut TestAppContext) -> (Self, VisualTestContext) {
        let (dir, shell, mut view) = open_score(cx, XML, true);
        let (project, panel) = cx.read(|cx| {
            let s = shell.read(cx);
            let Playback::Project(project) = &s.playback else {
                panic!()
            };
            (project.clone(), s.opcodes.clone().unwrap())
        });
        assert!(view.debug_bounds("project-opcodes").is_none());
        view.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
        view.run_until_parked();
        assert!(view.debug_bounds("project-opcodes").is_some());
        assert!(cx.read(|cx| panel.read(cx).editor().is_none()));
        (
            Self {
                dir,
                shell,
                project,
                panel,
            },
            view,
        )
    }

    fn state(&self, cx: &TestAppContext) -> ProjectOpcodeState {
        cx.read(|cx| {
            self.project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .project_opcode_state()
                .unwrap()
        })
    }

    fn visible(&self, cx: &TestAppContext) -> String {
        cx.read(|cx| {
            self.panel
                .read(cx)
                .editor()
                .unwrap()
                .read(cx)
                .value()
                .to_string()
        })
    }

    fn edit(&self, view: &mut VisualTestContext, value: &'static str) {
        view.update(|window, cx| {
            let editor = self.panel.read(cx).editor().unwrap();
            editor.update(cx, |e, cx| {
                e.set_value(value, window, cx);
                e.focus(window, cx);
            });
        });
        view.run_until_parked();
        view.update(|_, cx| assert!(self.panel.read(cx).dirty(cx)));
    }
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let at = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn project_completion_shows_overloads_and_escape_closes_its_menu_first(cx: &mut TestAppContext) {
    use gpui_kit::component::input::Position;
    let (workspace, mut view) = Workspace::open(cx);
    click(&mut view, "opcode-row-0");
    workspace.edit(&mut view, "Adj");
    view.update(|window, cx| {
        workspace
            .panel
            .read(cx)
            .editor()
            .unwrap()
            .update(cx, |editor, cx| {
                editor.set_cursor_position(Position::new(0, 3), window, cx);
            });
    });
    view.simulate_keystrokes("ctrl-space");
    view.run_until_parked();
    cx.read(|cx| {
        let editor = workspace.panel.read(cx).editor().unwrap();
        let menu = editor.read(cx).completion_menu_state();
        assert!(menu.open);
        assert_eq!(menu.items.len(), 2);
        assert!(menu.items.iter().all(|item| item.label == "AdjustLevel"));
        assert_ne!(menu.items[0].detail, menu.items[1].detail);
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), "Adj");
    assert!(cx.read(|cx| workspace.panel.read(cx).dirty(cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| workspace.panel.read(cx).dirty(cx)));
}

#[gpui::test]
fn opcodes_switch_commits_both_buffers_once_and_history_follows_the_overload(
    cx: &mut TestAppContext,
) {
    let (workspace, mut view) = Workspace::open(cx);
    let initial = workspace.state(cx);
    click(&mut view, "opcode-row-1");
    assert_eq!(workspace.visible(cx), initial.opcodes[1].code);
    let preparing = view.update(|_, cx| {
        workspace
            .shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    workspace.edit(&mut view, BODY);
    click(&mut view, "opcode-comments-tab");
    assert_eq!(workspace.visible(cx), initial.opcodes[1].comments);
    workspace.edit(&mut view, COMMENT);
    assert_eq!(workspace.state(cx), initial);
    assert!(!preparing.load(std::sync::atomic::Ordering::Acquire));
    click(&mut view, "opcode-row-0");
    assert!(preparing.load(std::sync::atomic::Ordering::Acquire));
    let after = workspace.state(cx);
    assert_eq!(after.revision, initial.revision + 1);
    assert_eq!(after.opcodes[0], initial.opcodes[0]);
    assert_eq!(after.opcodes[1].id, initial.opcodes[1].id);
    assert_eq!(after.opcodes[1].code, BODY);
    assert_eq!(after.opcodes[1].comments, COMMENT);
    click(&mut view, "opcode-row-1");
    click(&mut view, "opcode-code-tab");
    assert_eq!(workspace.visible(cx), BODY);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes, initial.opcodes);
    assert_eq!(workspace.visible(cx), initial.opcodes[1].code);
    workspace.edit(&mut view, "do not overwrite redo");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), "do not overwrite redo");
    assert_eq!(workspace.state(cx).opcodes, initial.opcodes);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), initial.opcodes[1].code);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes, after.opcodes);
    assert_eq!(workspace.visible(cx), BODY);
}

fn type_definition(view: &mut VisualTestContext, panel: &Entity<OpcodePanel>, value: &str) {
    view.update(|window, cx| {
        window.activate_window();
        let editor = panel.read(cx).editor().unwrap();
        editor.update(cx, |e, cx| {
            e.focus(window, cx);
            e.set_selected_range(0..e.text().len(), cx);
        });
    });
    view.run_until_parked();
    view.simulate_input(value);
    view.run_until_parked();
}

fn pause_typing(view: &mut VisualTestContext) {
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
}

#[gpui::test]
fn idle_code_and_comments_keep_their_editors_and_undo_separately(cx: &mut TestAppContext) {
    let (w, mut view) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut view, "opcode-row-1");
    for (tab, text) in [("opcode-code-tab", BODY), ("opcode-comments-tab", COMMENT)] {
        click(&mut view, tab);
        let input = cx.read(|cx| w.panel.read(cx).editor().unwrap());
        type_definition(&mut view, &w.panel, text);
        assert!(cx.read(|cx| w.panel.read(cx).dirty(cx)));
        pause_typing(&mut view);
        view.update(|window, cx| {
            assert!(!w.panel.read(cx).dirty(cx));
            assert_eq!(w.panel.read(cx).editor().unwrap(), input);
            assert!(input.focus_handle(cx).is_focused(window));
        });
    }
    let after = w.state(cx);
    assert_eq!(after.revision, before.revision + 2);
    assert_eq!(after.opcodes[0], before.opcodes[0]);
    assert_eq!(after.opcodes[1].code, BODY);
    assert_eq!(after.opcodes[1].comments, COMMENT);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let code_only = w.state(cx);
    assert_eq!(code_only.opcodes[1].code, BODY);
    assert_eq!(code_only.opcodes[1].comments, before.opcodes[1].comments);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(w.state(cx).opcodes, before.opcodes);
}

#[gpui::test]
fn unfinished_code_settles_after_a_switch_to_comments_without_more_typing(cx: &mut TestAppContext) {
    let (w, mut view) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut view, "opcode-row-1");
    type_definition(&mut view, &w.panel, BODY);
    click(&mut view, "opcode-comments-tab");
    assert_eq!(w.state(cx), before);
    pause_typing(&mut view);
    let after = w.state(cx);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.opcodes[1].code, BODY);
    assert_eq!(after.opcodes[1].comments, before.opcodes[1].comments);
    assert!(!cx.read(|cx| w.panel.read(cx).dirty(cx)));
    click(&mut view, "opcode-code-tab");
    assert_eq!(w.visible(cx), BODY);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(w.state(cx).opcodes, before.opcodes);
}

#[gpui::test]
fn idle_instrument_comments_do_not_change_the_project_definition(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../rust/fixtures/instrument-udos.blue");
    let (_dir, shell, mut view) = open_score(cx, xml, true);
    view.simulate_keystrokes(PanelKey::Orchestra.shortcut().unwrap());
    view.run_until_parked();
    click(&mut view, "orchestra-tab-udo");
    click(&mut view, "opcode-row-0");
    click(&mut view, "opcode-comments-tab");
    let (panel, project) = cx.read(|cx| {
        let s = shell.read(cx);
        let Playback::Project(p) = &s.playback else {
            panic!()
        };
        (
            s.orchestra.as_ref().unwrap().read(cx).opcodes.clone(),
            p.clone(),
        )
    });
    type_definition(&mut view, &panel, COMMENT);
    pause_typing(&mut view);
    cx.read(|cx| {
        let p = project.read(cx);
        let document = p.history().unwrap().document();
        let target = p.selected_instrument().unwrap();
        assert_eq!(
            document.instrument_opcode_state(target).unwrap().opcodes[0].comments,
            COMMENT
        );
        assert_ne!(
            document.project_opcode_state().unwrap().opcodes[0].comments,
            COMMENT
        );
        assert!(!panel.read(cx).dirty(cx));
    });
}

#[gpui::test]
fn idle_udo_rejects_oversize_without_a_reset_prompt_or_losing_the_draft(cx: &mut TestAppContext) {
    let (w, mut view) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut view, "opcode-row-0");
    click(&mut view, "opcode-comments-tab");
    view.update(|_, cx| w.project.update(cx, |p, _| p.set_test_history_limit(256)));
    let text = "unchanged history ".repeat(100);
    type_definition(&mut view, &w.panel, &text);
    pause_typing(&mut view);
    assert!(!cx.has_pending_prompt());
    assert_eq!(w.visible(cx), text);
    assert_eq!(w.state(cx), before);
    assert!(cx.read(|cx| w.panel.read(cx).dirty(cx)));
}

#[gpui::test]
fn opcodes_floating_save_reopens_only_the_selected_definition(cx: &mut TestAppContext) {
    let (workspace, mut main) = Workspace::open(cx);
    let before = workspace.state(cx);
    click(&mut main, "opcode-row-1");
    let id = main.update(|window, cx| {
        workspace.shell.update(cx, |owner, cx| {
            let id = owner
                .pane_for(PanelKey::Opcodes, cx)
                .unwrap()
                .entity_id()
                .into();
            owner.float_panels(id, false, window, cx);
            id
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| workspace.shell.read(cx).frames.host(id).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    frame.simulate_resize(size(px(900.), px(650.)));
    frame.run_until_parked();
    click(&mut frame, "opcode-comments-tab");
    workspace.edit(&mut frame, COMMENT);
    main.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
    main.run_until_parked();
    assert!(main.debug_bounds("project-opcodes").is_none());
    frame.dispatch_action(crate::SaveProject);
    frame.run_until_parked();
    frame.update(|window, cx| {
        let panel = workspace.panel.read(cx);
        assert!(!panel.dirty(cx));
        assert!(panel.editor().unwrap().focus_handle(cx).is_focused(window));
        let history = workspace.project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Edit Project UDO"));
        assert!(!history.dirty());
    });
    let after = workspace.state(cx);
    assert_eq!(after.revision, 1);
    assert_eq!(after.opcodes[0], before.opcodes[0]);
    assert_eq!(after.opcodes[1].code, before.opcodes[1].code);
    let opened = ProjectEditor::open(workspace.dir.path().join("score.blue"), true);
    let rows = opened
        .history()
        .unwrap()
        .document()
        .project_opcode_state()
        .unwrap()
        .opcodes;
    assert_eq!(rows[0].comments, before.opcodes[0].comments);
    assert_eq!(rows[1].comments, COMMENT);
    frame.dispatch_action(crate::UndoProject);
    frame.run_until_parked();
    assert_eq!(workspace.visible(cx), before.opcodes[1].comments);
    assert!(cx.read(|cx| workspace.project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn opcodes_stale_editor_cannot_dirty_a_new_selection_at_constrained_zoom(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    let original = workspace.state(cx);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..2 {
        view.dispatch_action(crate::zoom::ZoomIn);
        view.run_until_parked();
    }
    assert_eq!(cx.read(crate::zoom::percent), 120);
    click(&mut view, "opcode-row-0");
    let obsolete = cx.read(|cx| workspace.panel.read(cx).editor().unwrap());
    click(&mut view, "opcode-row-1");
    let bounds = view.debug_bounds("opcode-code-editor").unwrap();
    let panel = view.debug_bounds("project-opcodes").unwrap();
    assert!(
        bounds.size.height > px(0.) && bounds.top() < panel.bottom(),
        "{bounds:?} in {panel:?}"
    );
    view.update(|window, cx| {
        obsolete.update(cx, |e, cx| e.set_value("late input", window, cx));
    });
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), original.opcodes[1].code);
    assert!(!cx.read(|cx| workspace.panel.read(cx).dirty(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx), original);
}

#[gpui::test]
fn opcode_projection_skips_title_edits_but_keeps_the_current_revision(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    click(&mut view, "opcode-row-1");
    let epoch = || cx.read(|cx| workspace.panel.read(cx).projection_epoch());
    let before = epoch();
    view.update(|window, cx| {
        let title = workspace
            .project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .title
            .clone();
        title.update(cx, |input, cx| input.set_value("New title", window, cx));
    });
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    let changed = workspace.state(cx);
    assert_eq!(changed.revision, 1);
    assert_eq!(epoch(), before);
    workspace.edit(&mut view, BODY);
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes[1].code, BODY);
    assert_eq!(epoch(), before + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), changed.opcodes[1].code);
    assert_eq!(epoch(), before + 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).revision, 4);
    assert_eq!(epoch(), before + 2);
}

#[gpui::test]
fn opcodes_empty_project_has_no_phantom_editor(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, crate::test_support::SINE, true);
    view.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
    view.run_until_parked();
    assert!(view.debug_bounds("project-opcodes").is_some());
    assert!(view.debug_bounds("opcode-row-0").is_none());
    assert!(cx.read(|cx| {
        let panel = shell.read(cx).opcodes.as_ref().unwrap().read(cx);
        panel.editor().is_none() && !panel.dirty(cx)
    }));
}

#[gpui::test]
fn opcodes_preedit_blocks_selection_save_and_discard(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let (workspace, mut view) = Workspace::open(cx);
    let initial = workspace.state(cx);
    click(&mut view, "opcode-row-0");
    view.update(|window, cx| {
        let editor = workspace.panel.read(cx).editor().unwrap();
        editor.update(cx, |editor, cx| {
            editor.focus(window, cx);
            editor.replace_and_mark_text_in_range(None, "試", None, window, cx);
        });
        assert!(workspace.panel.read(cx).composing(cx));
        workspace.panel.update(cx, |panel, cx| {
            panel.request_select(&initial.opcodes[1].id, window, cx);
        });
    });
    view.run_until_parked();
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    assert_eq!(workspace.state(cx), initial);
    view.update(|window, cx| {
        assert_eq!(
            workspace.panel.read(cx).selected_key(),
            Some(initial.opcodes[0].id.as_str())
        );
        assert!(workspace.panel.read(cx).composing(cx));
        workspace.shell.update(cx, |owner, cx| {
            assert!(!owner.apply_project_command(super::Command::Discard, window, cx));
            assert!(!owner.apply_project_command(super::Command::Save, window, cx));
        });
    });
    assert_eq!(workspace.state(cx), initial);
    assert!(workspace.visible(cx).contains("試"));
}

#[gpui::test]
fn opcodes_and_details_drafts_remain_recoverable_on_rejected_save(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    let initial = workspace.state(cx);
    click(&mut view, "opcode-row-1");
    workspace.edit(&mut view, COMMENT);
    view.update(|window, cx| {
        let title = workspace
            .project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .title
            .clone();
        title.update(cx, |editor, cx| {
            editor.set_value("Pending title", window, cx)
        });
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(workspace.state(cx), initial);
    assert_eq!(workspace.visible(cx), COMMENT);
    assert!(cx.read(|cx| workspace.project.read(cx).pending(cx)));

    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| workspace.project.read(cx).pending(cx)));
    assert_eq!(workspace.visible(cx), COMMENT);
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), initial.opcodes[1].code);
    assert_eq!(workspace.state(cx), initial);
    assert!(!cx.read(|cx| workspace.shell.read(cx).opcode_draft(cx)));
}

#[gpui::test]
fn opcode_escape_collapses_extra_carets_before_discarding_text(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    let original = workspace.state(cx);
    click(&mut view, "opcode-row-1");
    click(&mut view, "opcode-comments-tab");
    workspace.edit(&mut view, COMMENT);
    click(&mut view, "opcode-code-tab");
    workspace.edit(&mut view, BODY);
    let editor = cx.read(|cx| workspace.panel.read(cx).editor().unwrap());
    view.update(|_, cx| {
        editor.update(cx, |buffer, cx| {
            buffer.set_selections(vec![(0..0, false), (4..4, false)], cx)
        });
    });
    view.run_until_parked();
    assert_eq!(cx.read(|cx| editor.read(cx).selections().len()), 2);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| editor.read(cx).selections().len()), 1);
    assert_eq!(workspace.visible(cx), BODY);
    click(&mut view, "opcode-comments-tab");
    assert_eq!(workspace.visible(cx), COMMENT);
    view.update(|w, cx| {
        let comments = workspace.panel.read(cx).editor().unwrap();
        comments.update(cx, |buffer, cx| buffer.focus(w, cx));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), original.opcodes[1].comments);
    assert_eq!(workspace.state(cx), original);
    assert!(!cx.read(|cx| workspace.panel.read(cx).dirty(cx)));
}

#[gpui::test]
fn opcode_queued_selection_cannot_commit_newer_text_or_consume_redo(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    click(&mut view, "opcode-row-0");
    workspace.edit(&mut view, BODY);
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let before = workspace.state(cx);
    view.update(|window, cx| {
        workspace.panel.update(cx, |panel, cx| {
            assert!(panel.request_select(&before.opcodes[1].id, window, cx));
            let editor = panel.editor().unwrap();
            editor.update(cx, |editor, cx| {
                editor.set_value("late keystroke", window, cx)
            });
        });
    });
    view.run_until_parked();
    assert_eq!(workspace.visible(cx), "late keystroke");
    assert_eq!(workspace.state(cx), before);
    cx.read(|cx| {
        let panel = workspace.panel.read(cx);
        assert!(panel.dirty(cx));
        assert_eq!(panel.selected_key(), Some(before.opcodes[0].id.as_str()));
        assert_eq!(
            workspace.project.read(cx).history().unwrap().redo_label(),
            Some("Edit Project UDO")
        );
    });
}

#[gpui::test]
fn opcode_keyboard_scrolls_to_the_last_definition_without_touching_its_text(
    cx: &mut TestAppContext,
) {
    let extra = (0..60).map(|n| format!(
        "<udo><opcodeName>Identity{n}</opcodeName><outTypes>k</outTypes><inTypes>k</inTypes><codeBody>kIn xin&#13;\n\txout kIn</codeBody></udo>"
    )).collect::<String>();
    let xml = XML.replace("</opcodeList>", &format!("{extra}</opcodeList>"));
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
    view.run_until_parked();
    click(&mut view, "opcode-row-0");
    view.simulate_keystrokes("end");
    view.run_until_parked();
    let table = view.debug_bounds("opcode-table").unwrap();
    let last = view.debug_bounds("opcode-row-61").unwrap();
    assert!(table.contains(&last.center()), "{table:?} {last:?}");
    cx.read(|cx| {
        let panel = shell.read(cx).opcodes.as_ref().unwrap().read(cx);
        assert_eq!(
            panel.editor().unwrap().read(cx).value().as_ref(),
            "kIn xin\r\n\txout kIn"
        );
        assert!(!panel.dirty(cx));
    });
    view.simulate_keystrokes("home");
    view.run_until_parked();
    let first = view.debug_bounds("opcode-row-0").unwrap();
    assert!(table.contains(&first.center()));
}

#[gpui::test]
fn opcode_table_range_and_toggle_move_and_remove_one_history_step(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    view.simulate_resize(size(px(1200.), px(980.)));
    view.run_until_parked();
    let divider = view.debug_bounds("opcode-divider").unwrap().center();
    let expanded = divider + gpui::point(px(0.), px(150.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(divider, None, mods);
    view.simulate_mouse_down(divider, gpui::MouseButton::Left, mods);
    view.simulate_mouse_move(expanded, gpui::MouseButton::Left, mods);
    view.simulate_mouse_up(expanded, gpui::MouseButton::Left, mods);
    view.run_until_parked();
    click(&mut view, "opcode-add");
    click(&mut view, "opcode-add");
    let initial = workspace.state(cx);
    assert_eq!(initial.opcodes.len(), 4);
    view.simulate_keystrokes("home");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| workspace.panel.read(cx).selected_key().map(str::to_owned)),
        Some(initial.opcodes[0].id.clone())
    );
    let second = view.debug_bounds("opcode-row-1").unwrap().center();
    view.simulate_click(
        second,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    view.run_until_parked();
    assert!(cx.read(|cx| workspace.panel.read(cx).editor().is_none()));
    let toggle = Modifiers {
        platform: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Modifiers::default()
    };
    view.simulate_click(second, toggle);
    view.run_until_parked();
    view.simulate_click(second, toggle);
    view.run_until_parked();
    let open_menu = |view: &mut VisualTestContext, selector| {
        let point = view.debug_bounds(selector).unwrap().center();
        view.simulate_mouse_move(point, None, Modifiers::default());
        view.simulate_mouse_down(point, gpui::MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(point, gpui::MouseButton::Right, Modifiers::default());
        view.run_until_parked();
    };
    open_menu(&mut view, "opcode-row-0");
    assert!(view.debug_bounds("opcode-duplicate").is_none());
    click(&mut view, "opcode-move-down");
    let moved = workspace.state(cx);
    assert_eq!(
        moved.opcodes,
        [
            initial.opcodes[2].clone(),
            initial.opcodes[0].clone(),
            initial.opcodes[1].clone(),
            initial.opcodes[3].clone()
        ]
    );
    assert_eq!(moved.revision, initial.revision + 1);
    assert!(cx.read(|cx| workspace.panel.read(cx).editor().is_none()));

    let fourth = view.debug_bounds("opcode-row-3").unwrap().center();
    view.simulate_click(
        fourth,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    view.run_until_parked();
    assert!(cx.read(|cx| {
        workspace
            .panel
            .read(cx)
            .selected_rows()
            .contains(&moved.opcodes[1].id)
    }));
    view.simulate_click(fourth, toggle);
    view.run_until_parked();
    let third = view.debug_bounds("opcode-row-2").unwrap().center();
    view.simulate_click(third, toggle);
    view.run_until_parked();
    assert!(cx.read(|cx| workspace.panel.read(cx).editor().is_some()));
    view.simulate_click(third, toggle);
    view.run_until_parked();
    open_menu(&mut view, "opcode-row-1");
    click(&mut view, "opcode-remove");
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    let removed = workspace.state(cx);
    assert_eq!(
        removed.opcodes,
        [initial.opcodes[2].clone(), initial.opcodes[3].clone()]
    );
    assert_eq!(removed.revision, moved.revision + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes, moved.opcodes);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes, initial.opcodes);

    click(&mut view, "opcode-row-0");
    let copy = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    };
    let paste = if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    };
    view.simulate_keystrokes(copy);
    view.run_until_parked();
    let second = view.debug_bounds("opcode-row-1").unwrap().center();
    view.simulate_click(
        second,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    view.run_until_parked();
    view.simulate_keystrokes(paste);
    view.run_until_parked();
    let pasted = workspace.state(cx);
    assert_eq!(pasted.opcodes.len(), 5);
    assert_eq!(pasted.opcodes[3..], initial.opcodes[2..]);
    assert_ne!(pasted.opcodes[2].id, initial.opcodes[0].id);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();

    click(&mut view, "opcode-row-0");
    let second = view.debug_bounds("opcode-row-1").unwrap().center();
    view.simulate_click(
        second,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    view.run_until_parked();
    click(&mut view, "opcode-add");
    let added = workspace.state(cx);
    assert_eq!(added.opcodes.len(), 5);
    assert_eq!(added.opcodes[3..], initial.opcodes[2..]);
    assert!(added.opcodes[2].name.starts_with("newOpcode"));

    view.update(|window, cx| {
        use super::opcodes::OpcodeCommand;
        let definitions = added.opcodes[..2]
            .iter()
            .zip(["ImportedA", "ImportedB"])
            .map(|(row, name)| {
                let mut definition = blue_data::project::OpcodeDefinition::from(row);
                definition.name = name.into();
                definition
            })
            .collect();
        workspace.panel.update(cx, |panel, cx| {
            assert!(panel.request_command(
                OpcodeCommand::Insert {
                    after: None,
                    definitions
                },
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    let imported = workspace.state(cx);
    assert_eq!(imported.opcodes.len(), 7);
    cx.read(|cx| {
        let panel = workspace.panel.read(cx);
        assert!(panel.editor().is_none());
        assert!(
            imported.opcodes[5..]
                .iter()
                .all(|row| panel.selected_rows().contains(&row.id))
        );
    });
}

#[gpui::test]
fn csound_caret_help_uses_focused_project_udo_without_changing_the_draft(cx: &mut TestAppContext) {
    use gpui_kit::component::input::Position;

    let (workspace, mut view) = Workspace::open(cx);
    click(&mut view, "opcode-row-0");
    let before = workspace.state(cx);
    workspace.edit(&mut view, "if kA<AdjustLevel(kA) then");
    view.update(|window, cx| {
        workspace
            .panel
            .read(cx)
            .editor()
            .unwrap()
            .update(cx, |editor, cx| {
                editor.set_cursor_position(Position::new(0, 9), window, cx);
            });
    });
    view.simulate_keystrokes("f1");
    view.run_until_parked();
    cx.read(|cx| {
        let input = workspace.panel.read(cx).editor().unwrap();
        let hover = input.read(cx).hover_popover().unwrap();
        assert_eq!(hover.symbol_range, 6..17);
        let lsp_types::HoverContents::Markup(help) = &hover.hover.contents else {
            panic!("expected plain text help");
        };
        assert!(help.value.contains("AdjustLevel"));
        assert!(help.value.contains("Project UDO"));
    });
    view.simulate_keystrokes("right");
    view.run_until_parked();
    cx.read(|cx| {
        let input = workspace.panel.read(cx).editor().unwrap();
        assert!(input.read(cx).hover_popover().is_none());
        assert!(workspace.panel.read(cx).dirty(cx));
    });
    assert_eq!(workspace.visible(cx), "if kA<AdjustLevel(kA) then");
    assert_eq!(workspace.state(cx), before);
}

#[gpui::test]
fn a_blue_menu_row_reaches_the_udo_code_editor(cx: &mut TestAppContext) {
    let (workspace, mut view) = Workspace::open(cx);
    click(&mut view, "opcode-row-0");
    click(&mut view, "opcode-code-editor");
    crate::workbench::code_repository::tests::blue_row_round_trip(&mut view);
    let inserted = workspace.visible(cx);
    assert!(inserted.starts_with("<INSTR_ID>"));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(workspace.state(cx).opcodes[0].code, inserted);
}
