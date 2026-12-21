use super::{CloseWindow, Defaults, Settings, SettingsWindow, current, show};
use gpui_kit::{
    self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext, component::Root,
};

fn open(cx: &mut TestAppContext) -> (VisualTestContext, Entity<Settings>) {
    cx.update(show);
    cx.run_until_parked();
    let handle = cx.read(|cx| cx.global::<SettingsWindow>().0.unwrap());
    let mut view = VisualTestContext::from_window(handle, cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let settings = view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        root.read(cx).view().clone().downcast::<Settings>().unwrap()
    });
    (view, settings)
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn navigation_and_reset_keep_other_drafts_until_cancel(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-author");
    view.simulate_keystrokes("a");
    view.run_until_parked();
    let author = cx.read(|cx| settings.read(cx).draft(cx).author);
    assert_ne!(author, saved.author);

    click(&mut view, "settings-realtime");
    click(&mut view, "settings-sample-rate");
    view.simulate_keystrokes("x");
    view.run_until_parked();
    click(&mut view, "settings-reset");
    cx.read(|cx| {
        let draft = settings.read(cx).draft(cx);
        assert_eq!(draft.author, author);
        assert_eq!(draft.realtime, Defaults::default().realtime);
        assert_eq!(current(cx), saved);
    });

    click(&mut view, "settings-cancel");
    cx.read(|cx| assert_eq!(settings.read(cx).draft(cx), saved));
}

#[gpui::test]
fn invalid_apply_and_close_keep_the_draft_and_reopen_reads_saved_values(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| super::store::install_at(dir.path().join("settings.json"), cx));
    let saved = cx.read(current);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-disk");
    click(&mut view, "settings-ksmps");
    view.simulate_keystrokes("x");
    view.run_until_parked();
    let changed = cx.read(|cx| settings.read(cx).draft(cx));
    assert_ne!(changed.disk.ksmps, saved.disk.ksmps);

    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert!(settings.read(cx).error.as_ref().unwrap().contains("ksmps"));
        assert_eq!(settings.read(cx).draft(cx), changed);
        assert_eq!(current(cx), saved);
    });

    let (_, reopened) = open(cx);
    assert_eq!(settings, reopened);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(|cx| assert_eq!(settings.read(cx).draft(cx), changed));

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    view.dispatch_action(CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));

    let (_, replacement) = open(cx);
    assert_ne!(settings, replacement);
    cx.read(|cx| assert_eq!(replacement.read(cx).draft(cx), saved));
}

#[gpui::test]
fn apply_persists_for_future_clean_projects_only(cx: &mut TestAppContext) {
    use crate::project::ProjectEditor;
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cx.update(|cx| super::store::install_at(path.clone(), cx));
    let original = cx.read(ProjectEditor::new_project);
    let (mut view, settings) = open(cx);
    click(&mut view, "settings-author");
    view.simulate_keystrokes("a");
    view.run_until_parked();
    click(&mut view, "settings-mixer");
    click(&mut view, "settings-apply");
    cx.read(|cx| {
        assert_eq!(settings.read(cx).error, None);
        assert_eq!(current(cx).author, "a");
        assert!(!current(cx).mixer);
    });
    cx.update(|cx| super::store::install_at(path, cx));
    let next = cx.read(ProjectEditor::new_project);
    for (project, author, mixer) in [(original, "", true), (next, "a", false)] {
        let history = project.history().unwrap();
        assert_eq!(
            history.document().project_properties().unwrap().author,
            author
        );
        assert_eq!(history.document().project().unwrap().mixer_enabled(), mixer);
        assert!(!history.dirty());
        assert_eq!(history.undo_label(), None);
    }
}
