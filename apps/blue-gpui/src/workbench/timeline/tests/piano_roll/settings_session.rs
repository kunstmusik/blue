//! Settlement of PianoRoll setting drafts across workbench commands.

use super::*;

const PROPERTIES: &str = "piano-roll-tab-properties";
const INSTRUMENT: &str = "piano-roll-instrument-id";
const FREQUENCY: &str = "piano-roll-base-frequency";

pub(super) fn open_tall_form(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(360.), window, cx)
        });
    });
    view.run_until_parked();
    click(view, PROPERTIES);
}

#[gpui::test]
fn saving_a_focused_setting_publishes_once_and_reopens_the_new_score(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let drafted = |cx: &App| shell.read(cx).score_editor_draft(cx);
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let original = cx.read(bound);
    let original_csd = cx.read(csd);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    replace_field(&mut view, INSTRUMENT, "2");
    assert!(cx.read(drafted));
    assert!(!cx.read(dirty));
    assert_eq!(cx.read(csd), original_csd);
    assert!(!token.load(Ordering::Acquire));

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    assert_eq!(saved.revision, original.revision + 1);
    assert_eq!(saved.roll.instrument_id, "2");
    assert_eq!(saved.keys, original.keys);
    assert_eq!(saved.roll.notes, original.roll.notes);
    assert!(!cx.read(dirty));
    assert!(!cx.read(drafted));
    assert!(token.load(Ordering::Acquire));
    let saved_csd = cx.read(csd);
    assert_ne!(saved_csd, original_csd);
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let roll = doc.piano_roll(&doc.piano_roll_targets()[0].id).unwrap();
    assert_eq!(roll.instrument_id, saved.roll.instrument_id);
    assert_eq!(roll.notes, saved.roll.notes);
    assert_eq!(reopened.csd(), Some(saved_csd.clone()));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(dirty));
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(bound).keys, original.keys);
    assert_eq!(cx.read(csd), original_csd);
    replace_field(&mut view, INSTRUMENT, "3");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(drafted));
    assert_eq!(cx.read(bound).roll, original.roll);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert_eq!(cx.read(bound).keys, saved.keys);
    assert_eq!(cx.read(csd), saved_csd);
    assert!(!cx.read(dirty));
}

#[gpui::test]
fn invalid_frequency_blocks_save_close_and_selection_without_stopping_playback(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    open_tall_form(&mut view, &shell);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let path = dir.path().join("score.blue");
    let disk = std::fs::read(&path).unwrap();
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    replace_field(&mut view, FREQUENCY, "0");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(std::fs::read(path).unwrap(), disk);
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    click(&mut view, SECOND);
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(bound).revision, original.revision);
    assert_eq!(cx.read(bound).roll, original.roll);
    assert!(!token.load(Ordering::Acquire));

    replace_field(&mut view, FREQUENCY, "432");
    click(&mut view, SECOND);
    let second = cx.read(bound);
    assert_ne!(second.roll.id, original.roll.id);
    assert_eq!(second.revision, original.revision + 1);
    assert_ne!(second.roll.base_frequency, 432.);
    assert!(token.load(Ordering::Acquire));
    click(&mut view, FIRST);
    assert_eq!(cx.read(bound).roll.base_frequency, 432.);
    assert_eq!(cx.read(bound).keys, original.keys);
}

#[gpui::test]
fn closing_commits_before_prompt_and_cancel_preserves_history(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    replace_field(&mut view, INSTRUMENT, "2");
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    assert_eq!(cx.read(bound).roll.instrument_id, "2");
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn conflicting_disk_edit_preserves_the_field_commit_and_undo(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let path = dir.path().join("score.blue");
    let external = std::fs::read_to_string(&path).unwrap() + "\n<!-- external -->\n";
    std::fs::write(&path, &external).unwrap();
    replace_field(&mut view, INSTRUMENT, "2");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
    assert_eq!(cx.read(bound).revision, original.revision + 1);
    assert_eq!(cx.read(bound).roll.instrument_id, "2");
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(bound).keys, original.keys);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pending_object_duration_guards_the_form_until_corrected(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    replace_field(&mut view, "score-properties-duration", "0");
    click(&mut view, INSTRUMENT);
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(bound).revision, original.revision);

    replace_field(&mut view, "score-properties-duration", "7");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    replace_field(&mut view, INSTRUMENT, "2");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let edited = cx.read(bound);
    assert_eq!(edited.revision, original.revision + 2);
    assert_eq!(edited.roll.duration_beats, 7.);
    assert_eq!(edited.roll.instrument_id, "2");
    assert_eq!(edited.keys, original.keys);
}

#[gpui::test]
fn discard_can_clear_a_competing_buffer_without_publishing_the_invalid_roll(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    open_tall_form(&mut view, &shell);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    replace_field(&mut view, FREQUENCY, "-1");
    // A delayed input callback in another panel can still edit the
    // independent project draft after roll validation has failed.
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |e, cx| e.set_value("unsaved", window, cx));
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    click(&mut view, FREQUENCY);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(bound).revision, original.revision);
    assert_eq!(cx.read(bound).roll, original.roll);
}

