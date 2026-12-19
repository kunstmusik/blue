//! The single-note template draft must stay bound to its original note.
use super::groups::select;
use super::*;

const CHECK: &str = "piano-roll-override";
const INPUT: &str = "piano-roll-note-template";
const CUSTOM: &str = "i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> 72 0 1";

fn toggle(view: &mut VisualTestContext) {
    let check = view.debug_bounds(CHECK).unwrap();
    view.simulate_click(
        point(check.left() + px(6.), check.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
}

#[gpui::test]
fn save_pending_note_template_reopens_with_the_same_score_and_undo_clears_just_that_note(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let generated = |cx: &App| project.read(cx).csd().unwrap();
    let initial = cx.read(generated);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.prepare()));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    assert_eq!(cx.read(bound), original);
    replace_field(&mut view, INPUT, CUSTOM);
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert!(!cx.read(dirty));
    assert!(!token.load(Ordering::Acquire));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    assert_eq!(saved.revision, original.revision + 1);
    assert_eq!(saved.keys, original.keys);
    assert_eq!(
        saved.roll.note_details[0].note_template.as_deref(),
        Some(CUSTOM)
    );
    assert_eq!(
        saved.roll.note_details[1..],
        original.roll.note_details[1..]
    );
    assert!(token.load(Ordering::Acquire));
    assert!(!cx.read(dirty));
    let csd = cx.read(generated);
    assert_ne!(csd, initial);
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.csd(), Some(csd));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert!(!cx.read(dirty));
    toggle(&mut view);
    assert!(cx.read(dirty));
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(generated), initial);
}

#[gpui::test]
fn template_escape_multi_selection_and_switching_notes_do_not_retarget_a_draft(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let drafted = |cx: &App| shell.read(cx).piano_property_draft(cx);
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    replace_field(&mut view, INPUT, CUSTOM);
    assert!(cx.read(drafted));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(drafted));
    assert_eq!(cx.read(bound), original);
    select(&mut view, &roll, 2, true);
    toggle(&mut view);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_notes().len()), 2);
    assert!(!cx.read(drafted));
    select(&mut view, &roll, 2, true);
    toggle(&mut view);
    replace_field(&mut view, INPUT, CUSTOM);
    select(&mut view, &roll, 2, false);
    let after = cx.read(bound);
    assert!(!cx.read(drafted));
    assert_eq!(after.revision, original.revision + 1);
    assert_eq!(
        after.roll.note_details[0].note_template.as_deref(),
        Some(CUSTOM)
    );
    assert_eq!(after.roll.note_details[2], original.roll.note_details[2]);
    assert_eq!(after.keys, original.keys);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(2));
}

#[gpui::test]
fn template_tab_settles_override_before_roll_properties_and_rejects_stale_text(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    replace_field(&mut view, INPUT, CUSTOM);
    click(&mut view, "piano-roll-tab-properties");
    assert!(view.debug_bounds("piano-roll-instrument-id").is_some());
    let original = cx.read(|cx| binding(&project, cx));
    assert_eq!(
        original.roll.note_details[0].note_template.as_deref(),
        Some(CUSTOM)
    );
    click(&mut view, "piano-roll-tab-notes");
    replace_field(&mut view, INPUT, "another template");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    click(&mut view, SECOND);
    assert_ne!(
        cx.read(|cx| binding(&project, cx).roll.id.clone()),
        original.roll.id
    );
    click(&mut view, FIRST);
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll, original.roll);
}

#[gpui::test]
fn saving_an_override_retains_the_text_caret_and_backspace_does_not_delete_a_note(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    replace_field(&mut view, INPUT, CUSTOM);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(|cx| binding(&project, cx));
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), saved);
    assert!(cx.read(|cx| shell.read(cx).piano_property_draft(cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).piano_property_draft(cx)));
}

#[gpui::test]
fn unconfirmed_composition_blocks_save_and_a_rejected_blur_restores_the_original_note(
    cx: &mut TestAppContext,
) {
    use gpui::EntityInputHandler;
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let before = cx.read(|cx| binding(&project, cx));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    let input = cx.read(|cx| roll.read(cx).template_input());
    view.update(|w, cx| {
        input.update(cx, |i, cx| {
            i.replace_and_mark_text_in_range(None, "五", None, w, cx)
        })
    });
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).is_composing()));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);
    assert!(cx.read(|cx| roll.read(cx).has_property_error()));
    view.update(|w, cx| input.update(cx, |i, cx| i.unmark_text(w, cx)));
    replace_field(&mut view, INPUT, "broken\u{1}template");
    select(&mut view, &roll, 2, false);
    assert_eq!(cx.read(|cx| roll.read(cx).selected_note()), Some(0));
    assert!(cx.read(|cx| roll.read(cx).has_property_error()));
    assert_eq!(cx.read(|cx| binding(&project, cx)), before);
    replace_field(&mut view, INPUT, CUSTOM);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let after = cx.read(|cx| binding(&project, cx));
    assert_eq!(
        after.roll.note_details[0].note_template.as_deref(),
        Some(CUSTOM)
    );
    assert_eq!(after.roll.note_details[2], before.roll.note_details[2]);
}

#[gpui::test]
fn a_checkbox_press_must_not_clear_the_override_restored_during_the_click(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    replace_field(&mut view, INPUT, CUSTOM);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    toggle(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    assert_eq!(cx.read(bound).roll.note_details[0].note_template, None);
    let check = view.debug_bounds(CHECK).unwrap();
    let pos = point(check.left() + px(6.), check.center().y);
    view.simulate_mouse_move(pos, None, Modifiers::default());
    view.simulate_mouse_down(pos, Left, Modifiers::default());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let restored = cx.read(bound);
    assert_eq!(
        restored.roll.note_details[0].note_template.as_deref(),
        Some(CUSTOM)
    );
    view.simulate_mouse_up(pos, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(bound), restored);
}
