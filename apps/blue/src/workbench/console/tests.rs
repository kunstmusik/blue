use super::{Console, ConsoleWorker, HISTORY_LIMIT, History, Kind, Language};
use crate::project::{Grant, ProjectEditor, ProjectSession};
use crate::test_support::{SINE, init};
use blue_data::project::ScriptKind;
use blue_data::project::{ProjectOperation, ProjectPropertiesEdit};
use blue_host::ConsoleBindings;
use gpui_kit as gpui;
use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, Focusable as _, Modifiers, TestAppContext,
    VisualTestContext,
    component::{WindowExt as _, input::Paste},
    px, size,
};
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

#[test]
fn history_preserves_unsent_draft_and_bounds_retained_commands() {
    let mut history = History::default();
    for n in 0..=HISTORY_LIMIT {
        history.record(n.to_string());
    }
    assert_eq!(history.commands.len(), HISTORY_LIMIT);
    assert_eq!(history.commands[0], "1");
    assert_eq!(
        history.navigate(true, "in progress").unwrap(),
        HISTORY_LIMIT.to_string()
    );
    assert_eq!(
        history.navigate(true, "").unwrap(),
        (HISTORY_LIMIT - 1).to_string()
    );
    assert_eq!(
        history.navigate(false, "").unwrap(),
        HISTORY_LIMIT.to_string()
    );
    assert_eq!(history.navigate(false, "").as_deref(), Some("in progress"));
    assert_eq!(history.navigate(false, ""), None);
}

fn open_console(
    cx: &mut TestAppContext,
    language: Language,
    java: bool,
    javascript: bool,
) -> (tempfile::TempDir, Entity<Console>, VisualTestContext) {
    init(cx);
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("console.blue");
    std::fs::write(&project, SINE).unwrap();
    let jar = java.then(|| directory.path().join("unused.jar"));
    let mut console = None;
    let handle = cx.open_window(size(px(620.), px(200.)), |window, cx| {
        let project = cx.new(|_| {
            let editor = ProjectEditor::with_runtime(project, true, jar, None);
            if javascript {
                editor.with_javascript()
            } else {
                editor
            }
        });
        let view = cx.new(|cx| Console::new(language, project, window, cx));
        view.update(cx, |view, cx| {
            view.set_host(Some(window.window_handle()), cx)
        });
        console = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    (directory, console.unwrap(), view)
}

/// Whether anything was run or answered, beyond the project line.
fn rendered_commands(view: &Console) -> bool {
    view.transcript
        .iter()
        .any(|(kind, _)| !matches!(kind, Kind::Status))
}

#[gpui::test]
fn a_grant_for_one_language_does_not_start_another_console_worker(cx: &mut TestAppContext) {
    for (language, java, javascript) in [
        (Language::JavaScript, true, false),
        (Language::Python, false, true),
        (Language::Clojure, false, true),
    ] {
        let (_directory, console, mut frame) = open_console(cx, language, java, javascript);
        frame.update(|window, cx| {
            console.update(cx, |view, cx| {
                view.input
                    .update(cx, |input, cx| input.set_value("1 + 1", window, cx));
                view.submit(window, cx);
                assert!(window.has_active_dialog(cx));
                assert!(view.worker.is_none());
                assert!(view.history.commands.is_empty());
                assert_eq!(view.input.read(cx).text().to_string(), "1 + 1");
                assert!(!view.project.read(cx).history().unwrap().dirty());
            });
        });
    }
}

#[gpui::test]
fn withdrawing_retires_the_interpreter_and_keeps_the_text(cx: &mut TestAppContext) {
    let (_directory, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let ticket = frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            let grant = view.scope.as_ref().unwrap().grant.clone().unwrap();
            let worker = ConsoleWorker::start(grant).unwrap();
            let ticket = worker.ticket().clone();
            view.worker = Some(worker);
            view.push(Kind::Status, "earlier output");
            view.history.record("earlier".into());
            view.input
                .update(cx, |input, cx| input.set_value("draft", window, cx));
            ticket
        })
    });
    frame.update(|_, cx| {
        let project = console.read(cx).project.clone();
        project.update(cx, |project, cx| {
            project.withdraw(ScriptKind::JavaScript);
            cx.notify();
        });
    });
    frame.run_until_parked();
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert!(ticket.load(Ordering::Acquire) && view.worker.is_none());
        assert_eq!(view.input.read(cx).text().to_string(), "draft");
        assert_eq!(view.history.commands.len(), 1);
        assert!(
            view.transcript
                .iter()
                .any(|(_, text)| text.as_ref() == "earlier output")
        );
    });
}