#[gpui::test]
fn validation_survives_tab_changes_and_prevents_competing_inline_edits(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    let at = marker_point(&mut view, 200.);
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
    click(&mut view, FIRST);
    open_tall_form(&mut view, &shell);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    replace_field(&mut view, FREQUENCY, "0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "score-properties-duration");
    assert_eq!(
        view.update(|window, cx| editor(&shell, cx).read(cx).focused_property_row(window, cx)),
        Some(3),
        "the invalid base frequency keeps focus"
    );
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    double_click(&mut view, "timeline-layer-name-0-0");
    assert!(!cx.read(|cx| shell.read(cx).timeline_renaming(cx)));
    double_click(&mut view, "timeline-marker-0");
    assert!(!cx.read(|cx| shell.read(cx).timeline_renaming(cx)));

    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    assert_eq!(cx.read(bound).revision, original.revision);
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    click(&mut view, FREQUENCY);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    replace_field(&mut view, "score-properties-duration", "7");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll.duration_beats, 7.);
    assert_eq!(cx.read(bound).revision, original.revision + 1);
    double_click_marker(&mut view);
}

fn whitespace_settings_fixture() -> String {
    fixture()
        .replace("&lt;START&gt; &lt;DUR&gt;", "&lt;START&gt;&#9;&lt;DUR&gt;")
        .replace(" 80 0 1</noteTemplate>", " 80 0 1&#13;&#10;</noteTemplate>")
        .replacen(
            "<instrumentId>1</instrumentId>",
            "<instrumentId>&#9;1&#13;&#10;</instrumentId>",
            1,
        )
}

#[gpui::test]
fn editing_only_a_trailing_value_preserves_template_and_instrument_whitespace(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::WindowExt as _;

    let (dir, shell, project, mut view) = setup_active(cx, &whitespace_settings_fixture());
    click(&mut view, FIRST);
    open_tall_form(&mut view, &shell);
    let bound = |cx: &App| binding(&project, cx);
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let original = cx.read(bound);
    let original_csd = cx.read(csd);
    let original_template = "i <INSTR_ID> <START>\t<DUR> <FREQ> <FREQ> 80 0 1\r\n";
    assert_eq!(original.roll.template, original_template);
    assert_eq!(original.roll.instrument_id, "\t1\r\n");

    click(&mut view, INSTRUMENT);
    view.update(|window, cx| {
        let focused = window.focused_input(cx).unwrap();
        let instrument = focused.as_textarea().unwrap();
        instrument.update(cx, |state, cx| state.set_selected_range(1..2, cx));
    });
    view.simulate_input("2");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    let edited_instrument = cx.read(bound);
    assert_eq!(edited_instrument.roll.instrument_id, "\t2\r\n");
    assert_eq!(edited_instrument.roll.template, original_template);
    assert_eq!(edited_instrument.revision, original.revision + 1);

    // Tab moved focus to Note Template and committed the Instrument ID on blur.
    view.update(|window, cx| {
        let focused = window.focused_input(cx).unwrap();
        let template = focused.as_textarea().unwrap();
        template.update(cx, |state, cx| {
            assert_eq!(state.text().to_string(), original_template);
            let last_value = original_template.rfind('1').unwrap();
            state.set_selected_range(last_value..last_value + 1, cx);
        });
    });
    view.simulate_input("0.25");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    let saved_csd = cx.read(csd);
    assert_eq!(
        saved.roll.template,
        "i <INSTR_ID> <START>\t<DUR> <FREQ> <FREQ> 80 0 0.25\r\n"
    );
    assert_eq!(saved.roll.instrument_id, "\t2\r\n");
    assert_eq!(saved.roll.note_details, original.roll.note_details);
    assert_eq!(saved.keys, original.keys);
    assert_eq!(saved.revision, edited_instrument.revision + 1);
    assert_ne!(saved_csd, original_csd);
    assert!(!cx.read(dirty));

    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let document = reopened.history().unwrap().document();
    let roll = document
        .piano_roll(&document.piano_roll_targets()[0].id)
        .unwrap();
    assert_eq!(roll.template, saved.roll.template);
    assert_eq!(roll.instrument_id, saved.roll.instrument_id);
    assert_eq!(roll.note_details, saved.roll.note_details);
    assert_eq!(reopened.csd(), Some(saved_csd.clone()));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, edited_instrument.roll);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    assert_eq!(cx.read(csd), original_csd);
    assert!(cx.read(dirty));
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert_eq!(cx.read(csd), saved_csd);
    assert!(!cx.read(dirty));
}

#[gpui::test]
fn template_paste_retains_exact_text_through_composition_and_cancellation(cx: &mut TestAppContext) {
    use gpui::{ClipboardItem, EntityInputHandler};
    use gpui_kit::component::{
        WindowExt as _,
        input::{Paste, SelectAll},
    };

    let (dir, shell, project, mut view) = setup_active(cx, &whitespace_settings_fixture());
    click(&mut view, FIRST);
    open_tall_form(&mut view, &shell);
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let pasted = "i <INSTR_ID> <START>\t<DUR> <FREQ> 0.5\r\n";
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(pasted.into())));
    click(&mut view, "piano-roll-template");
    view.dispatch_action(SelectAll);
    view.dispatch_action(Paste);
    view.run_until_parked();
    let input = view.update(|window, cx| {
        window
            .focused_input(cx)
            .unwrap()
            .as_textarea()
            .unwrap()
            .clone()
    });
    assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), pasted);
    let path = dir.path().join("score.blue");
    let disk = std::fs::read(&path).unwrap();
    view.update(|window, cx| {
        input.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "五", None, window, cx);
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
    assert_eq!(std::fs::read(&path).unwrap(), disk);
    assert_eq!(cx.read(bound), original);

    view.update(|window, cx| input.update(cx, |state, cx| state.unmark_text(window, cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(bound), original);
    assert_eq!(
        cx.read(|cx| input.read(cx).text().to_string()),
        original.roll.template
    );
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));

    view.dispatch_action(SelectAll);
    view.dispatch_action(Paste);
    view.simulate_keystrokes("shift-enter");
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll.template, pasted);
    assert_eq!(cx.read(bound).revision, original.revision + 1);
}
