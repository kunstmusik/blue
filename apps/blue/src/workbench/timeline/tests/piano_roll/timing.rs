use super::*;

const TOGGLE: &str = "piano-roll-snap-toggle";
const STEPS: &str = "piano-roll-snap-menu";
const RULER: &str = "piano-roll-ruler-config";
const DIALOG: &str = "piano-roll-ruler-dialog";
const GLOBAL: &str = "piano-roll-ruler-global";
const PRIMARY: &str = "piano-roll-ruler-primary";
const SECONDARY_ENABLE: &str = "piano-roll-ruler-secondary-enabled";
const SECONDARY: &str = "piano-roll-ruler-secondary";
const OK: &str = "piano-roll-ruler-ok";

#[gpui::test]
fn snap_step_and_toggle_are_independent_and_history_only_changes_the_roll(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let before = view.read(|cx| binding(&project, cx));
    let global = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .marker_state()
            .unwrap()
    };
    let original_global = view.read(global);
    assert!(before.roll.snap_enabled);
    click(&mut view, TOGGLE);
    let off = view.read(|cx| binding(&project, cx));
    assert!(!off.roll.snap_enabled);
    assert_eq!(off.roll.snap_value, before.roll.snap_value);
    click(&mut view, STEPS);
    click(&mut view, "piano-roll-snap-SAMPLE");
    let step = view.read(|cx| binding(&project, cx));
    assert_eq!(step.revision, off.revision + 1);
    assert_eq!(step.roll.snap_value, "SAMPLE");
    assert!(!step.roll.snap_enabled);
    assert_eq!(view.read(global).snap_enabled, original_global.snap_enabled);
    assert_eq!(view.read(global).snap_value, original_global.snap_value);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, off.roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, step.roll);
}

#[gpui::test]
fn alt_s_only_toggles_when_a_notes_control_or_grid_has_focus(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let before = view.read(|cx| binding(&project, cx));
    click(&mut view, TOGGLE);
    assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));
    view.simulate_keystrokes("alt-s");
    view.run_until_parked();
    let changed = view.read(|cx| binding(&project, cx));
    assert_eq!(changed.revision, before.revision + 2);
    assert_eq!(changed.roll.snap_enabled, before.roll.snap_enabled);
    click(&mut view, "piano-roll-tab-properties");
    view.simulate_keystrokes("alt-s");
    view.run_until_parked();
    assert!(Rc::ptr_eq(&changed, &view.read(|cx| binding(&project, cx))));

    click(&mut view, "piano-roll-tab-notes");
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "piano-roll-override");
    click(&mut view, "piano-roll-note-template");
    view.simulate_keystrokes("alt-s");
    view.run_until_parked();
    assert!(Rc::ptr_eq(&changed, &view.read(|cx| binding(&project, cx))));
}

#[gpui::test]
fn ruler_dialog_preserves_local_choices_through_disable_and_apply_replays_once(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let before = view.read(|cx| binding(&project, cx));
    assert!(!before.roll.use_global_ruler);
    click(&mut view, RULER);
    assert!(view.debug_bounds(DIALOG).is_some());
    click(&mut view, SECONDARY);
    assert!(view.debug_bounds("piano-roll-ruler-format-BEATS").is_none());
    click(&mut view, GLOBAL);
    click(&mut view, PRIMARY);
    assert!(view.debug_bounds("piano-roll-ruler-format-BEATS").is_none());
    click(&mut view, SECONDARY_ENABLE);
    click(&mut view, GLOBAL);
    click(&mut view, PRIMARY);
    click(&mut view, "piano-roll-ruler-format-SMPTE");
    click(&mut view, SECONDARY_ENABLE);
    click(&mut view, SECONDARY);
    click(&mut view, "piano-roll-ruler-format-SECONDS");
    assert!(Rc::ptr_eq(&before, &view.read(|cx| binding(&project, cx))));
    click(&mut view, OK);
    let after = view.read(|cx| binding(&project, cx));
    assert!(view.debug_bounds(DIALOG).is_none());
    assert!(view.debug_bounds("piano-roll-secondary-ruler").is_some());
    assert!(!after.roll.use_global_ruler);
    assert!(after.roll.secondary_ruler_enabled);
    assert_eq!(after.roll.primary_time_display, "SMPTE");
    assert_eq!(after.roll.secondary_time_display, "SECONDS");
    assert_eq!(after.revision, before.revision + 1);
    assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, before.roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, after.roll);
}

#[gpui::test]
fn cancel_escape_and_stale_dialog_leave_the_ruler_unchanged(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let initial = view.read(|cx| binding(&project, cx));
    click(&mut view, RULER);
    click(&mut view, GLOBAL);
    click(&mut view, "piano-roll-ruler-cancel");
    assert!(view.debug_bounds(DIALOG).is_none());
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));

    click(&mut view, RULER);
    click(&mut view, GLOBAL);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(DIALOG).is_none());
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));

    click(&mut view, TOGGLE);
    click(&mut view, RULER);
    click(&mut view, GLOBAL);
    // Exercise an externally dispatched history change even though Kit
    // intentionally routes ordinary keyboard input only inside the modal.
    assert!(view.update(|window, cx| shell.update(cx, |shell, cx| {
        shell.apply_project_command(crate::project::Command::Undo, window, cx)
    })));
    view.run_until_parked();
    assert!(view.debug_bounds(DIALOG).is_none());
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, initial.roll);
}

