use super::{Settlement, document, repeat_interval, space::Grid};
use crate::{
    project::Command,
    test_support::open_score,
    workbench::{PanelKey, Playback},
};
use gpui_kit::{self as gpui, App, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use std::time::Duration;

const PROJECT: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[test]
fn repeat_period_uses_quarter_note_beats_and_virtual_grid_limits_work() {
    assert_eq!(repeat_interval(60, 4), Some(Duration::from_secs(4)));
    assert_eq!(repeat_interval(120, 1), Some(Duration::from_millis(500)));
    assert_eq!(repeat_interval(0, 1), None);
    assert_eq!(repeat_interval(301, 1), None);
    assert_eq!(repeat_interval(120, 257), None);

    let snapshot = blue_data::project::BlueLiveSnapshot {
        document: "grid".into(),
        revision: 0,
        columns: 500,
        rows: 700,
        cells: Vec::new(),
        sets: Vec::new(),
        tempo: 60,
        repeat: 4,
        repeat_enabled: false,
        live_code_text: String::new(),
    };
    let grid = Grid::new(
        &snapshot,
        size(px(680.), px(400.)),
        point(px(-731.), px(-2000.)),
        px(16.),
    );
    assert!(grid.columns.start > 0 && grid.columns.len() < 15);
    assert!(grid.rows.start > 0 && grid.rows.len() < 22);
}

#[gpui::test]
fn blue_live_authors_score_and_code_through_project_history(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            project
        })
    });
    view.run_until_parked();
    let state = |cx: &App| document(&project, cx).unwrap().blue_live().unwrap();
    assert!(cx.read(state).cells.is_empty());
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let id = cx.read(state).cells[0].id.clone();

    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("blue-live-score-editor").is_some());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 0.25 440 0.1");
    click(&mut view, "blue-live-cell-0-1");
    assert!(view.debug_bounds("blue-live-score-editor").is_none());
    assert_eq!(
        cx.read(state).cells[0].score_text.as_deref(),
        Some("i1 0 0.25 440 0.1")
    );

    click(&mut view, "blue-live-set-add");
    assert_eq!(cx.read(state).sets[0].name, "Set 1");

    click(&mut view, "blue-live-tab-Live Code");
    assert!(view.debug_bounds("blue-live-code-editor").is_some());
    view.simulate_input("; Live code survives a tab switch");
    view.run_until_parked();
    let port = crate::engine::input::Port::default();
    let _worker = crate::engine::input::Performer::new(port.clone());
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, _| {
            player.set_test_input_port(Some(port.clone()))
        })
    });
    view.simulate_keystrokes("ctrl-enter");
    view.run_until_parked();
    assert_eq!(
        port.take_test_evaluation(),
        Some((
            blue_host::engine::EvaluationLanguage::Orchestra,
            "; Live code survives a tab switch".into()
        ))
    );
    view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.set_test_input_port(None))
    });
    click(&mut view, "blue-live-tab-Live Space");
    assert!(!cx.read(state).live_code_text.is_empty());
    click(&mut view, "blue-live-tab-Live Code");
    assert_eq!(
        cx.read(state).live_code_text,
        "; Live code survives a tab switch"
    );

    let command = |view: &mut VisualTestContext, command| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(command, window, cx));
            })
        });
        view.run_until_parked();
    };
    command(&mut view, Command::Undo);
    assert!(cx.read(state).live_code_text.is_empty());
    command(&mut view, Command::Redo);
    let committed = cx.read(state);
    assert_eq!(
        committed.live_code_text,
        "; Live code survives a tab switch"
    );
    assert_eq!(committed.cells[0].id, id);
    command(&mut view, Command::Save);
    let path = cx.read(|cx| project.read(cx).path().unwrap().to_path_buf());
    let reopened = crate::project::ProjectEditor::open(path, true);
    let reopened = reopened.history().unwrap().document().blue_live().unwrap();
    assert_eq!(reopened.live_code_text, committed.live_code_text);
    assert_eq!(reopened.cells[0].score_text, committed.cells[0].score_text);
    assert_eq!(reopened.sets[0].name, "Set 1");
}

