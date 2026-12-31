use super::Playback;
use crate::{
    project::{InstrumentTab, ProjectEditor},
    test_support::{SINE, open_score},
    workbench::Workbench,
};
use blue_data::project::{LayerEdit, ProjectOperation, TrackInstrumentKind};
use gpui_kit::{
    self as gpui, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext,
};

const HEADER: &str = "timeline-instrument-0-0";

struct Study {
    _dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    project: Entity<ProjectEditor>,
    track: String,
}

fn study(cx: &mut TestAppContext) -> (Study, VisualTestContext) {
    // A project whose score is two Tracks and nothing else.
    let start = SINE.find("<score").unwrap();
    let end = SINE.rfind("</score>").unwrap() + "</score>".len();
    let xml = format!(
        r#"{}<score><trackLayerGroup uniqueId="tracks"><tracks>
            <track name="Same" uniqueId="one"></track><track name="Same" uniqueId="two"></track>
            </tracks></trackLayerGroup></score>{}"#,
        &SINE[..start],
        &SINE[end..]
    );
    study_from(cx, &xml)
}

fn study_from(cx: &mut TestAppContext, xml: &str) -> (Study, VisualTestContext) {
    let (dir, shell, view) = open_score(cx, xml, true);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        project.clone()
    });
    let track = cx.read(|cx| {
        let layers = project.read(cx).document().unwrap().score_layer_targets();
        layers[0].id.clone()
    });
    let study = Study {
        _dir: dir,
        shell,
        project,
        track,
    };
    (study, view)
}

fn xml(study: &Study, cx: &TestAppContext) -> String {
    cx.read(|cx| {
        let document = study.project.read(cx).document().unwrap();
        document.project().unwrap().save_xml()
    })
}

/// The kind and name of the Track's instrument.
fn instrument(study: &Study, cx: &TestAppContext) -> Option<(String, String)> {
    cx.read(|cx| {
        let document = study.project.read(cx).document().unwrap();
        let row = document.track_instrument_target(&study.track)?;
        Some((row.kind.rsplit('.').next().unwrap().to_owned(), row.name))
    })
}

fn menu(view: &mut VisualTestContext, keys: &str) {
    let at = view.debug_bounds(HEADER).unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes(keys);
    view.run_until_parked();
}

fn double_click(view: &mut VisualTestContext) {
    let position = view.debug_bounds(HEADER).unwrap().center();
    for click_count in [1, 2] {
        view.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        view.simulate_event(MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count,
        });
    }
    view.run_until_parked();
}

fn layer(study: &Study, view: &mut VisualTestContext, edit: LayerEdit) {
    edit_layer(study, view, &study.track, edit);
}

fn edit_layer(study: &Study, view: &mut VisualTestContext, target: &str, edit: LayerEdit) {
    view.update(|window, cx| {
        let document = study.project.read(cx).document().unwrap();
        let patch = document.layer_patch(target.to_owned(), edit);
        study.shell.update(cx, |shell, cx| {
            shell.project_command(ProjectOperation::Layer(patch).into(), window, cx)
        });
    });
    view.run_until_parked();
}

fn create(study: &Study, view: &mut VisualTestContext, kind: TrackInstrumentKind) {
    layer(study, view, LayerEdit::NewInstrument { instrument: kind });
}

fn editor(study: &Study, cx: &mut TestAppContext) -> Option<VisualTestContext> {
    let handle = cx.read(|cx| study.shell.read(cx).track_instrument_handle(&study.track))?;
    let child = VisualTestContext::from_window(handle, cx);
    child.run_until_parked();
    Some(child)
}

