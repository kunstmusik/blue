mod selection;
use super::{Playback, Workbench};
use crate::project::{Command, ProjectEditor};
use blue_data::project::{ProjectDocument, ProjectOperation, StructureEdit};
use gpui_kit::{
    self as gpui, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext,
    component::dock::{DockPlacement, InsertTarget, PanelId},
    px, size,
};

use crate::test_support::TARGETS;
const FIRST: &str = "timeline-block-0-0-0";

fn setup(
    cx: &mut TestAppContext,
    xml: &str,
    edit: bool,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, view) = crate::test_support::open_score(cx, xml, edit);
    let preview = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    (dir, shell, preview, view)
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

// The two score phrases share a name. Navigate by their visible placements.
pub(super) fn open_nested_group(view: &mut VisualTestContext) {
    let position = view.debug_bounds("timeline-block-0-0-1").unwrap().center();
    let modifiers = Modifiers::default();
    view.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-back").is_some());
}

fn pick_nested_phrase(view: &mut VisualTestContext) {
    open_nested_group(view);
    click(view, FIRST);
}

fn assert_editor(view: &mut VisualTestContext, p: &Entity<ProjectEditor>, text: &str) {
    let bounds = view.debug_bounds("project-score").unwrap();
    assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    view.update(|window, cx| {
        let score = &p.read(cx).draft.as_ref().unwrap().score;
        assert_eq!(score.read(cx).value().as_ref(), text);
        assert!(score.focus_handle(cx).is_focused(window));
    });
}

#[gpui::test]
fn timeline_picks_replace_output(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    crate::test_support::open_editor_and_output(&mut view);
    cx.read(|cx| {
        let bottom = &shell.read(cx).groups[2].1;
        assert_eq!(bottom[0].read(cx).title, "Score Object Editor");
        assert_eq!(bottom[1].read(cx).title, "Output");
        assert_eq!(bottom[2].read(cx).title, "Mixer");
    });
    assert!(
        view.debug_bounds("project-score").unwrap().top()
            > view.debug_bounds(FIRST).unwrap().bottom()
    );
    for (nested, expected) in [(false, "i1 0 2 440 0.2"), (true, "i1 0 2 550 0.2")] {
        view.update(|window, cx| {
            shell.read(cx).area.clone().update(cx, |area, cx| {
                area.select_panel(shell.read(cx).output, window, cx)
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("project-score").is_none());
        if nested {
            open_nested_group(&mut view);
        }
        click(&mut view, FIRST);
        assert_editor(&mut view, &p, expected);
    }
}

#[gpui::test]
fn switching_commits_the_hidden_editor_and_reveals_the_new_phrase(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let area = cx.read(|cx| shell.read(cx).area.clone());
    let score = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| {
        score.update(cx, |editor, cx| editor.set_value("draft", window, cx));
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
    });
    view.run_until_parked();
    open_nested_group(&mut view);
    click(&mut view, FIRST);
    assert!(!cx.has_pending_prompt());
    cx.read(|cx| {
        assert_eq!(document(&p, cx).score_targets()[0].text, "draft");
        assert!(p.read(cx).history().unwrap().dirty());
    });
    assert!(cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Bottom)));
    assert_editor(&mut view, &p, "i1 0 2 550 0.2");
}

