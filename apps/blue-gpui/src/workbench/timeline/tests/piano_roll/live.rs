//! Live selection, cell enablement and the roll editor have distinct owners.
use super::super::header_context::menu;
use super::*;
use crate::workbench::PanelKey;
use blue_data::project::{BlueLiveSlot, BlueLiveTrigger};

const LIVE: &str = include_str!("../../../../../../../rust/fixtures/blue-live-piano-roll.blue");
const ONE: &str = "blue-live-cell-0-0";
const TWO: &str = "blue-live-cell-0-1";

fn live(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.activate_panel(PanelKey::BlueLive, window, cx))
    });
    view.run_until_parked();
}

fn enter(view: &mut VisualTestContext, slot: &'static str) {
    click(view, slot);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
}

fn selected(shell: &Entity<Workbench>, cx: &App) -> Option<String> {
    shell
        .read(cx)
        .blue_live
        .as_ref()
        .unwrap()
        .read(cx)
        .selected_id()
}

fn pending_delete(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> NoteEditRequest {
    clipboard::press_note(view, roll, 0, Modifiers::default());
    view.update(|w, cx| roll.update(cx, |r, cx| r.removal_request(w, cx).unwrap()))
}

#[gpui::test]
fn wrapped_live_controls_keep_the_second_cell_reachable_at_maximum_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 300);
    let space = view.debug_bounds("blue-live-space").unwrap();
    let slot = view.debug_bounds(TWO).unwrap();
    view.simulate_mouse_move(space.center(), None, Modifiers::default());
    view.simulate_event(gpui::ScrollEvent {
        position: space.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), space.center().y - slot.center().y)),
        ..Default::default()
    });
    view.run_until_parked();
    let grid = view.debug_bounds("blue-live-grid").unwrap();
    let cell = view.debug_bounds(TWO).unwrap();
    let hit = cell.intersect(&space).intersect(&grid);
    assert!(
        hit.size.width > px(30.) && hit.size.height > px(24.),
        "{space:?} {grid:?} {cell:?}"
    );
    menu(&mut view, TWO);
    let edit = "blue-live-menu-Edit Piano Roll";
    let button = view.debug_bounds(edit).unwrap();
    assert!(
        button.bottom() <= px(650.) && button.top() >= px(0.),
        "{button:?}"
    );
    click(&mut view, edit);
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.id, "two");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn narrow_live_space_scrolls_past_sets_to_a_whole_cell(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    view.simulate_resize(size(px(400.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    let space = view.debug_bounds("blue-live-space").unwrap();
    assert!(space.size.width <= px(400.));
    for horizontal in [false, true] {
        let slot = view.debug_bounds(ONE).unwrap();
        let delta = if horizontal {
            point(space.center().x - slot.center().x, px(0.))
        } else {
            point(px(0.), space.center().y - slot.center().y)
        };
        view.simulate_mouse_move(space.center(), None, Modifiers::default());
        view.simulate_event(gpui::ScrollEvent {
            position: space.center(),
            delta: gpui::ScrollDelta::Pixels(delta),
            touch_phase: gpui::TouchPhase::Started,
            ..Default::default()
        });
        view.run_until_parked();
    }
    let grid = view.debug_bounds("blue-live-grid").unwrap();
    let cell = view.debug_bounds(ONE).unwrap();
    assert!(
        space.contains(&cell.center()) && grid.contains(&cell.center()),
        "{space:?} {grid:?} {cell:?}"
    );
    enter(&mut view, ONE);
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.id, "one");
}

#[gpui::test]
fn live_roll_disabled_cell_owns_note_history_clipboard_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    let read = |cx: &App| binding(&project, cx);
    enter(&mut view, ONE);
    let first = cx.read(read);
    assert_eq!(first.roll.id, "one");
    menu(&mut view, TWO);
    assert!(view.debug_bounds("blue-live-menu-Enable").is_some());
    click(&mut view, "blue-live-menu-Edit Piano Roll");
    let second = cx.read(read);
    assert_eq!(second.roll.id, "two");
    assert_ne!(first.keys, second.keys);
    let roll = cx.read(|cx| editor(&shell, cx));
    assert!(view.update(|w, cx| roll.read(cx).focus_handle().is_focused(w)));
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.inspected_placement().is_none());
        assert!(p.score_selection().is_empty());
        assert!(!shell.read(cx).can_audition(cx));
        assert!(!p.history().unwrap().dirty());
    });
    view.dispatch_action(gpui_kit::component::input::SelectAll);
    view.run_until_parked();
    clipboard::shortcut(&mut view, "x");
    let cut = cx.read(read);
    assert!(cut.roll.notes.is_empty());
    assert_eq!(cut.revision, second.revision + 1);
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Cut Piano Roll Notes")
        );
        assert!(p.piano_note_clipboard().is_some());
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read).keys, second.keys);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(read).roll.notes.is_empty());
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    for owner in [first, cut] {
        let crate::project::RollOwner::Live(slot) = &owner.owner else {
            panic!("expected Live roll")
        };
        assert_eq!(
            doc.blue_live_piano_roll(slot, &owner.roll.id)
                .unwrap()
                .notes,
            owner.roll.notes
        );
    }
    let cells = doc.blue_live().unwrap().cells;
    assert!(cells.iter().find(|c| c.id == "one").unwrap().enabled);
    assert!(!cells.iter().find(|c| c.id == "two").unwrap().enabled);
    assert!(
        doc.piano_roll(&doc.piano_roll_targets()[0].id)
            .unwrap()
            .notes
            .is_empty()
    );
}

