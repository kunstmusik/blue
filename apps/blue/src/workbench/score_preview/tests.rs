use super::{
    Completion, Draft, EditorKind, Job, Playback, Request, ScriptRuntime, TestScope, Workbench,
};
use crate::{
    Input,
    project::ProjectEditor,
    test_support::{SINE, TARGETS, init, open, open_score},
};
use blue_data::project::{ScoreScriptLanguage, SoundObjectContent, SoundObjectEdit};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext, component::WindowExt, px,
    size,
};
use std::{fs, sync::atomic::Ordering};

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn generic_test_rejects_marked_text_and_preserves_the_local_undo_step(cx: &mut TestAppContext) {
    use gpui_kit::{EntityInputHandler, Focusable};
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    view.update(|window, _| window.activate_window());
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    click(&mut view, "project-score");
    let (project, input, original) = view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        let project = project.clone();
        let input = project.read(cx).draft.as_ref().unwrap().score.clone();
        let original = input.read(cx).value();
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx);
        });
        (project, input, original)
    });
    view.run_until_parked();
    click(&mut view, "generic-score-test");
    assert!(view.debug_bounds("score-composition-warning").is_some());
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(input.focus_handle(cx).is_focused(window));
        assert!(input.read(cx).is_composing());
        assert!(
            shell
                .read(cx)
                .score_panel()
                .unwrap()
                .score_test
                .running
                .borrow()
                .is_none()
        );
        assert!(!project.read(cx).history().unwrap().dirty());
        input.update(cx, |input, cx| input.unmark_text(window, cx));
    });
    view.run_until_parked();
    assert_ne!(cx.read(|cx| input.read(cx).value()), original);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    assert_eq!(cx.read(|cx| input.read(cx).value()), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn testing_pending_generic_score_leaves_history_and_player_alone(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let (project, run) = view.update(|_, cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected a project");
        };
        (
            project.clone(),
            shell
                .player
                .clone()
                .update(cx, |player, _| player.watch_edits()),
        )
    });
    let before = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .history_state()
    });
    let text = "i1 0 2 777 0.2";
    view.update(|window, cx| {
        let input = project.read(cx).draft.as_ref().unwrap().score.clone();
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    view.run_until_parked();
    view.simulate_accessibility_activation();
    click(&mut view, "generic-score-test");
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Generated Score");
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        let state = &shell.read(cx).score_panel().unwrap().score_test;
        let preview = state.editor.borrow().as_ref().unwrap().upgrade().unwrap();
        assert_eq!(preview.read(cx).value().as_ref(), "i1\t0.0\t2\t777\t0.2");
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        let project = project.read(cx);
        assert_eq!(
            project.history().unwrap().document().history_state(),
            before
        );
        assert_eq!(
            project
                .draft
                .as_ref()
                .unwrap()
                .score
                .read(cx)
                .value()
                .as_ref(),
            text
        );
        assert!(project.pending(cx));
    });
    assert!(!run.load(Ordering::Acquire));
}

#[gpui::test]
fn delayed_preview_is_discarded_after_the_panel_is_hidden(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.update(|window, cx| {
        let request = {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected a project");
            };
            let project = project.read(cx);
            Request {
                kind: EditorKind::Generic,
                target: project.selected_score().unwrap().to_owned(),
                revision: project.history().unwrap().document().revision(),
                host: window.window_handle(),
                root: crate::window_content_id(window, cx),
                scope: None,
            }
        };
        shell.update(cx, |shell, cx| {
            shell.test_score_object(&request, window, cx);
            assert!(
                shell
                    .score_panel()
                    .unwrap()
                    .score_test
                    .running
                    .borrow()
                    .is_some()
            );
            shell.activate_panel(crate::workbench::PanelKey::Output, window, cx);
        });
    });
    view.run_until_parked();
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}
#[gpui::test]
fn preview_opens_only_in_the_detached_editors_window(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, TARGETS, true);
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().id);
    main.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    click(&mut child, "generic-score-test");
    assert!(child.update(|window, cx| window.has_active_dialog(cx)));
    assert!(!main.update(|window, cx| window.has_active_dialog(cx)));
}

