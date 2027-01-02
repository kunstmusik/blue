mod bins;
mod clipboard;
mod field_lane;
mod field_stepper;
mod fields;
mod fields_session;
mod group_save;
mod groups;
mod live;
mod local_zoom;
mod menu;
mod override_session;
mod ruler;
mod scale_session;
mod scales;
mod settings;
mod settings_session;
mod sources;
mod structure;
mod timing;

use super::*;
use crate::{
    project::PianoRollBinding,
    workbench::piano_roll::{NoteEditRequest, PianoRollEditor},
};
use gpui::{
    CursorStyle, MouseButton::Left, MouseExitEvent, Pixels, Point, ScrollDelta, ScrollEvent,
};
use std::{path::Path, rc::Rc, sync::atomic::Ordering};

const GRID: &str = "piano-roll-grid";

fn fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/soundObjects/pianoRoll.blue"),
    )
    .unwrap()
}

fn setup_active(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, project, mut view) = setup(cx, xml);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    (dir, shell, project, view)
}

fn editor(shell: &Entity<Workbench>, cx: &App) -> Entity<PianoRollEditor> {
    shell.read(cx).score_panel().unwrap().piano_roll.clone()
}

fn binding(project: &Entity<ProjectEditor>, cx: &App) -> Rc<PianoRollBinding> {
    project.read(cx).inspected_piano_roll().unwrap()
}

fn drag(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> Point<Pixels> {
    let note = view.update(|_, cx| roll.read(cx).note_bounds(0).unwrap());
    let from = point(note.left() + px(16.), note.center().y);
    let to = from + point(px(64.), px(-15.));
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(
        grid.contains(&from) && grid.contains(&to),
        "{grid:?} {note:?}"
    );
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    to
}

fn release(view: &mut VisualTestContext, to: Point<Pixels>) {
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
}

fn defer_edit(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> NoteEditRequest {
    view.update(|window, cx| {
        let request = roll.update(cx, |e, _| e.defer_gesture_for_test());
        assert!(roll.read(cx).request_is_current(&request, window, cx));
        request
    })
}

fn emit_edit(
    view: &mut VisualTestContext,
    roll: &Entity<PianoRollEditor>,
    request: NoteEditRequest,
) {
    view.update(|_, cx| roll.update(cx, |_, cx| cx.emit(request)));
    view.run_until_parked();
}

fn focus_roll(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) {
    view.update(|window, cx| {
        let focus = roll.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    });
    view.run_until_parked();
}

fn shift_only() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

fn empty_note_point(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>) -> Point<Pixels> {
    let hit = view.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let pos = point(hit.left() + px(338.), hit.center().y);
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(grid.contains(&pos), "{grid:?} {pos:?}");
    pos
}

#[gpui::test]
fn creation_previews_initial_duration_and_uses_actual_release_position(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let index = original.roll.notes.len();
    let press = empty_note_point(&mut view, &roll);
    let previous = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(previous, Modifiers::default());
    view.simulate_click(previous, shift_only());
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), None);
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(index)), None);
    view.simulate_click(previous, shift_only());
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));

    view.simulate_mouse_down(press, Left, shift_only());
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).preview_note(index)),
        Some((5., 1.))
    );
    assert_eq!(
        cx.read(|cx| roll.read(cx).paint_order().unwrap().last().copied()),
        Some(index)
    );
    let moved = press + point(px(25.), px(-15.));
    view.simulate_mouse_move(moved, Left, shift_only());
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).preview_note(index)),
        Some((5., 2.))
    );
    assert!(Rc::ptr_eq(&cx.read(|cx| binding(&project, cx)), &original));

    release(&mut view, press + point(px(90.), px(-15.)));
    let added = cx.read(|cx| binding(&project, cx));
    let note = &added.roll.notes[index];
    assert_eq!(
        (note.start, note.duration, note.octave, note.scale_degree),
        (5., 3., 8, 0)
    );
    assert_eq!(added.revision, original.revision + 1);
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(index)), None);
}

#[gpui::test]
fn creation_click_keeps_its_initial_duration_when_mouse_up_shifts(cx: &mut TestAppContext) {
    for snap in [true, false] {
        let mut xml = fixture();
        if !snap {
            xml = xml.replace(
                "<snapEnabled>true</snapEnabled>",
                "<snapEnabled>false</snapEnabled>",
            );
        }
        let (_dir, shell, project, mut view) = setup_active(cx, &xml);
        click(&mut view, FIRST);
        let roll = cx.read(|cx| editor(&shell, cx));
        let original = cx.read(|cx| binding(&project, cx));
        assert_eq!(original.roll.snap_enabled, snap);
        let index = original.roll.notes.len();
        let press = empty_note_point(&mut view, &roll);
        view.simulate_mouse_down(press, Left, shift_only());
        view.run_until_parked();
        let (start, duration) = cx.read(|cx| roll.read(cx).preview_note(index).unwrap());
        assert_eq!(duration, if snap { 1. } else { 5. / 64. });

        release(&mut view, press + point(px(1.), px(0.)));
        let added = cx.read(|cx| binding(&project, cx));
        let note = &added.roll.notes[index];
        assert_eq!((note.start, note.duration), (start, duration));
    }
}

