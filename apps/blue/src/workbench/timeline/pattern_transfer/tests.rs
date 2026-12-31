use super::{
    Action, App, MAX_PATTERN_CELL_INDEX, Modifiers, MouseButton, ProjectOperation, Rc, Shape,
    map_cells, point, px,
};
use crate::workbench::timeline::tests::{
    click, marker_project_key, pattern_layers::fixture, setup,
};
use blue_data::project::StructureEdit;
use gpui_kit::{self as gpui, MouseButton::Right, TestAppContext, VisualTestContext};

const TOP: &str = "timeline-lane-1-0";
const SECOND: &str = "timeline-lane-1-1";

fn menu(view: &mut VisualTestContext, id: &'static str) {
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let lane = view.debug_bounds(id).unwrap();
    let at = point(lane.left() + px(5.), lane.center().y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, Right, mods);
    view.simulate_mouse_up(at, Right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("score-header-Properties").is_some());
}

#[gpui::test]
fn offsets_are_unique_clipped_and_checked_before_publishing(cx: &mut TestAppContext) {
    let (_dir, shell, _, _view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let rows = cx.read(|cx| timeline.read(cx).groups[1].layers.clone());
    let shape = [(0, 1), (1, 3), (0, 1), (-1, 2), (1, -1), (2, 1)];
    let mapped = map_cells(&rows, &rows[0].key, 18, &shape).unwrap();
    assert_eq!(mapped.len(), 2);
    assert_eq!(mapped[0].index, 19);
    assert_eq!(mapped[1].index, 21);
    assert_eq!(mapped[1].layer, rows[1].key.to_opaque_id());
    assert_eq!(map_cells(&rows, &rows[1].key, 18, &shape).unwrap().len(), 1);
    assert!(map_cells(&rows[1..], &rows[0].key, 18, &shape).is_none());
    assert!(
        map_cells(
            &rows,
            &rows[0].key,
            MAX_PATTERN_CELL_INDEX,
            &[(0, 0), (1, 1)]
        )
        .is_none()
    );
    assert!(map_cells(&rows, &rows[0].key, 1, &[(0, i64::MAX)]).is_none());
    timeline.update(cx, |s, _| {
        s.cells.copy("old");
        assert!(s.cells.shape("new").is_none());
        s.cells.reconcile(None);
        assert!(s.cells.clipboard.is_none());
    });
}

#[gpui::test]
fn copy_cut_undo_paste_and_noop_leave_score_clipboard_intact(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let rows = |cx: &App| timeline.read(cx).groups[1].layers.clone();
    let initial = cx.read(rows);
    click(&mut view, "timeline-block-0-0-0");
    // The first click may reveal and focus the phrase editor.
    view.update(|window, cx| {
        window.activate_window();
        let focus = timeline.read(cx).placement_focus.clone();
        window.focus(&focus, cx);
    });
    view.run_until_parked();
    marker_project_key(&mut view, "c");
    let copied = |cx: &App| project.read(cx).score_clipboard().cloned().unwrap();
    let objects = cx.read(copied);
    menu(&mut view, SECOND);
    cx.read(|cx| {
        let s = timeline.read(cx);
        let target = s.cells.cursor.as_ref().unwrap();
        assert!(Action::ALL.into_iter().all(|a| !target.enabled(s, a)));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    menu(&mut view, TOP);
    click(&mut view, "score-header-Copy");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    menu(&mut view, TOP);
    click(&mut view, "score-header-Cut");
    assert_eq!(cx.read(rows)[0].active_steps, [15]);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Cut Pattern Cell")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(rows), initial);
    menu(&mut view, TOP);
    click(&mut view, "score-header-Paste");
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Cut Pattern Cell")
    );
    menu(&mut view, SECOND);
    click(&mut view, "score-header-Paste");
    let pasted = cx.read(rows);
    assert_eq!(pasted[0], initial[0]);
    assert_eq!(pasted[1].objects, initial[1].objects);
    assert_eq!(pasted[1].active_steps, [0]);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(rows), pasted);
    menu(&mut view, SECOND);
    click(&mut view, "score-header-Delete");
    assert_eq!(cx.read(rows), initial);
    assert_eq!(cx.read(copied), objects);
}

#[gpui::test]
fn focused_cell_shortcuts_follow_successful_paint_and_not_objects(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    let lane = view.debug_bounds(SECOND).unwrap();
    let at = point(lane.left() + px(5.), lane.center().y);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let steps = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[1]
            .layers[1]
            .active_steps
            .clone()
    };
    assert_eq!(cx.read(steps), [0]);
    marker_project_key(&mut view, "c");
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(cx.read(steps).is_empty());
    marker_project_key(&mut view, "v");
    assert_eq!(cx.read(steps), [0]);
    marker_project_key(&mut view, "x");
    assert!(cx.read(steps).is_empty());
    assert!(!cx.read(|cx| project.read(cx).has_score_clipboard()));
}

