//! Bin rolls with identical labels must never share selection or history.
use super::super::header_context::menu;
use super::*;
use crate::workbench::PanelKey;

const BINS: &str = include_str!("../../../../../../../rust/fixtures/clip-source-piano-roll.blue");
const ONE: &str = "clips-slot-0-0";
const TWO: &str = "clips-slot-1-0";

fn clips(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.activate_panel(PanelKey::Clips, window, cx))
    });
    view.run_until_parked();
}

fn enter(view: &mut VisualTestContext, slot: &'static str) {
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(view, slot);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
}

fn pending_delete(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> NoteEditRequest {
    clipboard::press_note(view, roll, 0, Modifiers::default());
    view.update(|w, cx| roll.update(cx, |r, cx| r.removal_request(w, cx).unwrap()))
}

fn float_roll(
    cx: &mut TestAppContext,
    main: &mut VisualTestContext,
    shell: &Entity<Workbench>,
) -> VisualTestContext {
    let pane = cx.read(|cx| shell.read(cx).score_panel().unwrap().id);
    main.update(|window, cx| shell.update(cx, |s, cx| s.float_panels(pane, false, window, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(pane).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    detached
}

fn rename_with_floating_roll(
    cx: &mut TestAppContext,
    main: &mut VisualTestContext,
    shell: &Entity<Workbench>,
) -> VisualTestContext {
    clips(main, shell);
    enter(main, ONE);
    let mut detached = float_roll(cx, main, shell);
    menu(main, ONE);
    click(main, "clips-menu-Edit clip…");
    clipboard::shortcut(main, "a");
    main.simulate_input("New name");
    main.run_until_parked();
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    detached
}

#[gpui::test]
fn floating_bin_delete_leaves_the_open_clip_name_publishable(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, BINS);
    let mut detached = rename_with_floating_roll(cx, &mut main, &shell);
    let before = cx.read(|cx| binding(&project, cx));
    let roll = cx.read(|cx| editor(&shell, cx));
    clipboard::press_note(&mut detached, &roll, 0, Modifiers::default());
    detached.simulate_keystrokes("delete");
    detached.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
    }
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    click(&mut main, "clips-edit-save");
    cx.read(|cx| {
        assert!(!shell.read(cx).clips_modal.active());
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        assert_eq!(doc.revision(), before.revision + 1);
        let clips = doc.clips_snapshot().unwrap();
        assert!(matches!(
            &clips.scenes[0].cells[0].content,
            blue_data::project::ClipsCellContent::Clip { name, .. } if name == "New name"
        ));
        assert_eq!(binding(&project, cx).roll.notes, before.roll.notes);
    });
}

#[gpui::test]
fn detached_history_cannot_strand_a_clips_form(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, BINS);
    clips(&mut main, &shell);
    // Put one deletion on each side of the history cursor, with real actions
    // available in both directions when the name draft acquires its revision.
    for slot in [TWO, ONE] {
        enter(&mut main, slot);
        main.dispatch_action(gpui_kit::component::input::SelectAll);
        main.run_until_parked();
        main.simulate_keystrokes("delete");
        main.run_until_parked();
        assert!(cx.read(|cx| binding(&project, cx)).roll.notes.is_empty());
    }
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    let mut detached = rename_with_floating_roll(cx, &mut main, &shell);
    let before = cx.read(|cx| binding(&project, cx));
    assert_eq!(before.roll.notes.len(), 1);
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(history.undo_label().is_some() && history.redo_label().is_some());
    });
    detached.dispatch_action(crate::UndoProject);
    detached.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);
    cx.simulate_prompt_answer("OK");
    detached.run_until_parked();
    detached.dispatch_action(crate::RedoProject);
    detached.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);
    cx.simulate_prompt_answer("OK");
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    click(&mut main, "clips-edit-save");
    cx.read(|cx| {
        assert!(!shell.read(cx).clips_modal.active());
        let doc = project.read(cx).history().unwrap().document();
        assert_eq!(doc.revision(), before.revision + 1);
        assert!(matches!(
            &doc.clips_snapshot().unwrap().scenes[0].cells[0].content,
            blue_data::project::ClipsCellContent::Clip { name, .. } if name == "New name"
        ));
    });
}