#[gpui::test]
fn creation_keeps_selection_and_cancels_on_escape_outside_release_and_delete(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let snapshot = |cx: &App| binding(&project, cx);
    let original = cx.read(snapshot);
    let index = original.roll.notes.len();
    let press = empty_note_point(&mut view, &roll);

    for escape in [true, false] {
        view.simulate_mouse_down(press, Left, shift_only());
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| roll.read(cx).preview_note(index)),
            Some((5., 1.))
        );
        let end = if escape {
            let consumed = view.update(|window, cx| {
                window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
            });
            assert!(consumed);
            press
        } else {
            point(px(2.), px(2.))
        };
        release(&mut view, end);
        assert_eq!(cx.read(snapshot), original);
        assert_eq!(cx.read(|cx| roll.read(cx).preview_note(index)), None);
    }

    // Even with no selected note, keyboard removal consumes the keystroke and discards the preview.
    view.simulate_mouse_down(press, Left, shift_only());
    let consumed = view.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("delete").unwrap(), cx)
    });
    assert!(consumed);
    release(&mut view, press);
    assert_eq!(cx.read(snapshot), original);

    // A focused text input owns Backspace even when a PianoRoll note is selected.
    let note = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());
    let field = view.debug_bounds("score-properties-name").unwrap().center();
    view.simulate_click(field, Modifiers::default());
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert_eq!(cx.read(snapshot), original);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
}

#[gpui::test]
fn pending_keyboard_removal_dies_on_blur_and_same_turn_tab_switch(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    let note = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    view.simulate_click(note, Modifiers::default());

    let pending = view
        .update(|window, cx| roll.update(cx, |roll, cx| roll.removal_request(window, cx).unwrap()));
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    focus_roll(&mut view, &roll);
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, pending);
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);

    view.update(|window, cx| {
        let pending = roll.update(cx, |roll, cx| roll.removal_request(window, cx).unwrap());
        shell.update(cx, |shell, cx| {
            shell.show_output(window, cx);
            shell.show_panel(shell.score_panel().unwrap().id, window, cx);
        });
        roll.update(cx, |_, cx| cx.emit(pending));
    });
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_some());
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);

    focus_roll(&mut view, &roll);
    view.simulate_keystrokes("delete");
    view.run_until_parked();
    let removed = cx.read(|cx| binding(&project, cx));
    assert_eq!(removed.roll.notes, original.roll.notes[1..]);
}

#[gpui::test]
fn detached_roll_edits_the_same_notes_and_rejects_a_queued_main_window_edit(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup_active(cx, &fixture());
    click(&mut main, FIRST);
    let (roll, panel) = cx.read(|cx| {
        let panel = shell.read(cx).score_panel().unwrap();
        (panel.piano_roll.clone(), panel.id)
    });
    let original = cx.read(|cx| binding(&project, cx));
    let first = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    main.simulate_click(first, Modifiers::default());
    let queued = main
        .update(|window, cx| roll.update(cx, |roll, cx| roll.removal_request(window, cx).unwrap()));

    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    assert!(child.debug_bounds(GRID).is_some());

    emit_edit(&mut child, &roll, queued);
    assert_eq!(cx.read(|cx| binding(&project, cx)), original);

    let first = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap().center());
    child.simulate_click(first, Modifiers::default());
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    child.simulate_keystrokes("delete");
    child.run_until_parked();
    let edited = cx.read(|cx| binding(&project, cx));
    assert_eq!(edited.roll.notes, original.roll.notes[1..]);

    main.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.dock_floating(panel, false, window, cx)
        });
    });
    main.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).frames.host(panel).is_none()));
    assert!(main.debug_bounds(GRID).is_some());
    assert_eq!(cx.read(|cx| editor(&shell, cx)), roll);

    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes,
        original.roll.notes
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    main.dispatch_action(crate::RedoProject);
    main.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes,
        edited.roll.notes
    );
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
#[ignore = "opt-in headless Piano Roll note move and history measurement"]
fn desktop_composition_edit_piano_roll(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    assert_eq!(original.roll.notes.len(), 11);
    let mut moved = original.roll.clone();
    moved.notes[0].start = 1.;
    moved.notes[0].scale_degree = 1;
    assert_ne!(original.roll, moved);
    crate::test_support::composition::measure_edit_history(
        "piano-roll",
        &mut view,
        |view| {
            let to = drag(view, &roll);
            view.read(|cx| assert_eq!(binding(&project, cx).roll, original.roll));
            to
        },
        |view, to| view.simulate_mouse_up(to, Left, Modifiers::default()),
        |cx, edited| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.dirty(), edited);
            assert_eq!(
                history.undo_label(),
                edited.then_some("Move Piano Roll Note")
            );
            assert_eq!(
                &binding(&project, cx).roll,
                if edited { &moved } else { &original.roll }
            );
        },
    );
}

