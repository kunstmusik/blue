//! The Dropdown Items and Lines editors, driven by real clicks and keys.
use super::super::Workbench;
use super::*;
use blue_data::project::{ArrangementEdit, BsbEdit, BsbLine, BsbWidget, ProjectOperation};

/// The study without the references that protect its entries.
fn study() -> String {
    STUDY
        .replace("&lt;envelope_curve&gt;", "")
        .replace("id:square", "id:sine")
        .replace("&lt;wave&gt;", "")
}

fn widget(project: &ProjectEditor, id: &str) -> BsbWidget {
    interface(project)
        .widgets
        .into_iter()
        .find(|widget| widget.id == id)
        .unwrap()
}

/// Names, values and the selected item's name.
fn items(project: &ProjectEditor) -> (Vec<(String, String)>, Option<String>) {
    let BsbKind::Dropdown {
        items,
        selected_index,
        ..
    } = widget(project, "wave").kind
    else {
        panic!("dropdown");
    };
    let selected = items.get(selected_index).map(|item| item.name.clone());
    let items = items.into_iter().map(|i| (i.name, i.value)).collect();
    (items, selected)
}

fn names(project: &ProjectEditor) -> Vec<String> {
    items(project).0.into_iter().map(|item| item.0).collect()
}

fn lines(project: &ProjectEditor) -> Vec<BsbLine> {
    let BsbKind::LineObject { lines, .. } = widget(project, "envelope").kind else {
        panic!("line object");
    };
    lines
}

fn undo_label(project: &ProjectEditor) -> Option<&str> {
    project.history().unwrap().undo_label()
}

fn select(view: &mut VisualTestContext, x: f32, y: f32) {
    let position = canvas_point(view, x, y);
    view.simulate_click(position, Modifiers::none());
    view.run_until_parked();
}

/// Replace a field's whole value and commit it with Enter.
fn enter(view: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(view, selector);
    view.simulate_input(value);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
}

type Study = (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
);

fn setup_entries(cx: &mut TestAppContext, source: &str, at: (f32, f32)) -> Study {
    let (dir, shell, mut view) = open_score(cx, source, true);
    view.update(|window, cx| {
        window.activate_window();
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx);
        });
    });
    view.simulate_resize(gpui::size(px(1300.), px(1500.)));
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project");
        };
        project.clone()
    });
    click(&mut view, EDIT_MODE);
    select(&mut view, at.0, at.1);
    (dir, shell, project, view)
}

/// The line table is wider than the sheet. Show its first or last columns.
fn scroll_lines(view: &mut VisualTestContext, end: bool) {
    let table = view.debug_bounds("bsb-lines-scroll").unwrap();
    view.simulate_event(gpui::ScrollEvent {
        position: table.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(if end { -1000. } else { 1000. }), px(0.))),
        ..Default::default()
    });
    view.run_until_parked();
}

const WAVE: (f32, f32) = (30., 166.);
const ENVELOPE: (f32, f32) = (40., 300.);

#[gpui::test]
fn dropdown_items_edit_through_the_sheet_as_single_steps(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_entries(cx, &study(), WAVE);
    let revision = |cx: &mut TestAppContext| {
        cx.read(|cx| project.read(cx).history().unwrap().document().revision())
    };

    click(&mut view, "bsb-item-add");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(names(p), ["Sine", "Square", "New Item"]);
        assert_eq!(items(p).0[2].1, "2");
        assert_eq!(undo_label(p), Some("Add dropdown item"));
    });
    let before = revision(cx);
    enter(&mut view, "bsb-item-2-name", "Saw");
    assert_eq!(revision(cx), before + 1);
    enter(&mut view, "bsb-item-2-value", "3");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(items(p).0[2], ("Saw".into(), "3".into()));
        assert_eq!(undo_label(p), Some("Change dropdown item value"));
    });

    // Ends are disabled.
    let before = revision(cx);
    click(&mut view, "bsb-item-0-up");
    click(&mut view, "bsb-item-2-down");
    assert_eq!(revision(cx), before);
    click(&mut view, "bsb-item-0-down");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(names(p), ["Square", "Sine", "Saw"]);
        assert_eq!(items(p).1.as_deref(), Some("Sine"));
    });
    click(&mut view, "bsb-item-2-up");
    cx.read(|cx| assert_eq!(names(project.read(cx)), ["Square", "Saw", "Sine"]));
    click(&mut view, "bsb-item-1-remove");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(names(p), ["Square", "Sine"]);
        assert_eq!(undo_label(p), Some("Remove dropdown item"));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(names(project.read(cx)), ["Square", "Saw", "Sine"]));

    // A preset still selects Sine.
    let before = revision(cx);
    click(&mut view, "bsb-item-2-remove");
    let (_, message) = cx.pending_prompt().unwrap();
    assert_eq!(message, "A preset or automation still uses this entry");
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_eq!(revision(cx), before);
}

