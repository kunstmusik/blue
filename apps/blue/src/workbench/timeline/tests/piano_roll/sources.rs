//! A direct Pattern layer roll edits one phrase shared by its triggers.
use super::super::header_context::menu;
use super::*;
use blue_data::project::{ProjectOperation, StructureEdit};

const SOURCES: &str =
    include_str!("../../../../../../../rust/fixtures/pattern-source-piano-roll.blue");
const ROW_ONE: &str = "timeline-layer-name-1-0";
const ROW_TWO: &str = "timeline-layer-name-1-1";

fn inspect(view: &mut VisualTestContext, header: &'static str) {
    menu(view, header);
    click(view, "score-header-Edit Sound Object");
    assert!(view.debug_bounds(GRID).is_some());
}

#[gpui::test]
fn source_note_edit_keeps_the_owning_row_through_history_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, SOURCES);
    let bound = |cx: &App| binding(&project, cx);
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let before = cx.read(csd);
    inspect(&mut view, ROW_ONE);
    let first = cx.read(bound);
    inspect(&mut view, ROW_TWO);
    let second = cx.read(bound);
    assert_ne!(first.source_row(), second.source_row());
    assert_eq!(second.roll.notes[0].scale_degree, 4);
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.inspected_placement().is_none());
        assert!(p.score_selection().is_empty());
        assert!(!shell.read(cx).can_audition(cx));
        assert!(!p.history().unwrap().dirty());
    });

    let roll = cx.read(|cx| editor(&shell, cx));
    clipboard::press_note(&mut view, &roll, 0, Modifiers::default());
    clipboard::shortcut(&mut view, "x");
    let empty = cx.read(bound);
    assert!(empty.roll.notes.is_empty());
    assert_eq!(empty.revision, second.revision + 1);
    assert_ne!(cx.read(csd), before);
    assert!(cx.read(|cx| project.read(cx).piano_note_clipboard().is_some()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).keys, second.keys);
    assert_eq!(cx.read(csd), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(bound).roll.notes.is_empty());
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let groups = doc.keyed_score_timeline();
    let layers = &groups[1].layers;
    let phrase = |index: usize| {
        let row = &layers[index];
        assert_eq!(row.active_steps, [0, 2]);
        doc.pattern_source_piano_roll(&row.key.to_opaque_id(), &row.objects[0].key.to_opaque_id())
            .unwrap()
    };
    assert_eq!(phrase(0).notes, first.roll.notes);
    assert!(phrase(1).notes.is_empty());
    assert_eq!(reopened.csd(), Some(cx.read(csd)));
}

#[gpui::test]
fn source_properties_release_the_trigger_and_settle_the_original_draft(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, SOURCES);
    let bound = |cx: &App| binding(&project, cx);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    for step in [0, 1] {
        let lane = view.debug_bounds("timeline-lane-1-1").unwrap();
        let at = view.update(|window, cx| {
            let t = timeline.read(cx);
            let rem = window.rem_size();
            let axis = t.axis(
                t.sections().iter().flat_map(|s| s.layers),
                t.project.read(cx).transport(),
                None,
                t.scroll.bounds().size.width / rem,
                t.header_width(window),
            );
            point(
                lane.left() + rem * axis.x(4. * step as f64 + 0.25),
                lane.center().y,
            )
        });
        let mods = Modifiers::default();
        view.simulate_mouse_move(at, None, mods);
        view.simulate_mouse_down(at, gpui::MouseButton::Right, mods);
        view.simulate_mouse_up(at, gpui::MouseButton::Right, mods);
        view.run_until_parked();
        cx.read(|cx| {
            let t = timeline.read(cx);
            assert_eq!(t.focused_cell(&t.groups[1].layers[1].key, cx), Some(step));
        });
        click(&mut view, "score-header-Properties");
        assert!(view.debug_bounds(GRID).is_some());
        view.simulate_keystrokes("delete");
        view.run_until_parked();
        cx.read(|cx| {
            let t = timeline.read(cx);
            let row = &t.groups[1].layers[1];
            assert_eq!(t.focused_cell(&row.key, cx), None);
            assert_eq!(row.active_steps, [0, 2]);
            assert_eq!(
                bound(cx).source_row(),
                Some(row.key.to_opaque_id().as_str())
            );
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    }
    let original = cx.read(bound);
    settings_session::open_tall_form(&mut view, &shell);
    let frequency = "piano-roll-base-frequency";
    replace_field(&mut view, frequency, "0");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    assert_eq!(cx.read(bound), original);
    replace_field(&mut view, frequency, "432");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(bound);
    assert_eq!(saved.revision, original.revision + 1);
    assert_eq!(saved.roll.base_frequency, 432.);
    assert_eq!(saved.keys, original.keys);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, original.roll);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn stale_note_request_cannot_follow_an_embedded_roll_after_switch_or_removal(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup_active(cx, SOURCES);
    inspect(&mut view, ROW_TWO);
    let bound = |cx: &App| binding(&project, cx);
    let second = cx.read(bound);
    let roll = cx.read(|cx| editor(&shell, cx));
    clipboard::press_note(&mut view, &roll, 0, Modifiers::default());
    let late = view.update(|w, cx| roll.update(cx, |r, cx| r.removal_request(w, cx).unwrap()));
    inspect(&mut view, ROW_ONE);
    let first = cx.read(bound);
    emit_edit(&mut view, &roll, late.clone());
    assert_eq!(cx.read(bound), first);
    inspect(&mut view, ROW_TWO);
    emit_edit(&mut view, &roll, late.clone());
    assert_eq!(cx.read(bound), second);
    menu(&mut view, ROW_TWO);
    click(&mut view, "score-header-Push Up");
    inspect(&mut view, ROW_ONE);
    let moved = cx.read(bound);
    assert_eq!(moved.source_row(), second.source_row());
    assert_eq!(moved.keys, second.keys);
    emit_edit(&mut view, &roll, late.clone());
    assert_eq!(cx.read(bound), moved);
    view.update(|w, cx| {
        let document = project.read(cx).history().unwrap().document();
        let remove = document.structure_patch(StructureEdit::RemoveLayer {
            layer: second.source_row().unwrap().to_owned(),
        });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(ProjectOperation::Structure(remove).into(), w, cx))
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    inspect(&mut view, ROW_ONE);
    let restored = cx.read(bound);
    emit_edit(&mut view, &roll, late);
    assert_eq!(cx.read(bound), restored);
    assert_eq!(restored.keys, second.keys);
}

#[gpui::test]
fn revealing_a_pattern_roll_directs_keyboard_selection_to_its_host(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, SOURCES);
    let (roll, panel) = cx.read(|cx| {
        let editor = shell.read(cx).score_panel().unwrap();
        (editor.piano_roll.clone(), editor.id)
    });
    let select = |view: &mut VisualTestContext| {
        assert!(view.update(|window, cx| roll.read(cx).focus_handle().is_focused(window)));
        view.dispatch_action(gpui_kit::component::input::SelectAll);
        view.run_until_parked();
        view.read(|cx| assert_eq!(roll.read(cx).selected_notes(), &[0]));
    };
    inspect(&mut main, ROW_ONE);
    select(&mut main);
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    menu(&mut main, ROW_TWO);
    click(&mut main, "score-header-Edit Sound Object");
    child.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes[0].scale_degree,
        4
    );
    assert!(child.debug_bounds(GRID).is_some());
    assert!(cx.read(|cx| roll.read(cx).selected_notes().is_empty()));
    select(&mut child);
}