fn scripts() -> String {
    let with_python = SINE
        .replace(
            "blue.soundObject.GenericScore",
            r#"blue.soundObject.PythonObject" onLoadProcessable="false"#,
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<pythonCode>score = 'i1 0 2 440'</pythonCode>",
        );
    with_python.replace(
        "</soundLayer>",
        r#"<soundObject type="blue.clojure.soundObject.ClojureObject" onLoadProcessable="false">
          <name>Sine Phrase</name>
          <startTime type="BEATS"><csoundBeats>2</csoundBeats></startTime>
          <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
          <clojureCode>(def score "i1 0 1 550")</clojureCode>
        </soundObject>
        <soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="false">
          <name>Sine Phrase</name>
          <startTime type="BEATS"><csoundBeats>3</csoundBeats></startTime>
          <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
          <javaScriptCode>score = 'i1 0 1 660';</javaScriptCode>
        </soundObject></soundLayer>"#,
    )
}

fn open_script_score(
    cx: &mut TestAppContext,
    java: bool,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    open_script_score_with_grants(cx, java, false)
}

fn open_script_score_with_grants(
    cx: &mut TestAppContext,
    java: bool,
    javascript: bool,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scripts.blue");
    fs::write(&path, scripts()).unwrap();
    // The state-machine tests replace only the worker's response.
    let jar = java.then(|| dir.path().join("unused.jar"));
    let project = ProjectEditor::with_runtime(path, true, jar, None);
    let project = if javascript {
        project.with_javascript()
    } else {
        project
    };
    let (shell, mut view) = open(cx, Input::from(project));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-block-0-0-0");
    (dir, shell, view)
}

fn begin_script_test(view: &mut VisualTestContext, shell: &Entity<Workbench>) -> (Job, Completion) {
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let scope = owner
                .score_panel()
                .unwrap()
                .sound_object
                .read(cx)
                .scope(window, cx)
                .unwrap();
            let request = Request::sound_object(&TestScope::Content(scope), window, cx);
            owner
                .begin_score_test(&request, window, cx, |_, _| {})
                .unwrap()
        })
    })
}

#[gpui::test]
fn a_score_test_without_java_asks_and_keeps_the_project_clean(cx: &mut TestAppContext) {
    let (_, shell, mut view) = open_script_score(cx, false);
    click(&mut view, "score-script-test");
    assert!(view.debug_bounds("scripts-once").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        let owner = shell.read(cx);
        let preview = &owner.score_panel().unwrap().score_test;
        assert!(preview.editor.borrow().is_none() && !preview.object_running());
        let Playback::Project(project) = &owner.playback else {
            panic!("expected a project");
        };
        assert!(!project.read(cx).history().unwrap().dirty());
        assert!(!owner.player.read(cx).active());
    });
}

#[gpui::test]
fn java_grant_does_not_enable_javascript_test(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_script_score(cx, true);
    click(&mut view, "timeline-block-0-0-2");
    click(&mut view, "score-script-test");
    assert!(view.debug_bounds("scripts-once").is_some());
    view.update(|_, cx| {
        let owner = shell.read(cx);
        assert!(!owner.score_panel().unwrap().score_test.object_running());
        assert!(!owner.player.read(cx).active());
    });
}

#[gpui::test]
fn javascript_test_runs_the_current_draft_in_fresh_sessions(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_script_score_with_grants(cx, false, true);
    click(&mut view, "timeline-block-0-0-2");
    click(&mut view, "sound-object-script");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("globalThis.runs = (globalThis.runs || 0) + 1;\nscore = 'i1 0 ' + blueDuration + ' ' + (776 + runs);");
    view.run_until_parked();
    click(&mut view, "score-script-process-on-load");
    for _ in 0..2 {
        click(&mut view, "score-script-test");
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            let owner = shell.read(cx);
            let preview = &owner.score_panel().unwrap().score_test;
            let output = preview.editor.borrow().as_ref().unwrap().upgrade().unwrap();
            assert_eq!(output.read(cx).value().as_ref(), "i1\t3.0\t1\t778");
            let Playback::Project(project) = &owner.playback else {
                panic!("expected a project");
            };
            let project = project.read(cx);
            assert!(project.java_config().is_none());
            assert_eq!(project.history().unwrap().document().revision(), 0);
            assert!(!project.history().unwrap().dirty());
            assert!(owner.sound_object_draft(cx));
            assert!(!owner.player.read(cx).active());
        });
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
}

