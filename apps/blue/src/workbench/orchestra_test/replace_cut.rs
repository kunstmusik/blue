//! Orchestra replacement and clipboard actions through the visible controls.
use super::{Playback, VOICES, XML, click, edit, rows::menu, setup, show};
use crate::{project::ProjectEditor, test_support::open_score, workbench::library_transfer};
use gpui_kit::{self as gpui, TestAppContext};

const CUT_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "cmd-x"
} else {
    "ctrl-x"
};

#[gpui::test]
fn table_cut_publishes_detached_contents_and_leaves_focused_text_alone(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let original = cx.read(|cx| project.read(cx).instruments().to_vec());
    view.update(|window, _| window.activate_window());
    view.run_until_parked();

    click(&mut view, "instrument-name-1");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_keystrokes(CUT_SHORTCUT);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(shell.read(cx).arrangement_dirty(cx));
        assert_eq!(project.read(cx).instruments(), original);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            original[1].name
        );
        assert!(library_transfer::current(cx).is_none());
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    click(&mut view, "instrument-1");
    click(&mut view, "orchestra-table");
    view.simulate_keystrokes(CUT_SHORTCUT);
    view.run_until_parked();
    let cut = cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), [original[0].clone(), original[2].clone()]);
        assert_eq!(p.history().unwrap().undo_label(), Some("Cut Instrument"));
        assert!(p.history().unwrap().dirty());
        let transfer = library_transfer::current(cx).unwrap();
        assert_eq!(transfer.name, original[1].name);
        assert!(transfer.xml.contains("poscil 0.02, 220"));
        transfer
    });

    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    let pasted = cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.history().unwrap().undo_label(), Some("Paste Instrument"));
        assert_eq!(p.instruments()[1].text, original[1].text);
        assert_ne!(p.instruments()[1].id, original[1].id);
        p.instruments()[1].clone()
    });
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), original);
        assert!(!p.history().unwrap().dirty());
        assert!(library_transfer::is_current(&cut, cx));
    });
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        assert_eq!(project.read(cx).instruments()[1], pasted);
        assert!(library_transfer::is_current(&cut, cx));
    });
}

#[gpui::test]
fn referenced_cut_preserves_previous_clipboard_and_redo(cx: &mut TestAppContext) {
    let xml = XML
        .replace("</arrangement>", VOICES)
        .replace(
            "\n  </score>",
            r#"<trackLayerGroup name="Tracks" uniqueId="group"><tracks><track uniqueId="t" name="1"/></tracks></trackLayerGroup></score>"#,
        );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    show(&mut view, &shell);
    let (project, original) = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        (project.clone(), project.read(cx).instruments().to_vec())
    });

    menu(&mut view, "instrument-1");
    click(&mut view, "orchestra-copy");
    let prior = cx.read(|cx| library_transfer::current(cx).unwrap());
    click(&mut view, "instrument-use-1");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());

    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-cut");
    assert!(cx.pending_prompt().unwrap().1.contains("Track"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let history = p.history().unwrap();
        assert_eq!(p.instruments(), original);
        assert_eq!(history.document().revision(), before);
        assert_eq!(history.redo_label(), Some("Disable Instrument"));
        assert!(!history.dirty());
        assert!(library_transfer::is_current(&prior, cx));
    });
}