#[gpui::test]
fn a_note_move_uses_the_roll_scale_and_publishes_once(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    assert!(view.debug_bounds("score-properties-name").is_some());
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let get_csd = |cx: &App| project.read(cx).csd().unwrap();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let original = cx.read(bound);
    let before = cx.read(get_csd);
    assert_eq!((original.roll.degrees, original.roll.notes.len()), (13, 11));
    assert_eq!(original.roll.snap_beats, Some(1.));
    assert_eq!(
        view.debug_bounds("piano-roll-pitch-header")
            .unwrap()
            .size
            .width,
        px(72.)
    );
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    let to = drag(&mut view, &roll);
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(cx.read(bound), original);
    assert!(!cx.read(dirty));
    release(&mut view, to);
    let after = cx.read(bound);
    let mut expected = original.roll.clone();
    expected.notes[0].start = 1.;
    expected.notes[0].scale_degree = 1;
    assert_eq!(after.roll, expected);
    assert_eq!(after.revision, original.revision + 1);
    assert!(cx.read(dirty));
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert!(token.load(Ordering::Acquire));
    assert_ne!(cx.read(get_csd), before);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Move Piano Roll Note")
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let targets = doc.piano_roll_targets();
    assert_eq!(targets.len(), 3);
    assert_eq!(
        doc.piano_roll(&targets[0].id).unwrap().notes,
        expected.notes
    );
    assert_eq!(reopened.csd(), Some(cx.read(get_csd)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(get_csd), before);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, expected);
    assert!(!cx.read(dirty));
}

#[gpui::test]
fn stale_and_cancelled_note_drags_cannot_consume_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    let held = drag(&mut view, &roll);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    release(&mut view, held);
    let undone = cx.read(bound);
    assert_eq!(undone.roll, original.roll);
    let to = drag(&mut view, &roll);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, to);
    assert_eq!(cx.read(bound), undone);
    drag(&mut view, &roll);
    release(&mut view, point(px(3.), px(3.)));
    assert_eq!(cx.read(bound), undone);
    let to = drag(&mut view, &roll);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    release(&mut view, to);
    assert_eq!(cx.read(bound), undone);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Move Piano Roll Note")
    );
}

#[gpui::test]
fn a_click_selects_without_snapping_and_a_delayed_patch_cannot_target_a_sibling(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let first = cx.read(|cx| binding(&project, cx));
    let roll = cx.read(|cx| editor(&shell, cx));
    let note = cx.read(|cx| roll.read(cx).note_bounds(0).unwrap());
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);

    click(&mut view, FIRST);
    assert!(Rc::ptr_eq(&first, &cx.read(|cx| binding(&project, cx))));
    drag(&mut view, &roll);
    let sibling_request = defer_edit(&mut view, &roll);
    click(&mut view, SECOND);
    let second = cx.read(|cx| binding(&project, cx));
    assert_ne!(first.roll.id, second.roll.id);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), None);
    emit_edit(&mut view, &roll, sibling_request);
    assert_eq!(cx.read(|cx| binding(&project, cx)), second);

    click(&mut view, FIRST);
    drag(&mut view, &roll);
    let roundtrip_request = defer_edit(&mut view, &roll);
    click(&mut view, SECOND);
    click(&mut view, FIRST);
    focus_roll(&mut view, &roll);
    emit_edit(&mut view, &roll, roundtrip_request);
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);

    drag(&mut view, &roll);
    let earlier_press = defer_edit(&mut view, &roll);
    let other_note = cx.read(|cx| roll.read(cx).note_bounds(2).unwrap());
    view.simulate_click(other_note.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(2));
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    emit_edit(&mut view, &roll, earlier_press);
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn switching_to_output_invalidates_a_move_in_the_same_event_turn(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let first = cx.read(|cx| binding(&project, cx));
    drag(&mut view, &roll);
    let queued = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.show_output(window, cx));
        roll.update(cx, |_, cx| cx.emit(queued));
    });
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_none());
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pending_properties_block_note_moves_and_dock_changes_cancel_previews(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let initial = cx.read(bound);
    replace_field(&mut view, "score-properties-duration", "0");
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert_eq!(cx.read(bound), initial);
    replace_field(&mut view, "score-properties-duration", "7");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let updated = cx.read(bound);
    assert_eq!(updated.roll.duration_beats, 7.);
    assert_eq!(updated.roll.notes, initial.roll.notes);

    let to = drag(&mut view, &roll);
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_none());
    release(&mut view, to);
    assert_eq!(cx.read(bound), updated);
    click(&mut view, FIRST);
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    assert_eq!(cx.read(bound).revision, updated.revision + 1);
}