fn open(study: &Study, view: &mut VisualTestContext) -> VisualTestContext {
    double_click(view);
    editor(study, view).expect("an editor window")
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let at = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn text(study: &Study, cx: &TestAppContext, tab: InstrumentTab) -> String {
    cx.read(|cx| {
        let project = study.project.read(cx);
        let editor = project.editor_of(&study.track, tab).unwrap();
        editor.read(cx).text().to_string()
    })
}

fn windows(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

fn undo(view: &mut VisualTestContext) {
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
}

#[gpui::test]
fn each_new_instrument_entry_creates_its_kind_without_opening_it(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    let empty = xml(&study, cx);
    let before = windows(cx);
    for (index, kind) in [
        "GenericInstrument",
        "PythonInstrument",
        "JavaScriptInstrument",
        "BlueX7",
        "BlueSynthBuilder",
    ]
    .into_iter()
    .enumerate()
    {
        // With nothing to edit, cut, copy or paste, the submenu is all there is.
        let keys = format!("down right {}enter", "down ".repeat(index));
        menu(&mut view, &keys);
        assert_eq!(instrument(&study, cx).map(|i| i.0).as_deref(), Some(kind));
        assert_eq!(windows(cx), before);
        undo(&mut view);
        assert_eq!(xml(&study, cx), empty, "{kind}");
    }
}

#[gpui::test]
fn entries_that_need_an_instrument_or_clipboard_do_nothing_without_one(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    let empty = xml(&study, cx);
    let before = windows(cx);
    // The only enabled entry is the submenu, however far the keys step.
    for keys in [
        "down right enter",
        "up right enter",
        "down down right enter",
        "down down down right enter",
    ] {
        menu(&mut view, keys);
        assert!(instrument(&study, cx).is_some(), "{keys}");
        undo(&mut view);
    }
    double_click(&mut view);
    assert_eq!(xml(&study, cx), empty);
    assert_eq!(windows(cx), before);
}

#[gpui::test]
fn cut_copy_and_paste_move_an_independent_copy_between_tracks(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Python);
    let created = xml(&study, cx);
    // Edit, submenu, Cut, Copy.
    menu(&mut view, "down down down down enter");
    assert_eq!(xml(&study, cx), created, "copy changes nothing");
    view.update(|_, cx| assert!(super::library_transfer::current(cx).is_some()));
    // Edit, submenu, Cut.
    menu(&mut view, "down down down enter");
    assert_eq!(instrument(&study, cx), None);
    // Paste is last. Another paste after it shows the copy stays.
    let empty = xml(&study, cx);
    menu(&mut view, "up enter");
    assert_eq!(
        instrument(&study, cx),
        Some(("PythonInstrument".into(), "PythonInstrument".into()))
    );
    let pasted = xml(&study, cx);
    undo(&mut view);
    assert_eq!(xml(&study, cx), empty);
    undo(&mut view);
    assert_eq!(xml(&study, cx), created);
    view.dispatch_action(crate::RedoProject);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(xml(&study, cx), pasted);
}

#[gpui::test]
fn edit_and_double_click_open_one_window_per_track(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let before = windows(cx);
    menu(&mut view, "down enter");
    assert_eq!(windows(cx), before + 1);
    let mut child = editor(&study, cx).unwrap();
    assert!(child.debug_bounds("track-instrument-editor").is_some());
    assert!(child.debug_bounds("instrument-body").is_some());
    double_click(&mut view);
    menu(&mut view, "down enter");
    assert_eq!(windows(cx), before + 1);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert_eq!(windows(cx), before);
    open(&study, &mut view);
    assert_eq!(windows(cx), before + 1);
}

#[gpui::test]
fn text_applies_to_the_track_as_one_step_and_survives_reopening(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let created = xml(&study, cx);
    let mut child = open(&study, &mut view);
    click(&mut child, "instrument-body");
    child.simulate_keystrokes("cmd-a");
    child.simulate_input("outs 0, 0");
    child.run_until_parked();
    assert_eq!(xml(&study, cx), created, "a draft until applied");
    cx.read(|cx| assert!(study.project.read(cx).pending(cx)));
    child.dispatch_action(crate::ApplyProject);
    child.run_until_parked();
    let applied = xml(&study, cx);
    assert!(applied.contains("outs 0, 0"));
    cx.read(|cx| assert!(!study.project.read(cx).pending(cx)));
    undo(&mut view);
    assert_eq!(xml(&study, cx), created);
    assert_ne!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(xml(&study, cx), applied);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let path = cx.read(|cx| study.project.read(cx).path().unwrap().to_owned());
    let reopened = ProjectEditor::open(path, true);
    let saved = reopened.document().unwrap().project().unwrap().save_xml();
    assert_eq!(saved, applied);
}

#[gpui::test]
fn closing_with_unapplied_text_asks_first(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let other = sibling(&study, &mut view, TrackInstrumentKind::Generic);
    view.update(|window, cx| {
        study.shell.update(cx, |shell, cx| {
            shell.open_track_instrument(&other, window, cx)
        });
    });
    view.run_until_parked();
    let handle = cx.read(|cx| {
        study
            .shell
            .read(cx)
            .track_instrument_handle(&other)
            .unwrap()
    });
    let mut second = VisualTestContext::from_window(handle, cx);
    second.run_until_parked();
    type_body(&mut second, "outs 1, 1");
    let retained = cx.read(|cx| {
        study
            .project
            .read(cx)
            .editor_of(&other, InstrumentTab::Body)
            .unwrap()
            .clone()
    });
    let created = xml(&study, cx);
    let before = windows(cx);
    for (answer, applied) in [("Cancel", false), ("Discard", false), ("Apply", true)] {
        // After Cancel the window and its text are still there.
        let mut child = match editor(&study, cx) {
            Some(child) => child,
            None => open(&study, &mut view),
        };
        if text(&study, cx, InstrumentTab::Body) != "outs 0, 0" {
            type_body(&mut child, "outs 0, 0");
        }
        child.dispatch_action(crate::CloseWindow);
        child.run_until_parked();
        child.simulate_prompt_answer(answer);
        child.run_until_parked();
        assert_eq!(
            windows(cx),
            before + usize::from(answer == "Cancel"),
            "{answer}"
        );
        assert_eq!(xml(&study, cx) != created, applied, "{answer}");
        cx.read(|cx| {
            let project = study.project.read(cx);
            assert!(project.pending(cx));
            assert_eq!(
                project.track_instrument_pending(&study.track, cx),
                answer == "Cancel"
            );
            if answer == "Cancel" {
                let first = project
                    .editor_of(&study.track, InstrumentTab::Body)
                    .unwrap();
                assert_eq!(first.read(cx).text().to_string(), "outs 0, 0");
            }
            assert!(project.track_instrument_pending(&other, cx));
            let second = project.editor_of(&other, InstrumentTab::Body).unwrap();
            assert_eq!(second, &retained);
            assert_eq!(second.read(cx).text().to_string(), "outs 1, 1");
        });
    }
    let applied = xml(&study, cx);
    assert!(applied.contains("outs 0, 0") && !applied.contains("outs 1, 1"));
    second.update(|window, cx| {
        assert!(gpui_kit::Focusable::focus_handle(retained.read(cx), cx).is_focused(window));
        assert_eq!(
            study.project.read(cx).history().unwrap().undo_label(),
            Some("Edit GenericInstrument body")
        );
    });
    let (local_undo, local_redo) = if cfg!(target_os = "macos") {
        ("cmd-z", "cmd-shift-z")
    } else {
        ("ctrl-z", "ctrl-shift-z")
    };
    second.simulate_keystrokes(local_undo);
    second.run_until_parked();
    assert_ne!(
        cx.read(|cx| retained.read(cx).text().to_string()),
        "outs 1, 1"
    );
    assert_eq!(xml(&study, cx), applied);
    second.simulate_keystrokes(local_redo);
    second.run_until_parked();
    assert_eq!(
        cx.read(|cx| retained.read(cx).text().to_string()),
        "outs 1, 1"
    );
    // Save still publishes remaining text against the advanced document.
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = xml(&study, cx);
    assert!(saved.contains("outs 0, 0") && saved.contains("outs 1, 1"));
    undo(&mut view);
    assert_eq!(xml(&study, cx), applied);
    undo(&mut view);
    assert_eq!(xml(&study, cx), created);
    for expected in [&applied, &saved] {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(&xml(&study, cx), expected);
    }
    assert!(!cx.read(|cx| study.project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn each_kind_is_edited_with_the_orchestra_editors(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    for (kind, shown) in [
        (TrackInstrumentKind::Python, "python-instrument-source"),
        (
            TrackInstrumentKind::JavaScript,
            "javascript-instrument-source",
        ),
        (TrackInstrumentKind::BlueX7, "blue-x7-comment"),
        (
            TrackInstrumentKind::BlueSynthBuilder,
            "orchestra-builder-tabs",
        ),
        (TrackInstrumentKind::Generic, "instrument-body"),
    ] {
        create(&study, &mut view, kind);
        let mut child = open(&study, &mut view);
        let found = match kind {
            TrackInstrumentKind::BlueSynthBuilder => {
                child.debug_bounds("orchestra-tab-interface").is_some()
            }
            _ => child.debug_bounds(shown).is_some(),
        };
        assert!(found, "{shown}");
        assert!(
            child.debug_bounds("blue-x7-enabled").is_none(),
            "a Track instrument has no switch"
        );
        child.dispatch_action(crate::CloseWindow);
        child.run_until_parked();
    }
    // The local UDO list belongs to the Track instrument.
    let mut child = open(&study, &mut view);
    click(&mut child, "orchestra-tab-udo");
    assert!(child.debug_bounds("instrument-udo").is_some());
    let count = |cx: &TestAppContext| {
        cx.read(|cx| {
            let document = study.project.read(cx).document().unwrap();
            let state = document.instrument_opcode_state(&study.track).unwrap();
            state.opcodes.len()
        })
    };
    click(&mut child, "opcode-add");
    assert_eq!(count(cx), 1);
    undo(&mut view);
    assert_eq!(count(cx), 0);
}

#[gpui::test]
fn the_window_follows_replacement_and_closes_with_its_instrument_or_project(
    cx: &mut TestAppContext,
) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let before = windows(cx);
    let mut child = open(&study, &mut view);
    let old = cx.read(|cx| {
        let project = study.project.read(cx);
        project
            .editor_of(&study.track, InstrumentTab::Body)
            .unwrap()
            .clone()
    });
    let view_of = |cx: &TestAppContext| {
        cx.read(|cx| {
            let shell = study.shell.read(cx);
            shell
                .track_instrument_view(&study.track)
                .unwrap()
                .entity_id()
        })
    };
    let first = view_of(cx);
    // The same kind again, so only the instrument itself differs.
    create(&study, &mut view, TrackInstrumentKind::Generic);
    child.run_until_parked();
    assert_eq!(windows(cx), before + 1);
    assert_ne!(view_of(cx), first, "no selection or mode passes on either");
    cx.read(|cx| {
        let project = study.project.read(cx);
        let next = project.editor_of(&study.track, InstrumentTab::Body);
        assert_ne!(next, Some(&old), "no buffer passes to another instrument");
    });
    create(&study, &mut view, TrackInstrumentKind::Python);
    child.run_until_parked();
    assert!(child.debug_bounds("python-instrument-source").is_some());

    layer(&study, &mut view, LayerEdit::ClearInstrument);
    assert_eq!(windows(cx), before);
    undo(&mut view);
    assert_eq!(windows(cx), before, "undo does not reopen it");

    open(&study, &mut view);
    view.update(|window, cx| {
        let document = study.project.read(cx).document().unwrap();
        let id = document.score_layer_targets()[0].id.clone();
        let patch =
            document.structure_patch(blue_data::project::StructureEdit::RemoveLayer { layer: id });
        study.shell.update(cx, |shell, cx| {
            shell.project_command(ProjectOperation::Structure(patch).into(), window, cx)
        });
    });
    view.run_until_parked();
    assert_eq!(windows(cx), before, "its Track was removed");
    undo(&mut view);

    open(&study, &mut view);
    view.update(|_, cx| {
        study
            .shell
            .update(cx, |shell, cx| shell.track_editors.reset(cx))
    });
    view.run_until_parked();
    assert_eq!(windows(cx), before);
    view.update(|window, _| window.remove_window());
    view.run_until_parked();
}

fn right_click(view: &mut VisualTestContext, selector: &'static str, keys: &str) {
    let at = view.debug_bounds(selector).unwrap().origin
        + gpui_kit::point(gpui_kit::px(40.), gpui_kit::px(40.));
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes(keys);
    view.run_until_parked();
}

fn type_body(child: &mut VisualTestContext, text: &str) {
    click(child, "instrument-body");
    child.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    child.simulate_input(text);
    child.run_until_parked();
}

fn draft_body(study: &Study, view: &mut VisualTestContext) -> VisualTestContext {
    let mut child = open(study, view);
    view.run_until_parked();
    type_body(&mut child, "outs 0, 0");
    child
}

#[gpui::test]
fn interface_presets_and_design_mode_work_through_a_track_window(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::BlueSynthBuilder);
    let mut child = open(&study, &mut view);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, "orchestra-tab-interface");
    let interface = |cx: &TestAppContext| {
        cx.read(|cx| {
            let document = study.project.read(cx).document().unwrap();
            document.bsb_interface(&study.track).unwrap()
        })
    };
    let empty = interface(cx);
    right_click(&mut child, "bsb-design-canvas", "down enter");
    let designed = interface(cx);
    assert_eq!(designed.widgets.len(), empty.widgets.len() + 1);
    click(&mut child, "bsb-presets");
    click(&mut child, "bsb-preset-add");
    child.simulate_keystrokes("cmd-a");
    child.simulate_input("Bright");
    child.run_until_parked();
    click(&mut child, "bsb-preset-ok");
    assert_ne!(interface(cx), designed, "the preset belongs to the Track");
    assert!(format!("{:?}", interface(cx)).contains("Bright"));
    undo(&mut view);
    assert_eq!(interface(cx), designed);
    undo(&mut view);
    assert_eq!(interface(cx), empty);
}

#[gpui::test]
fn a_dx7_voice_imports_into_a_track_instrument(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::BlueX7);
    let mut child = open(&study, &mut view);
    let voice = |cx: &TestAppContext| {
        cx.read(|cx| {
            let document = study.project.read(cx).document().unwrap();
            document.blue_x7(&study.track).unwrap()
        })
    };
    let before = voice(cx);
    let path = voice_file(&study);
    click(&mut child, "blue-x7-import");
    // The detached frame goes away while its file prompt is outstanding.
    view.update(|_, cx| {
        study
            .shell
            .update(cx, |shell, cx| shell.close_track_editor(&study.track, cx));
    });
    view.run_until_parked();
    assert!(editor(&study, cx).is_none());
    let mut child = open(&study, &mut view);
    stale_choice(&study, &mut child, &path);
    assert_eq!(voice(cx), before);

    click(&mut child, "blue-x7-import");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    child.run_until_parked();
    click(&mut child, "confirm-sysex");
    view.run_until_parked();
    assert_ne!(voice(cx), before);
}

