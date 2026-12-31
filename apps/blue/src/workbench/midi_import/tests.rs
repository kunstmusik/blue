use crate::test_support::{init, open};
use crate::{ImportMidiFile, SaveProject, project::ProjectEditor, workbench::Workbench};
use gpui_kit::{
    self as gpui, AppContext, Modifiers, TestAppContext, VisualTestContext, component::Root,
};
use std::fs;

#[gpui::test]
fn import_midi_cancels_or_opens_an_independent_unsaved_project(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents"), cx));
    let project = cx.read(ProjectEditor::new_project);
    let (original, mut view) = open(cx, project.into());
    let source = dir.path().join("piece.mid");
    let bytes =
        b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x64\x60\x80\x3c\0\0\xff\x2f\0";
    fs::write(&source, bytes).unwrap();

    view.dispatch_action(ImportMidiFile);
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    for control in ["midi-import-cancel", "midi-import-submit"] {
        view.dispatch_action(ImportMidiFile);
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.directories && !options.multiple);
            Some(vec![source.clone()])
        });
        view.run_until_parked();
        assert!(view.debug_bounds("midi-import-settings").is_some());
        if control == "midi-import-cancel" {
            for expanded in [false, true] {
                view.update(|window, _| {
                    let help =
                        gpui::base::test_support::find(window, &[], &"midi-import-help".into())
                            .unwrap();
                    assert_eq!(help.label(), Some("Template placeholders"));
                    assert_eq!(help.expanded(), Some(expanded));
                });
                click(&mut view, "midi-import-help");
            }
        }
        click(&mut view, control);
        assert!(!cx.read(|cx| original.read(cx).picking));
        assert_eq!(
            cx.read(|cx| cx.windows().len()),
            if control == "midi-import-submit" {
                2
            } else {
                1
            }
        );
    }

    let imported = cx.read(|cx| {
        cx.windows()
            .into_iter()
            .find(|handle| {
                handle
                    .downcast::<Root>()
                    .and_then(|root| root.read(cx).ok())
                    .and_then(|root| crate::window_content(root, cx).downcast::<Workbench>().ok())
                    .is_some_and(|found| found != original)
            })
            .unwrap()
    });
    let mut imported = VisualTestContext::from_window(imported, cx);
    assert!(imported.document_path().is_none());
    imported.update(|window, _| window.activate_window());
    imported.run_until_parked();
    imported.dispatch_action(SaveProject);
    let output = dir.path().join("imported.blue");
    cx.simulate_new_path_selection(|_| Some(output.clone()));
    imported.run_until_parked();

    let reopened = ProjectEditor::open(output.clone(), true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(doc.keyed_score_timeline()[0].layers[0].name, "Track 0 Ch 1");
    assert!(
        fs::read_to_string(output)
            .unwrap()
            .contains("i1 0.0 1.0 60 100")
    );
    assert_eq!(fs::read(source).unwrap(), bytes);
    assert!(view.document_path().is_none());
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view.debug_bounds(selector).expect(selector);
    view.simulate_click(bounds.center(), Modifiers::none());
    view.run_until_parked();
}

fn replace(view: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(value);
    view.run_until_parked();
}

fn midi(tracks: u16) -> Vec<u8> {
    let mut bytes = b"MThd\0\0\0\x06\0\x01".to_vec();
    bytes.extend_from_slice(&tracks.to_be_bytes());
    bytes.extend_from_slice(&[0, 96]);
    for track in 0..tracks {
        bytes.extend_from_slice(b"MTrk\0\0\0\x0c");
        let channel = (track % 16) as u8;
        let key = 60 + (track % 12) as u8;
        bytes.extend_from_slice(&[
            96,
            0x90 | channel,
            key,
            100,
            96,
            0x80 | channel,
            key,
            0,
            0,
            0xff,
            0x2f,
            0,
        ]);
    }
    bytes
}

