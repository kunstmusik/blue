use super::{FIRST, TARGETS, click, replace_field, setup};
use blue_data::project::{
    NoteProcessor, NoteProcessorEdit, NoteProcessorKind, NoteProcessorTarget,
};
use gpui_kit::{
    self as gpui, App, ClipboardItem, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    component::input::Paste,
};

fn open_root(view: &mut VisualTestContext) {
    click(view, "score-root-processors");
    click(view, "score-edit-note-processors");
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
}

fn click_add(view: &mut VisualTestContext, kind: NoteProcessorKind) {
    click(view, "processors-add");
    let id = match kind {
        NoteProcessorKind::Add => "processors-add-AddProcessor",
        NoteProcessorKind::Multiply => "processors-add-MultiplyProcessor",
        NoteProcessorKind::Retrograde => "processors-add-RetrogradeProcessor",
        _ => unreachable!("test processor has no selector"),
    };
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("Missing {id}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn score_chain_saves_in_order_and_recovers_after_validation(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        (
            history
                .document()
                .note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            history.document().revision(),
            history.dirty(),
        )
    };
    let initial = cx.read(state);
    assert!(initial.0.is_empty());
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Add);
    replace_field(&mut view, "processor-value", "2");
    click_add(&mut view, NoteProcessorKind::Multiply);
    replace_field(&mut view, "processor-value", "3");
    click(&mut view, "processors-up");
    assert_eq!(cx.read(state), initial);

    replace_field(&mut view, "processor-pfield", "0");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert_eq!(cx.read(state), initial);

    replace_field(&mut view, "processor-pfield", "4");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("score-note-processor-dialog").is_none());
    let edited = cx.read(state);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Edit Note Processors")
    );
    assert_eq!(
        edited,
        (
            vec![
                NoteProcessor::Multiply {
                    field: 4,
                    value: 3.
                },
                NoteProcessor::Add {
                    field: 4,
                    value: 2.
                }
            ],
            initial.1 + 1,
            true,
        )
    );

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(state);
    assert_eq!(undone.0, initial.0);
    assert!(!undone.2);

    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Retrograde);
    click(&mut view, "processors-cancel");
    assert_eq!(cx.read(state), undone);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state).0, edited.0);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();

    let reopened = crate::project::ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .note_processor_chain(&NoteProcessorTarget::Score)
            .unwrap(),
        edited.0
    );
}

#[gpui::test]
fn object_chain_draft_closes_when_its_captured_revision_changes(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    open_first_object(&mut view);
    click_add(&mut view, NoteProcessorKind::Retrograde);
    let placement = cx.read(|cx| {
        let project = project.read(cx);
        let doc = project.history().unwrap().document();
        NoteProcessorTarget::Placement {
            target: doc.keyed_score_timeline()[0].layers[0].objects[0]
                .key
                .to_opaque_id(),
        }
    });
    view.update(|window, cx| {
        project.update(cx, |project, cx| {
            let doc = project.history().unwrap().document();
            let patch = doc.note_processor_patch(
                NoteProcessorTarget::Score,
                NoteProcessorEdit::Replace {
                    processors: vec![NoteProcessor::Retrograde],
                    save_preset: None,
                },
            );
            project.command(
                blue_data::project::ProjectOperation::NoteProcessors(patch).into(),
                |_| {},
                window,
                cx,
            );
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("score-note-processor-dialog").is_none());
    cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert!(
            history
                .document()
                .note_processor_chain(&placement)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            history
                .document()
                .note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            [NoteProcessor::Retrograde]
        );
    });
}

fn open_first_object(view: &mut VisualTestContext) {
    open_object(view, FIRST);
}

fn open_object(view: &mut VisualTestContext, block: &'static str) {
    let pos = view.debug_bounds(block).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(pos, None, mods);
    view.simulate_mouse_down(pos, MouseButton::Right, mods);
    view.simulate_mouse_up(pos, MouseButton::Right, mods);
    view.run_until_parked();
    click(view, "score-object-note-processors");
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
}

fn paste(view: &mut VisualTestContext, selector: &'static str, text: &'static str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.into())));
    view.dispatch_action(Paste);
    view.run_until_parked();
}