#[gpui::test]
fn item_drafts_settle_like_other_property_fields(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_entries(cx, &study(), WAVE);
    let sine = |cx: &mut TestAppContext| cx.read(|cx| names(project.read(cx))[0].clone());

    click(&mut view, "bsb-item-0-name");
    view.simulate_input("Cancelled");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(sine(cx), "Sine");
    cx.read(|cx| assert!(undo_label(project.read(cx)).is_none()));

    // A draft marks the window as unsaved, and Save commits it.
    click(&mut view, "bsb-item-1-value");
    view.simulate_input("5");
    cx.read(|cx| assert!(shell.read(cx).arrangement_dirty(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(items(p).0[1].1, "5");
        assert!(!p.history().unwrap().dirty());
    });

    // Selecting another widget first commits the draft.
    click(&mut view, "bsb-item-0-name");
    view.simulate_input("Selected away");
    select(&mut view, ENVELOPE.0, ENVELOPE.1);
    assert_eq!(sine(cx), "Selected away");

    // Undo settles the draft first, as for the comment field.
    select(&mut view, WAVE.0, WAVE.1);
    click(&mut view, "bsb-item-0-name");
    view.simulate_input("Undone");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(sine(cx), "Selected away");
    click(&mut view, "bsb-property-comment");
    view.simulate_input("note");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(widget(project.read(cx), "wave").comment, ""));
    assert_eq!(sine(cx), "Selected away");

    // A change from elsewhere settles the draft first, so it cannot drop it.
    // The removal is then stale and a fresh one closes the editor.
    for (attempt, expected) in [
        (0, "Rename dropdown item"),
        (1, "Remove BlueSynthBuilder widgets"),
    ] {
        if attempt == 0 {
            click(&mut view, "bsb-item-0-name");
            view.simulate_input("Settled");
        }
        view.update(|_, cx| {
            let patch = {
                let p = project.read(cx);
                p.history()
                    .unwrap()
                    .document()
                    .arrangement_patch(ArrangementEdit::Bsb {
                        target: p.instruments()[0].id.clone(),
                        edit: BsbEdit::RemoveWidgets {
                            widgets: vec!["wave".into()],
                        },
                    })
            };
            let orchestra = shell.read(cx).orchestra.as_ref().unwrap().clone();
            orchestra.update(cx, |_, cx| cx.emit(ProjectOperation::Arrangement(patch)));
        });
        view.run_until_parked();
        if cx.has_pending_prompt() {
            cx.simulate_prompt_answer("OK");
            view.run_until_parked();
        }
        cx.read(|cx| assert_eq!(undo_label(project.read(cx)), Some(expected)));
    }
    cx.read(|cx| {
        assert!(
            interface(project.read(cx))
                .widgets
                .iter()
                .all(|w| w.id != "wave")
        )
    });
}