fn voice_file(study: &Study) -> std::path::PathBuf {
    let mut dump = vec![0; 163];
    dump[..6].copy_from_slice(&[240, 67, 0, 0, 1, 0]);
    dump[162] = 247;
    let path = study._dir.path().join("voice.syx");
    std::fs::write(&path, dump).unwrap();
    path
}

#[gpui::test]
fn the_button_stays_while_text_is_unapplied_and_only_what_can_run_is_enabled(
    cx: &mut TestAppContext,
) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let created = xml(&study, cx);
    let before = windows(cx);
    draft_body(&study, &mut view);
    assert!(view.debug_bounds(HEADER).is_some());
    // Edit brings the window forward.
    menu(&mut view, "down enter");
    assert_eq!(windows(cx), before + 1);
    // New, Cut and Paste are disabled: Copy follows the submenu.
    menu(&mut view, "down down down enter");
    assert_eq!(xml(&study, cx), created);
    view.update(|_, cx| {
        let copy = super::library_transfer::current(cx).expect("Copy runs");
        assert!(copy.xml.contains("outs 0, 0"), "as the editor shows it");
    });
    // The only other enabled entry is the submenu, whose entries are not.
    for keys in ["up enter escape", "down down right enter escape"] {
        menu(&mut view, keys);
        assert_eq!(xml(&study, cx), created, "{keys}");
    }
    cx.read(|cx| assert!(study.project.read(cx).pending(cx)));
}

