use super::*;
use blue_data::project::{NoteProcessor, NoteProcessorKind, NoteProcessorTarget};
use gpui_kit::MouseButton;

const ADD: &str = "inline-processors-add";
const LIST: &str = "inline-processor-list";

fn add(view: &mut VisualTestContext, kind: NoteProcessorKind) {
    click(view, ADD);
    click(
        view,
        match kind {
            NoteProcessorKind::Add => "processors-add-AddProcessor",
            NoteProcessorKind::Multiply => "processors-add-MultiplyProcessor",
            _ => panic!("unexpected test family"),
        },
    );
}

fn target(project: &Entity<ProjectEditor>, cx: &App) -> NoteProcessorTarget {
    NoteProcessorTarget::Placement {
        target: project
            .read(cx)
            .processor_placement()
            .unwrap()
            .to_opaque_id(),
    }
}

fn chain(project: &Entity<ProjectEditor>, cx: &App) -> Vec<NoteProcessor> {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .note_processor_chain(&target(project, cx))
        .unwrap()
}

fn context(view: &mut VisualTestContext) {
    context_at(view, LIST);
}

fn context_at(view: &mut VisualTestContext, selector: &'static str) {
    let at = view.debug_bounds(selector).unwrap().center();
    view.simulate_mouse_move(at, None, Modifiers::default());
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn ordered_parameters_commit_on_accept_and_survive_history_and_reopen(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    let original = cx.read(|cx| target(&project, cx));
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let before = cx.read(revision);
    assert!(
        view.debug_bounds(LIST).unwrap().top()
            > view
                .debug_bounds("score-properties-repeat")
                .unwrap()
                .bottom()
    );
    add(&mut view, NoteProcessorKind::Add);
    assert_eq!(cx.read(revision), before + 1);
    replace_field(&mut view, "processor-value", "2");
    assert_eq!(cx.read(revision), before + 1);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(revision), before + 2);
    add(&mut view, NoteProcessorKind::Multiply);
    replace_field(&mut view, "processor-value", "3");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let expected = vec![
        NoteProcessor::Multiply {
            field: 4,
            value: 3.,
        },
        NoteProcessor::Add {
            field: 4,
            value: 2.,
        },
    ];
    assert!(cx.read(|cx| project.read(cx).csd().unwrap().contains("1326")));
    click(&mut view, "inline-processors-up");
    assert_eq!(cx.read(revision), before + 5);
    assert_eq!(cx.read(|cx| chain(&project, cx)), expected);
    assert!(cx.read(|cx| project.read(cx).csd().unwrap().contains("1322")));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    assert!(!cx.read(dirty));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(dirty));
    assert_eq!(cx.read(|cx| target(&project, cx)), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(
        doc.note_processor_chain(&NoteProcessorTarget::Placement { target: key })
            .unwrap(),
        expected
    );
}

#[gpui::test]
fn empty_keyboard_and_pointer_menus_clipboard_and_preset_are_independent(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    let revision = |cx: &App| project.read(cx).history().unwrap().document().revision();
    let before = cx.read(revision);
    click(&mut view, LIST);
    view.simulate_keystrokes("shift-f10");
    view.run_until_parked();
    assert!(view.debug_bounds("inline-processors-copy").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(revision), before);
    add(&mut view, NoteProcessorKind::Add);
    context(&mut view);
    click(&mut view, "inline-processors-copy");
    assert_eq!(cx.read(revision), before + 1);
    context(&mut view);
    click(&mut view, "inline-processors-paste");
    assert_eq!(cx.read(|cx| chain(&project, cx).len()), 2);
    context(&mut view);
    click(&mut view, "inline-processors-cut");
    click(&mut view, "processor-row-0");
    context(&mut view);
    click(&mut view, "inline-processors-save-as");
    replace_field(&mut view, "processor-value", "27");
    replace_field(&mut view, "processors-preset-name", "Saved");
    click(&mut view, "processors-preset-ok");
    assert_eq!(cx.read(revision), before + 4);
    cx.read(|cx| {
        assert_eq!(chain(&project, cx), [NoteProcessorKind::Add.authored()]);
        assert_eq!(
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .note_processor_presets()[0]
                .processors,
            [NoteProcessorKind::Add.authored()]
        );
    });
    context(&mut view);
    click(&mut view, "inline-processors-clear");
    assert!(cx.read(|cx| chain(&project, cx).is_empty()));
    context(&mut view);
    // On an empty chain only Paste and Import are enabled.
    view.simulate_keystrokes("end");
    view.run_until_parked();
    view.simulate_keystrokes("right");
    view.run_until_parked();
    click(&mut view, "processors-import-Saved");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [NoteProcessorKind::Add.authored()]
    );
    assert_eq!(cx.read(revision), before + 6);
}