#[gpui::test]
fn lines_edit_through_the_sheet(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_entries(cx, &study(), ENVELOPE);

    click(&mut view, "bsb-line-add");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(lines(p)[1].name, "line0");
        assert_eq!(undo_label(p), Some("Add line"));
    });
    enter(&mut view, "bsb-line-1-name", "bright");
    enter(&mut view, "bsb-line-1-min", "-2");
    enter(&mut view, "bsb-line-1-max", "4");
    scroll_lines(&mut view, true);
    click(&mut view, "bsb-line-1-linked");
    cx.read(|cx| {
        let line = &lines(project.read(cx))[1];
        assert_eq!(
            (
                line.name.as_str(),
                line.min,
                line.max,
                line.end_points_linked
            ),
            ("bright", -2., 4., true)
        );
    });

    scroll_lines(&mut view, false);
    // A duplicate name is refused with a message and the draft stays open.
    let before = cx.read(|cx| lines(project.read(cx)));
    enter(&mut view, "bsb-line-1-name", "curve");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    cx.read(|cx| assert_eq!(lines(project.read(cx)), before));

    // An invalid range never reaches the project.
    enter(&mut view, "bsb-line-1-min", "9");
    let (_, message) = cx.pending_prompt().unwrap();
    assert_eq!(message, "Enter an increasing range with a finite span.");
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    cx.read(|cx| assert_eq!(lines(project.read(cx)), before));

    scroll_lines(&mut view, true);
    click(&mut view, "bsb-line-1-up");
    cx.read(|cx| assert_eq!(lines(project.read(cx))[0].name, "bright"));
    click(&mut view, "bsb-line-0-down");
    cx.read(|cx| assert_eq!(lines(project.read(cx))[1].name, "bright"));

    scroll_lines(&mut view, false);
    click(&mut view, "bsb-line-1-color");
    click(&mut view, "color-picker-preset-0");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(lines(p)[1].color as u32, 0xffef4444);
        assert_eq!(undo_label(p), Some("Change line color"));
    });
    assert!(view.debug_bounds("color-picker-preset-0").is_none());

    scroll_lines(&mut view, true);
    click(&mut view, "bsb-line-1-remove");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(lines(p).len(), 1);
        assert_eq!(undo_label(p), Some("Remove line"));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(lines(project.read(cx))[1].name, "bright"));
}

/// Each line control with a draft open in another field of the same table. The
/// press settles the draft first and is not replayed against the old row.
#[gpui::test]
fn line_controls_settle_an_open_draft_before_acting(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_entries(cx, &study(), ENVELOPE);
    click(&mut view, "bsb-line-add");
    let before = cx.read(|cx| lines(project.read(cx)));
    let controls = [
        ("bsb-line-add", false),
        ("bsb-line-1-color", false),
        ("bsb-line-1-up", true),
        ("bsb-line-0-down", true),
        ("bsb-line-1-remove", true),
        ("bsb-line-1-linked", true),
    ];
    for (control, at_end) in controls {
        // A valid draft commits and the control needs a second click.
        scroll_lines(&mut view, false);
        click(&mut view, "bsb-line-1-name");
        view.simulate_input("bright");
        scroll_lines(&mut view, at_end);
        click(&mut view, control);
        assert!(!cx.has_pending_prompt(), "{control}");
        cx.read(|cx| {
            let p = project.read(cx);
            let mut renamed = before.clone();
            renamed[1].name = "bright".into();
            assert_eq!(lines(p), renamed, "{control}");
            assert_eq!(undo_label(p), Some("Rename line"), "{control}");
        });
        assert!(view.debug_bounds("color-picker-preset-0").is_none());
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        cx.read(|cx| assert_eq!(lines(project.read(cx)), before, "{control}"));

        // An invalid draft explains itself and nothing changes.
        scroll_lines(&mut view, false);
        click(&mut view, "bsb-line-1-min");
        view.simulate_input("9");
        scroll_lines(&mut view, at_end);
        click(&mut view, control);
        let (_, message) = cx.pending_prompt().expect(control);
        assert_eq!(message, "Enter an increasing range with a finite span.");
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        assert!(!cx.has_pending_prompt(), "one prompt for {control}");
        cx.read(|cx| assert_eq!(lines(project.read(cx)), before, "{control}"));
        assert!(view.debug_bounds("color-picker-preset-0").is_none());

        // The draft kept focus: Escape drops it and Undo reaches the project.
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert!(!cx.has_pending_prompt(), "{control}");
        cx.read(|cx| assert_eq!(lines(project.read(cx)).len(), 1, "{control}"));
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        cx.read(|cx| assert_eq!(lines(project.read(cx)), before, "{control}"));
    }
}

#[gpui::test]
fn undo_closes_the_line_color_picker(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_entries(cx, &study(), ENVELOPE);
    click(&mut view, "bsb-line-add");
    click(&mut view, "bsb-line-0-color");
    assert!(view.debug_bounds("color-picker-preset-0").is_some());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(lines(project.read(cx)).len(), 1));
    assert!(view.debug_bounds("color-picker-preset-0").is_none());
}