#[gpui::test]
fn timeline_pick_selects_moved_editor_without_opening_bottom(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    crate::test_support::open_editor_and_output(&mut view);
    view.update(|window, cx| {
        let shell = shell.read(cx);
        let panel = PanelId::from(shell.groups[2].1[0].entity_id());
        let timeline = PanelId::from(shell.groups[0].1[0].entity_id());
        shell.area.clone().update(cx, |area, cx| {
            let node = area
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(timeline)
                .unwrap();
            area.move_panel(
                panel,
                InsertTarget::Tabs {
                    node,
                    ix: None,
                    activate: false,
                },
                window,
                cx,
            );
            assert!(
                area.layout(DockPlacement::Center)
                    .unwrap()
                    .contains_panel(panel)
            );
            area.select_panel(timeline, window, cx);
            area.toggle_dock(DockPlacement::Bottom, window, cx);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("project-score").is_none());
    pick_nested_phrase(&mut view);
    assert_editor(&mut view, &p, "i1 0 2 550 0.2");
    assert!(!cx.read(|cx| {
        shell
            .read(cx)
            .area
            .read(cx)
            .is_dock_open(DockPlacement::Bottom)
    }));
}

fn assert_output_only(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|_, cx| {
        let bottom = &shell.read(cx).groups[2].1;
        assert_eq!(bottom.len(), 1);
        assert_eq!(bottom[0].read(cx).title, "Output");
    });
    assert!(view.debug_bounds("project-score").is_none());
}

#[gpui::test]
fn read_only_project_keeps_output_only(cx: &mut TestAppContext) {
    let (_dir, shell, _p, mut view) = setup(cx, TARGETS, false);
    assert_output_only(&shell, &mut view);
}

fn document<'a>(project: &'a Entity<ProjectEditor>, cx: &'a gpui::App) -> &'a ProjectDocument {
    project.read(cx).history().unwrap().document()
}

#[gpui::test]
fn layer_buttons_reconcile_generation_history_and_the_saved_file(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;
    let score = crate::test_support::UNTITLED.replace(
        "</soundLayer>",
        r#"</soundLayer>
        <soundLayer name="Bass">
          <soundObject type="blue.soundObject.GenericScore">
            <name>Bass</name>
            <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
            <subjectiveDuration type="BEATS"><csoundBeats>4</csoundBeats></subjectiveDuration>
            <score>i1 0 4 111.25</score>
          </soundObject>
        </soundLayer>"#,
    );
    let (dir, shell, project, mut view) = setup(cx, &score, true);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let prepare = |view: &mut VisualTestContext| {
        view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()))
    };
    let current = |cx: &gpui::App| project.read(cx).csd().unwrap();
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();
    let before = cx.read(current);
    assert!(before.contains("293.66") && before.contains("111.25"));
    let draft = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    let layers = cx.read(|cx| document(&project, cx).keyed_score_timeline());
    let token = prepare(&mut view);
    click(&mut view, "timeline-mute-0-0");
    assert!(token.load(Ordering::Acquire));
    let muted = cx.read(current);
    assert!(!muted.contains("293.66") && muted.contains("111.25"));
    assert!(cx.read(dirty));
    cx.read(|cx| {
        let next = document(&project, cx).keyed_score_timeline();
        assert!(next[0].layers[0].muted);
        assert_eq!(next[0].layers[0].key, layers[0].layers[0].key);
        assert_eq!(next[0].layers[0].objects, layers[0].layers[0].objects);
        assert_eq!(project.read(cx).draft.as_ref().unwrap().score, draft);
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.csd().unwrap(), muted);
    assert!(
        reopened
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .muted
    );
    let undo = prepare(&mut view);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(undo.load(Ordering::Acquire));
    assert!(cx.read(dirty));
    assert_eq!(cx.read(current), before);
    assert_eq!(
        cx.read(|cx| document(&project, cx).keyed_score_timeline()),
        layers
    );
    let redo = prepare(&mut view);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(redo.load(Ordering::Acquire));
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(current), muted);
    click(&mut view, "timeline-mute-0-0");
    click(&mut view, "timeline-solo-0-1");
    assert_eq!(cx.read(current), muted);
    view.update(|window, cx| {
        draft.update(cx, |e, cx| e.set_value("unsaved", window, cx));
    });
    view.run_until_parked();
    let revision = cx.read(|cx| document(&project, cx).revision());
    click(&mut view, "timeline-solo-0-1");
    cx.read(|cx| {
        assert_eq!(document(&project, cx).revision(), revision);
        assert_eq!(draft.read(cx).value().as_ref(), "unsaved");
        assert!(project.read(cx).pending(cx));
    });
}

fn structure(
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
    edit: StructureEdit,
    label: &'static str,
    view: &mut VisualTestContext,
) {
    view.update(|window, cx| {
        let operation = ProjectOperation::Structure(document(project, cx).structure_patch(edit));
        shell.update(cx, |shell, cx| {
            shell.project_command(Command::Operation(Box::new(operation), label), window, cx);
        });
    });
    view.run_until_parked();
}

fn history_command(shell: &Entity<Workbench>, command: Command<'_>, view: &mut VisualTestContext) {
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.project_command(command, window, cx));
    });
    view.run_until_parked();
}