#[gpui::test]
fn clips_rename_blocks_detached_ruler_and_properties_until_dismissed(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, BINS);
    let mut detached = rename_with_floating_roll(cx, &mut main, &shell);
    let before = cx.read(|cx| binding(&project, cx));
    click(&mut detached, "piano-roll-ruler-config");
    assert!(detached.debug_bounds("piano-roll-ruler-dialog").is_none());
    click(&mut detached, "piano-roll-tab-properties");
    let field = "piano-roll-instrument-id";
    replace_field(&mut detached, field, "17");
    assert!(!cx.read(|cx| shell.read(cx).piano_property_draft(cx)));
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);

    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).clips_modal.active()));
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    click(&mut detached, "piano-roll-tab-notes");
    click(&mut detached, "piano-roll-ruler-config");
    assert!(detached.debug_bounds("piano-roll-ruler-dialog").is_some());
    detached.simulate_keystrokes("escape");
    detached.run_until_parked();
    click(&mut detached, "piano-roll-tab-properties");
    replace_field(&mut detached, field, "17");
    detached.simulate_keystrokes("enter");
    detached.run_until_parked();
    let after = cx.read(|cx| binding(&project, cx));
    assert_eq!(after.roll.instrument_id, "17");
    assert_eq!(after.revision, before.revision + 1);
    assert!(!cx.read(|cx| shell.read(cx).piano_property_draft(cx)));
}

#[gpui::test]
fn scene_placement_and_detached_ruler_exclude_one_another(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, BINS);
    clips(&mut main, &shell);
    enter(&mut main, ONE);
    let mut detached = float_roll(cx, &mut main, &shell);
    let show_placement = |main: &mut VisualTestContext| {
        main.update(|w, _| w.activate_window());
        main.run_until_parked();
        click(main, "clips-scene-actions-0");
        click(main, "clips-menu-Place in Score…");
    };
    let ruler = "piano-roll-ruler-config";
    let dialog = "piano-roll-ruler-dialog";
    show_placement(&mut main);
    assert!(main.debug_bounds("clips-transfer-dialog").is_some());
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    click(&mut detached, ruler);
    assert!(detached.debug_bounds(dialog).is_none());
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).clips_modal.active()));
    detached.update(|w, _| w.activate_window());
    detached.run_until_parked();
    click(&mut detached, ruler);
    assert!(detached.debug_bounds(dialog).is_some());
    show_placement(&mut main);
    assert!(main.debug_bounds("clips-transfer-dialog").is_none());
    assert!(detached.debug_bounds(dialog).is_some());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    cx.simulate_prompt_answer("OK");
}

#[gpui::test]
fn constrained_clips_keep_a_bin_reachable_at_maximum_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, BINS);
    clips(&mut view, &shell);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 300);
    let controls = view.debug_bounds("clips-controls").unwrap();
    let grid = view.debug_bounds("clips-grid").unwrap();
    let panel = view.debug_bounds("clips-panel").unwrap();
    assert!(controls.size.height > px(30.) && controls.bottom() <= grid.top() + px(1.));
    assert!(
        grid.intersect(&panel).size.height >= px(60.),
        "{grid:?} {panel:?}"
    );
    let slot = view.debug_bounds(TWO).unwrap();
    view.simulate_mouse_move(grid.center(), None, Modifiers::default());
    view.run_until_parked();
    let by = grid.center() - slot.center();
    for delta in [point(px(0.), by.y), point(by.x, px(0.))] {
        view.simulate_event(gpui::ScrollEvent {
            position: grid.center(),
            delta: gpui::ScrollDelta::Pixels(delta),
            ..Default::default()
        });
        view.run_until_parked();
    }
    let hit = view.debug_bounds(TWO).unwrap().intersect(&grid);
    assert!(
        hit.size.width >= px(400.) && hit.size.height >= px(30.),
        "{hit:?} initial {slot:?}, viewport {grid:?}, panel {panel:?}, controls {controls:?}"
    );
    view.simulate_click(hit.center(), Modifiers::default());
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.id, "two");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn bin_note_commands_own_keyboard_history_and_reload(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, BINS);
    clips(&mut view, &shell);
    let read = |cx: &App| binding(&project, cx);
    super::super::double_click(&mut view, ONE);
    let first = cx.read(read);
    assert_eq!(first.roll.id, "one");
    menu(&mut view, TWO);
    assert!(view.debug_bounds("clips-menu-Edit clip…").is_some());
    click(&mut view, "clips-menu-Edit Piano Roll");
    let second = cx.read(read);
    assert_ne!(first.owner, second.owner);
    assert_eq!(second.roll.id, "two");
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
        let crate::project::RollOwner::Clip(slot) = &owner.owner else {
            panic!("expected clip")
        };
        assert_eq!(
            doc.clips_piano_roll(slot, &owner.roll.id).unwrap().notes,
            owner.roll.notes
        );
    }
    assert!(
        doc.piano_roll(&doc.piano_roll_targets()[0].id)
            .unwrap()
            .notes
            .is_empty()
    );
}

