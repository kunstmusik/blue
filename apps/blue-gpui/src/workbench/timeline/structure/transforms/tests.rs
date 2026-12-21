use super::{ProjectEditor, SelectScores, Timeline, TimelineObject};
use crate::{
    test_support::SINE,
    workbench::timeline::tests::{click, replace_field, setup},
};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use gpui_kit::{App, Entity, Modifiers, MouseButton};

const FIRST: &str = "timeline-block-0-0-0";
const SECOND: &str = "timeline-block-0-0-1";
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
    open_menu_at(view, FIRST);
}

fn open_menu_at(view: &mut VisualTestContext, selector: &'static str) {
    let point = view.debug_bounds(selector).unwrap().center();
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

fn mixed_objects() -> String {
    SINE.replacen("</soundLayer>", concat!(
        r#"<soundObject type="blue.soundObject.PythonObject">"#,
        "<name>Python source</name><startTime>4</startTime><subjectiveDuration>2</subjectiveDuration>",
        "<pythonCode>score = 'i1 0 2 440 .2'</pythonCode></soundObject></soundLayer>",
    ), 1)
}

#[gpui::test]
fn score_mixed_selection_can_align_and_group_without_losing_other_members(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &mixed_objects());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let ids = original
        .iter()
        .map(super::selection::object_selection_target)
        .collect::<Vec<_>>();
    select(&mut view, &timeline, vec![ids[0].clone()]);
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        [ids[0].clone()]
    );
    let second = view.debug_bounds(SECOND).unwrap().center();
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    view.simulate_mouse_down(second, MouseButton::Left, shift);
    view.simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        [ids[1].clone(), ids[0].clone()]
    );

    open_menu_at(&mut view, SECOND);
    assert!(view.debug_bounds("score-convert-machine").is_none());
    assert!(view.debug_bounds("score-set-objective-duration").is_some());
    click(&mut view, "score-follow-leader");
    let moved = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(
        moved.iter().map(|row| row.start_beat).collect::<Vec<_>>(),
        [0., 2.]
    );
    assert_eq!(moved[1].key, original[1].key);
    assert_eq!(cx.read(|cx| project.read(cx).score_selection().len()), 2);

    open_menu(&mut view);
    click(&mut view, "score-convert-polyobject");
    let grouped = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(grouped.len(), 1);
    assert_eq!(grouped[0].layers[0].objects[1].kind, original[1].kind);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), moved);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
}

#[gpui::test]
fn score_machine_conversion_rejects_cancelled_or_stale_confirmation(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &mixed_objects());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let before = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let begin = |view: &mut VisualTestContext| {
        open_menu_at(view, SECOND);
        click(view, "score-convert-machine");
    };
    open_menu(&mut view);
    assert!(view.debug_bounds("score-convert-machine").is_none());
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    begin(&mut view);
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    begin(&mut view);
    select(
        &mut view,
        &timeline,
        vec![original[0].target.clone().unwrap()],
    );
    cx.simulate_prompt_answer("Convert");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        before
    );
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);

    begin(&mut view);
    cx.simulate_prompt_answer("Convert");
    view.run_until_parked();
    let converted = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(converted[1].kind, "blue.soundObject.Machine");
    assert_eq!(converted[1].start_beat, original[1].start_beat);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
}

#[gpui::test]
fn score_copy_buffers_retain_non_generic_objects_for_replacement_and_grouped_paste(
    cx: &mut TestAppContext,
) {
    let (_dir, _, project, mut view) = setup(cx, &mixed_objects());
    view.update(|window, _| window.activate_window());
    let original = cx.read(|cx| root_objects(&project, cx));
    open_menu(&mut view);
    assert!(view.debug_bounds("score-replace-with-buffer").is_none());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    open_menu_at(&mut view, SECOND);
    click(&mut view, "score-copy");
    assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
    open_menu(&mut view);
    click(&mut view, "score-replace-with-buffer");
    let replaced = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(replaced[0].kind, original[1].kind);
    assert_eq!(replaced[0].start_beat, original[0].start_beat);
    assert_ne!(replaced[0].key, original[1].key);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);

    let second = view.debug_bounds(SECOND).unwrap();
    let point = gpui::point(second.right() + gpui::px(24.), second.center().y);
    view.simulate_mouse_move(point, None, Modifiers::default());
    view.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "score-paste-polyobject");
    let pasted = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(pasted.len(), 3);
    let group = pasted
        .iter()
        .find(|item| item.kind.ends_with("PolyObject"))
        .unwrap();
    assert_eq!(group.layers[0].objects[0].kind, original[1].kind);
}

#[gpui::test]
fn export_single_score_object_rejects_stale_owner_and_existing_file(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &two_phrases());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let ids = cx.read(|cx| targets(&root_objects(&project, cx)));
    select(&mut view, &timeline, vec![ids[0].clone()]);
    open_menu(&mut view);
    click(&mut view, "score-export");
    assert!(cx.did_prompt_for_new_path());
    view.update(|_, cx| {
        timeline.update(cx, |timeline, cx| timeline.structure_host_changed(None, cx))
    });
    let stale = dir.path().join("stale.xml");
    cx.simulate_new_path_selection(|_| Some(stale.clone()));
    view.run_until_parked();
    assert!(!stale.exists());

    select(&mut view, &timeline, vec![ids[0].clone()]);
    open_menu(&mut view);
    click(&mut view, "score-export");
    let path = dir.path().join("score.xml");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains("blue.soundObject.GenericScore"));
    assert!(xml.contains("i1"));

    let sentinel = b"existing user data";
    std::fs::write(&path, sentinel).unwrap();
    open_menu(&mut view);
    click(&mut view, "score-export");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    assert_eq!(std::fs::read(path).unwrap(), sentinel);
}

#[gpui::test]
fn export_non_generic_score_object_uses_its_placement_key(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &mixed_objects());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let objects = cx.read(|cx| root_objects(&project, cx));
    let target = super::selection::object_selection_target(&objects[1]);
    assert!(objects[1].target.is_none());
    select(&mut view, &timeline, vec![target]);
    open_menu_at(&mut view, SECOND);
    click(&mut view, "score-export");
    assert!(cx.did_prompt_for_new_path());
    let path = dir.path().join("python.xml");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    let xml = std::fs::read_to_string(path).unwrap();
    assert!(xml.contains("blue.soundObject.PythonObject"));
    assert!(xml.contains("score ="));
}

#[gpui::test]
fn export_rejects_sound_object_invalid_in_standalone_meter(cx: &mut TestAppContext) {
    let xml = SINE.replacen(
        "<score>",
        concat!("<score><timeContext><meterMap><measureMeterPair><measureNumber>1</measureNumber>",
            "<meter><numBeats>6</numBeats><beatLength>8</beatLength></meter></measureMeterPair></meterMap></timeContext>"),
        1,
    ).replacen(
        "<startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
        "<startTime type=\"BBT\"><bar>1</bar><beat>6</beat><ticks>0</ticks></startTime>",
        1,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let id =
        cx.read(|cx| super::selection::object_selection_target(&root_objects(&project, cx)[0]));
    select(&mut view, &timeline, vec![id]);
    open_menu(&mut view);
    click(&mut view, "score-export");
    assert!(!cx.did_prompt_for_new_path());
}