#[gpui::test]
fn first_phrase_reveals_editor_and_last_removal_reuses_its_panel(cx: &mut TestAppContext) {
    let mut xml = TARGETS.to_owned();
    xml.replace_range(
        xml.find("<soundLayer ").unwrap()
            ..xml.rfind("</soundLayer>").unwrap() + "</soundLayer>".len(),
        "<soundLayer/>",
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml, true);
    let (panel, layer, empty) = cx.read(|cx| {
        let document = document(&project, cx);
        assert!(document.score_targets().is_empty());
        (
            shell
                .read(cx)
                .project_panels
                .as_ref()
                .unwrap()
                .score_editor
                .as_ref()
                .unwrap()
                .id,
            document.editable_score_layers()[0].id.clone(),
            project.read(cx).draft.as_ref().unwrap().score.clone(),
        )
    });
    // No text is selected at startup. The first explicit reveal opens the
    // retained empty editor before we hide it and create a phrase.
    assert!(view.debug_bounds("project-score-empty").is_none());
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    assert!(view.debug_bounds("project-score-empty").is_some());
    view.update(|window, cx| {
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx);
        });
    });
    view.run_until_parked();
    structure(
        &shell,
        &project,
        StructureEdit::Create { layer, start: 0.0 },
        "Add GenericScore",
        &mut view,
    );
    let first = cx.read(|cx| {
        let project_state = project.read(cx);
        let first = document(&project, cx).score_targets().remove(0);
        assert_eq!(project_state.selected_score(), Some(first.id.as_str()));
        assert_ne!(project_state.draft.as_ref().unwrap().score, empty);
        assert_eq!(
            project_state.history().unwrap().undo_label(),
            Some("Add GenericScore")
        );
        first
    });
    assert_editor(&mut view, &project, &first.text);

    history_command(&shell, Command::Undo, &mut view);
    cx.read(|cx| {
        assert!(project.read(cx).selected_score().is_none());
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    assert!(view.debug_bounds("project-score-empty").is_some());

    history_command(&shell, Command::Redo, &mut view);
    assert_editor(&mut view, &project, &first.text);
    cx.read(|cx| assert_eq!(project.read(cx).selected_score(), Some(first.id.as_str())));

    structure(
        &shell,
        &project,
        StructureEdit::Delete {
            target: first.id.clone(),
        },
        "Delete GenericScore",
        &mut view,
    );
    assert!(view.debug_bounds("project-score-empty").is_some());
    history_command(&shell, Command::Undo, &mut view);
    assert_editor(&mut view, &project, &first.text);
    cx.read(|cx| {
        assert_eq!(project.read(cx).selected_score(), Some(first.id.as_str()));
        assert_eq!(
            shell
                .read(cx)
                .project_panels
                .as_ref()
                .unwrap()
                .score_editor
                .as_ref()
                .map(|e| e.id),
            Some(panel)
        );
    });
    history_command(&shell, Command::Redo, &mut view);
    assert!(view.debug_bounds("project-score-empty").is_some());
}

#[gpui::test]
fn removing_another_phrase_keeps_the_selected_nested_editor(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS, true);
    let targets = cx.read(|cx| document(&project, cx).score_targets());
    pick_nested_phrase(&mut view);
    assert_editor(&mut view, &project, &targets[1].text);
    let editor = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    structure(
        &shell,
        &project,
        StructureEdit::Delete {
            target: targets[0].id.clone(),
        },
        "Delete GenericScore",
        &mut view,
    );
    assert_editor(&mut view, &project, &targets[1].text);
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).selected_score(),
            Some(targets[1].id.as_str())
        );
        assert_eq!(project.read(cx).draft.as_ref().unwrap().score, editor);
        assert!(project.read(cx).history().unwrap().dirty());
    });

    history_command(&shell, Command::Undo, &mut view);
    assert_editor(&mut view, &project, &targets[0].text);
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).selected_score(),
            Some(targets[0].id.as_str())
        );
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    let removed = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    history_command(&shell, Command::Redo, &mut view);
    assert_editor(&mut view, &project, &targets[1].text);
    view.update(|window, cx| {
        removed.update(cx, |editor, cx| editor.set_value("stale draft", window, cx));
        assert_eq!(
            project.read(cx).selected_score(),
            Some(targets[1].id.as_str())
        );
        assert!(!project.read(cx).pending(cx));
        assert_eq!(
            document(&project, cx).score_targets()[0].text,
            targets[1].text
        );
    });
}