#[gpui::test]
fn detached_reply_is_ignored_and_reopen_starts_clean(cx: &mut TestAppContext) {
    let (_directory, console, mut frame) = open_console(cx, Language::Python, true, false);
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            assert!(view.worker.is_none());
            let grant = view.scope.as_ref().unwrap().grant.clone().unwrap();
            // Create an idle worker with no script submitted, then drive its
            // completion seam to deterministically simulate delayed delivery.
            let worker = ConsoleWorker::start(grant).unwrap();
            let ticket = worker.ticket().clone();
            view.worker = Some(worker);
            view.busy = true;
            view.input
                .update(cx, |input, cx| input.set_value("draft", window, cx));
            view.history.record("test".into());
            view.set_host(None, cx);
            assert!(ticket.load(Ordering::Acquire));
            view.set_host(Some(window.window_handle()), cx);
            view.complete(&ticket, Err("stale".into()), cx);
            assert!(view.history.commands.is_empty());
            assert!(
                view.transcript
                    .iter()
                    .all(|(_, text)| text.as_ref() != "stale")
            );
            assert!(!view.busy);
        });
    });
    frame.run_until_parked();
    frame.update(|_, cx| {
        assert!(
            console
                .read(cx)
                .input
                .read(cx)
                .text()
                .to_string()
                .is_empty()
        )
    });
}

#[gpui::test]
fn command_and_prompt_keep_their_alignment(cx: &mut TestAppContext) {
    for language in [Language::Python, Language::Clojure, Language::JavaScript] {
        let (_directory, console, mut frame) = open_console(cx, language, true, true);
        frame.update(|window, cx| {
            window.focus(&console.focus_handle(cx), cx);
            console.update(cx, |view, cx| {
                view.transcript.push_back((Kind::Command, "example".into()));
                cx.notify();
            });
        });
        frame.run_until_parked();
        let prompt = frame.debug_bounds("repl-live-prompt").unwrap();
        let command = frame.debug_bounds("repl-command").unwrap();
        let caret = cx.read(|cx| {
            console
                .read(cx)
                .input
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds()
        });
        assert!(
            (caret.left() - command.left()).abs() <= px(1.),
            "{caret:?} {command:?}"
        );
        assert!(
            (caret.center().y - prompt.center().y).abs() <= px(1.),
            "{caret:?} {prompt:?}"
        );
    }
}

#[gpui::test]
fn pasted_commands_preserve_source_through_enter_and_history(cx: &mut TestAppContext) {
    const PASTED: &str = "# café\r\nif True:\r\n\tprint('indent')";
    const NEXT_LINE: &str = "print('next')";
    const DRAFT: &str = "print('draft')";
    let (_directory, console, mut frame) = open_console(cx, Language::Python, true, false);
    frame.update(|window, cx| {
        window.focus(&console.focus_handle(cx), cx);
        cx.write_to_clipboard(ClipboardItem::new_string(PASTED.into()));
    });
    frame.dispatch_action(Paste);
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert_eq!(view.input.read(cx).text(), PASTED);
        assert!(view.worker.is_none());
    });

    frame.simulate_keystrokes("shift-enter");
    frame.simulate_input(NEXT_LINE);
    let submitted = format!("{PASTED}\n{NEXT_LINE}");
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert_eq!(view.input.read(cx).text().to_string(), submitted);
        assert!(view.worker.is_none());
    });

    // The intentionally missing JAR cannot execute this source. History and
    // command echo use the same string as the request sent to its worker.
    frame.simulate_keystrokes("enter");
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert_eq!(view.input.read(cx).text(), "");
        assert_eq!(view.history.commands.back(), Some(&submitted));
        assert!(view.transcript.iter().any(|(kind, text)| {
            matches!(kind, super::Kind::Command) && text.as_ref() == submitted.as_str()
        }));
    });

    frame.simulate_input(DRAFT);
    frame.simulate_keystrokes("up");
    frame.update(|_, cx| {
        assert_eq!(
            console.read(cx).input.read(cx).text().to_string(),
            submitted
        );
    });
    frame.simulate_keystrokes("down");
    frame.update(|_, cx| assert_eq!(console.read(cx).input.read(cx).text(), DRAFT));
}

fn submit_javascript(console: &Entity<Console>, frame: &mut VisualTestContext, code: &str) {
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            assert_eq!(view.unavailable(), None);
            view.input
                .update(cx, |input, cx| input.set_value(code, window, cx));
            view.submit(window, cx);
            assert!(view.busy);
        });
    });
}