#[gpui::test]
fn floating_live_code_commits_on_idle_and_blur(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, PROJECT, true);
    let (panel, id) = main.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            let pane = shell.pane_for(PanelKey::BlueLive, cx).unwrap();
            (shell.blue_live.clone().unwrap(), pane.entity_id().into())
        })
    });
    main.run_until_parked();
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx));
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, "blue-live-tab-Live Code");
    let project = cx.read(|cx| panel.read(cx).project.clone());
    let state = |cx: &App| document(&project, cx).unwrap().blue_live().unwrap();
    let initial = cx.read(state).revision;
    child.simulate_input("; idle");
    child.run_until_parked();
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    child.executor().advance_clock(Duration::from_secs(1));
    child.run_until_parked();
    assert_eq!(cx.read(state).live_code_text, "; idle");
    assert_eq!(cx.read(state).revision, initial + 1);

    child.simulate_input(" and blur");
    child.run_until_parked();
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    child.update(|window, cx| panel.read(cx).focus.clone().focus(window, cx));
    child.run_until_parked();
    assert_eq!(cx.read(state).live_code_text, "; idle and blur");
    assert_eq!(cx.read(state).revision, initial + 2);
    assert!(!cx.read(|cx| panel.read(cx).has_draft(cx)));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn live_code_idle_cannot_prompt_for_or_spend_history_reset(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    let project = cx.read(|cx| panel.read(cx).project.clone());
    project.update(cx, |p, _| p.set_test_history_limit(256));
    click(&mut view, "blue-live-tab-Live Code");
    // A single paste exercises the oversized edit without thousands of
    // separate keyboard events and deferred timers in the test scheduler.
    view.update(|window, cx| {
        use gpui::EntityInputHandler as _;
        let input = panel.read(cx).live_code_input_for_test();
        input.update(cx, |e, cx| {
            e.replace_text_in_range(None, &";large change".repeat(300), window, cx)
        });
    });
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .0
            .contains("reset undo history")
    );
    cx.simulate_prompt_answer("Allow Once");
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            assert!(!s.publish_live_text(Settlement::Automatic, window, cx))
        });
    });
    assert!(!cx.has_pending_prompt());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(!cx.read(|cx| panel.read(cx).has_draft(cx)));
    assert_eq!(
        cx.read(|cx| document(&project, cx)
            .unwrap()
            .blue_live()
            .unwrap()
            .live_code_text),
        ";large change".repeat(300)
    );
}

#[gpui::test]
fn live_code_save_settles_before_idle_and_protects_marked_text(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-tab-Live Code");
    view.simulate_input("; saved immediately");
    view.run_until_parked();
    let (project, input) = cx.read(|cx| {
        let live = panel.read(cx);
        assert!(live.has_draft(cx));
        (live.project.clone(), live.live_code_input_for_test())
    });
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.apply_project_command(Command::Save, window, cx));
        });
    });
    view.run_until_parked();
    let revision = cx.read(|cx| {
        let doc = document(&project, cx).unwrap();
        assert_eq!(
            doc.blue_live().unwrap().live_code_text,
            "; saved immediately"
        );
        assert!(!project.read(cx).history().unwrap().dirty());
        doc.revision()
    });
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "試", None, window, cx);
        });
        shell.update(cx, |owner, cx| {
            assert!(!owner.settle_live_text(window, cx));
        });
    });
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(input.read(cx).is_composing());
        assert_eq!(document(&project, cx).unwrap().revision(), revision);
        assert!(panel.read(cx).has_draft(cx));
    });
}

#[gpui::test]
fn live_code_delayed_edit_cannot_overwrite_a_newer_revision(cx: &mut TestAppContext) {
    use blue_data::project::{BlueLiveEdit, ProjectOperation};
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-tab-Live Code");
    view.simulate_input("; local");
    view.run_until_parked();
    let project = cx.read(|cx| panel.read(cx).project.clone());
    // Simulate another publication after the timer captured its scope.
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let patch =
                document(&project, cx)
                    .unwrap()
                    .blue_live_patch(BlueLiveEdit::SetLiveCode {
                        text: "; newer".into(),
                    });
            assert!(owner.run_prepared_project_command(
                ProjectOperation::BlueLive(patch).into(),
                crate::workbench::EditOwner::BlueLive,
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    click(&mut view, "blue-live-tab-Live Space");
    cx.read(|cx| {
        let live = panel.read(cx);
        assert!(live.code_tab);
        assert_eq!(
            live.live_code_input_for_test().read(cx).text().to_string(),
            "; local"
        );
        assert_eq!(
            document(&project, cx)
                .unwrap()
                .blue_live()
                .unwrap()
                .live_code_text,
            "; newer"
        );
    });
    click(&mut view, "blue-live-reload");
    cx.read(|cx| {
        let live = panel.read(cx);
        assert!(!live.has_draft(cx));
        assert_eq!(
            live.live_code_input_for_test().read(cx).text().to_string(),
            "; newer"
        );
    });
    click(&mut view, "blue-live-tab-Live Space");
    assert!(!cx.read(|cx| panel.read(cx).code_tab));
}

#[gpui::test]
fn live_score_settles_before_saving_a_set_and_editing_tempo(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.as_ref().unwrap().read(cx).project.clone()
        })
    });
    view.run_until_parked();
    let state = |cx: &App| document(&project, cx).unwrap().blue_live().unwrap();
    click(&mut view, "blue-live-cell-0-0");
    for _ in 0..2 {
        view.simulate_keystrokes("enter");
        view.run_until_parked();
    }
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("; first");
    view.run_until_parked();
    click(&mut view, "blue-live-set-add");
    assert_eq!(cx.read(state).sets.len(), 1);
    assert_eq!(
        cx.read(state).cells[0].score_text.as_deref(),
        Some("; first")
    );

    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("; second");
    view.run_until_parked();
    click(&mut view, "blue-live-tempo");
    assert_eq!(
        cx.read(state).cells[0].score_text.as_deref(),
        Some("; second")
    );
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("83");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(state).tempo, 83);
}