#[gpui::test]
fn stale_javascript_completion_cannot_replace_the_next_test(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_script_score_with_grants(cx, false, true);
    click(&mut view, "timeline-block-0-0-2");
    let (job, stale) = begin_script_test(&mut view, &shell);
    assert!(matches!(job.runtime, Some(ScriptRuntime::JavaScript)));
    view.run_until_parked();
    click(&mut view, "score-script-test");
    assert!(stale.ticket.load(Ordering::Acquire));
    let (_, current) = begin_script_test(&mut view, &shell);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&stale, Ok("stale".into()), window, cx);
            assert!(!window.has_active_dialog(cx));
            assert!(!current.ticket.load(Ordering::Acquire));
            assert!(owner.score_panel().unwrap().score_test.object_running());
        });
    });
}

#[gpui::test]
fn script_test_retires_previous_draft_and_does_not_commit_current_draft(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_script_score(cx, true);
    let (old_job, old) = begin_script_test(&mut view, &shell);
    assert!(old_job.draft.is_none());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let run = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));

    click(&mut view, "sound-object-script");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    let source = "score = 'i1 0 2 777'";
    view.simulate_input(source);
    view.run_until_parked();
    assert!(old.ticket.load(Ordering::Acquire));
    click(&mut view, "score-script-process-on-load");
    let (job, current) = begin_script_test(&mut view, &shell);
    // Leave the granted worker pending while the editor's idle timer fires.
    view.executor()
        .advance_clock(std::time::Duration::from_millis(550));
    view.run_until_parked();
    assert!(!current.ticket.load(Ordering::Acquire));
    let Some(ScriptRuntime::Java(config)) = &job.runtime else {
        panic!("expected a Java Test");
    };
    assert_eq!(config.project_dir, dir.path());
    let Some(Draft::SoundObject(patch)) = &job.draft else {
        panic!("expected the script draft");
    };
    assert_eq!(
        patch.op,
        SoundObjectEdit::SetContent {
            content: SoundObjectContent::Script {
                language: ScoreScriptLanguage::Python,
                text: source.into(),
                on_load_processable: true,
            },
        },
    );
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&old, Ok("stale".into()), window, cx);
            assert!(!window.has_active_dialog(cx));
            assert!(owner.score_panel().unwrap().score_test.object_running());
            owner.complete_score_test(&current, Ok("i1\t0.0\t2\t777".into()), window, cx);
            assert!(window.has_active_dialog(cx));
            let Playback::Project(project) = &owner.playback else {
                panic!("expected a project");
            };
            let history = project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(history.document().revision(), 0);
            assert!(owner.sound_object_draft(cx));
            assert!(!run.load(Ordering::Acquire));
        });
    });
}

#[gpui::test]
fn script_test_cancels_on_selection_docking_and_window_close(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_script_score(cx, true);
    let (_, python) = begin_script_test(&mut main, &shell);
    click(&mut main, "timeline-block-0-0-1");
    assert!(python.ticket.load(Ordering::Acquire));
    let (job, main_test) = begin_script_test(&mut main, &shell);
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().id);
    assert!(matches!(
        job.snapshot.sound_object_content(&job.target).unwrap(),
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::Clojure,
            ..
        }
    ));
    main.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    assert!(main_test.ticket.load(Ordering::Acquire));
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    let (_, child_test) = begin_script_test(&mut child, &shell);
    child.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&main_test, Ok("wrong window".into()), window, cx);
            assert!(!window.has_active_dialog(cx));
            assert!(owner.score_panel().unwrap().score_test.object_running());
        });
        window.remove_window();
    });
    child.run_until_parked();
    assert!(child_test.ticket.load(Ordering::Acquire));
    assert!(!main.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui::test]
fn script_test_cancel_and_replaced_workbench_ignore_delayed_result(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_script_score(cx, true);
    view.simulate_accessibility_activation();
    let has_cancel = |view: &mut gpui::VisualTestContext| {
        view.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["label"] == "Cancel Test")
        })
    };
    assert!(!has_cancel(&mut view));
    let (_, cancelled) = begin_script_test(&mut view, &shell);
    view.run_until_parked();
    assert!(has_cancel(&mut view));
    click(&mut view, "score-script-test");
    view.run_until_parked();
    assert!(!has_cancel(&mut view));
    assert!(cancelled.ticket.load(Ordering::Acquire));
    let (_, replaced) = begin_script_test(&mut view, &shell);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&cancelled, Ok("cancelled".into()), window, cx);
            assert!(!window.has_active_dialog(cx));
            assert!(owner.score_panel().unwrap().score_test.object_running());
        });
        crate::replace_project(
            ProjectEditor::open(dir.path().join("scripts.blue"), true),
            window,
            cx,
        );
    });
    view.run_until_parked();
    assert!(replaced.ticket.load(Ordering::Acquire));
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&replaced, Ok("replaced".into()), window, cx);
            assert!(!window.has_active_dialog(cx));
            assert!(!owner.score_panel().unwrap().score_test.object_running());
        });
    });
}

