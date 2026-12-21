use super::{ProjectEditor, SelectScores, Timeline, TimelineObject};
use crate::{
    test_support::SINE,
    workbench::timeline::tests::{click, replace_field, setup},
};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use gpui_kit::{App, Entity, Modifiers, MouseButton};

const FIRST: &str = "timeline-block-0-0-0";
const SHIFT: &str = "score-shift-beats";

fn two_phrases() -> String {
    SINE.replacen(
        "</soundObject>",
        concat!(
            "</soundObject>",
            "<soundObject type=\"blue.soundObject.GenericScore\">",
            "<name>Later</name>",
            "<startTime type=\"BEATS\"><csoundBeats>4</csoundBeats></startTime>",
            "<subjectiveDuration type=\"BEATS\"><csoundBeats>2</csoundBeats></subjectiveDuration>",
            "<score>i1 0 2 660 0.2</score>",
            "</soundObject>"
        ),
        1,
    )
}

fn select(view: &mut VisualTestContext, timeline: &Entity<Timeline>, targets: Vec<String>) {
    view.update(|_, cx| timeline.update(cx, |_, cx| cx.emit(SelectScores(targets))));
    view.run_until_parked();
}

fn open_menu(view: &mut VisualTestContext) {
    let point = view.debug_bounds(FIRST).unwrap().center();
    view.simulate_mouse_move(point, None, Modifiers::default());
    view.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
}

fn root_objects(project: &Entity<ProjectEditor>, cx: &App) -> Vec<TimelineObject> {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()[0]
        .layers[0]
        .objects
        .clone()
}

fn targets(objects: &[TimelineObject]) -> Vec<String> {
    objects
        .iter()
        .map(|object| object.target.clone().unwrap())
        .collect()
}

#[gpui::test]
fn follow_the_leader_and_convert_commit_as_individual_score_edits(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &two_phrases());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let ids = targets(&original);
    select(&mut view, &timeline, ids.clone());

    open_menu(&mut view);
    click(&mut view, "score-follow-leader");
    let followed = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(targets(&followed), ids);
    assert_eq!(followed[0].start_beat, 0.);
    assert_eq!(followed[1].start_beat, 2.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), followed);

    select(&mut view, &timeline, ids.clone());
    open_menu(&mut view);
    click(&mut view, "score-convert-polyobject");
    let grouped = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(grouped.len(), 1);
    assert_eq!(grouped[0].kind, "blue.soundObject.PolyObject");
    let children = &grouped[0].layers[0].objects;
    let grouped_ids = targets(children);
    assert_eq!(grouped_ids.len(), ids.len());
    assert_ne!(grouped_ids[0], grouped_ids[1]);
    assert!(grouped_ids.iter().all(|id| !ids.contains(id)));
    assert_eq!(children[0].start_beat, 0.);
    assert_eq!(children[1].start_beat, 2.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), followed);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), grouped);
}

#[gpui::test]
fn shift_checks_bounds_and_commits_only_for_the_captured_selection(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &two_phrases());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let ids = targets(&original);
    select(&mut view, &timeline, ids.clone());
    let open_shift = |view: &mut VisualTestContext| {
        open_menu(view);
        click(view, "score-shift");
        assert!(view.debug_bounds(SHIFT).is_some());
    };

    open_shift(&mut view);
    replace_field(&mut view, SHIFT, "-1");
    click(&mut view, "score-shift-ok");
    assert!(view.debug_bounds("score-shift-error").is_some());
    click(&mut view, "score-shift-cancel");
    assert!(view.debug_bounds(SHIFT).is_none());
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);

    open_shift(&mut view);
    replace_field(&mut view, SHIFT, "1.25");
    select(&mut view, &timeline, vec![ids[0].clone()]);
    select(&mut view, &timeline, ids.clone());
    click(&mut view, "score-shift-ok");
    assert!(view.debug_bounds(SHIFT).is_none());
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    select(&mut view, &timeline, ids.clone());
    open_shift(&mut view);
    replace_field(&mut view, SHIFT, "1.25");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(SHIFT).is_none());
    let changed = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(targets(&changed), ids);
    assert_eq!(changed[0].start_beat, 1.25);
    assert_eq!(changed[1].start_beat, 5.25);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
}
