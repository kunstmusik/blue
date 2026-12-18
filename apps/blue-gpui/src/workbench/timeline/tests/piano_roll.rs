use super::*;
use crate::{project::PianoRollBinding, workbench::piano_roll::PianoRollEditor};
use gpui::{MouseButton::Left, Pixels, Point};
use std::{path::Path, rc::Rc, sync::atomic::Ordering};

const GRID: &str = "piano-roll-grid";

fn fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/soundObjects/pianoRoll.blue"),
    )
    .unwrap()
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

#[gpui::test]
fn a_note_move_uses_the_roll_scale_and_publishes_once(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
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
    let token = view.update(|_, cx| player.update(cx, |p, _| p.prepare()));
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
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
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
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, FIRST);
    let first = cx.read(|cx| binding(&project, cx));
    let roll = cx.read(|cx| editor(&shell, cx));
    let note = view.update(|_, cx| roll.read(cx).note_bounds(0).unwrap());
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);
    let request = |cx: &App| {
        roll.read(cx)
            .move_request(blue_data::project::PianoRollEdit::MoveNote {
                index: 0,
                start: 1.,
                octave: 8,
                scale_degree: 1,
            })
            .unwrap()
    };
    click(&mut view, FIRST);
    assert!(Rc::ptr_eq(&first, &cx.read(|cx| binding(&project, cx))));
    let sibling_request = cx.read(request);
    let roundtrip_request = cx.read(request);
    click(&mut view, SECOND);
    let second = cx.read(|cx| binding(&project, cx));
    assert_ne!(first.roll.id, second.roll.id);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), None);
    view.update(|_, cx| roll.update(cx, |_, cx| cx.emit(sibling_request)));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), second);
    click(&mut view, FIRST);
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    view.update(|_, cx| roll.update(cx, |_, cx| cx.emit(roundtrip_request)));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);

    let other_note = cx.read(|cx| roll.read(cx).note_bounds(2).unwrap());
    let earlier_press = cx.read(request);
    view.simulate_click(other_note.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(2));
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    view.update(|_, cx| roll.update(cx, |_, cx| cx.emit(earlier_press)));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), first);

    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn switching_to_output_invalidates_a_move_in_the_same_event_turn(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let first = cx.read(|cx| binding(&project, cx));
    let note = cx.read(|cx| roll.read(cx).note_bounds(0).unwrap());
    view.simulate_click(note.center(), Modifiers::default());
    view.run_until_parked();
    let queued = cx.read(|cx| {
        roll.read(cx)
            .move_request(blue_data::project::PianoRollEdit::MoveNote {
                index: 0,
                start: 1.,
                octave: 8,
                scale_degree: 1,
            })
            .unwrap()
    });
    assert!(cx.read(|cx| roll.read(cx).current_move(&queued, cx).is_some()));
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
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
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
    let (_dir, shell, project, mut view) = setup(cx, &xml);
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