#[gpui::test]
fn prepared_duplicate_and_stale_selection_cannot_replace_a_newer_edit(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS, true);
    let original = cx.read(|cx| document(&project, cx).score_targets().remove(0));
    let duplicate = || StructureEdit::Duplicate {
        target: original.id.clone(),
    };
    let score = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| {
        score.update(cx, |editor, cx| {
            editor.set_value("i1 0 2 660 0.2", window, cx)
        });
    });
    structure(
        &shell,
        &project,
        duplicate(),
        "Duplicate GenericScore",
        &mut view,
    );
    assert_editor_text_is_uncommitted(cx, &project, &original.id, &original.text);
    view.update(|window, cx| {
        let next = document(&project, cx).score_targets()[1].id.clone();
        project.update(cx, |p, cx| {
            p.request_switch(crate::project::Target::Score(next), window, cx)
        });
        // The selection event has not reached Workbench yet.
        score.update(cx, |editor, cx| {
            editor.set_value("i1 0 2 770 0.2", window, cx)
        });
    });
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_editor_text_is_uncommitted(cx, &project, &original.id, &original.text);

    history_command(&shell, Command::Discard, &mut view);
    structure(
        &shell,
        &project,
        duplicate(),
        "Duplicate GenericScore",
        &mut view,
    );
    assert_editor(&mut view, &project, &original.text);
    let copy = cx.read(|cx| {
        let target = project.read(cx).selected_score().unwrap().to_owned();
        assert_ne!(target, original.id);
        assert_eq!(document(&project, cx).score_targets().len(), 3);
        target
    });
    view.update(|window, cx| {
        let new_editor = project.read(cx).draft.as_ref().unwrap().score.clone();
        new_editor.update(cx, |editor, cx| {
            editor.set_value("i1 0 2 880 0.2", window, cx)
        });
    });
    history_command(&shell, Command::Apply, &mut view);
    cx.read(|cx| {
        let targets = document(&project, cx).score_targets();
        assert_eq!(targets[0].id, original.id);
        assert_eq!(targets[0].text, original.text);
        assert_eq!(
            targets
                .iter()
                .find(|target| target.id == copy)
                .unwrap()
                .text,
            "i1 0 2 880 0.2"
        );
    });
}

fn assert_editor_text_is_uncommitted(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    id: &str,
    original: &str,
) {
    cx.read(|cx| {
        assert_eq!(project.read(cx).selected_score(), Some(id));
        assert!(project.read(cx).pending(cx));
        assert!(!project.read(cx).history().unwrap().dirty());
        let targets = document(project, cx).score_targets();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].text, original);
    });
}

#[gpui::test]
fn typing_a_phrase_groups_history_without_replacing_the_editor(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (_dir, shell, project, mut view) = setup(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let editor = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    let before = view.update(|window, cx| {
        editor.update(cx, |e, cx| {
            e.focus(window, cx);
            e.set_selected_range(7..10, cx);
        });
        project.read(cx).generation_revision()
    });
    for digit in ["6", "6", "0"] {
        view.simulate_input(digit);
        view.run_until_parked();
        view.executor().advance_clock(Duration::from_millis(200));
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(project.read(cx).generation_revision(), before);
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    }
    view.executor().advance_clock(Duration::from_millis(350));
    view.run_until_parked();
    view.update(|window, cx| {
        let state = project.read(cx);
        assert_eq!(state.draft.as_ref().unwrap().score, editor);
        assert!(editor.focus_handle(cx).is_focused(window));
        assert_eq!(editor.read(cx).selections(), vec![(10..10, false)]);
        assert!(!state.pending(cx));
        assert_eq!(
            document(&project, cx).score_targets()[0].text,
            "i1 0 2 660 0.2"
        );
        assert!(state.history().unwrap().dirty());
        assert!(state.generation_revision() > before);
    });
    history_command(&shell, Command::Undo, &mut view);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    history_command(&shell, Command::Redo, &mut view);
    assert_editor(&mut view, &project, "i1 0 2 660 0.2");
}

#[gpui::test]
fn project_undo_before_idle_keeps_the_redo_branch_and_invalidates_the_timer(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, project, mut view) = setup(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.update(|window, cx| {
        let editor = project.read(cx).draft.as_ref().unwrap().score.clone();
        editor.update(cx, |e, cx| {
            e.focus(window, cx);
            e.set_selected_range(7..10, cx);
        });
    });
    view.simulate_input("880");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.redo_label().is_some());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_editor(&mut view, &project, "i1 0 2 880 0.2");
}