#[gpui::test]
fn pasted_processor_values_keep_literal_whitespace_and_reject_split_numbers(
    cx: &mut TestAppContext,
) {
    const VALUE: &str = "processor-value";
    const PASTED: &str = "\t\r\n2.50\r\n\t";
    let xml = TARGETS.replacen(
        "<score>",
        concat!(
            "<score><noteProcessorChain>",
            "<noteProcessor type=\"blue.noteProcessor.EqualsProcessor\">",
            "<pfield>4</pfield><value>&#9;3.00&#13;&#10;</value>",
            "</noteProcessor></noteProcessorChain>",
        ),
        1,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history
                .document()
                .note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            history.document().revision(),
        )
    };
    let before = cx.read(state);
    assert_eq!(
        before.0,
        [NoteProcessor::Equals {
            field: 4,
            value: "\t3.00\r\n".into()
        }]
    );
    open_root(&mut view);
    click(&mut view, "processor-row-0");
    paste(&mut view, VALUE, PASTED);
    click(&mut view, "processors-cancel");
    assert_eq!(cx.read(state), before);

    open_root(&mut view);
    click(&mut view, "processor-row-0");
    paste(&mut view, "processor-pfield", "4\t2");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert_eq!(cx.read(state), before);
    replace_field(&mut view, "processor-pfield", "4");
    paste(&mut view, VALUE, PASTED);
    click(&mut view, "processors-save");
    assert_eq!(
        cx.read(state),
        (
            vec![NoteProcessor::Equals {
                field: 4,
                value: PASTED.into()
            }],
            before.1 + 1
        )
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state).0, before.0);
}

#[gpui::test]
fn instance_placement_offers_processor_editing_without_an_object_properties_editor(
    cx: &mut TestAppContext,
) {
    const SOURCE: &str = crate::test_support::SINE;
    let start = SOURCE
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let end = start + SOURCE[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    let definition =
        SOURCE[start..end].replacen("<soundObject ", "<soundObject objRefId=\"phrase\" ", 1);
    let instance = concat!(
        "<soundObject type=\"blue.soundObject.Instance\">",
        "<subjectiveDuration>2</subjectiveDuration>",
        "<soundObjectReference soundObjectLibraryID=\"phrase\"/>",
        "</soundObject>",
    );
    let xml = format!("{}{instance}{}", &SOURCE[..start], &SOURCE[end..]).replacen(
        "<score>",
        &format!("<soundObjectLibrary>{definition}</soundObjectLibrary><score>"),
        1,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let target = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let outer = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert!(doc.object_properties(&outer).is_err());
        NoteProcessorTarget::Placement { target: outer }
    });
    open_first_object(&mut view);
    click_add(&mut view, NoteProcessorKind::Retrograde);
    click(&mut view, "processors-save");
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        assert_eq!(
            doc.note_processor_chain(&target).unwrap(),
            [NoteProcessor::Retrograde]
        );
        assert!(
            doc.note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap()
                .is_empty()
        );
    });
}

#[gpui::test]
fn nested_automation_blocks_removal_but_keeps_processor_menu(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Inner"><parameterId>study-gain</parameterId>"#,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    cx.read(|cx| {
        let project = project.read(cx);
        let document = project.history().unwrap().document();
        let timeline = document.keyed_score_timeline();
        let nested = &timeline[0].layers[0].objects[1];
        assert!(!nested.can_remove_object);
        assert!(
            document
                .placed_sound_object_xml(&nested.key.to_opaque_id())
                .is_err()
        );
    });
    open_object(&mut view, "timeline-block-0-0-1");
}