#[gpui::test]
fn undo_and_discard_keep_the_caret_in_a_track_window(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let mut child = draft_body(&study, &mut view);
    child.update(|window, _| window.activate_window());
    let focused = |child: &mut VisualTestContext| {
        child.update(|window, cx| {
            let project = study.project.read(cx);
            let editor = project
                .editor_of(&study.track, InstrumentTab::Body)
                .unwrap();
            gpui_kit::Focusable::focus_handle(editor.read(cx), cx).is_focused(window)
        })
    };
    for action in [
        Box::new(crate::DiscardProject) as Box<dyn gpui_kit::Action>,
        Box::new(crate::ApplyProject),
        Box::new(crate::UndoProject),
    ] {
        if action.partial_eq(&crate::ApplyProject) {
            type_body(&mut child, "outs 0, 0");
        }
        assert!(focused(&mut child));
        let replaced = text(&study, cx, InstrumentTab::Body);
        child.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
        child.run_until_parked();
        assert!(
            focused(&mut child),
            "after {} of {replaced:?}",
            action.name()
        );
    }
}

#[gpui::test]
fn the_close_question_says_what_apply_takes(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let mut child = draft_body(&study, &mut view);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    let (_, detail) = child.pending_prompt().unwrap();
    assert!(detail.contains("only this Track instrument"), "{detail}");
    assert!(detail.contains("Other drafts stay open"), "{detail}");
}