#[gpui::test]
fn undo_never_requests_or_uses_permission_to_clear_history(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS, true);
    let edit = |view: &mut VisualTestContext, text: &str| {
        view.update(|window, cx| {
            let editor = project.read(cx).draft.as_ref().unwrap().score.clone();
            editor.update(cx, |e, cx| e.set_value(text.to_owned(), window, cx));
        });
        view.run_until_parked();
    };
    for phrase in ["i1 0 2 660 0.2", "i1 0 2 880 0.2"] {
        edit(&mut view, phrase);
        history_command(&shell, Command::Apply, &mut view);
    }
    history_command(&shell, Command::Undo, &mut view);
    view.update(|_, cx| project.update(cx, |p, _| p.set_test_history_limit(256)));
    let before = cx.read(|cx| project.read(cx).history().unwrap().position());
    assert_eq!((before.cursor, before.len), (1, 2));
    let phrase = format!("i1 0 2 770 0.2 ; {}", "notes ".repeat(1024));
    edit(&mut view, &phrase);

    for allow_play in [false, true] {
        if allow_play {
            view.dispatch_action(crate::ToggleCsd);
            view.run_until_parked();
            assert!(
                cx.pending_prompt()
                    .unwrap()
                    .0
                    .contains("reset undo history")
            );
            cx.simulate_prompt_answer("Allow Once");
            view.run_until_parked();
        }
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        let (title, detail) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Project Warning");
        assert!(detail.contains("exceeds this project's undo limit"));
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        cx.read(|cx| {
            let state = project.read(cx);
            assert!(state.pending(cx));
            assert_eq!(
                state.draft.as_ref().unwrap().score.read(cx).text(),
                phrase.as_str()
            );
            assert!(state.history().unwrap().position() == before);
            assert_eq!(
                document(&project, cx).score_targets()[0].text,
                "i1 0 2 660 0.2"
            );
            assert!(!shell.read(cx).player.read(cx).active());
        });
    }
}