#[gpui::test]
fn live_roll_gesture_changes_only_the_next_explicit_selected_trigger(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    enter(&mut view, TWO);
    let read = |cx: &App| binding(&project, cx);
    let prepare = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        let selected = doc
            .prepare_blue_live_trigger(BlueLiveTrigger::Selected("two".into()))
            .unwrap();
        let enabled = doc
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap();
        (selected.notes, enabled.notes)
    };
    let before = cx.read(read);
    let initial = cx.read(prepare);
    let roll = cx.read(|cx| editor(&shell, cx));
    let cancel = drag(&mut view, &roll);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, cancel);
    assert_eq!(cx.read(read), before);
    let to = drag(&mut view, &roll);
    assert_eq!(cx.read(read), before);
    release(&mut view, to);
    let after = cx.read(read);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.keys, before.keys);
    let moved = cx.read(prepare);
    assert_ne!(moved.0, initial.0);
    assert_eq!(moved.1, initial.1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(prepare), initial);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(prepare), moved);
}

#[gpui::test]
fn live_roll_follows_row_insert_but_rejects_retired_requests(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    let read = |cx: &App| binding(&project, cx);
    enter(&mut view, ONE);
    let before = cx.read(read);
    let roll = cx.read(|cx| editor(&shell, cx));
    let late = pending_delete(&mut view, &roll);
    enter(&mut view, TWO);
    emit_edit(&mut view, &roll, late.clone());
    assert_eq!(cx.read(read).roll.id, "two");
    enter(&mut view, ONE);
    emit_edit(&mut view, &roll, late);
    assert_eq!(cx.read(read), before);
    let late = pending_delete(&mut view, &roll);
    menu(&mut view, ONE);
    click(&mut view, "blue-live-menu-Insert Row Before");
    let shifted = cx.read(read);
    assert_eq!(shifted.roll.id, "one");
    assert_eq!(shifted.keys, before.keys);
    assert_eq!(
        shifted.owner,
        crate::project::RollOwner::Live(BlueLiveSlot { column: 0, row: 1 })
    );
    emit_edit(&mut view, &roll, late);
    assert_eq!(cx.read(read), shifted);
    menu(&mut view, TWO);
    click(&mut view, "blue-live-menu-Remove");
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    enter(&mut view, TWO);
    assert_eq!(cx.read(read).keys, before.keys);
}