#[gpui::test]
fn piano_roll_keeps_a_visible_note_at_maximum_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, FIRST);
    let initial = cx.read(|cx| binding(&project, cx));
    let roll = cx.read(|cx| editor(&shell, cx));
    let before = cx.read(|cx| roll.read(cx).note_bounds(0).unwrap());
    view.simulate_click(before.center(), Modifiers::default());
    view.run_until_parked();
    view.simulate_resize(size(px(780.), px(640.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    let grid = view.debug_bounds(GRID).unwrap();
    assert_eq!(cx.read(zoom::percent), 300);
    assert!(
        grid.size.height >= px(45.) && grid.size.width >= px(60.),
        "{grid:?}"
    );
    let note = view.update(|_, cx| roll.read(cx).note_bounds(0).unwrap());
    assert_eq!(note.size.height, px(39.));
    let hit = note.intersect(&grid);
    assert!(
        hit.size.height >= px(30.) && hit.size.width >= px(30.),
        "{note:?} {grid:?}"
    );
    view.simulate_click(hit.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert_eq!(cx.read(|cx| binding(&project, cx)), initial);
}

#[gpui::test]
fn release_below_the_last_pitch_cancels_the_note_move(cx: &mut TestAppContext) {
    let mut xml = fixture().replacen("<noteHeight>15", "<noteHeight>5", 1);
    let scale = xml.find("<scaleName>bohlen-p_et.scl").unwrap();
    let start = scale + xml[scale..].find("<ratios>").unwrap();
    let end = start + xml[start..].find("</ratios>").unwrap();
    xml.replace_range(start..end, "<ratios><ratio>1</ratio>");
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    assert_eq!(original.roll.degrees, 1);
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(|cx| binding(&project, cx));
    assert_eq!(undone.roll, original.roll);
    let grid = view.debug_bounds(GRID).unwrap();
    let blank = grid.origin + point(px(110.), px(100.));
    assert!(grid.contains(&blank));
    drag(&mut view, &roll);
    view.simulate_mouse_move(blank, Left, Modifiers::default());
    release(&mut view, blank);
    assert_eq!(cx.read(|cx| binding(&project, cx)), undone);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Move Piano Roll Note")
    );
}

fn edge_drag(
    view: &mut VisualTestContext,
    roll: &Entity<PianoRollEditor>,
    index: usize,
    left_edge: bool,
    dx: f32,
) -> Point<Pixels> {
    let note = view.update(|_, cx| roll.read(cx).note_hit_bounds(index).unwrap());
    let from = if left_edge {
        point(note.left() + px(2.), note.center().y)
    } else {
        point(note.right() - px(3.), note.center().y)
    };
    let to = from + point(px(dx), px(0.));
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(
        grid.contains(&from) && grid.contains(&to),
        "{grid:?} {note:?} {from:?} {to:?}"
    );
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.run_until_parked();
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    to
}

#[gpui::test]
fn resizing_both_edges_tracks_cursor_preview_save_history_branching_and_failed_publish(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let get_csd = |cx: &App| project.read(cx).csd().unwrap();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let original = cx.read(bound);
    let original_csd = cx.read(get_csd);
    let original_extent = cx.read(|cx| roll.read(cx).extent_end().unwrap());
    let note_hit = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());

    // Hover cursor matches edge vs body and stays absent during a body move.
    let mods = Modifiers::default();
    let right_edge = point(note_hit.right() - px(3.), note_hit.center().y);
    let left_edge = point(note_hit.left() + px(2.), note_hit.center().y);
    let body = note_hit.center();
    view.simulate_mouse_move(right_edge, None, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).cursor_style()),
        Some(CursorStyle::ResizeLeftRight)
    );
    view.simulate_mouse_move(body, None, mods);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).cursor_style()), None);
    view.simulate_mouse_move(left_edge, None, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| roll.read(cx).cursor_style()),
        Some(CursorStyle::ResizeLeftRight)
    );
    // Body move keeps resize cursor off.
    let moved_to = drag(&mut view, &roll);
    assert_eq!(cx.read(|cx| roll.read(cx).cursor_style()), None);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, moved_to);
    assert_eq!(cx.read(bound), original);

    // The Notes controls stay mounted after a cancelled drag.
    assert!(view.debug_bounds("piano-roll-time-ruler").is_some());
    assert!(view.debug_bounds("piano-roll-pitch-header").is_some());

    // First trim: preview at -128px (duration 2), release at -64px (duration 3).
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    let preview_at = edge_drag(&mut view, &roll, 0, false, -128.);
    assert_eq!(
        cx.read(|cx| roll.read(cx).cursor_style()),
        Some(CursorStyle::ResizeLeftRight)
    );
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(0)), Some((0., 2.)));
    let order = cx.read(|cx| roll.read(cx).paint_order().unwrap());
    assert_eq!(order.len(), original.roll.notes.len());
    assert_eq!(order.last().copied(), Some(0));
    assert_eq!(order.iter().filter(|&&i| i == 0).count(), 1);
    assert_eq!(
        cx.read(|cx| roll.read(cx).extent_end().unwrap()),
        original_extent
    );
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(cx.read(bound), original);
    assert!(!cx.read(dirty));
    // Release at a different final pointer position from the last preview.
    let final_right = preview_at + point(px(64.), px(0.));
    view.simulate_mouse_move(preview_at, Left, mods);
    release(&mut view, final_right);
    let after_first = cx.read(bound);
    let first_csd = cx.read(get_csd);
    let mut expected_first = original.roll.clone();
    expected_first.notes[0].duration = 3.;
    assert_eq!(after_first.roll, expected_first);
    assert_eq!(after_first.revision, original.revision + 1);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert!(cx.read(dirty));
    assert!(token.load(Ordering::Acquire));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Resize Piano Roll Note")
    );
    assert!(first_csd.contains("i1\t5.0\t2.25\t261.62558\t261.62558\t80\t0\t1"));
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));

    // Save between trims and verify reopened disposable copy matches first trim.
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened_first = ProjectEditor::open(dir.path().join("score.blue"), true);
    let first_doc = reopened_first.history().unwrap().document();
    let first_targets = first_doc.piano_roll_targets();
    assert_eq!(
        first_doc.piano_roll(&first_targets[0].id).unwrap().notes,
        expected_first.notes
    );
    assert_eq!(reopened_first.csd(), Some(first_csd.clone()));

    // Second trim: left edge dragged +64px from (0, 3) to (1, 2).
    let token2 = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    let left_to = edge_drag(&mut view, &roll, 0, true, 64.);
    assert_eq!(cx.read(|cx| roll.read(cx).preview_note(0)), Some((1., 2.)));
    assert!(!token2.load(Ordering::Acquire));
    assert!(!cx.read(dirty));
    release(&mut view, left_to);
    let after_second = cx.read(bound);
    let second_csd = cx.read(get_csd);
    let mut expected_second = expected_first.clone();
    expected_second.notes[0].start = 1.;
    expected_second.notes[0].duration = 2.;
    assert_eq!(after_second.roll, expected_second);
    assert_eq!(after_second.revision, original.revision + 2);
    assert!(cx.read(dirty));
    assert!(token2.load(Ordering::Acquire));
    assert!(second_csd.contains("i1\t5.75\t1.5\t261.62558\t261.62558\t80\t0\t1"));
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));

    // Failed publication leaves disk file, dirty flag and undo/redo intact.
    let path = dir.path().join("score.blue");
    let external = std::fs::read_to_string(&path).unwrap() + "\n<!-- external -->\n";
    std::fs::write(&path, &external).unwrap();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    assert!(cx.read(dirty));
    assert_eq!(cx.read(bound).roll, expected_second);

    // Undo/redo across the saved state.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, expected_first);
    assert_eq!(cx.read(get_csd), first_csd);
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(get_csd), original_csd);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, expected_first);
    assert!(!cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, expected_second);
    assert!(cx.read(dirty));

    // Undo second trim and branch with a new edit: redo clears, revision advances.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let branch_to = edge_drag(&mut view, &roll, 0, false, 64.);
    release(&mut view, branch_to);
    let branched = cx.read(bound);
    assert_eq!(branched.roll.notes[0].duration, 4.);
    assert!(branched.revision > after_second.revision);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        None
    );
}

