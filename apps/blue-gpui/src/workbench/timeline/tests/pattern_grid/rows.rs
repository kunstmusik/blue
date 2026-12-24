use super::*;
use crate::project::PatternBinding;
use std::rc::Rc;

const BEATS: &str = "pattern-beats";
const SUB: &str = "pattern-subdivisions";
const ADD: &str = "pattern-row-add";
const REMOVE: &str = "pattern-row-remove";
const DOWN: &str = "pattern-row-down";
const UP: &str = "pattern-row-up";

fn row(shell: &Entity<Workbench>, cx: &App) -> Option<usize> {
    shell
        .read(cx)
        .project_panels
        .as_ref()?
        .score_editor
        .as_ref()?
        .pattern
        .read(cx)
        .selected_row()
}

fn pattern(project: &Entity<ProjectEditor>, cx: &App) -> Rc<PatternBinding> {
    project.read(cx).inspected_pattern().unwrap()
}

#[gpui::test]
fn moves_follow_the_same_row_through_history_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture().replace("Bass", "Pulse"));
    click(&mut view, PATTERN);
    let selected = |cx: &App| row(&shell, cx);
    let binding = |cx: &App| pattern(&project, cx);
    let initial = cx.read(binding);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    assert_eq!(cx.read(selected), Some(0));
    click(&mut view, DOWN);
    assert!(token.load(Ordering::Acquire));
    let swapped = cx.read(binding);
    assert_eq!(swapped.grid.rows[1], initial.grid.rows[0]);
    assert_eq!(swapped.grid.rows[0], initial.grid.rows[1]);
    assert_eq!(cx.read(selected), Some(1));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected), Some(0));
    assert_eq!(cx.read(binding).grid, initial.grid);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected), Some(1));
    click(&mut view, UP);
    assert_eq!(cx.read(binding).grid, initial.grid);
    assert_eq!(cx.read(selected), Some(0));
    replace_field(&mut view, "pattern-row-name", "First");
    click(&mut view, DOWN);
    let renamed = cx.read(binding);
    assert_eq!(renamed.grid.rows[1].name, "First");
    assert_eq!(renamed.grid.rows[1].score, initial.grid.rows[0].score);
    assert_eq!(cx.read(selected), Some(1));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(
        doc.pattern_grid(&doc.pattern_grid_targets()[0].id)
            .unwrap()
            .rows,
        renamed.grid.rows
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn remove_the_final_row_and_edit_the_empty_pattern(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let selected = |cx: &App| row(&shell, cx);
    let binding = |cx: &App| pattern(&project, cx);
    let initial = cx.read(binding);
    click(&mut view, REMOVE);
    assert_eq!(cx.read(selected), Some(0));
    assert_eq!(
        cx.read(binding).grid.rows,
        vec![initial.grid.rows[1].clone()]
    );
    click(&mut view, REMOVE);
    assert_eq!(cx.read(selected), None);
    assert!(view.debug_bounds("pattern-row-name").is_none());
    assert!(view.debug_bounds("pattern-row-score").is_none());
    assert!(cx.read(binding).grid.rows.is_empty());
    replace_field(&mut view, BEATS, "5");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, ADD);
    let created = cx.read(binding);
    assert_eq!(cx.read(selected), Some(0));
    assert_eq!(created.grid.beats, 5);
    assert_eq!(created.grid.rows.len(), 1);
    assert_eq!(created.grid.rows[0].steps, "0".repeat(20));
    assert_eq!(created.grid.rows[0].name, "pattern");
    assert_eq!(created.grid.rows[0].score, "");
    assert!(view.debug_bounds("pattern-row-score").is_some());
    for _ in 0..4 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(binding).grid, initial.grid);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn resize_accepts_one_axis_and_restores_displaced_steps(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let binding = |cx: &App| pattern(&project, cx);
    let initial = cx.read(binding);
    replace_field(&mut view, BEATS, "3");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(binding), initial);
    for value in ["0", "65"] {
        replace_field(&mut view, SUB, value);
        view.simulate_keystrokes("enter");
        view.run_until_parked();
        assert_eq!(cx.read(binding), initial);
    }
    replace_field(&mut view, BEATS, "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let short = cx.read(binding);
    assert_eq!(short.grid.beats, 2);
    assert_eq!(short.grid.rows[0].steps, "10001000");
    replace_field(&mut view, SUB, "3");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let resized = cx.read(binding);
    assert_eq!((resized.grid.beats, resized.grid.subdivisions), (2, 3));
    assert!(resized.grid.rows.iter().all(|r| r.steps == "000000"));
    assert_eq!(resized.revision, initial.revision + 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, short.grid);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, initial.grid);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, short.grid);
}

