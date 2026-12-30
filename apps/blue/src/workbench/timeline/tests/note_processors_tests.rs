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
    let index = NoteProcessorKind::ALL
        .iter()
        .position(|entry| *entry == kind)
        .unwrap();
    // The last families can be below the visible menu in a constrained frame.
    view.simulate_keystrokes(&format!("{}enter", "down ".repeat(index + 1)));
    view.run_until_parked();
}

#[gpui::test]
fn zoomed_processor_menu_reveals_the_last_family_before_enter(cx: &mut TestAppContext) {
    use gpui_kit::{component::Theme, px, size};
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    open_root(&mut view);
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Note Processors");
    assert_eq!(
        crate::style::probe::named_nodes(&mut view, gpui::Role::Label, "Root Score").len(),
        1
    );
    view.update(|window, cx| {
        Theme::global_mut(cx).font_size = px(32.);
        window.refresh();
    });
    view.simulate_resize(size(px(1050.), px(700.)));
    view.run_until_parked();
    click(&mut view, "processors-add");
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(
        NoteProcessorKind::ALL.last(),
        Some(&NoteProcessorKind::Python)
    );
    let last = view
        .debug_bounds("processors-add-PythonProcessor")
        .expect("last processor");
    assert!(
        last.top() >= px(0.) && last.bottom() <= px(700.),
        "{last:?}"
    );
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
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
    click(&mut view, "draft-discard");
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
    click_add(&mut view, NoteProcessorKind::Python);
    click(&mut view, "processor-edit-code");
    assert!(view.debug_bounds("processor-code-dialog").is_some());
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
    assert!(view.debug_bounds("processor-code-dialog").is_none());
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
    click(&mut view, "draft-discard");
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

#[gpui::test]
fn processor_python_code_saves_to_the_chain_only_after_both_dialogs_accept(
    cx: &mut TestAppContext,
) {
    const SOURCE: &str = "# keep this indentation\nfor note in notes:\n    print(note)\n";
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        (
            doc.note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            doc.revision(),
        )
    };
    let before = cx.read(state);
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Python);
    click(&mut view, "processor-edit-code");
    assert!(view.debug_bounds("processor-code-dialog").is_some());
    paste(&mut view, "processor-code-editor", "# cancelled draft");
    crate::style::probe::Probe::assert_named_dialog(&mut view, "PythonProcessor - Edit Code");
    let frame = view.debug_bounds("dialog-1").unwrap();
    let body = view.debug_bounds("processor-code-dialog").unwrap();
    let close = view.update(|window, _| {
        gpui::base::test_support::snapshots(window)
            .into_iter()
            .filter(|node| node.role() == Some(gpui::Role::Button) && node.label() == Some("Close"))
            .map(|node| node.bounds().center())
            .find(|at| frame.contains(at) && at.y < body.top())
            .expect("Close in editor title bar")
    });
    view.simulate_click(close, Default::default());
    view.run_until_parked();
    click(&mut view, "draft-keep-editing");
    assert!(view.debug_bounds("processor-code-dialog").is_some());
    click(&mut view, "processor-code-cancel");
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    assert!(view.debug_bounds("processor-code-dialog").is_none());
    assert_eq!(cx.read(state), before);

    // Reopening the child gets the pending chain, independent of a cancelled child draft.
    click(&mut view, "processor-edit-code");
    click(&mut view, "processor-code-save");
    click(&mut view, "processors-save");
    let default = NoteProcessorKind::Python.authored();
    assert_eq!(cx.read(state), (vec![default], before.1 + 1));
    open_root(&mut view);
    click(&mut view, "processor-row-0");
    click(&mut view, "processor-edit-code");
    paste(&mut view, "processor-code-editor", SOURCE);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    });
    view.run_until_parked();
    assert!(view.debug_bounds("processor-code-dialog").is_none());
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    assert_eq!(cx.read(state).1, before.1 + 1);
    click(&mut view, "processors-save");
    let authored = NoteProcessor::Python {
        code: SOURCE.into(),
    };
    assert_eq!(cx.read(state), (vec![authored.clone()], before.1 + 2));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state).0, [NoteProcessorKind::Python.authored()]);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state).0.as_slice(), std::slice::from_ref(&authored));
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
        [authored]
    );
}