#[gpui::test]
fn live_roll_keyboard_reveal_and_detached_editor_keep_distinct_focus(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, LIVE);
    live(&mut main, &shell);
    let read = |cx: &App| binding(&project, cx);
    // Toggling leaves Live Space focused. Enter and Space may open the
    // selected roll without toggling it again or starting playback.
    for key in ["enter", "space"] {
        click(&mut main, ONE);
        let start = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
        super::super::double_click(&mut main, ONE);
        let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
        assert_eq!(revision, start + 1);
        main.simulate_keystrokes(key);
        main.run_until_parked();
        let active = cx.read(read);
        assert_eq!(active.roll.id, "one");
        assert_eq!(active.revision, revision);
        let roll = cx.read(|cx| editor(&shell, cx));
        assert!(main.update(|w, cx| roll.read(cx).focus_handle().is_focused(w)));
    }
    let roll = cx.read(|cx| editor(&shell, cx));
    let late = pending_delete(&mut main, &roll);
    let pane = cx.read(|cx| shell.read(cx).score_panel().unwrap().id);
    main.update(|window, cx| shell.update(cx, |s, cx| s.float_panels(pane, false, window, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(pane).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    let before = cx.read(read);
    emit_edit(&mut detached, &roll, late);
    assert_eq!(cx.read(read), before);
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    enter(&mut main, TWO);
    detached.run_until_parked();
    assert!(detached.debug_bounds(GRID).is_some());
    assert!(detached.update(|w, cx| roll.read(cx).focus_handle().is_focused(w)));
    detached.dispatch_action(gpui_kit::component::input::SelectAll);
    detached.run_until_parked();
    detached.simulate_keystrokes("delete");
    detached.run_until_parked();
    let after = cx.read(read);
    assert_eq!(after.roll.id, "two");
    assert!(after.roll.notes.is_empty());
    assert_eq!(after.revision, before.revision + 1);
}

#[gpui::test]
fn same_cell_menu_keeps_its_command_after_tuning_and_a_save_conflict(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    enter(&mut view, ONE);
    let read = |cx: &App| binding(&project, cx);
    let before = cx.read(read);
    settings_session::open_tall_form(&mut view, &shell);
    let field = "piano-roll-base-frequency";
    replace_field(&mut view, field, "432");
    menu(&mut view, ONE);
    click(&mut view, "blue-live-menu-Disable");
    let after = cx.read(read);
    assert_eq!(after.roll.base_frequency, 432.);
    assert_eq!(after.revision, before.revision + 2);
    let enabled = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .blue_live()
            .unwrap()
            .cells
            .iter()
            .find(|cell| cell.id == "one")
            .unwrap()
            .enabled
    };
    assert!(!cx.read(enabled));
    let path = dir.path().join("score.blue");
    std::fs::write(&path, "competing save").unwrap();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "competing save");
    assert_eq!(cx.read(read), after);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(enabled));
    assert_eq!(cx.read(read).roll, after.roll);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read).roll, before.roll);
}

#[gpui::test]
fn live_roll_switch_respects_source_and_properties_drafts(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    click(&mut view, "blue-live-cell-1-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.dispatch_action(gpui_kit::component::input::SelectAll);
    view.simulate_input("i1 0 1 880 0.1");
    view.run_until_parked();
    click(&mut view, ONE);
    assert!(view.debug_bounds("blue-live-score-editor").is_some());
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    click(&mut view, "blue-live-apply-text");
    click(&mut view, "blue-live-revert-text");
    enter(&mut view, ONE);
    let read = |cx: &App| binding(&project, cx);
    let before = cx.read(read);
    assert_eq!(before.roll.id, "one");
    settings_session::open_tall_form(&mut view, &shell);
    let field = "piano-roll-base-frequency";
    replace_field(&mut view, field, "0");
    click(&mut view, TWO);
    assert_eq!(cx.read(|cx| selected(&shell, cx)).as_deref(), Some("one"));
    assert_eq!(cx.read(read), before);
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    replace_field(&mut view, field, "432");
    menu(&mut view, TWO);
    click(&mut view, "blue-live-menu-Edit Piano Roll");
    let after = cx.read(read);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.roll.id, "two");
    assert_ne!(after.roll.base_frequency, 432.);
    enter(&mut view, ONE);
    assert_eq!(cx.read(read).roll.base_frequency, 432.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read).roll, before.roll);
}