#[gpui::test]
fn detached_nested_chain_rejects_invalid_values_without_touching_parent(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup(cx, TARGETS);
    click(&mut main, SECOND);
    let outer = cx.read(|cx| target(&project, cx));
    open_group(&mut main, SECOND);
    click(&mut main, FIRST);
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();
    let panel = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Properties, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.simulate_resize(size(px(800.), px(700.)));
    child.run_until_parked();
    add(&mut child, NoteProcessorKind::Add);
    replace_field(&mut child, "processor-pfield", "0");
    child.update(|w, cx| {
        use gpui_kit::component::WindowExt;
        let input = w.focused_input(cx).expect("detached parameter focus");
        assert_eq!(input.value(cx).as_ref(), "0");
        assert!(shell.read(cx).property_draft(cx), "dirty parameter");
    });
    child.simulate_keystrokes("enter");
    child.run_until_parked();
    assert!(child.debug_bounds("inline-processors-error").is_some());
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    child.simulate_keystrokes("escape");
    child.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    cx.read(|cx| {
        assert_eq!(chain(&project, cx), [NoteProcessorKind::Add.authored()]);
        assert!(
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .note_processor_chain(&outer)
                .unwrap()
                .is_empty()
        );
    });
}

#[gpui::test]
fn instance_has_a_chain_without_general_fields_and_preserves_its_definition(
    cx: &mut TestAppContext,
) {
    let xml = r#"<blueData version="2.10.1">
        <soundObjectLibrary><soundObject type="blue.soundObject.GenericScore" objRefId="phrase">
        <subjectiveDuration>2</subjectiveDuration><score>i1 0 2 440</score>
        </soundObject></soundObjectLibrary>
        <score><soundObject type="blue.soundObject.PolyObject"><subjectiveDuration>2</subjectiveDuration>
        <soundLayer name="Instances"><soundObject type="blue.soundObject.Instance">
        <subjectiveDuration>2</subjectiveDuration><soundObjectReference soundObjectLibraryID="phrase"/>
        </soundObject></soundLayer></soundObject></score></blueData>"#;
    let (dir, _, project, mut view) = setup(cx, xml);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(view.debug_bounds("score-properties-name").is_none());
    assert!(view.debug_bounds(LIST).is_some());
    add(&mut view, NoteProcessorKind::Add);
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [NoteProcessorKind::Add.authored()]
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let xml = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let definition = xml
        .split_once("<soundObjectLibrary>")
        .unwrap()
        .1
        .split_once("</soundObjectLibrary>")
        .unwrap()
        .0;
    assert!(!definition.contains("AddProcessor"));
    assert!(xml.contains("AddProcessor"));
}

#[gpui::test]
fn zoomed_add_menu_reaches_python_and_rejects_stale_selection(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    view.update(|window, cx| {
        gpui::component::Theme::global_mut(cx).font_size = px(19.2);
        window.refresh();
    });
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    let panel = view.debug_bounds("score-properties").unwrap();
    let position = point(panel.left() + px(45.), panel.center().y);
    view.simulate_mouse_move(position, None, Modifiers::default());
    view.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-1200.))),
        ..Default::default()
    });
    view.run_until_parked();
    let add = view.debug_bounds(ADD).unwrap();
    assert!(panel.contains(&add.center()), "{panel:?} {add:?}");
    click(&mut view, ADD);
    view.simulate_keystrokes("end");
    view.run_until_parked();
    let last = view
        .debug_bounds("processors-add-PythonProcessor")
        .expect("last family");
    assert!(
        last.top() >= px(0.) && last.bottom() <= px(650.),
        "{last:?}"
    );
    view.update(|window, cx| {
        project.update(cx, |editor, cx| {
            let key = editor.history().unwrap().document().keyed_score_timeline()[0].layers[0]
                .objects[1]
                .key
                .clone();
            editor.accept_selection(&crate::project::Target::Object(key), window, cx);
        })
    });
    view.run_until_parked();
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(cx.read(|cx| chain(&project, cx).is_empty()));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn audio_machine_excludes_the_chain_until_score_output_and_after_undo(cx: &mut TestAppContext) {
    let (_dir, _, _, mut view) = setup(cx, &crate::test_support::machine_project());
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(view.debug_bounds("score-properties-name").is_some());
    assert!(view.debug_bounds(LIST).is_none());
    click(&mut view, "machine-output");
    click(&mut view, "machine-output-Score");
    assert!(view.debug_bounds(LIST).is_some());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(view.debug_bounds(LIST).is_none());
}