#[gpui::test]
fn live_code_completion_tracks_unrelated_project_undo(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-set-add");
    click(&mut view, "blue-live-tab-Live Code");
    let input = cx.read(|cx| panel.read(cx).code.as_ref().unwrap().input.clone());
    view.simulate_keystrokes("ctrl-space");
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).completion_menu_state().open));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(panel.read(cx).code.as_ref().unwrap().input, input);
        assert!(!input.read(cx).completion_menu_state().open);
    });
}

#[gpui::test]
fn tempo_blur_after_undo_preserves_the_redo_branch(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    let value = |cx: &App| panel.read(cx).controls.values(cx)[0].to_string();
    let original = cx.read(value);
    click(&mut view, "blue-live-tempo");
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("83");
    view.run_until_parked();
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    click(&mut view, "blue-live-cell-0-0");
    assert_eq!(cx.read(value), "83");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(value), original);
    click(&mut view, "blue-live-tempo");
    click(&mut view, "blue-live-cell-0-0");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Redo, window, cx));
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(value), "83");
}

#[gpui::test]
fn blue_live_copy_cut_and_replace_share_the_score_buffer(cx: &mut TestAppContext) {
    use super::library_transfer;
    use crate::workbench::library_transfer::Transfer;
    use blue_data::project::{BlueLiveEdit, BlueLiveSlot, ProjectOperation, SelectionEdit};
    use blue_host::libraries::LibraryType;

    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let (panel, project) = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            (shell.blue_live.clone().unwrap(), project)
        })
    });
    view.run_until_parked();
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.update(|_, cx| {
        let doc = document(&project, cx).unwrap();
        let score_target = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        let mut value = Transfer::detached(
            LibraryType::SoundObject,
            "PianoRoll".into(),
            doc.placed_sound_object_xml(&score_target).unwrap(),
        );
        value.score_document = Some(doc.document_id().into());
        library_transfer::copy(value, cx);
    });
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes(&format!("{key}-v"));
    view.run_until_parked();
    let first = cx.read(|cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0].clone());
    assert_eq!(first.kind, "blue.soundObject.PianoRoll");
    assert!(!first.enabled);

    // Repeated paste back into the same cell must allocate a new disabled wrapper.
    view.simulate_keystrokes(&format!("{key}-v"));
    view.run_until_parked();
    let second =
        cx.read(|cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0].clone());
    assert_ne!(second.id, first.id);
    assert!(!second.enabled);
    view.simulate_keystrokes(&format!("{key}-x"));
    view.run_until_parked();
    assert!(cx.read(|cx| {
        document(&project, cx)
            .unwrap()
            .blue_live()
            .unwrap()
            .cells
            .is_empty()
    }));
    assert!(cx.read(|cx| panel.read(cx).selected_id().is_none()));

    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let editor = project.read(cx);
            let doc = editor.history().unwrap().document();
            let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
            let clipboard = editor.score_clipboard().unwrap().clone();
            let operation =
                ProjectOperation::Selection(doc.selection_patch(SelectionEdit::Paste {
                    layer,
                    start: 8.,
                    clipboard,
                }));
            assert!(shell.run_project_command(operation.into(), window, cx));
        })
    });
    view.run_until_parked();
    let (score_objects, live_objects) = cx.read(|cx| {
        let doc = document(&project, cx).unwrap();
        (
            doc.keyed_score_timeline()[0].layers[0].objects.len(),
            doc.blue_live().unwrap().cells.len(),
        )
    });
    assert_eq!((score_objects, live_objects), (2, 0));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    view.run_until_parked();
    assert_eq!(
        cx.read(
            |cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0]
                .id
                .clone()
        ),
        second.id
    );
    // The former wrapper cannot be targeted by a delayed command after Undo.
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            let scope = panel.scope(window, cx).unwrap();
            assert!(!panel.apply(&scope, BlueLiveEdit::Clear { id: first.id }, window, cx));
        })
    });
    assert_eq!(
        cx.read(|cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0].slot),
        BlueLiveSlot { column: 0, row: 0 }
    );
}

