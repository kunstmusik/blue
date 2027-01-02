use super::{ProjectProperties, Text};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::PanelKey,
};
use gpui_kit as gpui;
use gpui_kit::{
    Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, component::input::InputEvent,
    px, size,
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
fn author_keeps_undo_local_until_blur(cx: &mut TestAppContext) {
    let (_dir, pane, project, mut view) = open(cx);
    view.update(|window, _| window.activate_window());
    click(&mut view, "project-properties-author");
    view.simulate_input("x");
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(cx.read(|cx| pane.read(cx).dirty(cx)));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| pane.read(cx).dirty(cx)));
    click(&mut view, "project-properties-title");
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.position().len, 0);
    });
}

#[gpui::test]
fn title_to_author_in_one_click_keeps_two_undoable_edits(cx: &mut TestAppContext) {
    let (dir, pane, project, mut window) = open(cx);
    let before = cx.read(|cx| project.read(cx).project_properties().unwrap());
    click(&mut window, "project-properties-title");
    window.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..before.title.len(), cx);
        });
    });
    window.simulate_input("A new project title");
    window.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut window, "project-properties-author");
    assert!(!cx.has_pending_prompt());
    assert!(window.debug_bounds("project-properties-error").is_none());
    window.update(|window, cx| {
        let project = project.read(cx);
        assert!(!project.pending(cx));
        assert_eq!(
            project.project_properties().unwrap().title,
            "A new project title"
        );
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Rename project")
        );
        let author = pane.read(cx).draft.as_ref().unwrap();
        assert_eq!(author.field, Text::Author);
        assert!(author.input.focus_handle(cx).is_focused(window));
        let author = author.input.clone();
        author.update(cx, |input, cx| {
            input.set_selected_range(0..before.author.len(), cx)
        });
    });
    window.simulate_input("Composer");
    window.dispatch_action(crate::SaveProject);
    window.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let saved = reopened.project_properties().unwrap();
    assert_eq!(saved.title, "A new project title");
    assert_eq!(saved.author, "Composer");

    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        let values = project.project_properties().unwrap();
        assert_eq!(values.title, saved.title);
        assert_eq!(values.author, before.author);
        assert!(project.history().unwrap().dirty());
    });
    window.dispatch_action(crate::UndoProject);
    window.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.project_properties().unwrap().title, before.title);
        assert!(project.history().unwrap().dirty());
    });
    for _ in 0..2 {
        window.dispatch_action(crate::RedoProject);
        window.run_until_parked();
    }
    cx.read(|cx| {
        let project = project.read(cx);
        let values = project.project_properties().unwrap();
        assert_eq!(values.title, saved.title);
        assert_eq!(values.author, saved.author);
        assert!(!project.history().unwrap().dirty());
    });
    click(&mut window, "project-property-section-Realtime");
    assert!(window.debug_bounds("project-properties-title").is_none());
}

#[gpui::test]
fn read_only_information_shows_the_saved_title_without_a_draft(cx: &mut TestAppContext) {
    let (dir, shell, mut window) = open_score(cx, SINE, false);
    window.dispatch_action(crate::ShowProjectProperties);
    window.run_until_parked();
    for width in [1300., 690.] {
        window.simulate_resize(size(px(width), px(780.)));
        window.run_until_parked();
        let title = window.debug_bounds("project-properties-title").unwrap();
        let author = window.debug_bounds("project-properties-author").unwrap();
        let title_text = window
            .debug_bounds("project-properties-title-preview")
            .unwrap();
        let author_text = window
            .debug_bounds("project-properties-author-preview")
            .unwrap();
        assert_eq!(title.size, author.size);
        assert_eq!(
            title_text.origin - title.origin,
            author_text.origin - author.origin
        );
        assert_eq!(title_text.size.height, author_text.size.height);
    }
    click(&mut window, "project-properties-title");
    cx.read(|cx| {
        let panel = shell.read(cx).project_properties.as_ref().unwrap().read(cx);
        assert_eq!(
            panel.values.as_ref().unwrap().title,
            "Blue Projects Skill Example"
        );
        assert_eq!(
            panel.information.file.as_ref(),
            dir.path().join("score.blue").to_string_lossy()
        );
        assert!(panel.project.read(cx).draft.is_none());
        assert!(panel.draft_id().is_none());
    });
}

#[gpui::test]
fn constrained_information_reveals_the_title_caret_after_reflow(cx: &mut TestAppContext) {
    let (_dir, _panel, project, mut window) = open(cx);
    window.dispatch_action(crate::ShowScoreEditor);
    window.run_until_parked();
    let title = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().title.clone());
    click(&mut window, "project-properties-title");
    window.update(|window, cx| {
        title.update(cx, |title, cx| title.focus(window, cx));
    });
    window.simulate_resize(size(px(780.), px(640.)));
    for (steps, percent) in [(0_i32, 100), (20, 300), (-25, 50)] {
        for _ in 0..steps.abs() {
            if steps > 0 {
                window.dispatch_action(crate::zoom::ZoomIn);
            } else {
                window.dispatch_action(crate::zoom::ZoomOut);
            }
        }
        window.run_until_parked();
        assert!(window.debug_bounds("project-score").is_some());
        let viewport = window.debug_bounds("project-properties-fields").unwrap();
        window.update(|window, cx| {
            assert_eq!(crate::zoom::percent(cx), percent);
            assert!(title.focus_handle(cx).is_focused(window));
            let caret = title
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds();
            assert!(
                caret.top() >= viewport.top() && caret.bottom() <= viewport.bottom(),
                "caret {caret:?} outside {viewport:?} at {percent}%"
            );
        });
    }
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
    let (_dir, pane, _project, mut window) = open(cx);
    click(&mut window, "project-property-section-Realtime");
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