fn wait_for_javascript(console: &Entity<Console>, frame: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while frame.update(|_, cx| console.read(cx).busy) {
        assert!(
            Instant::now() < deadline,
            "JavaScript console response timed out"
        );
        thread::yield_now();
        frame.executor().advance_clock(Duration::from_millis(25));
        frame.run_until_parked();
    }
}

fn rendered_line(console: &Console, kind: Kind, text: &str) -> bool {
    console.transcript.iter().any(|(line_kind, line)| {
        std::mem::discriminant(line_kind) == std::mem::discriminant(&kind) && line.as_ref() == text
    })
}

#[gpui::test]
fn javascript_console_keeps_definitions_and_output_inside_the_granted_panel(
    cx: &mut TestAppContext,
) {
    let (dir, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let (_other_dir, other, mut other_frame) = open_console(cx, Language::JavaScript, false, true);
    frame.update(|_, cx| assert!(console.read(cx).worker.is_none()));
    submit_javascript(
        &console,
        &mut frame,
        "let pitch = 440; print('created'); console.warn('warning'); pitch",
    );
    wait_for_javascript(&console, &mut frame);
    frame.update(|_, cx| {
        let console = console.read(cx);
        assert!(rendered_line(console, Kind::Output, "created"));
        assert!(rendered_line(console, Kind::Error, "warning"));
        assert!(rendered_line(console, Kind::Output, "440"));
    });

    submit_javascript(&console, &mut frame, "pitch + 220");
    wait_for_javascript(&console, &mut frame);
    submit_javascript(&other, &mut other_frame, "typeof pitch");
    wait_for_javascript(&other, &mut other_frame);
    frame.update(|_, cx| {
        let primary = console.read(cx);
        assert!(rendered_line(primary, Kind::Output, "660"));
        assert!(rendered_line(other.read(cx), Kind::Output, "undefined"));
        assert!(!primary.project.read(cx).history().unwrap().dirty());
    });
    assert_eq!(
        std::fs::read_to_string(dir.path().join("console.blue")).unwrap(),
        SINE
    );
}

#[gpui::test]
fn javascript_console_reset_retires_an_active_evaluation_and_uses_a_fresh_session(
    cx: &mut TestAppContext,
) {
    let (_dir, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    submit_javascript(&console, &mut frame, "var oldValue = 7");
    wait_for_javascript(&console, &mut frame);
    submit_javascript(
        &console,
        &mut frame,
        "console.log('result from the retired worker'); while (true) {}",
    );
    let old = frame.update(|_, cx| console.read(cx).worker.as_ref().unwrap().ticket().clone());
    let reset = frame.debug_bounds("repl-reset").unwrap();
    frame.simulate_click(reset.center(), Modifiers::default());
    frame.run_until_parked();
    assert!(old.load(Ordering::Acquire));
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert!(!view.busy);
        assert!(view.worker.is_none());
    });

    submit_javascript(&console, &mut frame, "typeof oldValue");
    frame.update(|_, cx| {
        console.update(cx, |view, cx| {
            let current = view.worker.as_ref().unwrap().ticket().clone();
            view.complete(&old, Err("late JavaScript response".into()), cx);
            assert!(std::sync::Arc::ptr_eq(
                &current,
                view.worker.as_ref().unwrap().ticket()
            ));
        });
    });
    wait_for_javascript(&console, &mut frame);
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert!(rendered_line(view, Kind::Output, "undefined"));
        assert!(!rendered_line(
            view,
            Kind::Error,
            "late JavaScript response"
        ));
        assert!(!rendered_line(
            view,
            Kind::Output,
            "result from the retired worker"
        ));
    });
}

#[gpui::test]
fn reopening_without_javascript_grant_clears_the_console_and_ignores_pending_results(
    cx: &mut TestAppContext,
) {
    let (dir, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let path = dir.path().join("console.blue");
    submit_javascript(&console, &mut frame, "var oldValue = 7; while (true) {}");
    let old = frame.update(|_, cx| {
        let view = console.read(cx);
        let project = view.project.clone();
        let old = view.worker.as_ref().unwrap().ticket().clone();
        project.update(cx, |project, cx| {
            *project = ProjectEditor::with_runtime(path, true, None, None);
            cx.notify();
        });
        old
    });
    frame.run_until_parked();
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            assert!(old.load(Ordering::Acquire));
            assert!(view.worker.is_none());
            assert!(!view.busy);
            assert!(view.history.commands.is_empty());
            assert!(!rendered_commands(view));
            view.complete(&old, Err("stale".into()), cx);
            view.input
                .update(cx, |input, cx| input.set_value("1 + 1", window, cx));
            view.submit(window, cx);
            assert!(window.has_active_dialog(cx));
            assert!(view.worker.is_none());
            assert!(!rendered_commands(view));
        });
    });
}