#[gpui::test]
fn live_rename_cancels_and_a_copy_stays_in_its_project(cx: &mut TestAppContext) {
    let xml = r##"<blueData><score><trackLayerGroup name="Group" uniqueId="group"><tracks><track name="Music" uniqueId="music"/></tracks></trackLayerGroup></score>
    <clips version="1"><scene id="a" name="Scene" color="#abcdef"/></clips>
    <liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="phrase">
    <soundObject type="blue.soundObject.GenericScore"><name>A&#9;B&#10;C</name><subjectiveDuration>2</subjectiveDuration><score>i1 0 2</score></soundObject>
    </liveObject></bin></liveObjectBins></liveData></blueData>"##;
    let mut doc = blue_data::project::ProjectDocument::default();
    let report = doc.load_xml(xml, "test.blue", "test");
    assert!(report.ok, "{report:?}");
    let (_dir, shell, mut view) = open_score(cx, xml, true);
    let (project, panel) = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(editor) = &shell.playback else {
                panic!()
            };
            let project = editor.clone();
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            (project, shell.blue_live.clone().unwrap())
        })
    });
    view.run_until_parked();
    let state = |cx: &App| document(&project, cx).unwrap().blue_live().unwrap();
    let original = cx.read(state);
    assert_eq!(original.cells[0].name, "A\tB\nC");
    click(&mut view, "blue-live-cell-0-0");
    let invoke = |view: &mut VisualTestContext, action: super::Action| {
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let scope = panel.scope(window, cx).unwrap();
                panel.act(&scope, action, window, cx);
            })
        });
        view.run_until_parked();
    };
    invoke(&mut view, super::Action::Rename("phrase".into()));
    click(&mut view, "blue-live-rename-confirm");
    assert_eq!(cx.read(state), original);
    invoke(&mut view, super::Action::Copy("phrase".into()));
    cx.read(|cx| {
        let copy = super::library_transfer::current(cx).unwrap();
        assert!(copy.can_paste_into(&original.document));
        assert!(!copy.can_paste_into("other-document"));
    });

    // Copy and Cut both paste into a slot as a one-shot clip with the name.
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let slot = |cx: &App| {
        let doc = document(&project, cx).unwrap();
        let cells = &doc.clips_snapshot().unwrap().scenes[0].cells;
        cells.first().map(|cell| match &cell.content {
            blue_data::project::ClipsCellContent::Clip { name, mode, .. } => (name.clone(), *mode),
            _ => panic!(),
        })
    };
    let clip = Some(("A\tB\nC".to_owned(), blue_data::project::ClipMode::OneShot));
    let history = |view: &mut VisualTestContext, command| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(command, window, cx))
            })
        });
        view.run_until_parked();
    };
    for cut in [false, true] {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.activate_panel(PanelKey::BlueLive, window, cx)
            })
        });
        view.run_until_parked();
        click(&mut view, "blue-live-cell-0-0");
        view.simulate_keystrokes(&format!("{key}-{}", if cut { "x" } else { "c" }));
        view.run_until_parked();
        assert_eq!(cx.read(state).cells.len(), usize::from(!cut));
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.activate_panel(PanelKey::Clips, window, cx)
            })
        });
        view.run_until_parked();
        click(&mut view, "clips-slot-0-0");
        view.simulate_keystrokes(&format!("{key}-v"));
        view.run_until_parked();
        assert_eq!(cx.read(slot), clip);
        history(&mut view, Command::Undo);
        assert_eq!(cx.read(slot), None);
        history(&mut view, Command::Redo);
        assert_eq!(cx.read(slot), clip);
        history(&mut view, Command::Undo);
    }
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(state).cells, original.cells);
    history(&mut view, Command::Redo);
    assert!(cx.read(state).cells.is_empty());
}