#[gpui::test]
fn a_clean_window_closes_beside_an_invalid_udo_draft_elsewhere(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let before = windows(cx);
    let mut child = open(&study, &mut view);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    // An Orchestra UDO with no name cannot be committed.
    click(&mut view, "orchestra-add");
    view.simulate_keystrokes("down enter");
    view.run_until_parked();
    click(&mut view, "orchestra-tab-udo");
    click(&mut view, "opcode-add");
    click(&mut view, "opcode-row-0");
    click(&mut view, "opcode-name");
    view.simulate_keystrokes("cmd-a backspace");
    view.run_until_parked();
    cx.read(|cx| assert!(study.shell.read(cx).opcode_draft(cx)));
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(!child.has_pending_prompt());
    assert_eq!(windows(cx), before);
}

#[gpui::test]
fn a_new_instrument_commits_an_unfinished_field_and_then_runs(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    view.update(|window, _| window.activate_window());
    // The Orchestra floats, so a field there stays open beside the Score.
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let orchestra = view.update(|window, cx| {
        study.shell.update(cx, |shell, cx| {
            let pane = shell.pane_for(crate::workbench::PanelKey::Orchestra, cx);
            let id = pane.unwrap().entity_id().into();
            shell.float_panels(id, false, window, cx);
            id
        })
    });
    view.run_until_parked();
    let host = cx.read(|cx| study.shell.read(cx).frames.host(orchestra).unwrap().0);
    let mut table = VisualTestContext::from_window(host, cx);
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    let names =
        |cx: &TestAppContext| cx.read(|cx| study.project.read(cx).instruments()[0].name.clone());
    for (change, keys) in [("new", "down right enter"), ("paste", "up enter")] {
        click(&mut table, "instrument-name-0");
        table.simulate_keystrokes("cmd-a");
        table.simulate_input(change);
        table.run_until_parked();
        menu(&mut view, keys);
        assert_eq!(names(cx), change, "the field is committed");
        assert!(instrument(&study, cx).is_some(), "{change} then runs");
        // Cut with a field open leaves a clipboard for Paste.
        click(&mut table, "instrument-name-0");
        table.simulate_keystrokes("cmd-a");
        table.simulate_input("cut");
        table.run_until_parked();
        menu(&mut view, "down down down enter");
        assert_eq!(names(cx), "cut");
        assert_eq!(instrument(&study, cx), None, "Cut runs");
    }
}