#[gpui::test]
fn processor_preset_save_as_checks_draft_and_imports_a_detached_chain(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        (
            doc.note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            doc.note_processor_presets(),
            doc.revision(),
        )
    };
    let initial = cx.read(state);
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Add);
    replace_field(&mut view, "processor-value", "unfinished");
    click(&mut view, "processors-save-as");
    replace_field(&mut view, "processors-preset-name", "Discard this name");
    view.simulate_keystrokes("escape");
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds("processors-preset-name").is_none());
    assert!(view.debug_bounds("processor-value").is_some());
    assert_eq!(cx.read(state), initial);
    click(&mut view, "processors-save-as");
    replace_field(&mut view, "processors-preset-name", "Reusable");
    view.simulate_keystrokes("escape");
    click(&mut view, "draft-keep-editing");
    assert_eq!(cx.read(state), initial);
    click(&mut view, "processors-preset-ok");
    assert!(view.debug_bounds("processors-error").is_some());
    assert_eq!(cx.read(state), initial);
    replace_field(&mut view, "processor-value", "2");
    click(&mut view, "processors-preset-ok");
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    assert!(view.debug_bounds("processors-preset-name").is_none());
    let preset = cx.read(state);
    assert!(preset.0.is_empty());
    assert_eq!(preset.1[0].name, "Reusable");
    assert_eq!(
        preset.1[0].processors,
        [NoteProcessor::Add {
            field: 4,
            value: 2.
        }]
    );
    assert_eq!(preset.2, initial.2 + 1);
    click(&mut view, "processors-cancel");
    click(&mut view, "draft-discard");
    assert_eq!(cx.read(state), preset);

    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Multiply);
    click(&mut view, "processors-import");
    click(&mut view, "processors-import-Reusable");
    replace_field(&mut view, "processor-value", "7");
    click(&mut view, "processors-save");
    let imported = cx.read(state);
    assert_eq!(
        imported.0,
        [
            NoteProcessorKind::Multiply.authored(),
            NoteProcessor::Add {
                field: 4,
                value: 7.
            }
        ]
    );
    assert_eq!(imported.1, preset.1);
    assert_eq!(imported.2, preset.2 + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(state).0.is_empty());
    assert_eq!(cx.read(state).1, preset.1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(state).1.is_empty());
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state).0, imported.0);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = crate::project::ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .note_processor_presets(),
        preset.1
    );
}

#[gpui::test]
fn processor_tuning_ratios_are_read_only_and_base_frequency_must_be_positive(
    cx: &mut TestAppContext,
) {
    use blue_data::project::NoteProcessorTuning;
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        doc.note_processor_chain(&NoteProcessorTarget::Score)
            .unwrap()
    };
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Tuning);
    assert!(view.debug_bounds("processor-scale-ratios").is_some());
    paste(&mut view, "processor-scale-ratios", "9\n10");
    replace_field(&mut view, "processor-base-frequency", "-20");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert!(cx.read(state).is_empty());
    replace_field(&mut view, "processor-base-frequency", "440");
    click(&mut view, "processors-save");
    let NoteProcessor::Tuning {
        field: 4,
        tuning: NoteProcessorTuning::Embedded { mut scale },
    } = NoteProcessorKind::Tuning.authored()
    else {
        panic!("Embedded tuning default")
    };
    scale.base_frequency = 440.;
    assert_eq!(
        cx.read(state),
        [NoteProcessor::Tuning {
            field: 4,
            tuning: NoteProcessorTuning::Embedded { scale }
        }]
    );
}

#[gpui::test]
fn processor_random_fields_keep_an_inactive_seed_and_validate_bounds(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        doc.note_processor_chain(&NoteProcessorTarget::Score)
            .unwrap()
    };
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::RandomAdd);
    replace_field(&mut view, "processor-min", "2.5");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert!(cx.read(state).is_empty());
    replace_field(&mut view, "processor-max", "3.5");
    replace_field(&mut view, "processor-seed", "-9223372036854775808");
    click(&mut view, "processor-use-seed");
    click_add(&mut view, NoteProcessorKind::RandomMultiply);
    replace_field(&mut view, "processor-pfield", "5");
    replace_field(&mut view, "processor-seed", "93");
    click(&mut view, "processors-save");
    assert_eq!(
        cx.read(state),
        [
            NoteProcessor::RandomAdd {
                field: 4,
                min: 2.5,
                max: 3.5,
                seed: "-9223372036854775808".into(),
                seed_used: true,
            },
            NoteProcessor::RandomMultiply {
                field: 5,
                min: 0.,
                max: 1.,
                seed: "93".into(),
                seed_used: false,
            },
        ]
    );
}

#[gpui::test]
fn processor_line_and_time_warp_fields_keep_order_and_reject_invalid_pairs(
    cx: &mut TestAppContext,
) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        doc.note_processor_chain(&NoteProcessorTarget::Score)
            .unwrap()
    };
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::LineAdd);
    replace_field(&mut view, "processor-line", "0 0 4 2");
    click_add(&mut view, NoteProcessorKind::LineMultiply);
    replace_field(&mut view, "processor-line", "0 1 4 2");
    click_add(&mut view, NoteProcessorKind::TimeWarp);
    replace_field(&mut view, "processor-time-warp", "0 60 4");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert!(cx.read(state).is_empty());
    replace_field(&mut view, "processor-time-warp", "0 60 4 120");
    click(&mut view, "processors-save");
    assert_eq!(
        cx.read(state),
        [
            NoteProcessor::LineAdd {
                field: 4,
                line: "0 0 4 2".into()
            },
            NoteProcessor::LineMultiply {
                field: 4,
                line: "0 1 4 2".into()
            },
            NoteProcessor::TimeWarp {
                line: "0 60 4 120".into()
            },
        ]
    );
}