#[gpui::test]
fn zero_duration_live_cut_remains_local_and_cannot_reuse_a_score_copy(cx: &mut TestAppContext) {
    use crate::test_support::open;
    let source=PROJECT.replace("</blueData>",r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="short">
        <soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>0</subjectiveDuration><score>i1 0 2</score></soundObject>
    </liveObject></bin></liveObjectBins></liveData></blueData>"#);
    let (_dir, shell, mut view) = open_score(cx, &source, true);
    view.dispatch_action(crate::ShowBlueLive);
    view.run_until_parked();
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-x"
    } else {
        "ctrl-x"
    });
    view.run_until_parked();
    cx.read(|cx| {
        let panel = shell.read(cx).blue_live.as_ref().unwrap().read(cx);
        let doc = document(&panel.project, cx).unwrap();
        assert!(doc.blue_live().unwrap().cells.is_empty());
        assert!(!super::library_transfer::allows_score_clipboard(
            doc.document_id(),
            cx
        ));
        assert!(panel.live_paste_value(cx).is_some());
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    });
    view.run_until_parked();
    cx.read(|cx| {
        let panel = shell.read(cx).blue_live.as_ref().unwrap().read(cx);
        let live = document(&panel.project, cx).unwrap().blue_live().unwrap();
        assert_eq!(live.cells[0].score_text.as_deref(), Some("i1 0 2"));
    });
    let second = cx.read(crate::project::ProjectEditor::new_project);
    let (other, mut frame) = open(cx, second.into());
    frame.dispatch_action(crate::ShowBlueLive);
    frame.run_until_parked();
    assert!(cx.read(|cx| {
        other
            .read(cx)
            .blue_live
            .as_ref()
            .unwrap()
            .read(cx)
            .live_paste_value(cx)
            .is_none()
    }));
}

#[gpui::test]
fn live_script_draft_applies_through_history(cx: &mut TestAppContext) {
    use blue_data::project::{BlueLiveEdit, BlueLiveSlot, BlueLiveSoundType, ProjectOperation};
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            project
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let doc = document(&project, cx).unwrap();
            let op =
                ProjectOperation::BlueLive(doc.blue_live_patch(BlueLiveEdit::CreateSoundObject {
                    slot: BlueLiveSlot { column: 0, row: 0 },
                    object_type: BlueLiveSoundType::PythonObject,
                    expected_id: None,
                }));
            assert!(shell.apply_project_command(Command::from(op), window, cx));
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds("blue-live-score-editor").is_some());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    let original = cx.read(|cx| {
        let live = shell.read(cx).blue_live.as_ref().unwrap().read(cx);
        assert_eq!(
            live.score
                .as_ref()
                .unwrap()
                .input
                .read(cx)
                .language_name()
                .as_ref(),
            "python"
        );
        document(&project, cx).unwrap().blue_live().unwrap().cells[0]
            .script_text
            .clone()
    });
    view.simulate_input("notes = []");
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_millis(350));
    view.simulate_input("\n# draft");
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_millis(350));
    view.run_until_parked();
    assert_eq!(
        cx.read(
            |cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0]
                .script_text
                .clone()
        ),
        original
    );
    view.executor().advance_clock(Duration::from_millis(151));
    view.run_until_parked();
    assert_eq!(
        cx.read(
            |cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0]
                .script_text
                .clone()
        )
        .as_deref(),
        Some("notes = []\n# draft")
    );
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx));
        })
    });
    assert_eq!(
        cx.read(
            |cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0]
                .script_text
                .clone()
        ),
        original
    );
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Redo, window, cx));
        })
    });
    assert_eq!(
        cx.read(
            |cx| document(&project, cx).unwrap().blue_live().unwrap().cells[0]
                .script_text
                .clone()
        )
        .as_deref(),
        Some("notes = []\n# draft")
    );
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn live_source_editor_fits_and_scrolls_at_high_zoom(cx: &mut TestAppContext) {
    use crate::zoom;
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    view.simulate_resize(size(px(1200.), px(768.)));
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-cell-0-0");
    // Create a GenericScore and open the same inline editor as script cells.
    for _ in 0..2 {
        view.simulate_keystrokes("enter");
        view.run_until_parked();
    }
    view.simulate_input("; revised sketch");
    view.run_until_parked();
    let check_editor = |view: &mut VisualTestContext| {
        let space = view.debug_bounds("blue-live-space").unwrap();
        let editor = view.debug_bounds("blue-live-score-editor").unwrap();
        assert!(
            editor.left() >= space.left()
                && editor.top() >= space.top()
                && editor.right() <= space.right()
                && editor.bottom() <= space.bottom(),
            "{editor:?} in {space:?}"
        );
        assert!(view.debug_bounds("blue-live-apply-text").is_none());
        assert!(view.debug_bounds("blue-live-revert-text").is_none());
    };
    check_editor(&mut view);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..2 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 120);
    check_editor(&mut view);
    assert!(cx.read(|cx| panel.read(cx).has_draft(cx)));
    view.update(|window, cx| panel.read(cx).focus.clone().focus(window, cx));
    view.run_until_parked();
    assert!(!cx.read(|cx| panel.read(cx).has_draft(cx)));

    for _ in 0..8 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 200);
    let scroll = |view: &mut VisualTestContext, delta| {
        let space = view.debug_bounds("blue-live-space").unwrap();
        view.simulate_event(gpui::ScrollEvent {
            position: space.origin + point(px(2.), px(2.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(delta))),
            ..Default::default()
        });
        view.run_until_parked();
    };
    scroll(&mut view, -2000.);
    check_editor(&mut view);
    scroll(&mut view, 2000.);

    // Exercise a viewport that fits the minimum editor with very little room
    // left for padding, independently of the platform's window chrome.
    let chrome = px(650.) - view.debug_bounds("blue-live-space").unwrap().size.height;
    view.simulate_resize(size(px(900.), chrome + px(123.5)));
    view.run_until_parked();
    let space = view.debug_bounds("blue-live-space").unwrap();
    assert!(
        (px(122.5)..=px(124.5)).contains(&space.size.height),
        "{space:?}"
    );
    assert!(
        view.debug_bounds("blue-live-score-editor")
            .unwrap()
            .bottom()
            > space.bottom()
    );
    scroll(&mut view, -2000.);
    check_editor(&mut view);
    cx.read(|cx| {
        let live = panel.read(cx);
        let input = live.score.as_ref().unwrap().input.read(cx);
        let caret = input.prepaint_caret_geometry().unwrap();
        let bounds = caret.input_bounds();
        assert!(bounds.size.height >= caret.line_height() * 2., "{caret:?}");
        assert!(
            bounds.is_contained_within(&space),
            "{bounds:?} in {space:?}"
        );
    });
}