#[gpui::test]
fn copy_is_refused_beside_an_open_udo_draft_it_could_not_take(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let mut child = open(&study, &mut view);
    click(&mut child, "orchestra-tab-udo");
    click(&mut child, "opcode-add");
    click(&mut child, "opcode-row-0");
    click(&mut child, "orchestra-tab-comments");
    click(&mut child, "instrument-comments");
    child.simulate_input("unapplied");
    click(&mut child, "orchestra-tab-editor");
    click(&mut child, "orchestra-tab-udo");
    click(&mut child, "opcode-name");
    child.simulate_input("z");
    child.run_until_parked();
    cx.read(|cx| {
        assert!(study.project.read(cx).pending(cx));
        assert!(study.shell.read(cx).opcode_draft(cx));
    });
    menu(&mut view, "down down down enter");
    let prompt = view.pending_prompt().expect("an explanation").1;
    assert!(prompt.contains("Finish the pending edit"), "{prompt}");
    view.update(|_, cx| assert!(super::library_transfer::current(cx).is_none()));
}

#[gpui::test]
fn a_new_builder_opens_in_edit_mode_and_a_loaded_one_does_not(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::BlueSynthBuilder);
    let designing = |study: &Study, child: &VisualTestContext| {
        child.read(|cx| {
            let view = study.shell.read(cx).track_instrument_view(&study.track);
            view.unwrap().read(cx).surface.read(cx).designing()
        })
    };
    let mut child = open(&study, &mut view);
    assert!(designing(&study, &child));
    // The toggle outlasts the window.
    click(&mut child, "bsb-edit-mode");
    assert!(!designing(&study, &child));
    child.simulate_keystrokes("cmd-w");
    child.run_until_parked();
    let child = open(&study, &mut view);
    assert!(!designing(&study, &child));

    // A pasted builder is not newly made.
    menu(&mut view, "down down down down enter");
    layer(&study, &mut view, LayerEdit::ClearInstrument);
    menu(&mut view, "up enter");
    assert!(instrument(&study, &view).is_some());
    let child = open(&study, &mut view);
    assert!(!designing(&study, &child));
}

fn sibling(study: &Study, view: &mut VisualTestContext, instrument: TrackInstrumentKind) -> String {
    let id = view.read(|cx| {
        study
            .project
            .read(cx)
            .document()
            .unwrap()
            .score_layer_targets()[1]
            .id
            .clone()
    });
    edit_layer(study, view, &id, LayerEdit::NewInstrument { instrument });
    id
}

