use super::*;
use gpui::EntityInputHandler;

#[gpui::test]
fn score_press_settles_text_before_adding_a_marker_and_opening_processors(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| project.read(cx).marker_state().unwrap().clone();
    let before = cx.read(state);
    edit(&mut view, &project, "i1 0 2 660 0.2");
    let at = marker_point(&mut view, 135.);
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
    let after = cx.read(state);
    assert_eq!(after.revision, before.revision + 2);
    assert_eq!(after.markers.len(), 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(state).markers.is_empty());
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    let layer = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .key
            .to_opaque_id()
    });
    edit(&mut view, &project, "i1 0 3 880 0.2");
    let revision = cx.read(state).revision;
    click(
        &mut view,
        Box::leak(format!("layer-note-processors-{layer}").into_boxed_str()),
    );
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    assert_eq!(cx.read(state).revision, revision + 1);
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut view, "processors-cancel");
    assert_eq!(cx.read(state).revision, revision + 1);
}

#[gpui::test]
fn score_press_reports_competing_properties_without_losing_redo(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let at = marker_point(&mut view, 135.);
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let state = |cx: &App| {
        let project = project.read(cx);
        (
            project.marker_state().unwrap().clone(),
            project.history().unwrap().redo_label(),
        )
    };
    click(&mut view, SECOND);
    replace_field(&mut view, "score-properties-duration", "0");
    let before = cx.read(state);
    assert!(before.1.is_some());
    for processors in [false, true] {
        if processors {
            click(&mut view, "score-root-processors");
            click(&mut view, "score-edit-note-processors");
            assert!(view.debug_bounds("score-note-processor-dialog").is_none());
        } else {
            let at = marker_point(&mut view, 135.);
            view.simulate_click(at, SHIFT);
            view.run_until_parked();
        }
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        assert_eq!(cx.read(state), before);
        assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    }
}

#[gpui::test]
fn score_press_leaves_composing_text_with_its_owner(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| project.read(cx).marker_state().unwrap().clone();
    let before = cx.read(state);
    let editor = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| {
        editor.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "あ", None, window, cx);
            assert!(input.is_composing());
        })
    });
    view.run_until_parked();
    let at = marker_point(&mut view, 135.);
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    assert_eq!(cx.read(state), before);
    assert!(cx.read(|cx| editor.read(cx).is_composing()));
}

#[gpui::test]
fn save_and_undo_keep_blank_or_composing_marker_names_and_redo(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &marker_fixture());
    let file = dir.path().join("score.blue");
    let original = std::fs::read(&file).unwrap();
    let at = marker_point(&mut view, 235.);
    view.simulate_click(at, SHIFT);
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let state = |cx: &App| {
        let project = project.read(cx);
        (
            project.marker_state().unwrap().clone(),
            project.history().unwrap().redo_label(),
        )
    };
    let before = cx.read(state);
    assert!(before.1.is_some());
    type_marker_name(&mut view, " ");
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let field = cx.read(|cx| timeline.read(cx).marker_rename_input().unwrap().clone());
    for composing in [false, true] {
        if composing {
            view.update(|window, cx| {
                field.update(cx, |input, cx| {
                    input.replace_and_mark_text_in_range(None, "あ", None, window, cx)
                })
            });
        }
        let value = cx.read(|cx| field.read(cx).value());
        for save in [true, false] {
            if save {
                view.dispatch_action(crate::SaveProject);
            } else {
                view.dispatch_action(crate::UndoProject);
            }
            view.run_until_parked();
            assert!(cx.pending_prompt().unwrap().1.contains("marker name"));
            cx.simulate_prompt_answer("OK");
            view.run_until_parked();
            assert_eq!(cx.read(state), before);
            assert_eq!(std::fs::read(&file).unwrap(), original);
            cx.read(|cx| {
                assert_eq!(timeline.read(cx).marker_rename_input(), Some(&field));
                assert_eq!(field.read(cx).value(), value);
                assert_eq!(field.read(cx).is_composing(), composing);
            });
        }
    }
}