#[gpui::test]
fn escape_only_cancels_script_test_from_its_focused_editor_without_a_dialog(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_script_score(cx, true);
    click(&mut view, "sound-object-script");
    let (_, running) = begin_script_test(&mut view, &shell);
    view.update(|window, cx| window.blur(cx));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!running.ticket.load(Ordering::Acquire));

    click(&mut view, "sound-object-script");
    let competing = super::State::default();
    view.update(|window, cx| super::show(Ok("Competing dialog".into()), &competing, window, cx));
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!view.update(|window, cx| window.has_active_dialog(cx)));
    assert!(!running.ticket.load(Ordering::Acquire));

    click(&mut view, "sound-object-script");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(running.ticket.load(Ordering::Acquire));
}

#[gpui::test]
fn stopping_selection_audition_during_preparation_prevents_late_start(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    click(&mut view, "timeline-block-0-0-0");
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.can_audition(cx));
            owner.audition_score(window, cx);
            assert!(owner.player.read(cx).active());
            owner.stop_playback(cx);
        })
    });
    view.run_until_parked();
    cx.read(|cx| assert!(!shell.read(cx).player.read(cx).active()));
}

fn preview_text(view: &mut VisualTestContext, shell: &Entity<Workbench>) -> String {
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        let state = &shell.read(cx).score_panel().unwrap().score_test;
        let preview = state.editor.borrow().as_ref().unwrap().upgrade().unwrap();
        preview.read(cx).value().to_string()
    })
}

#[gpui::test]
fn poly_header_test_respects_its_selected_children_and_can_cancel(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
    click(&mut view, "timeline-block-0-0-1");
    assert!(view.debug_bounds("poly-object-editor").is_some());
    let completion = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let editor = owner.score_panel().unwrap().sound_object.read(cx);
            let scope = TestScope::Poly(editor.poly_scope(window, cx).unwrap());
            let request = Request::sound_object(&scope, window, cx);
            owner
                .begin_score_test(&request, window, cx, |_, _| {})
                .unwrap()
                .1
        })
    });
    view.run_until_parked();
    click(&mut view, "poly-score-test");
    assert!(completion.ticket.load(Ordering::Acquire));
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&completion, Ok("late".into()), window, cx);
        });
        assert!(!window.has_active_dialog(cx));
    });

    click(&mut view, "poly-score-test");
    assert_eq!(preview_text(&mut view, &shell), "i1\t2.0\t2\t550\t0.2");
    cx.read(|cx| assert!(!shell.read(cx).player.read(cx).active()));
}

#[gpui::test]
fn machine_shortcut_accepts_the_pending_score_and_keeps_it_out_of_history(cx: &mut TestAppContext) {
    let xml = SINE.replace("blue.soundObject.GenericScore", "Machine").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON">
        <code/><noteText>i1 0 2 440</noteText><commandLine/>
        </scoreGeneration><comment/>"#,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "machine-tab-score");
    click(&mut view, "machine-note-text");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 2 765");
    view.run_until_parked();

    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-t"
    } else {
        "ctrl-t"
    });
    view.run_until_parked();
    assert_eq!(preview_text(&mut view, &shell), "i1\t0.0\t2\t765");
    cx.read(|cx| {
        let owner = shell.read(cx);
        assert!(!owner.player.read(cx).active());
        let Playback::Project(project) = &owner.playback else {
            panic!("expected project");
        };
        assert_eq!(project.read(cx).history().unwrap().document().revision(), 0);
        assert!(
            owner
                .score_panel()
                .unwrap()
                .sound_object
                .read(cx)
                .has_draft(cx)
        );
    });
}

