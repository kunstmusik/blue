//! A saved chord is a history state, independent of the current selection.
use super::*;

#[gpui::test]
fn saved_chord_reopens_and_branching_preserves_the_on_disk_state(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let selected = |cx: &App| roll.read(cx).selected_notes().to_vec();
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let original = cx.read(bound);
    let original_csd = cx.read(csd);
    for (index, mods) in [(2, Modifiers::default()), (0, shift_only())] {
        let pos = cx.read(|cx| roll.read(cx).note_hit_bounds(index).unwrap().center());
        view.simulate_click(pos, mods);
        view.run_until_parked();
    }
    assert_eq!(cx.read(selected), [2, 0]);
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    let saved = cx.read(bound);
    let saved_csd = cx.read(csd);
    assert_ne!(saved_csd, original_csd);
    assert_eq!(saved.keys, original.keys);
    assert_eq!(saved.revision, original.revision + 1);
    assert_eq!(cx.read(selected), [2, 0]);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let path = dir.path().join("score.blue");
    let reopened = ProjectEditor::open(path.clone(), true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(
        doc.piano_roll(&doc.piano_roll_targets()[0].id)
            .unwrap()
            .notes,
        saved.roll.notes
    );
    assert_eq!(reopened.csd(), Some(saved_csd.clone()));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(csd), original_csd);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(csd), saved_csd);
    assert!(!cx.read(dirty));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected), [2, 0]);
    focus_roll(&mut view, &roll);
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    let branch = cx.read(bound);
    assert_eq!(branch.keys.len(), original.keys.len() - 2);
    assert!(branch.revision > saved.revision);
    assert!(cx.read(dirty));
    assert!(cx.read(selected).is_empty());
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        None
    );
    assert_eq!(ProjectEditor::open(path, true).csd(), Some(saved_csd));
}