#[gpui::test]
fn repeated_console_retirement_rejects_every_stale_reply(cx: &mut TestAppContext) {
    const RETIREMENTS: usize = 32;
    let (directory, console, mut frame) = open_console(cx, Language::Python, true, false);
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            let grant = view.scope.as_ref().unwrap().grant.clone().unwrap();
            let mut retired = Vec::new();
            for index in 0..RETIREMENTS {
                // An idle worker exercises ownership and cancellation without
                // launching a helper or evaluating project scripts.
                let worker = ConsoleWorker::start(grant.clone()).unwrap();
                let ticket = worker.ticket().clone();
                view.worker = Some(worker);
                view.busy = true;
                if index % 2 == 0 {
                    view.reset(cx);
                } else {
                    view.set_host(None, cx);
                    view.set_host(Some(window.window_handle()), cx);
                }
                assert!(ticket.load(Ordering::Acquire));
                assert!(view.worker.is_none());
                assert!(!view.busy);
                retired.push(ticket);
            }
            assert_eq!(retired.len(), RETIREMENTS);

            let current = ConsoleWorker::start(grant).unwrap();
            let current_ticket = current.ticket().clone();
            view.worker = Some(current);
            view.busy = true;
            let transcript_len = view.transcript.len();
            for ticket in &retired {
                view.complete(ticket, Err("stale response".into()), cx);
                assert!(view.busy);
                assert!(std::sync::Arc::ptr_eq(
                    &current_ticket,
                    view.worker.as_ref().unwrap().ticket()
                ));
                assert_eq!(view.transcript.len(), transcript_len);
            }
            assert!(!view.project.read(cx).history().unwrap().dirty());
            view.reset(cx);
            assert!(current_ticket.load(Ordering::Acquire));
        });
    });
    frame.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(directory.path().join("console.blue")).unwrap(),
        SINE
    );
}

fn commit_title(
    project: &Entity<ProjectEditor>,
    frame: &mut VisualTestContext,
    title: &'static str,
) {
    frame.update(|window, cx| {
        project.update(cx, |project, cx| {
            project.reset_draft(window, cx);
            let patch = project
                .history()
                .unwrap()
                .document()
                .project_properties_patch(ProjectPropertiesEdit {
                    title: Some(title.into()),
                    ..Default::default()
                });
            let operation = ProjectOperation::ProjectProperties(patch);
            assert!(project.command(operation.into(), |_| {}, window, cx));
        });
    });
    frame.run_until_parked();
}

fn evaluate(console: &Entity<Console>, frame: &mut VisualTestContext, code: &str) -> String {
    submit_javascript(console, frame, code);
    wait_for_javascript(console, frame);
    frame.update(|_, cx| {
        let (kind, line) = console.read(cx).transcript.back().unwrap();
        assert!(matches!(kind, Kind::Output), "{line}");
        line.to_string()
    })
}

#[gpui::test]
fn each_evaluation_reads_a_new_copy_of_the_committed_project(cx: &mut TestAppContext) {
    let (directory, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let project = frame.update(|_, cx| console.read(cx).project.clone());
    let title = "blueData.projectProperties.title";
    commit_title(&project, &mut frame, "First title");
    assert_eq!(evaluate(&console, &mut frame, title), "First title");
    assert_eq!(
        evaluate(&console, &mut frame, "blueProjectDir"),
        format!(
            "{}{}",
            directory.path().display(),
            std::path::MAIN_SEPARATOR
        )
    );
    let state = |frame: &mut VisualTestContext| {
        frame.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            (history.document().revision(), history.dirty())
        })
    };
    let before = state(&mut frame);
    assert_eq!(
        evaluate(
            &console,
            &mut frame,
            "blueData.projectProperties.title = 'Changed'; blueData.projectProperties.title"
        ),
        "Changed"
    );
    assert_eq!(evaluate(&console, &mut frame, title), "First title");
    assert_eq!(state(&mut frame), before);
    commit_title(&project, &mut frame, "Second title");
    assert_eq!(evaluate(&console, &mut frame, title), "Second title");
}