// Force the history transition below the modal command routing. A normal
// menu command cannot race a picker, but an already accepted reply can.
fn during_prompt(study: &Study, view: &mut VisualTestContext, cmd: crate::project::Command<'_>) {
    view.update(|window, cx| {
        assert!(study.project.read(cx).prompt_active());
        study.shell.update(cx, |shell, cx| {
            assert!(shell.run_project_command(cmd, window, cx));
        });
    });
    view.run_until_parked();
}

fn stale_choice(study: &Study, child: &mut VisualTestContext, path: &std::path::Path) {
    let position = |child: &VisualTestContext| {
        child.read(|cx| study.project.read(cx).history().unwrap().position())
    };
    let before = position(child);
    click(child, "blue-x7-comment");
    let focus = child.update(|window, cx| window.focused(cx).expect("comment focused"));
    child.simulate_path_prompt_response(|_| Some(vec![path.to_owned()]));
    child.run_until_parked();
    child.update(|window, cx| {
        assert!(focus.is_focused(window));
        assert!(!study.project.read(cx).prompt_active());
    });
    assert!(child.debug_bounds("confirm-sysex").is_none());
    assert!(position(child) == before);
}

#[gpui::test]
fn sysex_choice_cannot_cross_same_name_replacement_and_undo(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::{ArrangementEdit, BlueX7Edit};
    const KEY: &str = "operator.1.outputLevel";
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::BlueX7);
    let other = sibling(&study, &mut view, TrackInstrumentKind::BlueX7);
    for (target, value) in [(&study.track, 71), (&other, 37)] {
        view.update(|window, cx| {
            let doc = study.project.read(cx).document().unwrap();
            let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 {
                target: target.clone(),
                edit: BlueX7Edit::SetControl {
                    key: KEY.into(),
                    value,
                },
            });
            study.shell.update(cx, |shell, cx| {
                shell.project_command(ProjectOperation::Arrangement(patch).into(), window, cx);
            });
        });
    }
    view.run_until_parked();
    let levels = |cx: &TestAppContext| {
        cx.read(|cx| {
            let doc = study.project.read(cx).document().unwrap();
            [&study.track, &other].map(|track| {
                doc.blue_x7(track)
                    .unwrap()
                    .controls
                    .into_iter()
                    .find(|c| c.key == KEY)
                    .unwrap()
                    .value
            })
        })
    };
    assert_eq!(levels(cx), [71, 37]);
    let mut child = open(&study, &mut view);
    let original = xml(&study, cx);
    let voice = cx.read(|cx| {
        study
            .project
            .read(cx)
            .track_instrument_copy(&other, cx)
            .unwrap()
    });
    layer(&study, &mut view, LayerEdit::SetInstrument { xml: voice });
    assert_eq!(levels(cx), [37, 37]);
    let replaced = xml(&study, cx);
    undo(&mut view);
    assert_eq!(xml(&study, cx), original);
    let path = voice_file(&study);
    click(&mut child, "blue-x7-import");
    during_prompt(&study, &mut view, Command::Redo);
    assert_eq!(xml(&study, cx), replaced);
    during_prompt(&study, &mut view, Command::Undo);
    stale_choice(&study, &mut child, &path);
    assert_eq!(xml(&study, cx), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(xml(&study, cx), replaced);
    let csd = |cx: &TestAppContext| {
        cx.read(|cx| study.project.read(cx).document().unwrap().to_csd().unwrap())
    };
    let previous = csd(cx);
    click(&mut child, "blue-x7-import");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    child.run_until_parked();
    click(&mut child, "confirm-sysex");
    assert_eq!(levels(cx), [0, 37]);
    let imported = xml(&study, cx);
    let generated = csd(cx);
    assert!(
        generated != previous,
        "the imported voice changes generated CSD"
    );
    undo(&mut view);
    assert_eq!(xml(&study, cx), replaced);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(xml(&study, cx), imported);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(|cx| study.project.read(cx).path().unwrap().to_owned());
    let reopened = ProjectEditor::open(saved, true);
    let doc = reopened.document().unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), imported);
    assert!(doc.to_csd().unwrap() == generated);
}

