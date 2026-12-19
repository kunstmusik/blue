use super::*;
use gpui_kit::component::input;

const NOTES: &str = "piano-roll-tab-notes";
const PROPERTIES: &str = "piano-roll-tab-properties";
const FORM: &str = "piano-roll-properties-form";
const INSTRUMENT: &str = "piano-roll-instrument-id";
const TEMPLATE: &str = "piano-roll-template";
const FREQUENCY: &str = "piano-roll-base-frequency";
const MIDI: &str = "piano-roll-pitch-midi";
const TRANSPOSITION: &str = "piano-roll-transposition";
const ERROR: &str = "piano-roll-properties-error";

fn scroll_form(view: &mut VisualTestContext, dy: f32) {
    let form = view.debug_bounds(FORM).unwrap();
    let position = point(form.left() + px(24.), form.center().y);
    view.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        ..Default::default()
    });
    view.run_until_parked();
}

#[gpui::test]
fn tab_and_enter_apply_one_setting_at_a_time_without_losing_text_focus(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    click(&mut view, PROPERTIES);
    assert!(view.debug_bounds(GRID).is_none());
    assert!(view.debug_bounds("piano-roll-scale").is_some());

    replace_field(&mut view, INSTRUMENT, "12");
    let instrument_focus = view.update(|window, cx| window.focused(cx).unwrap());
    assert!(cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(Rc::ptr_eq(&cx.read(bound), &original));
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    let instrument = cx.read(bound);
    assert_eq!(instrument.roll.instrument_id, "12");
    assert_eq!(instrument.revision, original.revision + 1);
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));

    view.simulate_keystrokes("shift-tab");
    view.run_until_parked();
    assert!(view.update(|window, _| instrument_focus.is_focused(window)));
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(bound), &instrument));

    let authored = "  i <INSTR_ID> <START> <DUR> <FREQ> 0.5 ";
    view.simulate_input(authored);
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(bound), &instrument));
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let template = cx.read(bound);
    assert_eq!(template.roll.template, authored);
    assert_eq!(template.revision, instrument.revision + 1);
    assert_eq!(template.keys, original.keys);
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));

    replace_field(&mut view, TEMPLATE, "i <INSTR_ID> <START> <DUR> <FREQ> 0.7");
    click(&mut view, NOTES);
    assert!(view.debug_bounds(GRID).is_some());
    let switched = cx.read(bound);
    assert_eq!(
        switched.roll.template,
        "i <INSTR_ID> <START> <DUR> <FREQ> 0.7"
    );
    assert_eq!(switched.revision, template.revision + 1);
}

#[gpui::test]
fn invalid_numeric_draft_stays_visible_and_escape_preserves_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    click(&mut view, PROPERTIES);
    replace_field(&mut view, INSTRUMENT, "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(bound);
    assert_eq!(undone.roll, original.roll);

    scroll_form(&mut view, -140.);
    replace_field(&mut view, FREQUENCY, "NaN");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(ERROR).is_some());
    click(&mut view, NOTES);
    assert!(view.debug_bounds(FORM).is_some());
    assert!(view.debug_bounds(GRID).is_none());

    click(&mut view, FREQUENCY);
    assert!(view.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
    }));
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(view.debug_bounds(ERROR).is_none());
    assert!(Rc::ptr_eq(&cx.read(bound), &undone));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Edit Piano Roll Properties"),
    );

    replace_field(&mut view, FREQUENCY, "0261.625580");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(bound), &undone));
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    click(&mut view, NOTES);
    assert!(view.debug_bounds(GRID).is_some());
}