#[gpui::test]
fn delayed_bin_delete_cannot_follow_reselection_or_a_detached_frame(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, BINS);
    clips(&mut main, &shell);
    enter(&mut main, ONE);
    let read = |cx: &App| binding(&project, cx);
    let before = cx.read(read);
    let roll = cx.read(|cx| editor(&shell, cx));
    let to = drag(&mut main, &roll);
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    release(&mut main, to);
    assert_eq!(cx.read(read), before);
    let late = pending_delete(&mut main, &roll);
    enter(&mut main, TWO);
    emit_edit(&mut main, &roll, late.clone());
    assert_eq!(cx.read(read).roll.id, "two");
    enter(&mut main, ONE);
    emit_edit(&mut main, &roll, late);
    assert_eq!(cx.read(read), before);
    let late = pending_delete(&mut main, &roll);
    let mut detached = float_roll(cx, &mut main, &shell);
    emit_edit(&mut detached, &roll, late);
    assert_eq!(cx.read(read), before);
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
fn bin_switch_settles_properties_against_the_original_owner(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, BINS);
    clips(&mut view, &shell);
    enter(&mut view, ONE);
    let read = |cx: &App| binding(&project, cx);
    let before = cx.read(read);
    settings_session::open_tall_form(&mut view, &shell);
    let field = "piano-roll-base-frequency";
    replace_field(&mut view, field, "0");
    enter(&mut view, TWO);
    assert_eq!(cx.read(read), before);
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    replace_field(&mut view, field, "432");
    enter(&mut view, TWO);
    let after = cx.read(read);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.roll.id, "two");
    assert_ne!(after.roll.base_frequency, 432.);
    // Switching with Properties open keeps the visible tab editable without
    // a mouse click and commits the new draft to the second clip alone.
    let roll = cx.read(|cx| editor(&shell, cx));
    assert_eq!(
        view.update(|w, cx| roll.read(cx).focused_property_row(w, cx)),
        Some(0)
    );
    view.dispatch_action(gpui_kit::component::input::SelectAll);
    view.simulate_input("17");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(read).roll.instrument_id, "17");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read).roll, after.roll);
    enter(&mut view, ONE);
    assert_eq!(cx.read(read).roll.base_frequency, 432.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(read).roll, before.roll);
}

#[gpui::test]
fn moving_a_bin_note_and_removing_its_owner_revoke_previous_input(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, BINS);
    clips(&mut view, &shell);
    enter(&mut view, ONE);
    let read = |cx: &App| binding(&project, cx);
    let before = cx.read(read);
    let roll = cx.read(|cx| editor(&shell, cx));
    let at = drag(&mut view, &roll);
    assert_eq!(cx.read(read), before);
    release(&mut view, at);
    let moved = cx.read(read);
    assert_eq!(moved.revision, before.revision + 1);
    assert_eq!(moved.keys, before.keys);
    assert_ne!(moved.roll.notes, before.roll.notes);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Move Piano Roll Note")
    );
    let stale = pending_delete(&mut view, &roll);
    menu(&mut view, ONE);
    click(&mut view, "clips-menu-Clear slot");
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    enter(&mut view, ONE);
    emit_edit(&mut view, &roll, stale);
    assert_eq!(cx.read(read).keys, moved.keys);
    assert_eq!(cx.read(read).roll, moved.roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
}