#[gpui::test]
fn live_script_keeps_a_visible_source_line_in_a_short_dock_at_half_zoom(cx: &mut TestAppContext) {
    let xml = PROJECT.replace(
        "</blueData>",
        r#"<liveData><liveObjectBins columns="1" rows="1"><bin>
        <liveObject uniqueId="script"><enabled>false</enabled>
        <soundObject type="blue.soundObject.PythonObject" onLoadProcessable="false">
        <name>Sketch</name><timeBehavior>2</timeBehavior><pythonCode># sketch</pythonCode>
        </soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            shell.blue_live.clone().unwrap()
        })
    });
    view.simulate_resize(size(px(900.), px(400.)));
    for _ in 0..5 {
        view.dispatch_action(crate::zoom::ZoomOut);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 50);
    click(&mut view, "blue-live-cell-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    view.simulate_input("# revised");
    view.run_until_parked();

    // Force the editor to its minimum, allowing for platform menu heights.
    let chrome = px(400.) - view.debug_bounds("blue-live-space").unwrap().size.height;
    view.simulate_resize(size(px(900.), chrome + px(120.)));
    view.run_until_parked();
    let space = view.debug_bounds("blue-live-space").unwrap();
    assert!(
        view.debug_bounds("blue-live-score-editor")
            .unwrap()
            .bottom()
            > space.bottom()
    );
    view.simulate_event(gpui::ScrollEvent {
        position: space.origin + point(px(2.), px(2.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-400.))),
        ..Default::default()
    });
    view.run_until_parked();
    cx.read(|cx| {
        let live = panel.read(cx);
        assert!(live.has_draft(cx));
        let input = live.score.as_ref().unwrap().input.read(cx);
        let caret = input.prepaint_caret_geometry().unwrap();
        let bounds = caret.input_bounds();
        assert!(bounds.size.height >= caret.line_height(), "{bounds:?}");
        assert!(
            bounds.is_contained_within(&space),
            "{bounds:?} in {space:?}"
        );
    });
}
