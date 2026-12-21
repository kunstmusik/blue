use super::{Console, HISTORY_LIMIT, History, Language, NO_JAVA, NO_JAVASCRIPT, Worker};
use crate::project::ProjectEditor;
use crate::test_support::{SINE, init};
use blue_host::ConsoleLanguage;
use gpui_kit as gpui;
use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, Focusable as _, TestAppContext, VisualTestContext,
    component::input::Paste, px, size,
};
use std::sync::atomic::Ordering;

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
    grant: bool,
) -> (tempfile::TempDir, Entity<Console>, VisualTestContext) {
    init(cx);
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("console.blue");
    std::fs::write(&project, SINE).unwrap();
    let jar = grant.then(|| directory.path().join("unused.jar"));
    let mut console = None;
    let handle = cx.open_window(size(px(620.), px(200.)), |window, cx| {
        let project = cx.new(|_| ProjectEditor::with_runtime(project, true, jar, None));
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

#[gpui::test]
fn javascript_with_a_java_grant_and_python_without_one_do_not_start_workers(
    cx: &mut TestAppContext,
) {
    for (language, grant, diagnostic) in [
        (Language::JavaScript, true, NO_JAVASCRIPT),
        (Language::Python, false, NO_JAVA),
        (Language::Clojure, false, NO_JAVA),
    ] {
        let (_directory, console, mut frame) = open_console(cx, language, grant);
        frame.update(|window, cx| {
            console.update(cx, |view, cx| {
                assert_eq!(view.unavailable(), Some(diagnostic));
                view.input
                    .update(cx, |input, cx| input.set_value("1 + 1", window, cx));
                view.submit(window, cx);
                view.reset(cx);
                assert!(view.worker.is_none());
                assert!(view.transcript.is_empty());
                assert!(!view.project.read(cx).history().unwrap().dirty());
            });
        });
    }
}

#[gpui::test]
fn detached_reply_is_ignored_and_reopen_starts_clean(cx: &mut TestAppContext) {
    let (_directory, console, mut frame) = open_console(cx, Language::Python, true);
    frame.update(|window, cx| {
        console.update(cx, |view, cx| {
            assert!(view.worker.is_none());
            let config = view.scope.as_ref().unwrap().java.clone().unwrap();
            // Create an idle worker with no script submitted, then drive its
            // completion seam to deterministically simulate delayed delivery.
            let worker = Worker::new(ConsoleLanguage::Python, config).unwrap();
            let ticket = worker.cancel.clone();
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
fn pasted_commands_preserve_source_through_enter_and_history(cx: &mut TestAppContext) {
    const PASTED: &str = "# café\r\nif True:\r\n\tprint('indent')";
    const NEXT_LINE: &str = "print('next')";
    const DRAFT: &str = "print('draft')";
    let (_directory, console, mut frame) = open_console(cx, Language::Python, true);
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