#[gpui::test]
fn a_project_over_the_data_limit_is_refused_and_keeps_the_command(cx: &mut TestAppContext) {
    let (directory, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let path = directory.path().join("console.blue");
    let large = SINE.replace(
        "</blueData>",
        &format!(
            "<scratchPadData><scratchText>{}</scratchText></scratchPadData></blueData>",
            "a".repeat(4 * 1024 * 1024)
        ),
    );
    std::fs::write(&path, large).unwrap();
    frame.update(|_, cx| {
        let project = console.read(cx).project.clone();
        project.update(cx, |project, cx| {
            *project = ProjectEditor::with_runtime(path, true, None, None).with_javascript();
            cx.notify();
        });
    });
    frame.run_until_parked();
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            view.input
                .update(cx, |input, cx| input.set_value("1 + 1", window, cx));
            view.submit(window, cx);
            assert!(!view.busy && view.worker.is_none());
            assert_eq!(view.input.read(cx).text().to_string(), "1 + 1");
            let (kind, line) = view.transcript.back().unwrap();
            assert!(
                matches!(kind, Kind::Error) && line.contains("4 MiB"),
                "{line}"
            );
        });
    });
}

#[gpui::test]
fn a_reply_that_arrives_after_the_project_changed_is_discarded(cx: &mut TestAppContext) {
    let (directory, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let path = directory.path().join("console.blue");
    submit_javascript(&console, &mut frame, "'earlier project'");
    wait_for_the_reply_to_be_sent(&console, &mut frame);
    frame.update(|_, cx| {
        let project = console.read(cx).project.clone();
        project.update(cx, |project, cx| {
            *project = ProjectEditor::with_runtime(path, true, None, None).with_javascript();
            cx.notify();
        });
    });
    frame.executor().advance_clock(Duration::from_millis(100));
    frame.run_until_parked();
    frame.update(|_, cx| {
        let view = console.read(cx);
        assert!(!view.busy && view.worker.is_none());
        assert!(!rendered_commands(view));
    });
}

/// The worker answers in order, so once a second command is answered the first
/// reply is waiting. The interface has not read it: the test clock stands still.
fn wait_for_the_reply_to_be_sent(console: &Entity<Console>, frame: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let response = loop {
        let sent = frame.update(|_, cx| {
            console.update(cx, |view, cx| {
                let grant = view.scope.as_ref().unwrap().grant.clone().unwrap();
                let project = view.project.read(cx);
                let bindings = ConsoleBindings::new(project.document().unwrap(), None, None);
                view.submit_to_worker(grant, "1".into(), bindings.unwrap())
            })
        });
        // The queue holds one command, so it may still be full.
        match sent {
            Ok((_, response)) => break response,
            Err(error) => assert!(Instant::now() < deadline, "{error}"),
        }
        thread::yield_now();
    };
    response
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
}

#[gpui::test]
fn a_project_with_only_a_source_folder_still_names_it(cx: &mut TestAppContext) {
    let (directory, console, mut frame) = open_console(cx, Language::JavaScript, false, true);
    let folder = directory.path().to_path_buf();
    let expected = format!(
        "|{0}{1}|{0}|{0}",
        folder.display(),
        std::path::MAIN_SEPARATOR
    );
    let session = ProjectSession::from_source(SINE.into(), folder.clone());
    frame.update(|_, cx| {
        let project = console.read(cx).project.clone();
        project.update(cx, |project, cx| {
            *project = ProjectEditor::new(session.unwrap());
            project.allow(ScriptKind::JavaScript, Grant::Once);
            cx.notify();
        });
    });
    frame.run_until_parked();
    assert_eq!(
        evaluate(
            &console,
            &mut frame,
            "[blueData.filePath, blueProjectDir, blueData.projectDir, blueProject.projectDir].join('|')"
        ),
        expected
    );
}

#[test]
fn project_comments_use_the_console_language() {
    for (language, prefix) in [
        (Language::JavaScript, "//"),
        (Language::Python, "#"),
        (Language::Clojure, ";;"),
    ] {
        assert_eq!(
            language.project_comment("My Score"),
            format!("{prefix} project: My Score")
        );
    }
}

#[test]
fn project_comments_keep_every_line_of_a_multiline_title_commented() {
    let title = "First\nsecond\r\nthird\rfourth\u{2028}fifth\u{2029}sixth\n\n";
    for (language, prefix) in [
        (Language::JavaScript, "//"),
        (Language::Python, "#"),
        (Language::Clojure, ";;"),
    ] {
        assert_eq!(
            language.project_comment(title),
            format!(
                "{prefix} project: First\n{prefix} second\r\n{prefix} third\r{prefix} fourth\u{2028}{prefix} fifth\u{2029}{prefix} sixth\n{prefix} \n{prefix} "
            )
        );
        let room =
            super::MAX_TEXT_BYTES - language.project_comment("").len() - "… [truncated]".len();
        let long = format!("{}\r\nnext", "a".repeat(room - 2));
        assert!(!language.project_comment(&long).contains('\n'));
    }
}