#[gpui::test]
fn external_score_test_requires_permission_executes_and_withdraws(cx: &mut TestAppContext) {
    // Empty External placeholder does not prompt or open a dialog.
    let empty_xml = SINE.replace("GenericScore", "External").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<commandLine> </commandLine><text> </text>",
    );
    let (_dir, shell, mut view) = open_score(cx, &empty_xml, true);
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "external-score-test");
    assert!(!view.update(|window, cx| window.has_active_dialog(cx)));
    cx.read(|cx| assert!(!shell.read(cx).player.read(cx).active()));

    // Non-empty External prompts -> Deny runs nothing -> Allow Once runs `cat $infile` -> Withdraw prompts again.
    #[cfg(unix)]
    {
        init(cx);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ext.blue");
        let xml = SINE.replace("GenericScore", "External").replace(
            "<score>i1 0 2 440 0.2</score>",
            "<commandLine>cat $infile</commandLine><text>i1 0 1 555 0.2</text>",
        );
        fs::write(&path, xml).unwrap();
        let project = ProjectEditor::open(path, true);
        let (shell, mut view) = open(cx, Input::from(project));
        view.simulate_resize(size(px(1300.), px(920.)));
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        click(&mut view, "timeline-block-0-0-0");
        click(&mut view, "external-score-test");
        assert!(view.debug_bounds("scripts-once").is_some());
        click(&mut view, "scripts-deny");
        assert!(!view.update(|window, cx| window.has_active_dialog(cx)));

        click(&mut view, "external-score-test");
        assert!(view.debug_bounds("scripts-once").is_some());
        click(&mut view, "scripts-once");
        view.run_until_parked();
        // Wait for background thread executing `cat $infile`.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !view.update(|window, cx| window.has_active_dialog(cx))
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
            view.run_until_parked();
        }
        assert!(preview_text(&mut view, &shell).contains("555"));
        view.simulate_keystrokes("escape");
        view.run_until_parked();

        // Withdraw -> prompts again.
        let project = view.read(|cx| shell.read(cx).script_project().unwrap());
        view.update(|_, cx| {
            crate::script_permission::revoke(
                &project,
                blue_data::project::ScriptKind::External,
                cx,
            );
        });
        view.run_until_parked();
        click(&mut view, "external-score-test");
        assert!(view.debug_bounds("scripts-once").is_some());
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
}

#[cfg(unix)]
#[gpui::test]
fn machine_external_score_test_requires_permission_and_executes(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mach-ext.blue");
    let xml = SINE.replace("blue.soundObject.GenericScore", "Machine").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL">
        <code>i1 0 2 777</code><noteText/><commandLine>cat $infile</commandLine>
        </scoreGeneration><comment/>"#,
    );
    fs::write(&path, xml).unwrap();
    let project = ProjectEditor::open(path, true);
    let (shell, mut view) = open(cx, Input::from(project));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "machine-tab-score");
    click(&mut view, "machine-test");
    assert!(view.debug_bounds("scripts-once").is_some());
    click(&mut view, "scripts-once");
    view.run_until_parked();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !view.update(|window, cx| window.has_active_dialog(cx))
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
        view.run_until_parked();
    }
    assert!(preview_text(&mut view, &shell).contains("777"));
}

#[gpui::test]
fn external_uncommitted_draft_refuses_without_prompt_or_execution(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ext-draft.blue");
    let xml = SINE.replace("GenericScore", "External").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<commandLine>cat $infile</commandLine><text>i1 0 1 440</text>",
    );
    fs::write(&path, xml).unwrap();
    let marker = dir.path().join("uncommitted-ran");
    for pregrant in [None, Some(crate::project::Grant::Once)] {
        let project = ProjectEditor::open(path.clone(), true);
        let (shell, mut view) = open(cx, Input::from(project));
        view.simulate_resize(size(px(1300.), px(920.)));
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        if let Some(grant) = pregrant {
            let p = view.read(|cx| shell.read(cx).script_project().unwrap());
            view.update(|_, cx| {
                p.update(cx, |editor, _| {
                    editor.allow(blue_data::project::ScriptKind::External, grant);
                });
            });
        }
        click(&mut view, "timeline-block-0-0-0");
        click(&mut view, "sound-object-command");
        view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        view.simulate_input(&format!("touch '{}' # $infile", marker.display()));
        view.run_until_parked();
        click(&mut view, "external-score-test");
        assert!(
            preview_text(&mut view, &shell)
                .contains("Return to the edited field and pause or save the project, then test the External object again.")
        );
        assert!(!marker.exists(), "uncommitted draft must never execute");
    }
}