#[gpui::test]
fn compact_properties_scroll_and_a_midi_switch_retargets_the_note_grid(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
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
    click(&mut view, PROPERTIES);
    let area = cx.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(155.), window, cx);
        });
    });
    view.run_until_parked();
    let tabs = view.debug_bounds(PROPERTIES).unwrap();
    let form = view.debug_bounds(FORM).unwrap();
    let bottom_before = view.debug_bounds(TRANSPOSITION).unwrap();
    assert!(bottom_before.bottom() > form.bottom());

    scroll_form(&mut view, -200.);
    assert_eq!(view.debug_bounds(PROPERTIES), Some(tabs));
    let bottom_after = view.debug_bounds(TRANSPOSITION).unwrap();
    assert!(bottom_after.top() < bottom_before.top());
    assert!(
        form.contains(&bottom_after.center()),
        "{form:?} {bottom_after:?}"
    );
    replace_field(&mut view, TRANSPOSITION, "-7");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll.transposition, -7);
    reveal_control_by_scrolling(&mut view, MIDI);
    click(&mut view, MIDI);
    let midi = cx.read(bound);
    assert!(midi.roll.midi);
    assert_eq!(midi.roll.pch_generation_method, 2);
    assert_eq!(midi.revision, original.revision + 2);
    assert_eq!(midi.keys, original.keys);

    click(&mut view, NOTES);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);
    let grid = view.debug_bounds(GRID).unwrap();
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    assert!(grid.contains(&note), "{grid:?} {note:?}");
    view.dispatch_action(input::Paste);
    view.run_until_parked();
    let pasted = cx.read(bound);
    assert_eq!(pasted.keys.len(), original.keys.len() + 1);
    assert_eq!(pasted.roll.notes.last().unwrap().start, 0.);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().to_vec()), [0]);
}

#[gpui::test]
fn properties_tabs_stay_reachable_with_tall_rows_or_maximum_zoom(cx: &mut TestAppContext) {
    for zoomed in [false, true] {
        let xml = if zoomed {
            fixture()
        } else {
            fixture().replacen(
                "<noteHeight>15</noteHeight>",
                "<noteHeight>180</noteHeight>",
                1,
            )
        };
        let (_dir, shell, _project, mut view) = setup_active(cx, &xml);
        click(&mut view, FIRST);
        if zoomed {
            view.simulate_resize(size(px(780.), px(640.)));
            for _ in 0..20 {
                view.dispatch_action(zoom::ZoomIn);
            }
        } else {
            resize_roll_dock(&mut view, &shell, 155.);
        }
        view.run_until_parked();
        let pane = view.debug_bounds("piano-roll").unwrap();
        let tabs = view.debug_bounds(PROPERTIES).unwrap();
        assert!(pane.contains(&tabs.center()), "{pane:?} {tabs:?}");
        click(&mut view, PROPERTIES);
        assert!(view.debug_bounds(FORM).is_some());
        assert!(view.debug_bounds(NOTES).is_some());
        click(&mut view, NOTES);
        assert!(view.debug_bounds(GRID).is_some());
    }
}

fn resize_roll_dock(view: &mut VisualTestContext, shell: &Entity<Workbench>, height: f32) {
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(height), window, cx);
        });
    });
    view.run_until_parked();
}

fn reveal_control_by_scrolling(view: &mut VisualTestContext, control: &'static str) {
    let form = view.debug_bounds(FORM).unwrap();
    let bounds = view.debug_bounds(control).unwrap();
    if !form.contains(&bounds.center()) {
        scroll_form(view, (form.center().y - bounds.center().y).as_f32());
    }
    assert_control_revealed(view, control);
}

fn assert_control_revealed(view: &mut VisualTestContext, control: &'static str) {
    let form = view.debug_bounds(FORM).unwrap();
    let bounds = view.debug_bounds(control).unwrap();
    assert!(
        form.contains(&bounds.center()),
        "{control}: {form:?} {bounds:?}"
    );
}

#[gpui::test]
fn tab_focus_reveals_lower_properties_in_a_compact_dock(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    click(&mut view, PROPERTIES);
    resize_roll_dock(&mut view, &shell, 155.);
    click(&mut view, INSTRUMENT);
    for (control, row) in [
        (TEMPLATE, 1),
        ("piano-roll-load-scale", 2),
        (FREQUENCY, 3),
        ("piano-roll-pitch-frequency", 4),
        (TRANSPOSITION, 5),
    ] {
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        assert_eq!(
            view.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
            Some(row),
            "{control}",
        );
        assert_control_revealed(&mut view, control);
    }
    resize_roll_dock(&mut view, &shell, 129.);
    assert_control_revealed(&mut view, TRANSPOSITION);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert_control_revealed(&mut view, TRANSPOSITION);
    view.dispatch_action(input::SelectAll);
    view.simulate_input("3");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.transposition, 3);
}