#[gpui::test]
fn resize_keeps_preview_extent_frozen_until_commit(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original_extent = cx.read(|cx| roll.read(cx).extent_end().unwrap());
    let note_hit = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let from = point(note_hit.right() - px(3.), note_hit.center().y);
    // Drag past the initial 8-beat note range while keeping inside the visible grid.
    let grid = view.debug_bounds(GRID).unwrap();
    let to = point((grid.right() - px(24.)).min(from.x + px(512.)), from.y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    let preview = cx.read(|cx| roll.read(cx).preview_note(0).unwrap());
    assert!(preview.1 > 8., "{preview:?}");
    assert_eq!(
        cx.read(|cx| roll.read(cx).extent_end().unwrap()),
        original_extent
    );
    release(&mut view, to);
    assert!(cx.read(|cx| roll.read(cx).extent_end().unwrap()) > original_extent);
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes[0].duration,
        preview.1
    );
}

#[gpui::test]
fn read_only_and_pending_drafts_block_resize_and_preserve_cursor_policy(cx: &mut TestAppContext) {
    // Read-only project opens without an editable score editor.
    let (_dir, _ro_shell, mut ro_view) = crate::test_support::open_score(cx, &fixture(), false);
    assert!(ro_view.debug_bounds(FIRST).is_none());
    assert!(ro_view.debug_bounds(GRID).is_none());

    // Pending project draft makes the PianoRoll read-only (selection allowed, no resize).
    let (_dir, ro_shell, ro_project, mut ro_view) = setup_active(cx, &fixture());
    click(&mut ro_view, FIRST);
    // Stage an edit from a different input without moving local focus.
    ro_view.update(|window, cx| {
        let title = ro_project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |e, cx| {
            e.set_value("Pending title", window, cx);
            cx.emit(gpui_kit::component::input::InputEvent::Change);
        });
    });
    ro_view.run_until_parked();
    let ro_roll = cx.read(|cx| editor(&ro_shell, cx));
    let ro_initial = cx.read(|cx| binding(&ro_project, cx));
    assert!(cx.read(|cx| !ro_project.read(cx).can_set_range(cx)));
    let ro_hit = cx.read(|cx| ro_roll.read(cx).note_hit_bounds(0).unwrap());
    let edge = point(ro_hit.right() - px(3.), ro_hit.center().y);
    ro_view.simulate_mouse_move(edge, None, Modifiers::default());
    ro_view.run_until_parked();
    assert_eq!(cx.read(|cx| ro_roll.read(cx).cursor_style()), None);
    let ro_to = edge_drag(&mut ro_view, &ro_roll, 0, false, -64.);
    release(&mut ro_view, ro_to);
    assert_eq!(cx.read(|cx| ro_roll.read(cx).selected_note()), Some(0));
    assert_eq!(cx.read(|cx| binding(&ro_project, cx)), ro_initial);
    let empty = empty_note_point(&mut ro_view, &ro_roll);
    ro_view.simulate_click(empty, shift_only());
    ro_view.simulate_keystrokes("delete backspace");
    ro_view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&ro_project, cx)), ro_initial);
    assert_eq!(cx.read(|cx| ro_roll.read(cx).selected_note()), Some(0));

    // Pending property draft blocks resize cursor and gesture start.
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let initial = cx.read(|cx| binding(&project, cx));
    replace_field(&mut view, "score-properties-duration", "0");
    let hit = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    view.simulate_mouse_move(
        point(hit.right() - px(3.), hit.center().y),
        None,
        Modifiers::default(),
    );
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).cursor_style()), None);
    let to = edge_drag(&mut view, &roll, 0, false, -64.);
    release(&mut view, to);
    assert_eq!(cx.read(|cx| binding(&project, cx)), initial);
}

