use super::*;

const LANE: &str = "piano-roll-field-lane";
const SPLITTER: &str = "piano-roll-field-splitter";

fn field_fixture() -> String {
    fixture().replacen(
        "<pianoNote>",
        r#"<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>
        <fieldDef name="step" fieldType="DISCRETE" min="0" max="10" default="5"/><pianoNote>"#,
        1,
    )
}

fn open_lane(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    // With no GenericScore selected the first pick creates the bottom dock.
    click(view, FIRST);
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(340.), window, cx);
        });
    });
    view.run_until_parked();
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(40.));
}

fn last_pin_at_start(binding: &PianoRollBinding, beat: f64) -> usize {
    binding
        .roll
        .notes
        .iter()
        .rposition(|note| note.start == beat)
        .unwrap()
}

fn pin(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>, note: usize) -> Point<Pixels> {
    view.read(|cx| roll.read(cx).field_pin(note).unwrap())
}

fn press_at(view: &mut VisualTestContext, position: Point<Pixels>, mods: Modifiers) {
    view.simulate_mouse_move(position, None, mods);
    view.simulate_mouse_down(position, Left, mods);
    view.run_until_parked();
}

fn values(binding: &PianoRollBinding, note: usize) -> &[f64] {
    &binding.roll.note_details[note].field_values
}

#[gpui::test]
fn pin_drag_targets_last_overlapping_note_previews_and_commits_once(cx: &mut TestAppContext) {
    let xml = field_fixture().replacen(
        "80 0 1</noteTemplate>",
        "&lt;gain&gt; 0 1</noteTemplate>",
        12,
    );
    let (dir, shell, project, mut view) = setup_active(cx, &xml);
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = view.read(bound);
    let generated = |cx: &App| project.read(cx).csd().unwrap();
    let initial = view.read(generated);
    let index = last_pin_at_start(&original, 0.);
    let from = pin(&mut view, &roll, index);
    assert_eq!(from.x - view.debug_bounds(LANE).unwrap().left(), px(3.));
    let to = from - point(px(0.), px(12.));
    press_at(&mut view, from, Modifiers::default());
    assert_eq!(
        view.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [index]
    );
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    let preview = view.read(|cx| roll.read(cx).field_preview(index).unwrap());
    assert!((preview - 0.9).abs() < 1e-6);
    assert!(Rc::ptr_eq(&original, &view.read(bound)));

    release(&mut view, to);
    let changed = view.read(bound);
    assert_eq!(changed.revision, original.revision + 1);
    assert_eq!(changed.keys, original.keys);
    assert_eq!(changed.roll.notes, original.roll.notes);
    assert!((values(&changed, index)[0] - 0.9).abs() < 1e-6);
    assert_eq!(values(&changed, index)[1], 5.);
    assert_eq!(values(&changed, 0)[0], 0.5);
    assert_eq!(
        view.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Edit Piano Roll Field Values")
    );

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(bound).roll, original.roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(view.read(bound).roll, changed.roll);
    assert_eq!(
        view.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [index]
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let csd = view.read(generated);
    assert_ne!(csd, initial);
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.csd(), Some(csd));
}