#[gpui::test]
fn identical_rows_move_with_focus_and_caret_through_history(cx: &mut TestAppContext) {
    let xml = fixture()
        .replace("Bass", "Pulse")
        .replace("110 0.10", "196 0.10")
        .replace("<muted>true", "<muted>false")
        .replace("1010010010100100", "1000100010001000");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    click(&mut view, PATTERN);
    let initial = cx.read(|cx| pattern(&project, cx));
    assert_eq!(initial.grid.rows[0], initial.grid.rows[1]);
    let buffer = |cx: &App| {
        shell
            .read(cx)
            .project_panels
            .as_ref()
            .unwrap()
            .score_editor
            .as_ref()
            .unwrap()
            .pattern
            .read(cx)
            .row_score_buffer()
    };
    click(&mut view, "pattern-row-score");
    view.simulate_keystrokes("home right right");
    view.run_until_parked();
    let before = cx.read(buffer);
    let selection = cx.read(|cx| before.read(cx).selections());
    click(&mut view, DOWN);
    let swapped = cx.read(|cx| pattern(&project, cx));
    assert_eq!(swapped.grid, initial.grid);
    assert_eq!(swapped.revision, initial.revision + 1);
    for (step, expected) in [1, 0, 1].into_iter().enumerate() {
        if step == 1 {
            view.dispatch_action(crate::UndoProject);
        }
        if step == 2 {
            view.dispatch_action(crate::RedoProject);
        }
        view.run_until_parked();
        assert_eq!(cx.read(|cx| row(&shell, cx)), Some(expected));
        view.update(|window, cx| {
            assert_eq!(buffer(cx), before);
            assert!(before.focus_handle(cx).is_focused(window));
            assert_eq!(before.read(cx).selections(), selection);
        });
    }
    click(&mut view, REMOVE);
    assert_ne!(cx.read(buffer), before);
}

#[gpui::test]
fn undo_during_a_row_or_dimension_press_keeps_redo(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    for selector in [REMOVE, "pattern-subdivisions-increment"] {
        click(&mut view, ADD);
        if selector != REMOVE {
            click(&mut view, SUB);
        }
        let pos = view.debug_bounds(selector).unwrap().center();
        view.simulate_mouse_move(pos, None, Modifiers::default());
        view.run_until_parked();
        view.simulate_mouse_down(pos, Left, Modifiers::default());
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        view.simulate_mouse_up(pos, Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
            Some("Add Pattern Row")
        );
    }
}

#[gpui::test]
fn dimension_arrows_stop_after_enter(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let binding = |cx: &App| pattern(&project, cx);
    let initial = cx.read(binding);
    click(&mut view, SUB);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.simulate_keystrokes("down");
    view.run_until_parked();
    assert_eq!(cx.read(binding), initial);
    click(&mut view, BEATS);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid.beats, 5);
    click(&mut view, "pattern-beats-decrement");
    assert_eq!(cx.read(binding).grid, initial.grid);
    replace_field(&mut view, BEATS, "6");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.simulate_keystrokes("down");
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid.beats, 6);
}
