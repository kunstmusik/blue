//! Project load failures through the rendered in-window prompts.
use super::*;
use crate::style::{TextRole, palette, probe::Probe};
use crate::test_support::{press_key, project_dir};
use gpui::{px, rgb, size};

const MALFORMED_XML: &str = "<blueData>\n<score></blueData>";

fn assert_load_warning(view: &mut VisualTestContext, title: &str, operation: &str, file: &Path) {
    let probe = Probe::start();
    crate::prompt::check_prompt_focus(view, title, "OK");
    let diagnostic = ProjectEditor::open(file.to_owned(), true)
        .diagnostics()
        .join("\n");
    assert!(
        diagnostic.contains("error · syntax · / at line 2"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("expected 'score' tag, not 'blueData'"),
        "{diagnostic}"
    );
    probe.assert_label(
        &format!("Could not {operation} {}.\n\n{diagnostic}", file.display()),
        TextRole::Body,
        rgb(palette::MUTED).into(),
    );
    let message = view.debug_bounds("prompt-message").unwrap();
    let detail = view.debug_bounds("prompt-detail").unwrap();
    assert!(!message.intersect(&detail).is_empty());
    let choices = view.debug_bounds("prompt-choices").unwrap();
    let ok = view.debug_bounds("prompt-0").unwrap();
    assert!(!ok.is_empty());
    assert_eq!(ok.intersect(&choices), ok);
}

#[gpui::test]
fn malformed_open_shows_warning_before_continuing_the_batch(cx: &mut TestAppContext) {
    init(cx);
    cx.update(crate::prompt::install);
    let dir = project_dir();
    install_recents(cx, &dir.path().join("recents"));
    let malformed = dir.path().join("Interrupted export.blue");
    let good = dir.path().join("Complete study.blue");
    fs::write(&malformed, MALFORMED_XML).unwrap();
    fs::write(&good, START).unwrap();

    let mut view = open_welcome(cx);
    view.simulate_accessibility_activation();
    view.simulate_resize(size(px(500.), px(380.)));
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    assert!(cx.read(crate::zoom::percent) > 100);
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.multiple);
        Some(vec![malformed.clone(), good.clone()])
    });
    view.run_until_parked();

    assert!(view.document_path().is_none());
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert_load_warning(&mut view, "Project Recovery Warning", "open", &malformed);
    press_key(&mut view, "enter");

    assert!(!view.update(|window, _| window.has_active_prompt()));
    assert_eq!(view.document_path().as_deref(), Some(good.as_path()));
    let shell = workbench(&mut view);
    let opened = project(cx, &shell);
    cx.read(|cx| assert!(!opened.read(cx).history().unwrap().dirty()));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert_eq!(fs::read_to_string(malformed).unwrap(), MALFORMED_XML);
    assert_eq!(fs::read_to_string(good).unwrap(), START);
}

#[gpui::test]
fn malformed_revert_shows_warning_and_preserves_draft_and_history(cx: &mut TestAppContext) {
    init(cx);
    cx.update(crate::prompt::install);
    let dir = project_dir();
    cx.update(|cx| crate::recovery::install_test(dir.path().join("recovery"), cx));
    let file = dir.path().join("Current study.blue");
    fs::write(&file, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    view.update(|window, _| window.activate_window());
    view.simulate_accessibility_activation();
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 610");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    let (state, revision, undo, redo) = cx.read(|cx| {
        let editor = editor.read(cx);
        let history = editor.history().unwrap();
        assert!(!editor.pending(cx));
        assert!(history.dirty() && history.undo_label().is_some());
        (
            history.state(),
            history.document().revision(),
            history.undo_label(),
            history.redo_label(),
        )
    });
    let draft = "i1 0 1 630";
    edit(&mut view, &editor, draft);
    fs::write(&file, MALFORMED_XML).unwrap();

    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    let confirmation = "Revert to last saved version?";
    crate::prompt::check_prompt_focus(&mut view, confirmation, "Cancel");
    press_key(&mut view, "tab");
    crate::prompt::check_prompt_focus(&mut view, confirmation, "Revert");
    press_key(&mut view, "enter");
    assert_load_warning(&mut view, "Project Warning", "revert", &file);
    press_key(&mut view, "space");

    assert!(!view.update(|window, _| window.has_active_prompt()));
    assert_eq!(view.document_path().as_deref(), Some(file.as_path()));
    assert_eq!(workbench(&mut view), shell);
    assert_eq!(project(cx, &shell), editor);
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert!(editor.pending(cx));
        assert!(!editor.prompt_active());
        let score = &editor.draft.as_ref().unwrap().score;
        assert_eq!(score.read(cx).value().as_ref(), draft);
        let history = editor.history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.state(), state);
        assert_eq!(history.document().revision(), revision);
        assert_eq!(history.undo_label(), undo);
        assert_eq!(history.redo_label(), redo);
    });
    assert_eq!(fs::read_to_string(file).unwrap(), MALFORMED_XML);
}