#[gpui::test]
fn a_revealed_pattern_roll_keeps_properties_and_accepts_keyboard_input(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_active(cx, SOURCES);
    let (roll, panel) = cx.read(|cx| {
        let editor = shell.read(cx).score_panel().unwrap();
        (editor.piano_roll.clone(), editor.id)
    });
    let type_instrument = |view: &mut VisualTestContext, text: &'static str| {
        assert!(view.debug_bounds(GRID).is_none());
        assert!(view.debug_bounds("piano-roll-instrument-id").is_some());
        assert_eq!(
            view.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
            Some(0)
        );
        view.dispatch_action(gpui_kit::component::input::SelectAll);
        view.simulate_input(text);
        view.simulate_keystrokes("enter");
        view.run_until_parked();
        assert_eq!(
            view.read(|cx| binding(&project, cx).roll.instrument_id.clone()),
            text
        );
    };
    inspect(&mut main, ROW_ONE);
    settings_session::open_tall_form(&mut main, &shell);
    menu(&mut main, ROW_ONE);
    click(&mut main, "score-header-Edit Sound Object");
    type_instrument(&mut main, "72");
    main.update(|window, cx| shell.update(cx, |s, cx| s.float_panels(panel, false, window, cx)));
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    menu(&mut main, ROW_TWO);
    click(&mut main, "score-header-Edit Sound Object");
    child.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.notes[0].scale_degree,
        4
    );
    type_instrument(&mut child, "73");
    // A detached editor can be visible without being the active frame.
    // The invalid draft already blocks header commands. Saving from the
    // project window must bring the invalid field back into keyboard focus.
    let invalid = cx.read(|cx| binding(&project, cx));
    replace_field(&mut child, "piano-roll-base-frequency", "0");
    child.deactivate_window();
    child.run_until_parked();
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    main.dispatch_action(crate::SaveProject);
    main.run_until_parked();
    child.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)), invalid);
    assert!(child.debug_bounds("piano-roll-properties-error").is_some());
    assert_eq!(
        child.update(|window, cx| roll.read(cx).focused_property_row(window, cx)),
        Some(3)
    );
    child.dispatch_action(gpui_kit::component::input::SelectAll);
    child.simulate_input("431");
    child.simulate_keystrokes("enter");
    child.run_until_parked();
    assert_eq!(
        cx.read(|cx| binding(&project, cx)).roll.base_frequency,
        431.
    );
    menu(&mut main, ROW_ONE);
    click(&mut main, "score-header-Edit Sound Object");
    child.run_until_parked();
    assert_eq!(cx.read(|cx| binding(&project, cx)).roll.instrument_id, "72");
}

#[gpui::test]
fn escape_cancels_a_source_note_drag_without_consuming_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, SOURCES);
    inspect(&mut view, ROW_TWO);
    let roll = cx.read(|cx| editor(&shell, cx));
    let bound = |cx: &App| binding(&project, cx);
    let original = cx.read(bound);
    let to = drag(&mut view, &roll);
    release(&mut view, to);
    let moved = cx.read(bound);
    assert_ne!(moved.roll.notes, original.roll.notes);
    assert_eq!(moved.owner, original.owner);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let undone = cx.read(bound);
    assert_eq!(undone.roll, original.roll);
    let to = drag(&mut view, &roll);
    assert_eq!(cx.read(bound), undone);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, to);
    assert_eq!(cx.read(bound), undone);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, moved.roll);
    assert_eq!(cx.read(bound).keys, original.keys);
}