#[gpui::test]
fn invalid_frequency_keeps_focus_and_cannot_leave_a_pending_pitch_change(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    click(&mut view, PROPERTIES);
    resize_roll_dock(&mut view, &shell, 155.);
    scroll_form(&mut view, -110.);
    assert_control_revealed(&mut view, FREQUENCY);
    replace_field(&mut view, FREQUENCY, "0");
    assert!(cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert_control_revealed(&mut view, MIDI);
    click(&mut view, MIDI);
    assert!(cx.read(|cx| roll.read(cx).has_property_error()));
    assert_control_revealed(&mut view, FREQUENCY);
    let panel = view.debug_bounds("piano-roll").unwrap();
    assert!(panel.contains(&view.debug_bounds(ERROR).unwrap().center()));

    view.dispatch_action(input::SelectAll);
    view.simulate_input("261.62558");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));

    replace_field(&mut view, FREQUENCY, "NaN");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    assert!(cx.read(|cx| roll.read(cx).has_property_error()));
    assert!(view.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
    }));
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));
}

#[gpui::test]
fn radio_release_cannot_overwrite_undo_and_valid_text_settles_before_pitch(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    click(&mut view, PROPERTIES);
    replace_field(&mut view, INSTRUMENT, "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll.instrument_id, "2");
    scroll_form(&mut view, -160.);
    reveal_control_by_scrolling(&mut view, MIDI);

    let midi = view.debug_bounds(MIDI).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(midi, None, mods);
    view.simulate_mouse_down(midi, Left, mods);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(bound);
    assert_eq!(undone.roll, original.roll);
    release(&mut view, midi);
    assert!(Rc::ptr_eq(&cx.read(bound), &undone));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Edit Piano Roll Properties"),
    );

    reveal_control_by_scrolling(&mut view, FREQUENCY);
    replace_field(&mut view, FREQUENCY, "300");
    reveal_control_by_scrolling(&mut view, MIDI);
    click(&mut view, MIDI);
    let changed = cx.read(bound);
    assert_eq!(changed.revision, undone.revision + 2);
    assert_eq!(changed.roll.base_frequency, 300.);
    assert!(changed.roll.midi);
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_pitch_choice(window)),
        Some(2)
    );
    view.simulate_keystrokes("space");
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(Rc::ptr_eq(&changed, &cx.read(bound)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let pitch_undone = cx.read(bound);
    assert_eq!(pitch_undone.roll.base_frequency, 300.);
    assert!(!pitch_undone.roll.midi);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
}

#[gpui::test]
fn clicking_the_selected_pitch_settles_text_and_keeps_keyboard_radio_navigation(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    click(&mut view, PROPERTIES);
    assert_control_revealed(&mut view, TEMPLATE);
    let template = "i <INSTR_ID> <START> <DUR> <FREQ> 0.25";
    replace_field(&mut view, TEMPLATE, template);
    assert!(cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    scroll_form(&mut view, -160.);
    assert_control_revealed(&mut view, "piano-roll-pitch-frequency");
    click(&mut view, "piano-roll-pitch-frequency");

    let changed = cx.read(bound);
    assert_eq!(changed.roll.template, template);
    assert_eq!(changed.roll.pch_generation_method, 0);
    assert_eq!(changed.revision, original.revision + 1);
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_pitch_choice(window)),
        Some(0)
    );
    view.simulate_keystrokes("space");
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_property_draft(cx)));
    assert!(Rc::ptr_eq(&changed, &cx.read(bound)));

    view.simulate_keystrokes("right");
    view.run_until_parked();
    let moved = cx.read(bound);
    assert_eq!(moved.roll.pch_generation_method, 1);
    assert_eq!(moved.revision, changed.revision + 1);
    assert_eq!(
        view.update(|window, cx| roll.read(cx).focused_pitch_choice(window)),
        Some(1)
    );
}