#[gpui::test]
fn stale_cut_cannot_replace_shape_or_edit_a_surviving_row(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let before: Shape = Rc::from([(0, 3), (0, 8)]);
    timeline.update(cx, |s, cx| {
        let doc = s
            .project
            .read(cx)
            .transport()
            .unwrap()
            .patch
            .document
            .clone();
        s.cells.clipboard = Some((doc, before.clone()));
    });
    menu(&mut view, TOP);
    let old = cx.read(|cx| timeline.read(cx).cells.cursor.clone().unwrap());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|w, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op = ProjectOperation::Structure(doc.structure_patch(StructureEdit::RemoveLayer {
            layer: old.row.to_opaque_id(),
        }));
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(op.into(), w, cx))
        });
    });
    view.run_until_parked();
    view.update(|w, cx| timeline.update(cx, |s, cx| s.transfer_cell(&old, Action::Cut, w, cx)));
    view.run_until_parked();
    cx.read(|cx| {
        let s = timeline.read(cx);
        assert!(Rc::ptr_eq(
            s.cells.shape(&old.scope.document).unwrap(),
            &before
        ));
        assert_eq!(s.groups[1].layers.len(), 1);
        assert!(s.groups[1].layers[0].active_steps.is_empty());
    });
}

#[gpui::test]
fn properties_resolves_the_owner_of_active_and_empty_cells(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    for (row, name) in [(SECOND, "Second"), (TOP, "First")] {
        menu(&mut view, row);
        click(&mut view, "score-header-Properties");
        assert_eq!(
            cx.read(|cx| project.read(cx).selected_phrase().unwrap().1.name.clone()),
            name
        );
    }
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pending_stroke_cannot_address_previous_cell_or_score_objects(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "timeline-block-0-0-0");
    menu(&mut view, TOP);
    click(&mut view, "score-header-Copy");
    let shape = cx.read(|cx| timeline.read(cx).cells.clipboard.clone().unwrap().1);
    let lane = view.debug_bounds(SECOND).unwrap();
    let at = point(lane.left() + px(5.), lane.center().y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Left, mods);
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).stroke.is_some()));
    for key in ["c", "v", "x"] {
        marker_project_key(&mut view, key);
    }
    view.simulate_keystrokes("backspace escape");
    view.simulate_mouse_up(at, MouseButton::Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        let s = timeline.read(cx);
        assert!(s.stroke.is_none());
        assert!(Rc::ptr_eq(&shape, &s.cells.clipboard.as_ref().unwrap().1));
        assert!(!project.read(cx).has_score_clipboard());
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn far_shape_paste_and_cut_restore_extent_and_empty_encoding(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    timeline.update(cx, |s, cx| {
        let doc = s
            .project
            .read(cx)
            .transport()
            .unwrap()
            .patch
            .document
            .clone();
        s.cells.clipboard = Some((doc, Rc::from([(0, 205), (1, 5), (0, 205)])));
    });
    let width = |view: &mut VisualTestContext| view.debug_bounds(SECOND).unwrap().size.width;
    let narrow = width(&mut view);
    menu(&mut view, SECOND);
    click(&mut view, "score-header-Paste");
    let wide = width(&mut view);
    assert!(wide > narrow);
    let end = |cx: &App| timeline.read(cx).groups[1].layers[1].pattern_end_beat;
    assert_eq!(cx.read(end), 206);
    view.update(|w, cx| {
        timeline.update(cx, |s, cx| {
            let mut cell = s.cells.cursor.clone().unwrap();
            cell.index = 205;
            s.transfer_cell(&cell, Action::Cut, w, cx);
        })
    });
    view.run_until_parked();
    assert_eq!(width(&mut view), narrow);
    assert_eq!(cx.read(end), 0);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let xml = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    assert!(xml.contains("<patternData>0000000000000000</patternData>"));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(width(&mut view), wide);
    assert_eq!(cx.read(end), 206);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn unsupported_properties_never_switch_to_adjacent_phrase(cx: &mut TestAppContext) {
    let xml = fixture().replace(
        r#"type="blue.soundObject.GenericScore"><name>Second</name><score>i1 0 1 660 0.2</score>"#,
        r#"type="blue.soundObject.Comment"><name>First</name><commentText>Note</commentText>"#,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let selected = |cx: &App| project.read(cx).selected_phrase().map(|v| v.1.name.clone());
    let initial = cx.read(selected);
    menu(&mut view, SECOND);
    click(&mut view, "score-header-Properties");
    assert!(cx.pending_prompt().unwrap().1.contains("Comment"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(cx.read(selected), initial);
}

#[gpui::test]
fn a_property_draft_keeps_focus_when_a_cell_is_right_clicked(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-block-0-0-1");
    crate::workbench::timeline::tests::replace_field(&mut view, "score-properties-duration", "0");
    let prior = view.update(|w, cx| w.focused(cx).unwrap());
    let row = view.debug_bounds(TOP).unwrap();
    let at = point(row.left() + px(6.), row.center().y);
    view.simulate_mouse_down(at, Right, Modifiers::default());
    view.simulate_mouse_up(at, Right, Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds("score-header-Properties").is_none());
    view.update(|w, cx| {
        assert!(prior.is_focused(w));
        assert!(shell.read(cx).property_draft(cx));
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn scrolled_away_keyboard_cell_cannot_be_deleted(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let lane = view.debug_bounds(SECOND).unwrap();
    view.simulate_click(
        point(lane.left() + px(5.), lane.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    let rev = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let painted = cx.read(rev);
    timeline.update(cx, |s, cx| {
        assert!(s.cells.cursor.is_some());
        s.scroll.set_offset(point(px(-375.), px(0.)));
        cx.notify();
    });
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).scroll.offset().x < px(-125.)));
    view.simulate_keystrokes("delete");
    view.run_until_parked();
    assert_eq!(cx.read(rev), painted);
    assert!(cx.read(|cx| timeline.read(cx).cells.cursor.is_none()));
}