#[gpui::test]
fn composing_parameter_blocks_structural_actions_and_preserves_the_buffer(cx: &mut TestAppContext) {
    use gpui_kit::{EntityInputHandler, component::WindowExt};
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    add(&mut view, NoteProcessorKind::Add);
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    click(&mut view, "processor-value");
    let input = view.update(|window, cx| {
        let input = window
            .focused_input(cx)
            .unwrap()
            .as_textarea()
            .unwrap()
            .clone();
        input.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "5", None, window, cx);
            assert!(state.is_composing());
        });
        input
    });
    view.run_until_parked();
    click(&mut view, "inline-processors-remove");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).history().unwrap().document().revision(),
            revision
        );
        assert_eq!(chain(&project, cx), [NoteProcessorKind::Add.authored()]);
        assert!(input.read(cx).text().to_string().contains('5'));
    });
}

#[gpui::test]
fn tab_accepts_the_first_parameter_without_losing_focus_on_the_next(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    add(&mut view, NoteProcessorKind::Add);
    replace_field(&mut view, "processor-pfield", "5");
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [NoteProcessor::Add {
            field: 5,
            value: 0.
        }]
    );
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("7");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [NoteProcessor::Add {
            field: 5,
            value: 7.
        }]
    );
}

#[gpui::test]
fn mixed_selection_with_polyobject_lead_hides_processor_controls(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, SECOND);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(view.debug_bounds(LIST).is_some());
    let at = view.debug_bounds(FIRST).unwrap().center();
    view.simulate_click(
        at,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    assert_eq!(cx.read(|cx| project.read(cx).score_selection().len()), 2);
    assert!(view.debug_bounds(LIST).is_none());
}

#[gpui::test]
fn keyboard_traversal_reveals_both_ends_of_a_long_chain(cx: &mut TestAppContext) {
    let rows = r#"<noteProcessor type="blue.noteProcessor.RetrogradeProcessor"/>"#.repeat(12);
    let xml = TARGETS.replacen(
        "<name>Sine Phrase</name>",
        &format!("<name>Sine Phrase</name><noteProcessorChain>{rows}</noteProcessorChain>"),
        1,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    click(&mut view, "processor-row-0");
    for (key, row) in [("down", "processor-row-11"), ("up", "processor-row-0")] {
        view.simulate_keystrokes(&[key; 11].join(" "));
        view.run_until_parked();
        let list = view.debug_bounds(LIST).unwrap();
        let selected = view
            .debug_bounds(row)
            .expect("selected row should be rendered");
        assert!(list.contains(&selected.center()), "{list:?} {selected:?}");
    }
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn secondary_press_targets_the_pointed_processor_before_cut(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    add(&mut view, NoteProcessorKind::Add);
    add(&mut view, NoteProcessorKind::Multiply);
    click(&mut view, "processor-row-0");
    context_at(&mut view, "processor-row-1");
    click(&mut view, "inline-processors-cut");
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [NoteProcessorKind::Add.authored()]
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| chain(&project, cx)),
        [
            NoteProcessorKind::Add.authored(),
            NoteProcessorKind::Multiply.authored()
        ]
    );
}

#[gpui::test]
fn shift_escape_preserves_unfinished_processor_text(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    click(&mut view, FIRST);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    add(&mut view, NoteProcessorKind::Add);
    replace_field(&mut view, "processor-pfield", "0");
    let input = view.update(|window, cx| window.focused_input(cx).unwrap());
    view.simulate_keystrokes("shift-escape");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(shell.read(cx).property_draft(cx));
        assert_eq!(input.value(cx).as_ref(), "0");
        assert_eq!(chain(&project, cx), [NoteProcessorKind::Add.authored()]);
    });
}