#[gpui::test]
fn long_property_previews_wrap_from_the_first_line_and_edit_in_full(cx: &mut TestAppContext) {
    let text = format!(
        "{}\n{}last",
        "wrap these words ".repeat(60),
        "another line\n".repeat(36)
    );
    let xml = SINE.replace(
        "</projectProperties>",
        &format!("<notes>{text}</notes><advancedSettings>{text}</advancedSettings><diskAdvancedSettings>{text}</diskAdvancedSettings></projectProperties>"),
    );
    let (_dir, shell, mut window) = open_score(cx, &xml, true);
    window.dispatch_action(crate::ShowProjectProperties);
    window.run_until_parked();
    let pane = cx.read(|cx| shell.read(cx).project_properties.clone().unwrap());
    for (section, field, selector, preview) in [
        (
            "project-property-section-Project Information",
            Text::Notes,
            "project-properties-notes",
            "project-properties-notes-preview",
        ),
        (
            "project-property-section-Realtime",
            Text::Advanced,
            "project-properties-advanced",
            "project-properties-advanced-preview",
        ),
        (
            "project-property-section-Disk Render",
            Text::DiskAdvanced,
            "project-properties-disk-advanced",
            "project-properties-disk-advanced-preview",
        ),
    ] {
        click(&mut window, section);
        for width in [1300., 690.] {
            window.simulate_resize(size(px(width), px(780.)));
            window.run_until_parked();
            if field != Text::Notes {
                window.update(|_, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.scroll.scroll_to_bottom();
                        cx.notify();
                    })
                });
                window.run_until_parked();
            }
            let frame = window.debug_bounds(selector).unwrap();
            let content = window.debug_bounds(preview).unwrap();
            assert_eq!(content.left() - frame.left(), px(9.), "{selector}");
            assert_eq!(content.top() - frame.top(), px(5.), "{selector}");
            assert!(
                content.size.height > px(16. * text.lines().count() as f32),
                "{selector} should wrap {content:?}"
            );
            assert!(content.bottom() > frame.bottom());
            if field != Text::Notes {
                assert_eq!(frame.size.height, px(58.));
            }
        }
        click(&mut window, selector);
        cx.read(|cx| {
            let draft = pane.read(cx).draft.as_ref().unwrap();
            assert_eq!(draft.field, field);
            assert_eq!(draft.input.read(cx).value().as_ref(), text);
        });
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        window.simulate_resize(size(px(1300.), px(920.)));
        window.run_until_parked();
    }
}

#[gpui::test]
fn title_and_author_share_a_frame_and_first_line_in_both_layouts(cx: &mut TestAppContext) {
    let (_dir, pane, project, mut window) = open(cx);
    let title = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().title.clone());
    for width in [1300., 690.] {
        window.simulate_resize(size(px(width), px(780.)));
        window.update(|window, cx| {
            title.update(cx, |editor, cx| {
                editor.set_cursor_position(lsp_types::Position::new(0, 0), window, cx);
            })
        });
        window.run_until_parked();
        let title_box = window.debug_bounds("project-properties-title").unwrap();
        let author_box = window.debug_bounds("project-properties-author").unwrap();
        let preview = window
            .debug_bounds("project-properties-author-preview")
            .unwrap();
        assert_eq!(title_box.size, author_box.size);
        assert_eq!(title_box.size.height, px(26.));
        assert_eq!(preview.size.height, px(16.));
        let caret = cx.read(|cx| {
            title
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds()
        });
        assert_eq!(
            caret.left() - title_box.left(),
            preview.left() - author_box.left()
        );
        assert!((caret.center().y - title_box.center().y).abs() <= px(1.));
        assert_eq!(preview.center().y, author_box.center().y);

        click(&mut window, "project-properties-author");
        window.update(|window, cx| {
            let author = pane.read(cx).draft.as_ref().unwrap().input.clone();
            author.update(cx, |editor, cx| {
                editor.set_cursor_position(lsp_types::Position::new(0, 0), window, cx);
            });
        });
        window.run_until_parked();
        assert_eq!(
            window.debug_bounds("project-properties-author").unwrap(),
            author_box
        );
        cx.read(|cx| {
            let draft = pane.read(cx).draft.as_ref().unwrap();
            let active = draft
                .input
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds();
            // Subtracting different window coordinates can round the same inset differently.
            let author_inset = active.origin - author_box.origin;
            let title_inset = caret.origin - title_box.origin;
            let delta = author_inset - title_inset;
            assert!(
                delta.x.abs() < px(0.001) && delta.y.abs() < px(0.001),
                "width {width}: Author {author_inset:?}, Title {title_inset:?}"
            );
        });
        window.simulate_keystrokes("escape");
        window.run_until_parked();
    }
}