#[gpui::test]
fn live_cell_selection_keeps_repeat_trigger_and_copy_in_live_space(cx: &mut TestAppContext) {
    use crate::engine::input::{Performer, Port};
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    let panel = cx.read(|cx| shell.read(cx).blue_live.clone().unwrap());
    let port = cx.read(|cx| Port::for_document(project.read(cx).history().unwrap().document()));
    let _worker = Performer::new(port.clone());
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        });
    });
    view.run_until_parked();
    click(&mut view, TWO);
    assert!(view.update(|w, cx| panel.read(cx).focus_handle(cx).is_focused(w)));
    assert!(cx.read(|cx| project.read(cx).inspected_live_cell().is_none()));
    clipboard::shortcut(&mut view, "c");
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let copy = crate::workbench::library_transfer::current(cx).unwrap();
        assert_eq!(copy.xml, doc.blue_live_object_xml("two").unwrap());
    });
    clipboard::shortcut(&mut view, "t");
    let batch = port.queued_notes();
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].len(), 1);
    assert_eq!(batch[0][0].onset_seconds, 0.5);
    click(&mut view, "blue-live-repeat");
    assert!(cx.read(|cx| panel.read(cx).repeat_active()));
    click(&mut view, ONE);
    assert!(cx.read(|cx| panel.read(cx).repeat_active()));
    assert_eq!(cx.read(|cx| selected(&shell, cx)).as_deref(), Some("one"));
    assert_eq!(port.queued_notes().len(), 1);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| panel.read(cx).repeat_active()));
}

#[gpui::test]
fn changing_live_cells_retires_only_the_live_inspection(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    for (slot, id) in [
        ("blue-live-cell-1-1", None),
        ("blue-live-cell-1-0", Some("text")),
        (TWO, Some("two")),
    ] {
        enter(&mut view, ONE);
        assert_eq!(cx.read(|cx| binding(&project, cx)).roll.id, "one");
        click(&mut view, slot);
        assert_eq!(cx.read(|cx| selected(&shell, cx)).as_deref(), id);
        assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    }
    super::super::double_click(&mut view, TWO);
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    view.simulate_keystrokes("space");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.id, "two");
}

#[gpui::test]
fn live_roll_unconfirmed_note_composition_keeps_the_trigger_owner(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (_dir, shell, project, mut view) = setup_active(cx, LIVE);
    live(&mut view, &shell);
    enter(&mut view, ONE);
    let original = cx.read(|cx| binding(&project, cx));
    let roll = cx.read(|cx| editor(&shell, cx));
    clipboard::press_note(&mut view, &roll, 0, Modifiers::default());
    click(&mut view, "piano-roll-override");
    let input = cx.read(|cx| roll.read(cx).template_input());
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx)
        })
    });
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).is_composing()));
    click(&mut view, TWO);
    view.update(|window, cx| {
        assert!(gpui_kit::Focusable::focus_handle(&input, cx).is_focused(window));
        assert!(input.read(cx).is_composing());
    });
    assert_eq!(cx.read(|cx| selected(&shell, cx)).as_deref(), Some("one"));
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);
    assert!(cx.read(|cx| roll.read(cx).has_property_error()));
}
