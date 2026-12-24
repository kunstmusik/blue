//! Verify note identity at the boundary between history, the editor and playback.
use super::*;

fn select_note(view: &mut VisualTestContext, roll: &Entity<PianoRollEditor>, index: usize) {
    let point = view.update(|_, cx| roll.read(cx).note_hit_bounds(index).unwrap().center());
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
    assert_eq!(
        view.update(|_, cx| roll.read(cx).selected_note()),
        Some(index)
    );
}

#[gpui::test]
fn drawing_a_note_appends_once_and_branching_never_reuses_its_key(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    select_note(&mut view, &roll, 0);
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let original = cx.read(bound);
    let original_csd = cx.read(csd);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));

    // A one-beat drag from inside local beat five on 8.00.
    let first = cx.read(|cx| roll.read(cx).note_hit_bounds(0).unwrap());
    let press = point(first.left() + px(338.), first.center().y);
    let end = press + point(px(64.), px(0.));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    view.simulate_mouse_down(press, Left, shift);
    view.simulate_mouse_move(end, Left, shift);
    view.run_until_parked();
    assert!(!token.load(Ordering::Acquire));
    assert!(Rc::ptr_eq(&cx.read(bound), &original));
    view.simulate_mouse_up(end, Left, shift);
    view.run_until_parked();

    let added = cx.read(bound);
    let index = original.keys.len();
    assert_eq!(added.revision, original.revision + 1);
    assert_eq!(added.keys.len(), index + 1);
    assert_eq!(&added.keys[..index], original.keys);
    assert_eq!(&added.roll.notes[..index], original.roll.notes);
    let note = &added.roll.notes[index];
    assert_eq!(
        (note.start, note.duration, note.octave, note.scale_degree),
        (5., 2., 8, 0)
    );
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Add Piano Roll Note")
    );
    assert!(token.load(Ordering::Acquire));
    assert!(cx.read(dirty));
    assert_ne!(cx.read(csd), original_csd);

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let id = &doc.piano_roll_targets()[0].id;
    assert_eq!(doc.piano_roll(id).unwrap().notes, added.roll.notes);
    assert_eq!(reopened.csd(), Some(cx.read(csd)));

    select_note(&mut view, &roll, index);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, original.keys);
    assert_eq!(cx.read(csd), original_csd);
    assert!(cx.read(dirty));
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), None);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, added.keys);
    assert!(!cx.read(dirty));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.simulate_click(press, shift);
    view.run_until_parked();
    let branch = cx.read(bound);
    assert_eq!(branch.roll.notes[index].duration, 1.);
    assert_ne!(branch.keys[index], added.keys[index]);
    assert!(branch.revision > added.revision);
    assert!(cx.read(dirty));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        None
    );
}

#[gpui::test]
fn removing_a_sibling_keeps_the_right_duplicate_selected_through_replay(cx: &mut TestAppContext) {
    // Duplicate the third note so the topmost note has identical data to
    // the one underneath it. Only its key can identify it after undo.
    let mut xml = fixture();
    let start = xml.match_indices("<pianoNote>").nth(2).unwrap().0;
    let end = start + xml[start..].find("</pianoNote>").unwrap() + "</pianoNote>".len();
    let duplicate = xml[start..end].to_string();
    xml.insert_str(end, &duplicate);
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let selected = |cx: &App| roll.read(cx).selected_note();
    let before = cx.read(bound);
    assert_eq!(before.roll.notes[2], before.roll.notes[3]);
    assert_ne!(before.keys[2], before.keys[3]);
    select_note(&mut view, &roll, 0);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    assert_eq!(cx.read(selected), None);
    assert_eq!(cx.read(bound).keys, &before.keys[1..]);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Remove Piano Roll Note")
    );

    select_note(&mut view, &roll, 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, before.keys);
    assert_eq!(cx.read(selected), Some(3));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected), Some(2));
    view.simulate_keystrokes("delete");
    view.run_until_parked();
    let after = cx.read(bound);
    assert!(after.keys.contains(&before.keys[2]));
    assert!(!after.keys.contains(&before.keys[3]));
    assert_eq!(cx.read(selected), None);
}