#[gpui::test]
fn invalid_track_close_keeps_the_window_draft_and_redo(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    create(&study, &mut view, TrackInstrumentKind::Python);
    undo(&mut view);
    let before = xml(&study, cx);
    let mut child = open(&study, &mut view);
    child.update(|window, cx| {
        let body = study
            .project
            .read(cx)
            .editor_of(&study.track, InstrumentTab::Body)
            .unwrap()
            .clone();
        body.update(cx, |editor, cx| editor.set_value("bad\0text", window, cx));
    });
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    child.simulate_prompt_answer("Apply");
    child.run_until_parked();
    assert!(view.has_pending_prompt());
    assert!(editor(&study, cx).is_some());
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "bad\0text");
    cx.read(|cx| {
        let project = study.project.read(cx);
        assert!(!project.prompt_active());
        assert!(project.history().unwrap().redo_label().is_some());
    });
}

#[gpui::test]
fn obsolete_close_cannot_discard_a_restored_track_draft(cx: &mut TestAppContext) {
    use crate::project::Command;
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    undo(&mut view);
    let mut child = draft_body(&study, &mut view);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    during_prompt(&study, &mut view, Command::Discard);
    during_prompt(&study, &mut view, Command::Redo);
    during_prompt(&study, &mut view, Command::Undo);
    type_body(&mut child, "outs 0, 0");
    let before = xml(&study, cx);
    child.simulate_prompt_answer("Discard");
    child.run_until_parked();
    assert!(editor(&study, cx).is_some());
    assert_eq!(xml(&study, cx), before);
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    cx.read(|cx| {
        let project = study.project.read(cx);
        assert!(!project.prompt_active());
        assert!(project.history().unwrap().redo_label().is_some());
    });
}

#[gpui::test]
fn an_old_close_reply_releases_the_prompt_without_closing_the_reopened_editor(
    cx: &mut TestAppContext,
) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let saved = xml(&study, cx);
    let mut child = draft_body(&study, &mut view);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(cx.has_pending_prompt());
    // Simulate loss of the frame while the native answer is outstanding.
    view.update(|_, cx| {
        study
            .shell
            .update(cx, |shell, cx| shell.close_track_editor(&study.track, cx));
    });
    view.run_until_parked();
    let mut reopened = open(&study, &mut view);
    type_body(&mut reopened, "outs 1, 1");
    cx.simulate_prompt_answer("Apply");
    reopened.run_until_parked();
    assert!(!cx.read(|cx| study.project.read(cx).prompt_active()));
    assert!(editor(&study, cx).is_some());
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 1, 1");
    assert_eq!(xml(&study, cx), saved);
}

mod apply;

#[gpui::test]
fn track_close_preserves_a_dirty_processors_dialog_and_its_epoch(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let mut child = open(&study, &mut view);
    click(&mut view, "score-root-processors");
    click(&mut view, "score-edit-note-processors");
    click(&mut view, "processors-add");
    view.simulate_keystrokes("down enter");
    view.run_until_parked();
    assert!(view.debug_bounds("processor-row-0").is_some());
    type_body(&mut child, "outs 0, 0");
    let before = xml(&study, cx);
    let epoch = cx.read(|cx| study.project.read(cx).prompt_epoch());
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("open project dialog")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| study.project.read(cx).prompt_epoch()), epoch);
    assert!(view.debug_bounds("processor-row-0").is_some());
    assert!(editor(&study, cx).is_some());
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    assert_eq!(xml(&study, cx), before);
}

#[gpui::test]
fn track_close_preserves_a_pending_project_property(cx: &mut TestAppContext) {
    use crate::workbench::PanelKey;
    let (study, mut view) = study(cx);
    create(&study, &mut view, TrackInstrumentKind::Generic);
    let mut child = open(&study, &mut view);
    view.simulate_keystrokes(PanelKey::ProjectProperties.shortcut().unwrap());
    view.run_until_parked();
    click(&mut view, "project-property-section-Realtime");
    click(&mut view, "project-properties-sample-rate");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("48000");
    view.run_until_parked();
    let pane = cx.read(|cx| study.shell.read(cx).project_properties.clone().unwrap());
    let draft = cx.read(|cx| pane.read(cx).draft_id().unwrap());
    let epoch = cx.read(|cx| study.project.read(cx).prompt_epoch());
    type_body(&mut child, "outs 0, 0");
    let before = xml(&study, cx);
    child.dispatch_action(crate::CloseWindow);
    child.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Project Properties")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(study.project.read(cx).prompt_epoch(), epoch);
        assert_eq!(pane.read(cx).draft_id(), Some(draft));
        let patch = pane.read(cx).prepare(cx).unwrap();
        assert!(patch.is_some());
    });
    assert!(editor(&study, cx).is_some());
    assert_eq!(text(&study, cx, InstrumentTab::Body), "outs 0, 0");
    assert_eq!(xml(&study, cx), before);
}