#[gpui::test]
fn layer_and_group_buttons_edit_independent_chains(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    let probe = Probe::start();
    let (dir, _, project, mut view) =
        setup(cx, &TARGETS.replace("SoundObject Layer Group", "Chords"));
    probe.assert_label(
        "N",
        TextRole::Callout,
        gpui::rgb(palette::LAYER_DETAIL).into(),
    );
    let targets = |doc: &blue_data::project::ProjectDocument| {
        let groups = doc.keyed_score_timeline();
        let group = &groups[0];
        assert_eq!(group.layers.len(), 1);
        (group.key.to_opaque_id(), group.layers[0].key.to_opaque_id())
    };
    let chains = |doc: &blue_data::project::ProjectDocument| {
        let (group, layer) = targets(doc);
        (
            doc.note_processor_chain(&NoteProcessorTarget::Group { target: group })
                .unwrap(),
            doc.note_processor_chain(&NoteProcessorTarget::Layer { target: layer })
                .unwrap(),
            doc.note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
        )
    };
    let state = |cx: &App| chains(project.read(cx).history().unwrap().document());
    let (group, layer) = cx.read(|cx| targets(project.read(cx).history().unwrap().document()));
    click(
        &mut view,
        Box::leak(format!("group-note-processors-{group}").into_boxed_str()),
    );
    click_add(&mut view, NoteProcessorKind::Retrograde);
    click(&mut view, "processors-save");
    probe.assert_label(
        "N•",
        TextRole::Callout,
        gpui::rgb(palette::CONTROL_FOCUS).into(),
    );
    let group_only = cx.read(state);
    assert_eq!(
        group_only,
        (vec![NoteProcessor::Retrograde], vec![], vec![])
    );
    click(
        &mut view,
        Box::leak(format!("layer-note-processors-{layer}").into_boxed_str()),
    );
    click_add(&mut view, NoteProcessorKind::Add);
    replace_field(&mut view, "processor-pfield", "4");
    replace_field(&mut view, "processor-value", "12");
    click(&mut view, "processors-save");
    let both = cx.read(state);
    assert_eq!(
        both,
        (
            vec![NoteProcessor::Retrograde],
            vec![NoteProcessor::Add {
                field: 4,
                value: 12.
            }],
            vec![]
        )
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), group_only);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), both);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = crate::project::ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(chains(reopened.history().unwrap().document()), both);
}

#[gpui::test]
fn imported_signed_sublist_survives_neighbor_edits_but_requires_a_valid_new_range(
    cx: &mut TestAppContext,
) {
    let legacy = r#"<score><noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.SubListProcessor"><start>-2</start><end>1</end></noteProcessor>
    </noteProcessorChain>"#;
    let input = TARGETS.replacen("<score>", legacy, 1);
    let (_dir, _, project, mut view) = setup(cx, &input);
    let state = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .note_processor_chain(&NoteProcessorTarget::Score)
            .unwrap()
    };
    open_root(&mut view);
    click_add(&mut view, NoteProcessorKind::Add);
    click(&mut view, "processors-save");
    let saved = cx.read(state);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0], NoteProcessor::SubList { start: -2, end: 1 });
    open_root(&mut view);
    click(&mut view, "processor-row-0");
    replace_field(&mut view, "processor-end", "2");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("processors-error").is_some());
    assert_eq!(cx.read(state), saved);
    replace_field(&mut view, "processor-start", "1");
    click(&mut view, "processors-save");
    assert_eq!(
        cx.read(state)[0],
        NoteProcessor::SubList { start: 1, end: 2 }
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), saved);
}

#[gpui::test]
fn correcting_literal_equals_then_undoing_restores_the_exact_import(cx: &mut TestAppContext) {
    let legacy = r#"<score><noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.SubListProcessor"><start>-2</start><end>1</end></noteProcessor>
        <noteProcessor type="blue.noteProcessor.EqualsProcessor">
            <pfield>5</pfield><value>&quot;Flute&quot;&#13;&#10;second line</value>
        </noteProcessor>
    </noteProcessorChain>"#;
    let input = TARGETS.replacen("<score>", legacy, 1);
    let (_dir, _, project, mut view) = setup(cx, &input);
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        (
            doc.note_processor_chain(&NoteProcessorTarget::Score)
                .unwrap(),
            doc.project().unwrap().save_xml(),
            history.dirty(),
            doc.to_csd().is_ok(),
        )
    };
    let before = cx.read(state);
    assert!(!before.2 && !before.3);
    assert_eq!(
        before.0,
        [
            NoteProcessor::SubList { start: -2, end: 1 },
            NoteProcessor::Equals {
                field: 5,
                value: "\"Flute\"\r\nsecond line".into()
            },
        ]
    );
    open_root(&mut view);
    click(&mut view, "processor-row-1");
    paste(&mut view, "processor-value", "\t0.5\r\n");
    click(&mut view, "processors-save");
    assert!(view.debug_bounds("score-note-processor-dialog").is_none());
    let corrected = cx.read(state);
    assert!(corrected.2 && corrected.3);
    assert_eq!(corrected.0[0], before.0[0]);
    assert_eq!(
        corrected.0[1],
        NoteProcessor::Equals {
            field: 5,
            value: "\t0.5\r\n".into()
        }
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), corrected);
}