#[gpui::test]
fn replace_rejects_a_competing_draft_and_replays_in_place(cx: &mut TestAppContext) {
    let xml = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/bsb-controls.blue"
    ));
    let (dir, shell, mut view) = open_score(cx, xml, true);
    show(&mut view, &shell);
    let (project, original, original_interface) = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let p = project.read(cx);
        let original = p.instruments()[0].clone();
        let interface = p
            .history()
            .unwrap()
            .document()
            .bsb_interface(&original.id)
            .unwrap();
        (project.clone(), original, interface)
    });
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    let previous_copy = cx.read(|cx| library_transfer::current(cx).unwrap());

    click(&mut view, "orchestra-tab-code");
    edit(&mut view, &project, "out 0, 0");
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-replace-generic");
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Finish editing the project text")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.pending(cx));
        assert_eq!(p.instruments()[0], original);
        assert!(!p.history().unwrap().dirty());
        assert!(library_transfer::is_current(&previous_copy, cx));
    });

    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-replace-generic");
    assert!(view.debug_bounds("instrument-body").is_some());
    let replacement = cx.read(|cx| {
        let p = project.read(cx);
        let row = &p.instruments()[0];
        assert_eq!(row.id, original.id);
        assert_eq!(row.arrangement_id, original.arrangement_id);
        assert_eq!(row.enabled, original.enabled);
        assert_eq!(row.kind, "blue.orchestra.GenericInstrument");
        assert_eq!(row.text.as_deref(), Some(""));
        assert_eq!(p.selected_instrument(), Some(original.id.as_str()));
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Replace with Generic Instrument")
        );
        assert!(library_transfer::is_current(&previous_copy, cx));
        row.clone()
    });

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.instruments()[0].kind, replacement.kind);
    assert_eq!(reopened.instruments()[0].text, replacement.text);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[0], original);
        assert_eq!(p.selected_instrument(), Some(original.id.as_str()));
        let history = p.history().unwrap();
        assert!(history.dirty());
        assert_eq!(
            history.document().bsb_interface(&original.id).unwrap(),
            original_interface
        );
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[0], replacement);
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn arrangement_commands_preserve_a_floating_mixer_draft_and_redo(cx: &mut TestAppContext) {
    use crate::workbench::PanelKey;
    use gpui_kit::{Modifiers, MouseButton, VisualTestContext, px, size};

    const MIXER_FIELD: &str = "mixer-level-input-1";
    let xml = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/mixer-insert-study.blue"
    ));
    // Linked already, so that the Orchestra edits below leave the Mixer alone.
    let xml = xml.replacen(
        "<channel><name>1</name>",
        r#"<channel association="1"><name>1</name>"#,
        1,
    );
    assert!(xml.contains("association=\"1\""));
    let (dir, shell, mut main) = open_score(cx, &xml, true);
    main.dispatch_action(crate::ShowMixer);
    main.run_until_parked();
    let mixer = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(mixer, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(mixer).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.run_until_parked();

    main.update(|window, _| window.activate_window());
    show(&mut main, &shell);
    menu(&mut main, "instrument-0");
    click(&mut main, "orchestra-copy");
    let clipboard = cx.read(|cx| library_transfer::current(cx).unwrap());
    click(&mut main, "instrument-use-0");
    main.dispatch_action(crate::UndoProject);
    main.run_until_parked();
    let (project, revision, arrangement, mixer_snapshot) = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let p = project.read(cx);
        let history = p.history().unwrap();
        assert_eq!(history.redo_label(), Some("Disable Instrument"));
        let document = history.document();
        (
            project.clone(),
            document.revision(),
            p.instruments().to_vec(),
            document.mixer_snapshot(),
        )
    });

    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    let position = child.debug_bounds("mixer-level-value-1").unwrap().center();
    let modifiers = Modifiers::default();
    child.simulate_event(gpui::MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    child.simulate_event(gpui::MouseUpEvent {
        position,
        button: MouseButton::Left,
        modifiers,
        click_count: 2,
    });
    child.run_until_parked();
    assert!(child.debug_bounds(MIXER_FIELD).is_some());
    child.simulate_input("-12");
    child.run_until_parked();

    // A deferred Orchestra request can arrive in the main frame while
    // the Mixer field still has focus. Do not blur and publish that field first.
    assert!(cx.read(|cx| shell.read(cx).mixer_editing(cx)));
    let malformed = dir.path().join("malformed.binstr");
    std::fs::write(&malformed, "<instrument").unwrap();
    for action in [
        "orchestra-cut",
        "orchestra-import",
        "orchestra-replace-generic",
    ] {
        menu(&mut main, "instrument-0");
        click(&mut main, action);
        if action == "orchestra-import" {
            assert!(cx.did_prompt_for_paths());
            cx.simulate_path_prompt_response(|_| Some(vec![malformed.clone()]));
            main.run_until_parked();
        }
        assert!(
            cx.pending_prompt()
                .unwrap()
                .1
                .contains("Finish the pending edit")
        );
        cx.simulate_prompt_answer("OK");
        main.run_until_parked();
        cx.read(|cx| {
            let p = project.read(cx);
            let history = p.history().unwrap();
            assert_eq!(p.instruments(), arrangement);
            assert_eq!(history.document().revision(), revision);
            assert_eq!(history.document().mixer_snapshot(), mixer_snapshot);
            assert_eq!(history.redo_label(), Some("Disable Instrument"));
            assert!(!history.dirty());
            assert!(library_transfer::is_current(&clipboard, cx));
            assert!(shell.read(cx).mixer_editing(cx));
        });
        assert!(child.debug_bounds(MIXER_FIELD).is_some());
    }

    child.update(|window, _| window.activate_window());
    child.simulate_keystrokes("escape");
    child.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).mixer_editing(cx)));
    main.update(|window, _| window.activate_window());
    main.dispatch_action(crate::RedoProject);
    main.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.instruments()[0].enabled);
        assert_eq!(
            p.history().unwrap().document().mixer_snapshot(),
            mixer_snapshot
        );
    });
}

#[gpui::test]
fn generic_replacement_and_replay_release_equal_text_buffers(cx: &mut TestAppContext) {
    use crate::project::InstrumentTab;

    let start = XML.find("<instrumentText>").unwrap() + "<instrumentText>".len();
    let end = start + XML[start..].find("</instrumentText>").unwrap();
    let mut xml = XML.to_owned();
    xml.replace_range(start..end, "");
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    let buffers = |cx: &TestAppContext| {
        cx.read(|cx| {
            let p = project.read(cx);
            [
                InstrumentTab::Body,
                InstrumentTab::Comments,
                InstrumentTab::GlobalOrc,
                InstrumentTab::GlobalSco,
            ]
            .map(|tab| {
                let editor = p.instrument_editor(tab).unwrap();
                assert!(editor.read(cx).value().is_empty());
                editor.clone()
            })
        })
    };
    let before = buffers(cx);
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-replace-generic");
    let after = buffers(cx);
    for (old, new) in before.iter().zip(&after) {
        assert_ne!(old, new);
    }
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = buffers(cx);
    for (old, new) in after.iter().zip(&undone) {
        assert_ne!(old, new);
    }
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    let redone = buffers(cx);
    for (old, new) in undone.iter().zip(&redone) {
        assert_ne!(old, new);
    }
}
