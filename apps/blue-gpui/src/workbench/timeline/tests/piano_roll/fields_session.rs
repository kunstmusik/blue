//! Publication of field definitions through the active workbench and history.
use super::*;

const ADD: &str = "piano-roll-add-field";
const NAME: &str = "piano-roll-field-name-0";
const REMOVE: &str = "piano-roll-field-remove-0";

fn bottom(view: &mut VisualTestContext) {
    let form = view.debug_bounds("piano-roll-properties-form").unwrap();
    view.simulate_event(ScrollEvent {
        position: point(form.left() + px(4.), form.center().y),
        delta: ScrollDelta::Pixels(point(px(0.), px(-900.))),
        ..Default::default()
    });
    view.run_until_parked();
}

fn open_fields(view: &mut VisualTestContext) {
    click(view, FIRST);
    click(view, "piano-roll-tab-properties");
    bottom(view);
}

#[gpui::test]
fn add_rename_save_remove_and_restore_the_exact_column(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    open_fields(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let initial = cx.read(bound);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    click(&mut view, ADD);
    let added = cx.read(bound);
    assert_eq!(added.revision, initial.revision + 1);
    assert_eq!(added.roll.field_definitions[0].field_name, "field1");
    assert!(token.load(Ordering::Acquire));
    bottom(&mut view);
    replace_field(&mut view, NAME, "gain");
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(bound), added);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    assert_eq!(saved.revision, added.revision + 1);
    assert_eq!(saved.roll.field_definitions[0].field_name, "gain");
    assert_eq!(saved.keys, initial.keys);
    assert_eq!(saved.roll.notes, initial.roll.notes);
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let roll = doc.piano_roll(&doc.piano_roll_targets()[0].id).unwrap();
    assert_eq!(roll.field_definitions, saved.roll.field_definitions);
    assert_eq!(reopened.csd(), cx.read(|cx| project.read(cx).csd()));
    bottom(&mut view);
    click(&mut view, REMOVE);
    assert_eq!(cx.read(bound).roll, initial.roll);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert_eq!(cx.read(bound).keys, initial.keys);
    assert!(!cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, initial.roll);
    assert!(cx.read(dirty));
}

#[gpui::test]
fn adding_after_a_pending_name_settles_first_and_invalid_bounds_block_save_and_remove(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    open_fields(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    click(&mut view, ADD);
    bottom(&mut view);
    let added = cx.read(bound);
    replace_field(&mut view, NAME, "gain");
    click(&mut view, ADD);
    let pair = cx.read(bound);
    assert_eq!(pair.revision, added.revision + 2);
    assert_eq!(pair.roll.field_definitions[0].field_name, "gain");
    assert_eq!(pair.roll.field_definitions[1].field_name, "field2");
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    bottom(&mut view);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    replace_field(&mut view, "piano-roll-field-max-0", "0.5");
    click(&mut view, REMOVE);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert_eq!(cx.read(bound), pair);
    assert!(!token.load(Ordering::Acquire));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let renamed = cx.read(bound);
    assert_eq!(renamed.roll.field_definitions.len(), 1);
    assert_eq!(renamed.roll.field_definitions[0].field_name, "gain");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, added.roll);
}

fn referenced_gain() -> String {
    fixture()
        .replacen("<pianoNote>", r#"<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="1" default="0.75"/><pianoNote>"#, 1)
        .replacen("80 0 1</noteTemplate>", "&lt;gain&gt; 0 1</noteTemplate>", 1)
}

#[gpui::test]
fn referenced_field_cannot_be_renamed_or_removed_even_after_changing_selection(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, &referenced_gain());
    open_fields(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    let initial = cx.read(bound);
    let original = cx.read(|cx| project.read(cx).csd().unwrap());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    replace_field(&mut view, NAME, "volume");
    click(&mut view, SECOND);
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(bound), initial);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    bottom(&mut view);
    click(&mut view, REMOVE);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(cx.read(bound), initial);
    assert_eq!(cx.read(|cx| project.read(cx).csd().unwrap()), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(!token.load(Ordering::Acquire));
}

#[gpui::test]
fn legacy_field_name_survives_sibling_edit_and_invalid_paste_is_rejected(cx: &mut TestAppContext) {
    use gpui::ClipboardItem;
    use gpui_kit::component::{
        WindowExt as _,
        input::{Paste, SelectAll},
    };

    let xml = fixture().replacen(
        "<pianoNote>",
        r#"<fieldDef name="gain&#9;&#13;&#10;envelope" fieldType="CONTINUOUS" min="0" max="1" default="0.75"/><pianoNote><field name="gain&#9;&#13;&#10;envelope" val="0.25"/>"#,
        1,
    );
    let (dir, shell, project, mut view) = setup_active(cx, &xml);
    open_fields(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let initial = cx.read(bound);
    let name = "gain\t\r\nenvelope";
    assert_eq!(initial.roll.field_definitions[0].field_name, name);

    replace_field(&mut view, "piano-roll-field-default-0", "0.5");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    assert_eq!(saved.revision, initial.revision + 1);
    assert_eq!(saved.roll.field_definitions[0].field_name, name);
    assert_eq!(saved.roll.field_definitions[0].default_value, 0.5);
    assert_eq!(saved.roll.note_details, initial.roll.note_details);
    assert_eq!(saved.keys, initial.keys);
    assert!(!cx.read(dirty));

    let path = dir.path().join("score.blue");
    let reopened = ProjectEditor::open(path.clone(), true);
    let document = reopened.history().unwrap().document();
    let roll = document
        .piano_roll(&document.piano_roll_targets()[0].id)
        .unwrap();
    assert_eq!(roll.field_definitions, saved.roll.field_definitions);
    assert_eq!(roll.note_details, saved.roll.note_details);
    let disk = std::fs::read(&path).unwrap();

    bottom(&mut view);
    click(&mut view, NAME);
    let pasted = "wrong\t\r\nname";
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(pasted.into())));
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
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    assert_eq!(cx.read(bound), saved);
    assert_eq!(std::fs::read(&path).unwrap(), disk);
    assert!(!cx.read(dirty));

    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| input.read(cx).text().to_string()), name);
    assert!(!cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, initial.roll);
    assert!(cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, saved.roll);
    assert!(!cx.read(dirty));
}