#[gpui::test]
fn cancelled_and_stale_resizes_preserve_redo_and_selection(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);

    // Seed redo with one committed resize followed by Undo.
    let first_to = edge_drag(&mut view, &roll, 0, false, -64.);
    release(&mut view, first_to);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(bound);
    assert_eq!(undone.roll, original.roll);
    let assert_redo = |cx: &App| {
        assert_eq!(
            project.read(cx).history().unwrap().redo_label(),
            Some("Resize Piano Roll Note")
        );
    };
    let mods = Modifiers::default();

    // 1. Escape consumes keystroke and cancels active preview.
    let esc_to = edge_drag(&mut view, &roll, 0, false, -64.);
    let consumed = view.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
    });
    view.run_until_parked();
    assert!(consumed);
    release(&mut view, esc_to);
    assert_eq!(cx.read(bound), undone);
    assert_eq!(cx.read(|cx| roll.read(cx).cursor_style()), None);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));

    // 2. Release outside visible grid.
    let _out_to = edge_drag(&mut view, &roll, 0, false, -64.);
    release(&mut view, point(px(3.), px(3.)));
    assert_eq!(cx.read(bound), undone);

    // 3. Lost button during drag.
    let lost_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.simulate_mouse_move(lost_to, None, mods);
    view.run_until_parked();
    release(&mut view, lost_to);
    assert_eq!(cx.read(bound), undone);

    // 4. MouseExit cancels preview.
    let exit_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.simulate_event(MouseExitEvent {
        position: exit_to,
        pressed_button: Some(Left),
        modifiers: mods,
    });
    view.run_until_parked();
    release(&mut view, exit_to);
    assert_eq!(cx.read(bound), undone);

    // 5. Focus blur and restore cancels active gesture.
    let blur_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    view.update(|window, cx| {
        let focus = roll.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
    });
    view.run_until_parked();
    release(&mut view, blur_to);
    assert_eq!(cx.read(bound), undone);

    // 6. Window deactivation and reactivation cancels active gesture.
    let deact_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    release(&mut view, deact_to);
    assert_eq!(cx.read(bound), undone);

    // 7. No-op (vertical-only motion and return to press x) leaves redo intact.
    let note_hit = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let from = point(note_hit.right() - px(3.), note_hit.center().y);
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    release(&mut view, from + point(px(1.), px(0.)));
    assert_eq!(cx.read(bound), undone);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(from + point(px(0.), px(-15.)), Left, mods);
    view.run_until_parked();
    release(&mut view, from + point(px(0.), px(-15.)));
    assert_eq!(cx.read(bound), undone);
    let back_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.simulate_mouse_move(back_to + point(px(64.), px(0.)), Left, mods);
    view.run_until_parked();
    release(&mut view, back_to + point(px(64.), px(0.)));
    assert_eq!(cx.read(bound), undone);

    // 8. Zoom and viewport resize before release cancel preview.
    let zoom_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    release(&mut view, zoom_to);
    assert_eq!(cx.read(bound), undone);
    view.dispatch_action(zoom::ActualSize);
    view.run_until_parked();

    let resize_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.simulate_resize(size(px(1100.), px(700.)));
    view.run_until_parked();
    release(&mut view, resize_to);
    assert_eq!(cx.read(bound), undone);
    cx.read(assert_redo);
}