#[gpui::test]
fn score_columns_and_selection_survive_commit_save_and_layout_changes(cx: &mut TestAppContext) {
    let (dir, shell, p, mut view) = setup(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let score = |cx: &gpui::App| p.read(cx).draft.as_ref().unwrap().score.clone();
    let original = cx.read(score);
    let line = format!("i1 0 2 330 0.2 ; {}\n; second line", "notes ".repeat(60));
    view.update(|window, cx| {
        original.update(cx, |e, cx| {
            e.set_value(line.clone(), window, cx);
            e.set_selected_range(7..10, cx);
            e.focus(window, cx);
        });
    });
    view.run_until_parked();
    let verify = |cx: &gpui::App| {
        let editor = score(cx);
        let state = editor.read(cx);
        assert_eq!(state.language_name().as_ref(), "csound");
        assert_eq!(state.display_map().wrap_row_count(), 2);
        assert_eq!(state.value().as_ref(), line);
        assert_eq!(state.selections(), vec![(7..10, false)]);
    };
    cx.read(verify);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.update(|window, cx| shell.update(cx, |s, cx| s.layout(window, cx)));
    view.run_until_parked();
    assert!(view.debug_bounds("project-score").is_none());
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    assert_eq!(cx.read(score), original);
    cx.read(verify);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(verify);
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        saved.history().unwrap().document().score_targets()[0].text,
        line
    );
    cx.read(|cx| assert!(!p.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| score(cx).read(cx).value()).as_ref(),
        "i1 0 2 440 0.2"
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(score(cx).read(cx).value().as_ref(), line);
        assert!(!p.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn identical_score_text_has_independent_editors(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, &TARGETS.replace("550", "440"), true);
    let score = |cx: &gpui::App| p.read(cx).draft.as_ref().unwrap().score.clone();
    let initial = cx.read(score);
    pick_nested_phrase(&mut view);
    let second = cx.read(score);
    assert_ne!(initial, second);
    view.update(|window, cx| {
        initial.update(cx, |e, cx| e.set_value("stale", window, cx));
        assert_eq!(second.read(cx).value().as_ref(), "i1 0 2 440 0.2");
        assert!(!p.read(cx).pending(cx));
    });
}

#[gpui::test]
fn score_caret_stays_in_view_when_the_dock_is_constrained(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, crate::test_support::UNTITLED, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let editor = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    let before = view.debug_bounds("project-score").unwrap();
    view.update(|window, cx| {
        editor.update(cx, |e, cx| {
            e.focus(window, cx);
            let end = e.value().len();
            e.set_selected_range(end..end, cx);
        });
    });
    view.run_until_parked();
    view.simulate_resize(size(px(780.), px(640.)));
    for step in 0..45 {
        if step == 19 {
            view.simulate_resize(size(px(480.), px(510.)));
        }
        if step == 20 {
            view.simulate_resize(size(px(780.), px(640.)));
        }
        if step < 20 {
            view.dispatch_action(crate::zoom::ZoomIn);
        } else {
            view.dispatch_action(crate::zoom::ZoomOut);
        }
        view.run_until_parked();
        let bounds = view.debug_bounds("project-score").unwrap();
        view.update(|window, cx| {
            let cursor = editor
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds();
            assert!(
                cursor.top() >= bounds.top().max(editor.read(cx).input_bounds().top()) - px(1.)
                    && cursor.bottom()
                        <= bounds.bottom().min(window.viewport_size().height) + px(1.)
                    && cursor.left()
                        >= editor.read(cx).input_bounds().left()
                            + editor.read(cx).line_number_width()
                            - px(1.)
                    && cursor.right() <= editor.read(cx).input_bounds().right() + px(1.),
                "zoom {:?} caret {cursor:?} beyond {bounds:?} input {:?} offset {:?}",
                window.rem_size(),
                editor.read(cx).input_bounds(),
                editor.read(cx).scroll_offset()
            );
        });
    }
    view.dispatch_action(crate::zoom::ActualSize);
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    assert_eq!(view.debug_bounds("project-score").unwrap(), before);
}

#[gpui::test]
fn picking_the_same_score_reveals_a_caret_resized_while_unfocused(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, crate::test_support::UNTITLED, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let editor = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    let end = view.update(|window, cx| {
        editor.update(cx, |e, cx| {
            e.set_value(
                format!(
                    "{}i1 0 4 440 ; {}",
                    "; previous\n".repeat(100),
                    "last note ".repeat(6)
                ),
                window,
                cx,
            );
            e.focus(window, cx);
            let end = e.value().len();
            e.set_selected_range(end..end, cx);
            end
        })
    });
    view.run_until_parked();
    view.dispatch_action(crate::ShowProjectProperties);
    view.run_until_parked();
    click(&mut view, "project-properties-title");
    view.update(|window, cx| assert!(!editor.focus_handle(cx).is_focused(window)));
    // Keep the same Score viewport at 200% where the menu is inside the window.
    let menu_height = crate::menus::ROW_REM * crate::style::BASE_REM * 2.;
    view.simulate_resize(size(px(780.), px(880. + menu_height)));
    for _ in 0..10 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    // The long phrase extends past the viewport at 200%. Pick its visible start.
    let block = view.debug_bounds(FIRST).unwrap();
    view.simulate_click(
        gpui::point(block.left() + px(30.), block.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    view.update(|window, cx| {
        // The initial press commits the draft and retires its input history.
        // Selection and focus must follow the live editor for the same phrase.
        let current = p.read(cx).draft.as_ref().unwrap().score.clone();
        assert_ne!(editor, current);
        assert!(!p.read(cx).pending(cx));
        assert!(current.focus_handle(cx).is_focused(window));
        let state = current.read(cx);
        assert_eq!(state.cursor(), end);
        let frame = state.prepaint_caret_geometry().unwrap();
        let caret = frame.cursor_bounds();
        let bounds = frame.input_bounds();
        assert!(
            caret.left() >= bounds.left() + state.line_number_width() - px(1.)
                && caret.right() <= bounds.right() + px(1.),
            "caret {caret:?} in {bounds:?}"
        );
    });
}