#[gpui::test]
fn midi_mapping_errors_keep_the_draft_and_valid_selection_saves(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents"), cx));
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut view) = open(cx, project.into());
    let path = dir.path().join("mapping.mid");
    fs::write(&path, midi(2)).unwrap();
    let probe = crate::style::probe::Probe::start();
    view.dispatch_action(ImportMidiFile);
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();

    for label in ["Track", "SoundObject"] {
        probe.assert_label(
            label,
            crate::style::TextRole::Body,
            gpui::rgb(crate::style::palette::FOREGROUND).into(),
        );
    }
    drop(probe);
    replace(&mut view, "midi-import-instrument-0", "0");
    // Enter inside a field must leave both the dialog and original window active.
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    click(&mut view, "midi-import-submit");
    assert!(view.debug_bounds("midi-import-error").is_some());
    assert!(cx.read(|cx| shell.read(cx).picking));

    replace(&mut view, "midi-import-instrument-0", "7");
    click(&mut view, "midi-import-template-0");
    view.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            "i<INSTR_ID>\t<START>\t<DUR>\t<KEY> 0.25".into(),
        ))
    });
    view.dispatch_action(gpui::component::input::SelectAll);
    view.dispatch_action(gpui::component::input::Paste);
    view.run_until_parked();
    click(&mut view, "midi-import-include-1");
    click(&mut view, "midi-import-trim-0");
    click(&mut view, "midi-import-sound-object");
    click(&mut view, "midi-import-submit");
    assert!(!cx.read(|cx| shell.read(cx).picking));

    let opened = cx.read(|cx| {
        cx.windows()
            .into_iter()
            .find(|handle| {
                handle
                    .downcast::<Root>()
                    .and_then(|root| root.read(cx).ok())
                    .and_then(|root| crate::window_content(root, cx).downcast::<Workbench>().ok())
                    .is_some_and(|candidate| candidate != shell)
            })
            .unwrap()
    });
    let mut opened = VisualTestContext::from_window(opened, cx);
    opened.update(|window, _| window.activate_window());
    opened.run_until_parked();
    let imported_shell = opened.update(|window, cx| {
        crate::window_content(window.root::<Root>().unwrap().unwrap().read(cx), cx)
            .downcast::<Workbench>()
            .unwrap()
    });
    let editor = cx.read(|cx| match &imported_shell.read(cx).playback {
        crate::workbench::Playback::Project(editor) => editor.clone(),
        _ => panic!("MIDI import did not open a project"),
    });
    opened.update(|window, cx| {
        imported_shell.update(cx, |shell, cx| {
            let document = editor.read(cx).history().unwrap().document();
            let target = document.score_targets()[0].id.clone();
            let patch = document.patch(
                Some(target),
                blue_data::project::ProjectEdit {
                    score_text: Some("i7 0 1 62 0.25".into()),
                    ..Default::default()
                },
            );
            assert!(shell.run_project_command(
                blue_data::project::ProjectOperation::Text(patch).into(),
                window,
                cx
            ));
        })
    });
    assert!(cx.read(|cx| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .text
            .contains("62")
    }));
    opened.dispatch_action(crate::UndoProject);
    opened.run_until_parked();
    assert!(cx.read(|cx| {
        editor
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .text
            .contains("60")
    }));
    opened.dispatch_action(SaveProject);
    let output = dir.path().join("mapped.blue");
    cx.simulate_new_path_selection(|_| Some(output.clone()));
    opened.run_until_parked();
    let project = ProjectEditor::open(output.clone(), true);
    let doc = project.history().unwrap().document();
    assert_eq!(doc.score_targets().len(), 1);
    let xml = fs::read_to_string(output).unwrap();
    assert!(!xml.contains("<trackLayerGroup"));
    assert!(xml.contains("i7\t0.0\t1.0\t60 0.25"), "{xml}");
    let timeline = doc.keyed_score_timeline();
    assert_eq!(timeline[0].layers[0].objects[0].start_beat, 1.);
}

#[gpui::test]
fn midi_pages_bound_fields_and_keep_text_across_navigation(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut view) = open(cx, project.into());
    let source = dir.path().join("many.mid");
    let tracks = (super::dialog::PAGE_SIZE + 1) as u16;
    fs::write(&source, midi(tracks)).unwrap();
    view.dispatch_action(ImportMidiFile);
    cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    view.run_until_parked();
    assert!(view.debug_bounds("midi-import-instrument-8").is_none());
    replace(&mut view, "midi-import-instrument-0", "0");
    click(&mut view, "midi-import-next");
    assert!(view.debug_bounds("midi-import-instrument-0").is_none());
    assert!(view.debug_bounds("midi-import-instrument-8").is_some());
    click(&mut view, "midi-import-prev");
    assert!(view.debug_bounds("midi-import-instrument-0").is_some());
    click(&mut view, "midi-import-submit");
    assert!(view.debug_bounds("midi-import-error").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
}

#[gpui::test]
fn midi_picker_result_cannot_open_a_dialog_after_its_window_closes(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut view) = open(cx, project.into());
    let source = dir.path().join("late.mid");
    fs::write(&source, midi(1)).unwrap();
    view.dispatch_action(ImportMidiFile);
    view.update(|window, _| window.remove_window());
    cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
}

