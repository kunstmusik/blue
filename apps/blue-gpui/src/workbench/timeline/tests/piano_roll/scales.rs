use super::*;
use gpui::{KeyUpEvent, Keystroke, MouseButton, component::input};

const PROPERTIES: &str = "piano-roll-tab-properties";
const NOTES: &str = "piano-roll-tab-notes";
const SCALE: &str = "piano-roll-scale";
const LOAD: &str = "piano-roll-load-scale";
const FREQUENCY: &str = "piano-roll-base-frequency";

fn tall_properties(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(360.), window, cx);
        });
    });
    view.run_until_parked();
    click(view, PROPERTIES);
}

fn press_scale(
    view: &mut VisualTestContext,
    id: &'static str,
    button: MouseButton,
) -> Point<Pixels> {
    let point = view.debug_bounds(id).unwrap().center();
    view.simulate_mouse_move(point, None, Modifiers::default());
    view.simulate_mouse_down(point, button, Modifiers::default());
    view.run_until_parked();
    point
}

fn release_scale(view: &mut VisualTestContext, point: Point<Pixels>, button: MouseButton) {
    view.simulate_mouse_move(point, Some(button), Modifiers::default());
    view.simulate_mouse_up(point, button, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn scale_reset_keeps_authored_coordinates_selection_and_reanchors_paste(cx: &mut TestAppContext) {
    let xml = fixture().replacen(
        "<scaleDegree>8</scaleDegree>",
        "<scaleDegree>12</scaleDegree>",
        1,
    );
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    assert_eq!(original.roll.degrees, 13);
    // Copy a note that is visible in the original domain and capture a nonzero paste target.
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    view.dispatch_action(input::Copy);
    view.run_until_parked();
    let blank = empty_note_point(&mut view, &roll);
    view.simulate_click(
        blank,
        Modifiers {
            alt: true,
            ..Default::default()
        },
    );
    tall_properties(&mut view, &shell);
    let right = press_scale(&mut view, SCALE, MouseButton::Right);
    release_scale(&mut view, right, MouseButton::Right);
    let reset = view.read(|cx| binding(&project, cx));
    assert_eq!(reset.roll.degrees, 12);
    assert_eq!(reset.roll.scale_name, "12TET");
    assert_eq!(reset.roll.notes, original.roll.notes);
    assert_eq!(reset.keys, original.keys);
    assert_eq!(view.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);
    click(&mut view, NOTES);
    view.dispatch_action(input::Paste);
    view.run_until_parked();
    let pasted = view.read(|cx| binding(&project, cx));
    assert_eq!(pasted.roll.notes.last().unwrap().start, 0.);
    assert_eq!(
        &pasted.roll.notes[..original.keys.len()],
        &original.roll.notes
    );
}

#[gpui::test]
fn scale_buttons_drop_presses_invalidated_by_revision_or_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    tall_properties(&mut view, &shell);
    replace_field(&mut view, "piano-roll-instrument-id", "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();

    let right = press_scale(&mut view, SCALE, MouseButton::Right);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = view.read(|cx| binding(&project, cx));
    release_scale(&mut view, right, MouseButton::Right);
    assert!(Rc::ptr_eq(&undone, &view.read(|cx| binding(&project, cx))));

    press_scale(&mut view, LOAD, MouseButton::Left);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let load = view.debug_bounds(LOAD).unwrap().center();
    release_scale(&mut view, load, MouseButton::Left);
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn scale_controls_follow_the_zoomed_form_and_honor_inspector_gating(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    tall_properties(&mut view, &shell);
    let field = view.debug_bounds(SCALE).unwrap();
    let load = view.debug_bounds(LOAD).unwrap();
    assert_eq!(field.top(), load.top());
    assert_eq!(field.size.height, px(26.));
    assert_eq!(load.size.height, field.size.height);
    assert_eq!(load.left() - field.right(), px(4.));
    assert!((load.size.width - px(28.3)).abs() < px(1.));

    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    let zoomed = view.debug_bounds(LOAD).unwrap();
    assert!(zoomed.size.height > load.size.height);
    assert!(zoomed.size.width > load.size.width);
    let original = view.read(|cx| binding(&project, cx));
    let roll = view.read(|cx| editor(&shell, cx));
    view.update(|_, cx| roll.update(cx, |roll, cx| roll.set_inspector_pending(true, cx)));
    view.run_until_parked();
    click(&mut view, LOAD);
    let field = press_scale(&mut view, SCALE, MouseButton::Right);
    release_scale(&mut view, field, MouseButton::Right);
    assert!(!cx.did_prompt_for_paths());
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    view.update(|_, cx| roll.update(cx, |roll, cx| roll.set_inspector_pending(false, cx)));
    view.run_until_parked();
    click(&mut view, "piano-roll-template");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
        Some(2)
    );
    view.simulate_keystrokes("space");
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
}

#[gpui::test]
fn one_degree_scale_excludes_unrepresentable_notes_from_selection_and_deletion(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    let scale = dir.path().join("one-degree.scl");
    std::fs::write(&scale, "One degree\n1\n2/1\n").unwrap();
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();
    let (in_grid, out_of_grid): (Vec<_>, Vec<_>) =
        (0..original.roll.notes.len()).partition(|&index| {
            let note = &original.roll.notes[index];
            (0..16).contains(&(note.octave + note.scale_degree))
        });
    assert!(!in_grid.is_empty());
    assert!(out_of_grid.iter().any(|&index| {
        let note = &original.roll.notes[index];
        (note.octave, note.scale_degree) == (8, 8)
    }));

    focus_roll(&mut view, &roll);
    view.dispatch_action(input::SelectAll);
    view.run_until_parked();
    assert_eq!(
        view.read(selected),
        (0..original.keys.len()).collect::<Vec<_>>()
    );
    tall_properties(&mut view, &shell);
    click(&mut view, LOAD);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![scale]));
    view.run_until_parked();

    let imported = view.read(|cx| binding(&project, cx));
    assert_eq!(imported.roll.degrees, 1);
    assert_eq!(imported.roll.notes, original.roll.notes);
    assert_eq!(imported.keys, original.keys);
    assert_eq!(view.read(selected), in_grid);
    click(&mut view, NOTES);
    view.dispatch_action(input::SelectAll);
    view.run_until_parked();
    assert_eq!(view.read(selected), in_grid);
    view.simulate_keystrokes("backspace");
    view.run_until_parked();

    let remaining = view.read(|cx| binding(&project, cx));
    assert_eq!(remaining.revision, imported.revision + 1);
    assert_eq!(remaining.keys.len(), out_of_grid.len());
    assert_eq!(remaining.roll.notes.len(), out_of_grid.len());
    for (index, original_index) in out_of_grid.into_iter().enumerate() {
        assert_eq!(remaining.keys[index], original.keys[original_index]);
        assert_eq!(
            remaining.roll.notes[index],
            original.roll.notes[original_index]
        );
    }
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let restored = view.read(|cx| binding(&project, cx));
    assert_eq!(restored.keys, imported.keys);
    assert_eq!(restored.roll.notes, imported.roll.notes);
}

