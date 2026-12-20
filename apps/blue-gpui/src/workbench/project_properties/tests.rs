use super::{ProjectProperties, Text};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::PanelKey,
};
use gpui_kit as gpui;
use gpui_kit::{
    Entity, Modifiers, TestAppContext, VisualTestContext, component::input::InputEvent,
};
use std::fs;

fn open(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<ProjectProperties>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, mut window) = open_score(cx, SINE, true);
    window.simulate_keystrokes(PanelKey::ProjectProperties.shortcut().unwrap());
    window.run_until_parked();
    assert!(window.debug_bounds("project-properties").is_some());
    let (pane, project) = cx.read(|cx| {
        let wb = shell.read(cx);
        let pane = wb.project_properties.clone().unwrap();
        let project = pane.read(cx).project.clone();
        assert!(project.read(cx).title_in_project_properties());
        assert_ne!(
            wb.pane_for(PanelKey::Details, cx).unwrap().entity_id(),
            wb.pane_for(PanelKey::ProjectProperties, cx)
                .unwrap()
                .entity_id(),
        );
        (pane, project)
    });
    (dir, pane, project, window)
}

fn click(window: &mut VisualTestContext, selector: &'static str) {
    let point = window
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    window.simulate_click(point, Modifiers::default());
    window.run_until_parked();
}

fn type_field(
    window: &mut VisualTestContext,
    pane: &Entity<ProjectProperties>,
    field: Text,
    selector: &'static str,
    text: &'static str,
) {
    assert_eq!(field.id(), selector);
    click(window, selector);
    window.update(|window, cx| {
        let draft = pane.read(cx).draft.as_ref().unwrap();
        assert_eq!(draft.field, field);
        let input = draft.input.clone();
        input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
            cx.emit(InputEvent::Change);
        });
    });
    window.run_until_parked();
}

#[gpui::test]
fn invalid_property_stays_local_and_corrected_field_saves_and_replays(cx: &mut TestAppContext) {
    let (dir, pane, project, mut window) = open(cx);
    let baseline = fs::read_to_string(dir.path().join("score.blue")).unwrap();
    click(&mut window, "project-property-section-Realtime");
    type_field(
        &mut window,
        &pane,
        Text::SampleRate,
        "project-properties-sample-rate",
        "0",
    );
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    assert!(window.debug_bounds("project-properties-error").is_some());
    cx.read(|cx| {
        assert!(pane.read(cx).dirty(cx));
        assert_eq!(
            project.read(cx).project_properties().unwrap().sample_rate,
            "44100"
        );
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    assert_eq!(
        fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        baseline
    );

    window.update(|window, cx| {
        let input = pane.read(cx).draft.as_ref().unwrap().input.clone();
        input.update(cx, |input, cx| {
            input.set_value("48000", window, cx);
            input.focus(window, cx);
            cx.emit(InputEvent::Change);
        });
    });
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    assert!(window.debug_bounds("project-properties-error").is_none());
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.project_properties().unwrap().sample_rate, "48000");
    cx.read(|cx| {
        assert!(pane.read(cx).draft_id().is_none());
        let project = project.read(cx);
        assert!(project.csd().unwrap().contains("sr=48000"));
        assert!(!project.history().unwrap().dirty());
    });

    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).project_properties().unwrap().sample_rate,
            "44100"
        );
        assert!(project.read(cx).history().unwrap().dirty());
    });
    window.dispatch_action(crate::RedoProject);
    window.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).project_properties().unwrap().sample_rate,
            "48000"
        );
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn title_is_shared_and_prevents_a_second_draft_until_saved(cx: &mut TestAppContext) {
    let (_, pane, project, mut window) = open(cx);
    window.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |input, cx| {
            input.set_value("Canonical shared title", window, cx)
        });
    });
    click(&mut window, "project-properties-author");
    cx.read(|cx| assert!(pane.read(cx).draft_id().is_none()));
    assert!(window.debug_bounds("project-properties-error").is_some());
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(
            project.project_properties().unwrap().title,
            "Canonical shared title"
        );
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Rename project")
        );
    });
    window.dispatch_action(crate::ShowScore);
    window.run_until_parked();
    cx.read(|cx| assert!(!project.read(cx).title_in_project_properties()));
}