#[gpui::test]
fn midi_mapping_does_not_submit_or_page_during_ime(cx: &mut TestAppContext) {
    use super::dialog::{MidiImportDialog, Origin, PAGE_SIZE};
    use gpui_kit::EntityInputHandler;
    use std::sync::Arc;

    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut view) = open(cx, project.into());
    let source = dir.path().join("composition.mid");
    fs::write(&source, midi((PAGE_SIZE + 1) as u16)).unwrap();
    let preview = Arc::new(blue_host::midi_import::preview_file(&source).unwrap());
    let dialog = view.update(|window, cx| {
        let origin = Origin::new(shell.downgrade(), window);
        cx.new(|cx| MidiImportDialog::new(origin, preview, dir.path().to_owned(), window, cx))
    });
    let instrument = cx.read(|cx| dialog.read(cx).fields[0].instrument.clone());
    view.update(|window, cx| {
        instrument.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "七", None, window, cx);
        });
        dialog.update(cx, |dialog, cx| {
            dialog.include(0, false, cx);
            assert!(dialog.rows[0].selected);
            dialog.show_page(1, window, cx);
            dialog.submit(window, cx);
            assert_eq!(dialog.page, 0);
            assert!(!dialog.busy);
        });
    });
    assert!(cx.read(|cx| instrument.read(cx).is_composing()));
    view.update(|window, cx| {
        instrument.update(cx, |input, cx| input.unmark_text(window, cx));
        instrument.update(cx, |input, cx| input.set_value("x".repeat(257), window, cx));
        dialog.update(cx, |dialog, cx| {
            dialog.show_page(1, window, cx);
            assert_eq!(dialog.page, 0);
            assert!(dialog.error.as_ref().unwrap().contains("256 bytes"));
            assert_eq!(instrument.read(cx).text().len(), 257);
            dialog.include(0, false, cx);
            assert!(dialog.rows[0].selected);
            instrument.update(cx, |input, cx| input.set_value("1", window, cx));
            dialog.fields[0].template.update(cx, |input, cx| {
                input.set_value("i1\t<START>\t<DUR>", window, cx)
            });
            dialog.show_page(1, window, cx);
            assert_eq!(dialog.rows[0].note_template, "i1\t<START>\t<DUR>");
        });
    });
    assert_eq!(cx.read(|cx| dialog.read(cx).page), 1);
}

#[gpui::test]
fn new_import_dialogs_load_saved_grouping_and_keep_overrides_local(cx: &mut TestAppContext) {
    use super::dialog::{MidiImportDialog, Origin};
    use blue_host::midi_import::MidiImportLayerGroup;
    use std::sync::Arc;

    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    let source = dir.path().join("grouping.mid");
    fs::write(&source, midi(1)).unwrap();
    let preview = Arc::new(blue_host::midi_import::preview_file(&source).unwrap());
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut view) = open(cx, project.into());
    let new_dialog = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let origin = Origin::new(shell.downgrade(), window);
            cx.new(|cx| {
                MidiImportDialog::new(origin, preview.clone(), dir.path().into(), window, cx)
            })
        })
    };

    let mut defaults = cx
        .read(|cx| serde_json::to_value(crate::settings::current(cx)))
        .unwrap();
    let data = defaults.as_object_mut().unwrap();
    assert!(!data.contains_key("midi_import_sound_object"));
    let legacy = serde_json::json!({ "version": 1, "defaults": defaults });
    fs::write(&settings, serde_json::to_vec(&legacy).unwrap()).unwrap();
    cx.update(|cx| crate::settings::install_at(settings.clone(), cx));
    let first = new_dialog(&mut view);
    assert_eq!(
        cx.read(|cx| first.read(cx).group),
        MidiImportLayerGroup::Track
    );
    let mut saved = legacy;
    saved["defaults"]["midi_import_sound_object"] = true.into();
    fs::write(&settings, serde_json::to_vec(&saved).unwrap()).unwrap();
    cx.update(|cx| crate::settings::install_at(settings.clone(), cx));

    let second = new_dialog(&mut view);
    assert_eq!(
        cx.read(|cx| second.read(cx).group),
        MidiImportLayerGroup::SoundObject
    );
    assert_eq!(
        cx.read(|cx| first.read(cx).group),
        MidiImportLayerGroup::Track
    );
    view.update(|_, cx| second.update(cx, |dialog, _| dialog.group = MidiImportLayerGroup::Track));
    let reopened = new_dialog(&mut view);
    assert_eq!(
        cx.read(|cx| reopened.read(cx).group),
        MidiImportLayerGroup::SoundObject
    );
}