#[gpui::test]
fn invalid_frequency_blocks_scale_controls_and_valid_frequency_undoes_separately(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    tall_properties(&mut view, &shell);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    replace_field(&mut view, FREQUENCY, "0");

    click(&mut view, LOAD);
    assert!(!cx.did_prompt_for_paths());
    assert!(view.read(|cx| roll.read(cx).has_property_error()));
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
        Some(3)
    );
    let right = press_scale(&mut view, SCALE, MouseButton::Right);
    release_scale(&mut view, right, MouseButton::Right);
    assert!(view.read(|cx| roll.read(cx).has_property_error()));
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
        Some(3)
    );
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    replace_field(&mut view, FREQUENCY, "432");
    assert!(view.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
    let right = press_scale(&mut view, SCALE, MouseButton::Right);
    release_scale(&mut view, right, MouseButton::Right);
    let reset = view.read(|cx| binding(&project, cx));
    assert_eq!(reset.revision, original.revision + 2);
    assert_eq!(reset.roll.scale_name, "12TET");
    assert_eq!(reset.roll.base_frequency, 261.625565);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let edited = view.read(|cx| binding(&project, cx));
    assert_eq!(edited.roll.scale_name, original.roll.scale_name);
    assert_eq!(edited.roll.base_frequency, 432.);
    assert_eq!(edited.keys, original.keys);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, original.roll);
}