#[gpui::test]
fn discrete_lane_group_uses_one_batch_and_snaps_to_edges(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    click(&mut view, "piano-roll-field-selector");
    click(&mut view, "piano-roll-lane-field-1");

    let a = last_pin_at_start(&original, 0.);
    let b = last_pin_at_start(&original, 4.);
    let x = pin(&mut view, &roll, a);
    let y = pin(&mut view, &roll, b);
    view.simulate_click(x, Modifiers::default());
    view.simulate_click(y, shift_only());
    view.run_until_parked();
    assert_eq!(
        view.read(|cx| roll.read(cx).selected_notes().to_vec()),
        [a, b]
    );

    press_at(&mut view, x, Modifiers::default());
    let preview = x - point(px(0.), px(5.));
    view.simulate_mouse_move(preview, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(view.read(|cx| roll.read(cx).field_preview(a)), Some(7.));
    assert_eq!(view.read(|cx| roll.read(cx).field_preview(b)), Some(7.));
    let to = point(x.x, view.debug_bounds(LANE).unwrap().top() + px(6.));
    release(&mut view, to);
    let result = view.read(|cx| binding(&project, cx));
    assert_eq!(result.revision, original.revision + 1);
    assert_eq!(values(&result, a), &[0.5, 10.]);
    assert_eq!(values(&result, b), &[0.5, 10.]);
}

#[gpui::test]
fn modifier_note_drag_edits_field_without_changing_pitch_or_time(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let from = point(note.left() + px(16.), note.center().y);
    assert!(view.debug_bounds(GRID).unwrap().contains(&from));
    let mods = Modifiers {
        platform: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Default::default()
    };
    press_at(&mut view, from, mods);
    let to = from + point(px(48.), px(-20.));
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    let preview = view.read(|cx| roll.read(cx).field_preview(0).unwrap());
    assert!((preview - 0.6).abs() < 1e-6);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let changed = view.read(|cx| binding(&project, cx));
    assert_eq!(changed.roll.notes, original.roll.notes);
    assert_eq!(changed.keys, original.keys);
    assert_eq!(changed.revision, original.revision + 1);
    assert!((values(&changed, 0)[0] - 0.6).abs() < 1e-6);
}

#[gpui::test]
fn zoom_scales_the_pin_hit_target_and_drag_distance(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let index = last_pin_at_start(&original, 0.);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let height = view.debug_bounds(LANE).unwrap().size.height;
    assert!(height > px(40.));
    let from = pin(&mut view, &roll, index);
    let to = from - point(px(0.), height * 0.3);
    press_at(&mut view, from, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    release(&mut view, to);
    let updated = view.read(|cx| binding(&project, cx));
    assert!((values(&updated, index)[0] - 0.9).abs() < 1e-6);
}

#[gpui::test]
fn lane_and_splitter_cancel_without_touching_history(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let index = last_pin_at_start(&original, 0.);
    let from = pin(&mut view, &roll, index);
    let to = from - point(px(0.), px(12.));
    press_at(&mut view, from, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    release(&mut view, to);
    assert_eq!(view.read(|cx| roll.read(cx).field_preview(index)), None);
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    let grip = view.debug_bounds(SPLITTER).unwrap().center();
    let moved = grip - point(px(0.), px(22.));
    press_at(&mut view, grip, Modifiers::default());
    view.simulate_mouse_move(moved, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(62.));
    view.simulate_keystrokes("escape");
    release(&mut view, moved);
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(40.));
    press_at(&mut view, grip, Modifiers::default());
    release(&mut view, moved);
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(62.));
    view.simulate_keystrokes("home");
    view.run_until_parked();
    assert!(view.debug_bounds(LANE).unwrap().size.height > px(62.));
    view.simulate_keystrokes("end");
    view.run_until_parked();
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(40.));
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(view.debug_bounds(LANE).unwrap().size.height, px(64.));
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
}

#[gpui::test]
fn queued_field_edit_cannot_follow_a_different_roll(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let index = last_pin_at_start(&original, 0.);
    let from = pin(&mut view, &roll, index);
    let to = from - point(px(0.), px(12.));
    press_at(&mut view, from, Modifiers::default());
    view.simulate_mouse_move(to, Left, Modifiers::default());
    view.run_until_parked();
    let request = defer_edit(&mut view, &roll);
    click(&mut view, SECOND);
    let second = view.read(|cx| binding(&project, cx));
    assert_ne!(second.roll.id, original.roll.id);
    emit_edit(&mut view, &roll, request);
    release(&mut view, to);
    assert!(Rc::ptr_eq(&second, &view.read(|cx| binding(&project, cx))));

    click(&mut view, FIRST);
    let restored = view.read(|cx| binding(&project, cx));
    assert_eq!(restored.revision, original.revision);
    assert_eq!(restored.roll.note_details, original.roll.note_details);
}

#[gpui::test]
fn discrete_modifier_half_step_preserves_the_starting_value(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    click(&mut view, "piano-roll-field-selector");
    click(&mut view, "piano-roll-lane-field-1");
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let from = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    let mods = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    press_at(&mut view, from, mods);
    let to = from + point(px(0.), px(10.));
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    assert_eq!(view.read(|cx| roll.read(cx).field_preview(0)), Some(5.));
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
}

#[gpui::test]
fn hidden_lane_disables_modifier_edits(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &field_fixture());
    open_lane(&mut view, &shell);
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(135.), window, cx);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds(LANE).is_none());
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let grid = view.debug_bounds(GRID).unwrap();
    let from = view.read(|cx| {
        (0..original.roll.notes.len())
            .filter_map(|index| roll.read(cx).note_hit_bounds(index))
            .map(|bounds| point(bounds.left() + px(16.), bounds.center().y))
            .find(|position| grid.contains(position))
            .expect("visible note")
    });
    let mods = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    let to = from - point(px(0.), px(10.));
    press_at(&mut view, from, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
}
