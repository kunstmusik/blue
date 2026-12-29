use super::*;

#[gpui::test]
fn header_spacer_appends_once_and_restores_the_layer_key(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, TARGETS);
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history.document().keyed_score_timeline(),
            history.undo_label(),
            history.dirty(),
        )
    };
    let before = cx.read(state);
    click(&mut view, FIRST);
    assert!(!cx.read(|cx| project.read(cx).score_selection().is_empty()));
    let gap = view.debug_bounds("timeline-group-gap-0").unwrap();
    double_click_at(&mut view, point(gap.left() + px(32.), gap.center().y));
    assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));
    click(&mut view, "timeline-add-layer-0");
    assert_eq!(cx.read(state), before);
    double_click(&mut view, "timeline-add-layer-0");
    let after = cx.read(state);
    assert_eq!(after.1, Some("Add Layer"));
    assert!(after.2);
    assert_eq!(after.0[0].layers.len(), 2);
    assert_eq!(after.0[0].layers[0], before.0[0].layers[0]);
    assert!(after.0[0].layers[1].objects.is_empty());

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), after);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened.history().unwrap().document().score_timeline()[0]
            .layers
            .len(),
        2
    );
}

#[gpui::test]
fn empty_group_spacer_targets_only_that_group_and_keeps_rows_aligned(cx: &mut TestAppContext) {
    let xml = TARGETS.replace(
        "\n  </score>",
        r#"<soundObject type="blue.soundObject.PolyObject"><name>Empty</name><startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior></soundObject></score>"#,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let groups = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let before = cx.read(groups);
    assert!(before[1].layers.is_empty());
    double_click(&mut view, "timeline-add-layer-1");
    let after = cx.read(groups);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].layers.len(), 1);
    assert_eq!(after[1].key, before[1].key);
    assert_eq!(
        view.debug_bounds("timeline-layer-1-0").unwrap().top(),
        view.debug_bounds("timeline-lane-1-0").unwrap().top(),
    );
}

#[gpui::test]
fn default_group_processor_opens_without_inserting_a_layer(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    let id = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .key
            .to_opaque_id()
    });
    assert!(view.debug_bounds("timeline-group-banner-0").is_none());
    click(
        &mut view,
        Box::leak(format!("group-note-processors-{id}").into_boxed_str()),
    );
    assert!(view.debug_bounds("score-note-processor-dialog").is_some());
    click(&mut view, "processors-cancel");
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    double_click(&mut view, SECOND);
    double_click(&mut view, "timeline-add-layer-0");
    let groups = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    });
    assert_eq!(groups[0].layers.len(), 1);
    let nested = &groups[0].layers[0].objects[1].layers;
    assert_eq!(nested.len(), 2);
    assert_eq!(nested[0].name, "Inner");
    assert!(nested[1].objects.is_empty());
}

#[gpui::test]
fn spacer_does_not_edit_read_only_scores_or_automation_modes(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = crate::test_support::open_score(cx, TARGETS, false);
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-add-layer-0").is_none());
    assert!(cx.read(|cx| shell.read(cx).score_panel().is_none()));

    let (_dir, _, project, mut view) = setup(cx, TARGETS);
    for mode in ["score-mode-single-line", "score-mode-multi-line"] {
        click(&mut view, mode);
        double_click(&mut view, "timeline-add-layer-0");
        assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    }
}