#[gpui::test]
fn revoking_external_cancels_running_score_test_and_suppresses_late_output(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ext-rev.blue");
    let xml = SINE.replace("GenericScore", "External").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<commandLine>cat $infile</commandLine><text>i1 0 1 440</text>",
    );
    fs::write(&path, xml).unwrap();
    let project = ProjectEditor::open(path, true);
    let (shell, mut view) = open(cx, Input::from(project));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let p = view.read(|cx| shell.read(cx).script_project().unwrap());
    view.update(|_, cx| {
        p.update(cx, |editor, _| {
            editor.allow(
                blue_data::project::ScriptKind::External,
                crate::project::Grant::Once,
            );
        });
    });
    click(&mut view, "timeline-block-0-0-0");
    let completion = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let scope = owner
                .score_panel()
                .unwrap()
                .sound_object
                .read(cx)
                .scope(window, cx)
                .unwrap();
            let request = Request::sound_object(&TestScope::Content(scope), window, cx);
            owner
                .begin_score_test(&request, window, cx, |_, _| {})
                .unwrap()
                .1
        })
    });
    view.update(|_, cx| {
        crate::script_permission::revoke(&p, blue_data::project::ScriptKind::External, cx);
    });
    view.run_until_parked();
    assert!(completion.ticket.load(Ordering::Acquire));
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.complete_score_test(&completion, Ok("late-output".into()), window, cx);
        });
        assert!(!window.has_active_dialog(cx));
    });
}
#[gpui::test]
fn machine_javascript_test_observes_opt_in_and_previews_a_detached_draft(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("machine.blue");
    let xml=SINE.replace("blue.soundObject.GenericScore", "Machine").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="JAVASCRIPT">
        <code>score = 'i1 0 2 110'</code><noteText/><commandLine/>
        </scoreGeneration><comment/>"#,
    );
    fs::write(&path, xml).unwrap();
    for enabled in [false, true] {
        let project = ProjectEditor::with_runtime(path.clone(), true, None, None);
        let project = if enabled {
            project.with_javascript()
        } else {
            project
        };
        let (shell, mut view) = open(cx, Input::from(project));
        view.simulate_resize(size(px(1300.), px(920.)));
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        click(&mut view, "timeline-block-0-0-0");
        click(&mut view, "machine-tab-score");
        click(&mut view, "machine-code");
        let cancel_test = |view: &mut VisualTestContext| {
            let (_, running) = view.update(|window, cx| {
                shell.update(cx, |owner, cx| {
                    let scope = owner
                        .score_panel()
                        .unwrap()
                        .sound_object
                        .read(cx)
                        .machine_scope(window, cx)
                        .unwrap();
                    let request = Request::sound_object(&TestScope::Machine(scope), window, cx);
                    owner
                        .begin_score_test(&request, window, cx, |_, _| {})
                        .unwrap()
                })
            });
            view.simulate_keystrokes("escape");
            view.run_until_parked();
            assert!(running.ticket.load(Ordering::Acquire));
            view.update(|window, cx| {
                shell.update(cx, |owner, cx| {
                    owner.complete_score_test(&running, Ok("late".into()), window, cx)
                });
                assert!(!window.has_active_dialog(cx));
            });
        };
        if enabled {
            cancel_test(&mut view);
        }
        view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        view.simulate_input("score = 'i1 0 2 880'");
        view.run_until_parked();
        if enabled {
            cancel_test(&mut view);
        }
        click(&mut view, "machine-test");
        if enabled {
            assert_eq!(preview_text(&mut view, &shell), "i1\t0.0\t2\t880");
        } else {
            assert!(view.debug_bounds("scripts-once").is_some());
            view.simulate_keystrokes("escape");
            view.run_until_parked();
        }
        cx.read(|cx| {
            let owner = shell.read(cx);
            assert!(!owner.player.read(cx).active());
            let Playback::Project(project) = &owner.playback else {
                panic!("project")
            };
            assert_eq!(project.read(cx).history().unwrap().document().revision(), 0);
            assert!(owner.sound_object_draft(cx));
        });
    }
}

#[gpui::test]
fn narrow_failed_preview_keeps_a_visible_close(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) = open_score(cx, TARGETS, true);
    view.simulate_resize(size(px(210.), px(640.)));
    let state = super::State::default();
    view.update(|window, cx| super::show(Err("failure".into()), &state, window, cx));
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Score generation failed");
    let frame = view.debug_bounds("dialog-0").unwrap();
    let close = view.debug_bounds("score-preview-close").unwrap();
    let body = view.debug_bounds("generated-score-preview").unwrap();
    assert!(frame.contains(&close.center()) && close.top() >= body.bottom());
    click(&mut view, "score-preview-close");
    assert!(!view.update(|window, cx| window.has_active_dialog(cx)));
}