#[gpui::test]
fn dependency_settings_edit_metadata_without_granting_a_runtime(cx: &mut TestAppContext) {
    let (dir, pane, project, mut window) = open(cx);
    click(&mut window, "project-property-section-Clojure");
    click(&mut window, "project-properties-library-add");
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.java_enabled());
        assert_eq!(
            project
                .project_properties()
                .unwrap()
                .clojure_dependencies
                .unwrap()
                .len(),
            1
        );
    });
    type_field(
        &mut window,
        &pane,
        Text::Coordinates(0),
        "project-properties-coordinates-0",
        "example/safe",
    );
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let entries = reopened
        .project_properties()
        .unwrap()
        .clojure_dependencies
        .unwrap();
    assert_eq!(entries[0].coordinates, "example/safe");
    assert!(!reopened.java_enabled());
}

#[gpui::test]
fn floating_settings_apply_and_discard_are_routed_to_the_owning_frame(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, SINE, true);
    main.dispatch_action(crate::ShowProjectProperties);
    main.run_until_parked();
    let (panel, pane) = cx.read(|cx| {
        let wb = shell.read(cx);
        (
            wb.pane_for(PanelKey::ProjectProperties, cx)
                .unwrap()
                .entity_id()
                .into(),
            wb.project_properties.clone().unwrap(),
        )
    });
    main.update(|window, cx| shell.update(cx, |s, cx| s.float_panels(panel, false, window, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.refresh());
    child.run_until_parked();
    click(&mut child, "project-property-section-Realtime");
    type_field(
        &mut child,
        &pane,
        Text::SampleRate,
        "project-properties-sample-rate",
        "48000",
    );
    child.dispatch_action(crate::ApplyProject);
    child.run_until_parked();
    cx.read(|cx| {
        assert!(!shell.read(cx).project_properties_dirty(cx));
        assert_eq!(pane.read(cx).values.as_ref().unwrap().sample_rate, "48000");
    });
    type_field(
        &mut child,
        &pane,
        Text::SampleRate,
        "project-properties-sample-rate",
        "0",
    );
    main.dispatch_action(crate::DiscardProject);
    main.run_until_parked();
    cx.read(|cx| {
        assert!(pane.read(cx).draft.is_none());
        assert_eq!(pane.read(cx).values.as_ref().unwrap().sample_rate, "48000");
    });
}

#[gpui::test]
fn notes_enter_remains_local_until_apply_and_undo_restores_both_lines(cx: &mut TestAppContext) {
    let (_dir, pane, project, mut window) = open(cx);
    let before = cx.read(|cx| pane.read(cx).values.as_ref().unwrap().notes.clone());
    let notes = window.debug_bounds("project-properties-notes").unwrap();
    let form = window.debug_bounds("project-properties-fields").unwrap();
    window.simulate_click(notes.center(), Modifiers::default());
    window.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).draft.is_some()),
        "notes={notes:?} form={form:?}"
    );
    window.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a a enter b"
    } else {
        "ctrl-a a enter b"
    });
    window.run_until_parked();
    cx.read(|cx| {
        assert!(!project.read(cx).history().unwrap().dirty());
        let form = pane.read(cx);
        assert_eq!(
            form.draft.as_ref().unwrap().input.read(cx).value().as_ref(),
            "a\nb"
        );
    });
    window.dispatch_action(crate::ApplyProject);
    window.run_until_parked();
    assert_eq!(
        cx.read(|cx| pane.read(cx).values.as_ref().unwrap().notes.clone()),
        "a\nb"
    );
    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    assert_eq!(
        cx.read(|cx| pane.read(cx).values.as_ref().unwrap().notes.clone()),
        before
    );
}

#[gpui::test]
fn hidden_invalid_input_is_revealed_on_save(cx: &mut TestAppContext) {
    let (_dir, pane, project, mut window) = open(cx);
    click(&mut window, "project-property-section-Realtime");
    assert!(!cx.read(|cx| project.read(cx).title_in_project_properties()));
    type_field(
        &mut window,
        &pane,
        Text::SampleRate,
        "project-properties-sample-rate",
        "0",
    );
    window.dispatch_action(crate::ShowScore);
    window.run_until_parked();
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    assert!(window.debug_bounds("project-properties-error").is_some());
    assert!(cx.read(|cx| pane.read(cx).dirty(cx)));
}
