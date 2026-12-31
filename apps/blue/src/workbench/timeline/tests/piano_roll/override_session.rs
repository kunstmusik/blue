//! The single-note template draft must stay bound to its original note.
use super::groups::select;
use super::*;
use gpui::ClipboardItem;

const CHECK: &str = "piano-roll-override";
const INPUT: &str = "piano-roll-note-template";
const CUSTOM: &str = "i <INSTR_ID> <START> <DUR> <FREQ> <FREQ> 72 0 1";
const TEMPLATE_XML: &str = "<noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;FREQ&gt; 80 0 1</noteTemplate>";
const WHITESPACE_XML: &str = concat!(
    "<noteTemplate>; note&#13;&#10;i &lt;INSTR_ID&gt; &lt;START&gt;&#9;",
    "&lt;DUR&gt;&#13;&lt;FREQ&gt; &lt;FREQ&gt; 80 0 1</noteTemplate>",
);
const WHITESPACE: &str = "; note\r\ni <INSTR_ID> <START>\t<DUR>\r<FREQ> <FREQ> 80 0 1";
const PASTED: &str = "; pasted\r\ni <INSTR_ID> <START>\t<DUR>\r<FREQ> <FREQ> 80 0 9";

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
    // The first note inherits the roll's template because both XML values agree.
    let xml = fixture().replacen(TEMPLATE_XML, WHITESPACE_XML, 2);
    let (dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    assert_eq!(original.roll.template, WHITESPACE);
    assert_eq!(original.roll.note_details[0].note_template, None);
    let generated = |cx: &App| project.read(cx).csd().unwrap();
    let generated_disk = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap()
    };
    let initial = cx.read(generated);
    let initial_disk = cx.read(generated_disk);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    select(&mut view, &roll, 0, false);
    toggle(&mut view);
    assert_eq!(cx.read(bound), original);
    let input = cx.read(|cx| roll.read(cx).template_input());
    assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), WHITESPACE);
    let height = view.debug_bounds(INPUT).unwrap().size.height;
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!(view.debug_bounds(INPUT).unwrap().size.height > height);
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-down shift-left"
    } else {
        "ctrl-end shift-left"
    });
    view.simulate_input("7");
    view.run_until_parked();
    let expected = WHITESPACE.strip_suffix("1").unwrap().to_owned() + "7";
    assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), expected);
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
        Some(expected.as_str())
    );
    assert_eq!(
        saved.roll.note_details[1..],
        original.roll.note_details[1..]
    );
    assert!(token.load(Ordering::Acquire));
    assert!(!cx.read(dirty));
    let csd = cx.read(generated);
    let csd_disk = cx.read(generated_disk);
    assert_ne!(csd, initial);
    assert_ne!(csd_disk, initial_disk);
    let original_event = "i1\t5.0\t3\t261.62558\t261.62558\t80\t0\t1\n";
    let edited_event = "i1\t5.0\t3\t261.62558\t261.62558\t80\t0\t7\n";
    assert_eq!(
        csd.as_ref(),
        initial.replacen(original_event, edited_event, 1)
    );
    assert_eq!(
        csd_disk,
        initial_disk.replacen(original_event, edited_event, 1)
    );
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let document = reopened.history().unwrap().document();
    let reopened_roll = document
        .piano_roll(&document.piano_roll_targets()[0].id)
        .unwrap();
    assert_eq!(reopened_roll.template, saved.roll.template);
    assert_eq!(reopened_roll.notes, saved.roll.notes);
    assert_eq!(reopened_roll.note_details, saved.roll.note_details);
    assert_eq!(reopened.csd(), Some(csd));
    assert_eq!(document.to_disk_csd().unwrap(), csd_disk);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(bound).keys, original.keys);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert_eq!(cx.read(bound).keys, original.keys);
    assert!(!cx.read(dirty));
    toggle(&mut view);
    assert!(cx.read(dirty));
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(generated), initial);
}

#[gpui::test]
fn clipboard_paste_keeps_override_separators_through_cancel_and_tab_commit(
    cx: &mut TestAppContext,
) {
    let xml = fixture();
    let (before_roll_template, after_roll_template) = xml.split_once(TEMPLATE_XML).unwrap();
    let xml = format!(
        "{before_roll_template}{TEMPLATE_XML}{}",
        after_roll_template.replacen(TEMPLATE_XML, WHITESPACE_XML, 1)
    );
    let (_dir, shell, project, mut view) = setup_active(cx, &xml);
    click(&mut view, FIRST);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    assert_eq!(
        original.roll.note_details[0].note_template.as_deref(),
        Some(WHITESPACE)
    );
    select(&mut view, &roll, 0, false);
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(PASTED.into())));
    for exit in ["escape", "tab"] {
        click(&mut view, INPUT);
        let input = cx.read(|cx| roll.read(cx).template_input());
        assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), WHITESPACE);
        view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a cmd-v"
        } else {
            "ctrl-a ctrl-v"
        });
        view.run_until_parked();
        assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), PASTED);
        view.simulate_keystrokes("shift-enter");
        view.run_until_parked();
        assert_eq!(cx.read(bound), original);
        assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), PASTED);
        view.simulate_keystrokes(exit);
        view.run_until_parked();
        assert!(!view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
        assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    }
    let committed = cx.read(bound);
    assert_eq!(committed.revision, original.revision + 1);
    assert_eq!(committed.keys, original.keys);
    assert_eq!(
        committed.roll.note_details[0].note_template.as_deref(),
        Some(PASTED)
    );
    assert_eq!(
        committed.roll.note_details[1..],
        original.roll.note_details[1..]
    );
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
    let marked = cx.read(|cx| input.read(cx).text().clone());
    view.simulate_keystrokes("shift-enter");
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).is_composing()));
    assert_eq!(cx.read(|cx| input.read(cx).text().clone()), marked);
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