#[gpui::test]
fn pending_resizes_are_cancelled_by_focus_activation_escape_and_pane_round_trips(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let pending_blur = defer_edit(&mut view, &roll);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    focus_roll(&mut view, &roll);
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, pending_blur);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let pending_deact = defer_edit(&mut view, &roll);
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, pending_deact);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let pending_escape = defer_edit(&mut view, &roll);
    let pending_consumed = view.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
    });
    view.run_until_parked();
    assert!(pending_consumed);
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, pending_escape);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let same_turn = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_output(window, cx);
            shell.show_panel(shell.score_panel().unwrap().id, window, cx);
        });
        roll.update(cx, |_, cx| cx.emit(same_turn));
    });
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_some());
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued_roundtrip = defer_edit(&mut view, &roll);
    view.update(|window, cx| shell.update(cx, |s, cx| s.show_output(window, cx)));
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_none());
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            s.show_panel(s.score_panel().unwrap().id, window, cx);
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds(GRID).is_some());
    focus_roll(&mut view, &roll);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, queued_roundtrip);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued_vp = defer_edit(&mut view, &roll);
    view.simulate_resize(size(px(1020.), px(680.)));
    emit_edit(&mut view, &roll, queued_vp);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued_tab = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        shell.update(cx, |s, cx| s.show_output(window, cx));
        roll.update(cx, |_, cx| cx.emit(queued_tab));
    });
    view.run_until_parked();
    assert_eq!(cx.read(bound), original);
}