#[gpui::test]
fn detached_midi_import_keeps_the_preview_in_the_picker_window(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("detached.mid");
    fs::write(&path, midi(1)).unwrap();
    let project = cx.read(ProjectEditor::new_project);
    let (shell, mut main) = open(cx, project.into());
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    let output = cx.read(|cx| shell.read(cx).output);
    main.update(|w, cx| shell.update(cx, |s, cx| s.float_panels(output, false, w, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(output).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.dispatch_action(ImportMidiFile);
    child.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    child.update(|w, _| w.refresh());
    child.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    main.run_until_parked();
    assert!(main.debug_bounds("midi-import-settings").is_some());
    assert!(child.debug_bounds("midi-import-settings").is_none());
    assert!(cx.read(|cx| shell.read(cx).picking));
    click(&mut main, "midi-import-cancel");
    assert!(!cx.read(|cx| shell.read(cx).picking));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

#[gpui::test]
fn midi_default_templates_fit_both_rows_and_scroll_at_zoom(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point, px, size};
    use std::{cell::Cell, rc::Rc};

    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("two.mid");
    fs::write(&source, midi(2)).unwrap();
    let project = cx.read(ProjectEditor::new_project);
    let (_shell, mut view) = open(cx, project.into());
    let current = Rc::new(Cell::new(None));
    let capture = current.clone();
    let _observer = cx.update(|cx| {
        cx.observe_new::<super::MidiImportDialog>(move |_, _, cx| {
            capture.set(Some(cx.weak_entity()));
        })
    });
    for (width, zoom) in [(900., 100), (1200., 100), (900., 150), (2700., 300)] {
        view.dispatch_action(crate::zoom::ActualSize);
        for _ in 0..(zoom - 100) / 10 {
            view.dispatch_action(crate::zoom::ZoomIn);
        }
        view.simulate_resize(size(px(width), px(if zoom == 300 { 2304. } else { 768. })));
        view.run_until_parked();
        assert_eq!(view.read(crate::zoom::percent), zoom);
        view.dispatch_action(ImportMidiFile);
        cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
        view.run_until_parked();
        let table = view.debug_bounds("midi-import-stream-scroll").unwrap();
        let scale = f32::from(zoom) / 100.;
        let dialog = current.take().unwrap().upgrade().unwrap();
        for (index, [include, instrument, template, trim]) in [
            [
                "midi-import-include-0",
                "midi-import-instrument-0",
                "midi-import-template-0",
                "midi-import-trim-0",
            ],
            [
                "midi-import-include-1",
                "midi-import-instrument-1",
                "midi-import-template-1",
                "midi-import-trim-1",
            ],
        ]
        .into_iter()
        .enumerate()
        {
            let include = view.debug_bounds(include).unwrap();
            let instrument = view.debug_bounds(instrument).unwrap();
            let template = view.debug_bounds(template).unwrap();
            cx.read(|cx| {
                let fields = &dialog.read(cx).fields[index];
                for (name, input, field) in [
                    ("Instrument ID", &fields.instrument, instrument),
                    ("Note template", &fields.template, template),
                ] {
                    // Measure the painted text row, including its offset inside the textarea.
                    let line = input.read(cx).row_bounds(0).expect(name);
                    assert!(
                        line.size.height > px(0.)
                            && line.top() >= field.top()
                            && line.bottom() <= field.bottom()
                            && (line.center().y - field.center().y).abs() <= px(1.),
                        "{name} row {index} at {width}@{zoom}: {line:?} in {field:?}"
                    );
                }
            });
            assert!(include.left() >= table.left() && include.right() <= instrument.left());
            assert!(
                instrument.size.width >= px(89. * scale) && instrument.right() < template.left()
            );
            // Budget an eight-unit monospace advance plus the inner field padding.
            let text_width = blue_host::midi_import::DEFAULT_NOTE_TEMPLATE.len() as f32 * 8.;
            assert!(
                template.size.width >= px((text_width + 21.) * scale),
                "{width}@{zoom}: {template:?}"
            );
            if zoom == 100 {
                let trim = view.debug_bounds(trim).unwrap();
                assert!(template.right() < trim.left() && trim.right() <= table.right());
            }
        }
        if zoom == 150 {
            let position = table.center();
            view.simulate_mouse_move(position, None, Modifiers::default());
            view.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(-1500.), px(0.))),
                ..Default::default()
            });
            view.run_until_parked();
            let trim = view.debug_bounds("midi-import-trim-0").unwrap();
            assert!(trim.right() <= table.right() && trim.left() > table.left());
        }
        drop(dialog);
        click(&mut view, "midi-import-cancel");
    }
}