#[gpui::test]
fn opening_ruler_settles_pending_note_template_and_enter_applies_a_separate_edit(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "piano-roll-override");
    let override_text = "i <INSTR_ID> <START> <DUR> <FREQ> 120";
    replace_field(&mut view, "piano-roll-note-template", override_text);
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    click(&mut view, RULER);
    assert!(view.debug_bounds(DIALOG).is_some());
    let authored = view.read(|cx| binding(&project, cx));
    assert_eq!(authored.revision, original.revision + 1);
    assert_eq!(
        authored.roll.note_details[0].note_template.as_deref(),
        Some(override_text)
    );
    // Kit gives Enter to the focused global checkbox. It changes the
    // draft, disables the local settings and leaves the dialog open.
    crate::test_support::press_key(&mut view, "enter");
    assert!(view.debug_bounds(DIALOG).is_some());
    assert_eq!(view.read(|cx| binding(&project, cx)), authored);
    view.simulate_keystrokes("tab");
    view.update(|window, cx| {
        assert!(
            roll.read(cx)
                .ruler_cancel_focus(cx)
                .unwrap()
                .is_focused(window)
        );
    });
    view.simulate_keystrokes("tab");
    crate::test_support::press_key(&mut view, "enter");
    assert!(view.debug_bounds(DIALOG).is_none());
    let confirmed = view.read(|cx| binding(&project, cx));
    assert_eq!(confirmed.revision, authored.revision + 1);
    assert!(confirmed.roll.use_global_ruler);
    assert_eq!(confirmed.roll.note_details, authored.roll.note_details);
    assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, authored.roll);
}

#[gpui::test]
fn active_note_composition_blocks_timing_commands(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = view.read(|cx| editor(&shell, cx));
    let original = view.read(|cx| binding(&project, cx));
    let note = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "piano-roll-override");
    let input = view.read(|cx| roll.read(cx).template_input());
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx);
        })
    });
    view.run_until_parked();

    click(&mut view, RULER);
    assert!(view.debug_bounds(DIALOG).is_none());
    assert!(view.read(|cx| roll.read(cx).has_property_error()));
    click(&mut view, TOGGLE);
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));
}

#[gpui::test]
fn snap_press_cannot_survive_window_deactivation(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let initial = view.read(|cx| binding(&project, cx));
    let at = view.debug_bounds(TOGGLE).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, Left, mods);
    view.run_until_parked();
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_mouse_up(at, Left, mods);
    view.run_until_parked();
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));
    click(&mut view, TOGGLE);
    assert_eq!(
        view.read(|cx| binding(&project, cx)).revision,
        initial.revision + 1
    );
}

#[gpui::test]
fn escape_cancels_a_pending_timing_button_press(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let initial = view.read(|cx| binding(&project, cx));
    for control in [TOGGLE, RULER] {
        let point = view.debug_bounds(control).unwrap().center();
        let mods = Modifiers::default();
        view.simulate_mouse_move(point, None, mods);
        view.simulate_mouse_down(point, Left, mods);
        view.run_until_parked();
        view.simulate_keystrokes("escape");
        view.simulate_mouse_up(point, Left, mods);
        view.run_until_parked();
        assert!(view.debug_bounds(DIALOG).is_none());
        assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));
    }
}

#[gpui::test]
fn enter_on_cancel_discards_the_ruler_and_returns_grid_focus(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let editor = view.read(|cx| editor(&shell, cx));
    let initial = view.read(|cx| binding(&project, cx));
    click(&mut view, RULER);
    click(&mut view, GLOBAL);
    view.update(|window, cx| {
        let cancel = editor.read(cx).ruler_cancel_focus(cx).unwrap();
        window.focus(&cancel, cx);
    });
    view.run_until_parked();
    crate::test_support::press_key(&mut view, "enter");
    assert!(view.debug_bounds(DIALOG).is_none());
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));
    assert!(view.update(|window, cx| editor.read(cx).focus_handle().is_focused(window)));
}

#[gpui::test]
fn compacting_dock_drops_the_open_step_menu(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let initial = view.read(|cx| binding(&project, cx));
    click(&mut view, STEPS);
    assert!(view.debug_bounds("piano-roll-snap-SAMPLE").is_some());
    let area = view.read(|cx| shell.read(cx).area.clone());
    let resize = |view: &mut VisualTestContext, height| {
        view.update(|window, cx| {
            area.update(cx, |area, cx| {
                area.set_dock_size(DockPlacement::Bottom, px(height), window, cx);
            });
        });
        view.run_until_parked();
    };
    resize(&mut view, 97.);
    assert!(view.debug_bounds(STEPS).is_none());
    resize(&mut view, 260.);
    assert!(view.debug_bounds(STEPS).is_some());
    assert!(view.debug_bounds("piano-roll-snap-SAMPLE").is_none());
    assert!(Rc::ptr_eq(&initial, &view.read(|cx| binding(&project, cx))));
}