#[gpui::test]
fn pending_resizes_recheck_live_dock_geometry_before_repaint(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let (area, editor_id) = cx.read(|cx| {
        let s = shell.read(cx);
        (s.area.clone(), s.score_panel().unwrap().id)
    });
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        let note_before = roll.read(cx).note_bounds(0);
        area.update(cx, |area, cx| {
            let size = area.dock_size(DockPlacement::Bottom).unwrap() + px(40.);
            area.set_dock_size(DockPlacement::Bottom, size, window, cx);
        });
        assert!(shell.read(cx).score_panel_visible(cx));
        assert_eq!(roll.read(cx).note_bounds(0), note_before);
        assert!(!roll.read(cx).request_is_current(&queued, window, cx));
        roll.update(cx, |_, cx| cx.emit(queued));
    });
    view.run_until_parked();
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        let note_before = roll.read(cx).note_bounds(0);
        area.update(cx, |area, cx| {
            let group = area
                .layout(DockPlacement::Bottom)
                .unwrap()
                .find_panel_node(editor_id)
                .unwrap();
            area.set_zoomed_in(group, window, cx);
        });
        assert!(shell.read(cx).score_panel_visible(cx));
        assert_eq!(roll.read(cx).note_bounds(0), note_before);
        assert!(!roll.read(cx).request_is_current(&queued, window, cx));
        roll.update(cx, |_, cx| cx.emit(queued));
    });
    view.run_until_parked();
    assert_eq!(cx.read(bound), original);

    view.update(|window, cx| area.update(cx, |area, cx| area.set_zoomed_out(window, cx)));
    view.run_until_parked();
    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued = defer_edit(&mut view, &roll);
    view.update(|_, cx| area.update(cx, |area, cx| area.set_version(Some(2), cx)));
    view.run_until_parked();
    assert!(cx.read(|cx| roll.read(cx).has_pending()));
    view.update(|window, cx| {
        assert!(roll.read(cx).request_is_current(&queued, window, cx));
        roll.update(cx, |_, cx| {
            cx.emit(queued.clone());
            cx.emit(queued);
        });
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    let after = cx.read(bound);
    assert_eq!(after.revision, original.revision + 1);
    assert_eq!(after.roll.notes[0].duration, 3.);

    // Taking a matching request twice yields one patch even before a revision change.
    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued = defer_edit(&mut view, &roll);
    view.update(|window, cx| {
        roll.update(cx, |editor, cx| {
            assert!(editor.take_request(&queued, true, window, cx).is_some());
            assert!(editor.take_request(&queued, true, window, cx).is_none());
        })
    });
    assert_eq!(cx.read(bound), after);
}

#[gpui::test]
fn wheel_save_and_redo_cancel_resizes(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let wheel = |view: &mut VisualTestContext, position, dy| {
        view.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            ..ScrollEvent::default()
        });
        view.run_until_parked();
    };

    let drag_to = edge_drag(&mut view, &roll, 0, false, -64.);
    wheel(&mut view, drag_to, -15.);
    assert!(cx.read(|cx| roll.read(cx).preview_note(0)).is_none());
    release(&mut view, drag_to);
    assert_eq!(cx.read(bound), original);

    let drag_to = edge_drag(&mut view, &roll, 0, false, -64.);
    let queued_wheel = defer_edit(&mut view, &roll);
    wheel(&mut view, drag_to, 15.);
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, queued_wheel);
    assert_eq!(cx.read(bound), original);

    let drag_to = edge_drag(&mut view, &roll, 0, false, -64.);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(cx.read(|cx| roll.read(cx).preview_note(0)).is_none());
    release(&mut view, drag_to);
    assert_eq!(cx.read(bound), original);

    edge_drag(&mut view, &roll, 0, false, -64.);
    let queued_save = defer_edit(&mut view, &roll);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    emit_edit(&mut view, &roll, queued_save);
    assert_eq!(cx.read(bound), original);

    let to = edge_drag(&mut view, &roll, 0, false, -64.);
    release(&mut view, to);
    let edited = cx.read(bound);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);

    let drag_to = edge_drag(&mut view, &roll, 0, false, -128.);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| roll.read(cx).preview_note(0)).is_none());
    let redone = cx.read(bound);
    assert_eq!(redone.roll, edited.roll);
    release(&mut view, drag_to);
    assert_eq!(cx.read(bound), redone);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    edge_drag(&mut view, &roll, 0, false, -128.);
    let queued_redo = defer_edit(&mut view, &roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).has_pending()));
    let redone = cx.read(bound);
    assert_eq!(redone.roll, edited.roll);
    emit_edit(&mut view, &roll, queued_redo);
    assert_eq!(cx.read(bound), redone);
}
#[gpui::test]
fn slideout_note_move_works_without_an_underlying_dock(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let original = cx.read(|cx| binding(&project, cx));
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let id = s.score_panel().unwrap().id;
            s.minimize(id, false, window, cx);
            assert!(!s.area.read(cx).has_dock(DockPlacement::Bottom));
            s.toggle_slideout(id, window, cx);
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("blue-slideout").is_some());
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    let moved = cx.read(|cx| binding(&project, cx));
    assert_eq!(moved.revision, original.revision + 1);
    assert_eq!(moved.roll.notes[0].start, 1.);
    assert_eq!(moved.roll.notes[0].scale_degree, 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx).roll.clone()),
        original.roll
    );
}

#[gpui::test]
fn pitch_header_audition_releases_on_mouse_up_escape_and_replaced_audio(cx: &mut TestAppContext) {
    use crate::engine::input::{Performer, Port};

    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    let port = Port::default();
    let _worker = Performer::new(port.clone());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        })
    });
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let header = view.debug_bounds("piano-roll-pitch-header").unwrap();
    let start = header.center();
    let next = start + point(px(0.), px(20.));
    let modifiers = Modifiers::default();

    view.simulate_mouse_down(start, Left, modifiers);
    assert!(cx.read(|cx| roll.read(cx).audition_active()));
    view.simulate_mouse_move(next, Left, modifiers);
    assert!(cx.read(|cx| roll.read(cx).audition_active()));
    release(&mut view, point(px(1.), px(1.)));
    assert!(!cx.read(|cx| roll.read(cx).audition_active()));

    view.simulate_mouse_down(start, Left, modifiers);
    assert!(cx.read(|cx| roll.read(cx).audition_active()));
    view.simulate_keystrokes("escape");
    assert!(!cx.read(|cx| roll.read(cx).audition_active()));

    view.simulate_mouse_down(start, Left, modifiers);
    assert!(cx.read(|cx| roll.read(cx).audition_active()));
    let replacement = Port::default();
    let _replacement_worker = Performer::new(replacement.clone());
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(replacement.clone()));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| roll.read(cx).audition_active()));
    view.simulate_mouse_move(next, Left, modifiers);
    assert!(!cx.read(|cx| roll.read(cx).audition_active()));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        revision
    );
}
