use super::*;

const NAME: &str = "pattern-row-name";
const SCORE: &str = "pattern-row-score";

pub(super) fn replace(view: &mut VisualTestContext, id: &'static str, value: &'static str) {
    click(view, id);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(value);
    view.run_until_parked();
}

#[gpui::test]
fn row_name_and_multiline_score_save_once_and_preserve_history(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let grid = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let original = cx.read(grid);
    let initial = cx.read(csd);
    replace(&mut view, NAME, "Pulse & Line");
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    assert_eq!(cx.read(grid), original);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let named = cx.read(grid);
    assert_eq!(named.grid.rows[0].name, "Pulse & Line");
    assert_eq!(named.revision, original.revision + 1);
    assert_eq!(cx.read(csd), initial);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.prepare()));
    replace(&mut view, SCORE, "i1 0 0.25 247 0.1");
    view.simulate_keystrokes("enter");
    view.simulate_input("i1 0.125 0.125 440 0.1");
    view.run_until_parked();
    assert_eq!(cx.read(grid), named);
    assert!(!token.load(Ordering::Acquire));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    let saved = cx.read(grid);
    assert_eq!(saved.revision, named.revision + 1);
    assert_eq!(
        saved.grid.rows[0].score,
        "i1 0 0.25 247 0.1\ni1 0.125 0.125 440 0.1"
    );
    assert_eq!(saved.grid.rows[1], original.grid.rows[1]);
    assert_ne!(cx.read(csd), initial);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let id = &doc.pattern_grid_targets()[0].id;
    assert_eq!(doc.pattern_grid(id).unwrap().rows, saved.grid.rows);
    assert_eq!(reopened.csd(), Some(cx.read(csd)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(dirty));
    assert_eq!(cx.read(grid).grid, named.grid);
    assert_eq!(cx.read(csd), initial);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(grid).grid, saved.grid);
    assert!(!cx.read(dirty));
}

#[gpui::test]
fn cancel_switch_rows_and_leave_the_pattern_without_retargeting(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let grid = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let original = cx.read(grid);
    replace(&mut view, SCORE, "draft");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(grid), original);
    assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    replace(&mut view, NAME, "Kick");
    click(&mut view, "pattern-row-1");
    let next = cx.read(grid);
    assert_eq!(next.grid.rows[0].name, "Kick");
    assert_eq!(next.grid.rows[1], original.grid.rows[1]);
    replace(&mut view, SCORE, "i1 0 0.25 555 0.1");
    click(&mut view, FIRST);
    assert!(view.debug_bounds("project-score").is_some());
    click(&mut view, PATTERN);
    let after = cx.read(grid);
    assert_eq!(after.grid.rows[1].score, "i1 0 0.25 555 0.1");
    assert_eq!(after.grid.rows[0], next.grid.rows[0]);
    assert_eq!(after.revision, original.revision + 2);
}

#[gpui::test]
fn pending_inline_name_is_settled_before_the_close_prompt(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    double_click(&mut view, "pattern-row-1");
    replace(&mut view, "pattern-row-inline-name", "Bass ostinato");
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    let current = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    assert_eq!(current.grid.rows[1].name, "Bass ostinato");
    assert_eq!(current.grid.rows[0].name, "Pulse");
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn historical_row_whitespace_is_not_a_user_edit(cx: &mut TestAppContext) {
    let xml = fixture().replace(">Pulse<", ">A\tB\nC<");
    let (dir, shell, project, mut view) = setup(cx, &xml);
    click(&mut view, PATTERN);
    let name = |cx: &App| {
        project.read(cx).inspected_pattern().unwrap().grid.rows[0]
            .name
            .clone()
    };
    assert_eq!(cx.read(name), "A\tB\nC");
    assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    replace(&mut view, NAME, "Temporary");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    replace(&mut view, SCORE, "i1 0 0.25 330 0.1");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let row = &doc
        .pattern_grid(&doc.pattern_grid_targets()[0].id)
        .unwrap()
        .rows[0];
    assert_eq!(row.name, "A\tB\nC");
    assert_eq!(row.score, "i1 0 0.25 330 0.1");
}

#[gpui::test]
fn invalid_inspector_field_keeps_row_text_read_only_until_corrected(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let binding = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let initial = cx.read(binding);
    replace(&mut view, "score-properties-duration", "0");
    replace(&mut view, NAME, "Must wait");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    assert_eq!(cx.read(binding), initial);
    replace(&mut view, "score-properties-duration", "3");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    replace(&mut view, NAME, "Accepted");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid.rows[0].name, "Accepted");
}

#[gpui::test]
fn pending_pattern_text_cannot_consume_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    click(&mut view, "pattern-row-mute-0");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    replace(&mut view, NAME, "Tentative");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Mute Pattern Row")
    );
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    let pattern = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    assert_eq!(pattern.grid.rows[0].name, "Pulse");
    assert!(pattern.grid.rows[0].muted);
}

#[gpui::test]
fn late_pattern_score_changes_invalidate_save_as_and_discard_replies(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let change = |view: &mut VisualTestContext, text: &'static str| {
        view.update(|window, cx| {
            let pattern = &shell
                .read(cx)
                .project_panels
                .as_ref()
                .unwrap()
                .score_editor
                .as_ref()
                .unwrap()
                .pattern;
            let buffer = pattern.read(cx).row_score_buffer();
            buffer.update(cx, |b, cx| b.set_value(text, window, cx));
        });
    };
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    change(&mut view, "i1 0 1 42 0.2");
    let path = dir.path().join("late.blue");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("changed"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(!path.exists());
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    change(&mut view, "i1 0 1 87 0.2");
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let grid = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    assert_eq!(grid.grid.rows[0].score, "i1 0 1 87 0.2");
}

#[gpui::test]
fn enter_with_selected_pattern_name_leaves_the_text_intact(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let revision = cx.read(|cx| project.read(cx).inspected_pattern().unwrap().revision);
    click(&mut view, NAME);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a enter"
    } else {
        "ctrl-a enter"
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let grid = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    assert_eq!(grid.revision, revision);
    assert_eq!(grid.grid.rows[0].name, "Pulse");
}

#[gpui::test]
fn stale_inspector_event_cannot_publish_new_pattern_text(cx: &mut TestAppContext) {
    use blue_data::project::{ObjectPropertyEdit, ProjectOperation};
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let stale = cx.read(|cx| {
        let editor = project.read(cx);
        let doc = editor.history().unwrap().document();
        let target = editor.inspected_pattern().unwrap().grid.id.clone();
        ProjectOperation::ObjectProperties(doc.object_properties_patch(
            target,
            ObjectPropertyEdit::Rename {
                name: "Stale".into(),
            },
        ))
    });
    click(&mut view, "pattern-row-mute-0");
    replace(&mut view, SCORE, "i1 0 0.5 220 0.1");
    let revision = cx.read(|cx| project.read(cx).inspected_pattern().unwrap().revision);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.apply_property(&stale, window, cx));
    });
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    assert_eq!(
        cx.read(|cx| project.read(cx).inspected_pattern().unwrap().revision),
        revision
    );
}
