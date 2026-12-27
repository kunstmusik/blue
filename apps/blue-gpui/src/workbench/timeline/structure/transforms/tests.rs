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

fn scripted_group() -> String {
    let (top, _) = SINE.split_once("<score>").unwrap();
    format!(
        r#"{top}<score><soundObject type="blue.soundObject.PolyObject">
        <name>SoundObject Layer Group</name><timeBehavior>2</timeBehavior>
        <soundLayer name="Layer 1">
          <soundObject type="blue.soundObject.PolyObject">
            <name>Group</name><startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
            <timeBehavior>2</timeBehavior>
            <soundLayer name="Child">
              <soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="false">
                <name>Generator</name><startTime>1</startTime><subjectiveDuration>8</subjectiveDuration>
                <timeBehavior>2</timeBehavior><javaScriptCode>score = 'i1 0 3 440 0.2';</javaScriptCode>
              </soundObject>
            </soundLayer>
          </soundObject>
        </soundLayer></soundObject></score></blueData>"#
    )
}

#[gpui::test]
fn objective_duration_measures_a_granted_group_once_and_replays_without_grants(
    cx: &mut TestAppContext,
) {
    use blue_data::project::ScriptKind;

    let (dir, shell, project, mut view) = setup(cx, &scripted_group());
    view.update(|window, cx| {
        window.activate_window();
        project.update(cx, |project, cx| {
            // Save As revokes the old audio folder. Its retired token cannot
            // invalidate a later JavaScript-only measurement.
            assert!(project.command(
                crate::project::Command::SaveAs(&dir.path().join("measured.blue")),
                |_| {},
                window,
                cx,
            ));
            project.allow(ScriptKind::JavaScript, crate::project::Grant::Once);
            cx.notify();
        });
    });
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let target = super::selection::object_selection_target(&original[0]);
    select(&mut view, &timeline, vec![target]);
    open_menu(&mut view);
    assert!(cx.read(|cx| timeline.read(cx).objective_measurement.is_none()));
    click(&mut view, "score-set-objective-duration");
    let measured = cx.read(|cx| root_objects(&project, cx));
    assert_eq!(measured[0].duration_beats, 4.);
    assert_eq!(measured[0].key, original[0].key);
    assert_eq!(measured[0].layers, original[0].layers);
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            project.revoke(ScriptKind::JavaScript);
            cx.notify();
        });
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), measured);
}

#[gpui::test]
fn objective_duration_rejects_a_revoked_request_even_after_regrant(cx: &mut TestAppContext) {
    use crate::project::Grant;
    use blue_data::project::ScriptKind;

    let (_dir, shell, project, mut view) = setup(cx, &scripted_group());
    view.update(|window, cx| {
        window.activate_window();
        project.update(cx, |project, cx| {
            project.allow(ScriptKind::JavaScript, Grant::Once);
            cx.notify();
        });
    });
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let id = super::selection::object_selection_target(&original[0]);
    select(&mut view, &timeline, vec![id.clone()]);
    open_menu(&mut view);
    // Delay delivery until the UI has revoked and restored the same grant.
    view.update(|window, cx| {
        timeline.update(cx, |score, cx| {
            let captured = super::SelectionOwner {
                timeline: cx.weak_entity(),
                editor_revision: project.read(cx).editor_revision(),
                scope: score.structure_popup.as_ref().unwrap().scope.clone(),
                generation: score.structure_generation,
            };
            score.set_objective_duration(&captured, vec![id.clone()], true, window, cx);
            let old_generation = score.structure_generation;
            let first = score
                .objective_measurement
                .as_ref()
                .unwrap()
                .cancelled
                .clone();
            score.advance_structure_generation();
            assert!(first.load(std::sync::atomic::Ordering::Acquire));

            let second = super::SelectionOwner {
                generation: score.structure_generation,
                ..captured
            };
            score.set_objective_duration(&second, vec![id], true, window, cx);
            assert!(!score.cancel_objective_measurement(old_generation));
            assert!(score.objective_measurement.is_some());
        });
        project.update(cx, |project, cx| {
            project.revoke(ScriptKind::JavaScript);
            project.allow(ScriptKind::JavaScript, Grant::Once);
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).objective_measurement.is_none()));
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn objective_duration_never_grants_a_missing_runtime(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &scripted_group());
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let target = super::selection::object_selection_target(&original[0]);
    select(&mut view, &timeline, vec![target]);
    open_menu(&mut view);
    click(&mut view, "score-set-objective-duration");
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).javascript_enabled()));
    let (_, detail) = view.pending_prompt().expect("explain the refused edit");
    assert!(detail.contains("Cannot measure"), "{detail}");
}

#[gpui::test]
fn objective_duration_reports_a_failed_worker_without_publishing_source(cx: &mut TestAppContext) {
    let source = scripted_group().replace("score = 'i1 0 3 440 0.2';", "throw 'private source';");
    let (_dir, shell, project, mut view) = setup(cx, &source);
    view.update(|window, cx| {
        window.activate_window();
        project.update(cx, |project, cx| {
            project.allow(
                blue_data::project::ScriptKind::JavaScript,
                crate::project::Grant::Once,
            );
            cx.notify();
        });
    });
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let original = cx.read(|cx| root_objects(&project, cx));
    let id = super::selection::object_selection_target(&original[0]);
    select(&mut view, &timeline, vec![id]);
    open_menu(&mut view);
    click(&mut view, "score-set-objective-duration");
    let (warning, detail) = view.pending_prompt().expect("explain generation failure");
    assert_eq!(warning, "Cannot measure the selected SoundObjects");
    assert!(!detail.contains("private source"));
    assert!(cx.read(|cx| timeline.read(cx).objective_measurement.is_none()));
    assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn objective_duration_retires_when_the_user_moves_on(cx: &mut TestAppContext) {
    use blue_data::project::{ProjectCodeField, ScriptKind};
    enum Interrupt {
        Escape,
        Selection,
        Draft,
        Frame,
        Mixer,
    }
    for interrupt in [
        Interrupt::Escape,
        Interrupt::Selection,
        Interrupt::Draft,
        Interrupt::Frame,
        Interrupt::Mixer,
    ] {
        let (_dir, shell, project, mut view) = setup(cx, &scripted_group());
        view.update(|window, cx| {
            window.activate_window();
            project.update(cx, |project, cx| {
                project.allow(ScriptKind::JavaScript, crate::project::Grant::Once);
                cx.notify();
            });
        });
        let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
        let original = cx.read(|cx| root_objects(&project, cx));
        let id = super::selection::object_selection_target(&original[0]);
        select(&mut view, &timeline, vec![id.clone()]);
        if matches!(interrupt, Interrupt::Mixer) {
            view.dispatch_action(crate::ShowMixer);
            view.run_until_parked();
        }
        open_menu(&mut view);
        // Submit and interrupt before the executor can publish a completed reply.
        let cancelled = view.update(|window, cx| {
            let token = timeline.update(cx, |score, cx| {
                let owner = super::SelectionOwner {
                    timeline: cx.weak_entity(),
                    editor_revision: project.read(cx).editor_revision(),
                    scope: score.structure_popup.as_ref().unwrap().scope.clone(),
                    generation: score.structure_generation,
                };
                score.set_objective_duration(&owner, vec![id], true, window, cx);
                score
                    .objective_measurement
                    .as_ref()
                    .unwrap()
                    .cancelled
                    .clone()
            });
            match interrupt {
                Interrupt::Escape => {
                    window.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
                }
                Interrupt::Selection => timeline.update(cx, |_, cx| cx.emit(SelectScores(vec![]))),
                Interrupt::Frame => {
                    timeline.update(cx, |score, cx| score.structure_host_changed(None, cx))
                }
                Interrupt::Mixer => {
                    let mixer = shell.read(cx).mixer.clone().unwrap();
                    mixer.update(cx, |panel, cx| panel.test_start_render_time(window, cx));
                }
                Interrupt::Draft => {
                    let editor = project
                        .read(cx)
                        .project_code_editor(ProjectCodeField::Tables)
                        .unwrap()
                        .clone();
                    editor.update(cx, |input, cx| {
                        input.set_value("; keep this draft", window, cx)
                    });
                }
            }
            token
        });
        if matches!(interrupt, Interrupt::Mixer) {
            assert!(cx.read(|cx| shell.read(cx).mixer_editing(cx)));
            assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
            view.simulate_keystrokes("escape");
            view.run_until_parked();
            assert!(!cx.read(|cx| shell.read(cx).mixer_editing(cx)));
        }
        view.run_until_parked();
        assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
        assert!(cx.read(|cx| timeline.read(cx).objective_measurement.is_none()));
        assert_eq!(cx.read(|cx| root_objects(&project, cx)), original);
        assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
        match interrupt {
            Interrupt::Selection => {
                assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()))
            }
            Interrupt::Draft => assert!(cx.read(|cx| project.read(cx).pending(cx))),
            Interrupt::Escape | Interrupt::Frame | Interrupt::Mixer => {}
        }
    }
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
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    open_menu(&mut view);
    click(&mut view, "score-export");
    assert!(cx.did_prompt_for_new_path());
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
            "<meter><numBeats>7</numBeats><beatLength>8</beatLength></meter></measureMeterPair></meterMap></timeContext>"),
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
    select(&mut view, &timeline, vec![id.clone()]);
    open_menu(&mut view);
    click(&mut view, "score-export");
    assert!(!cx.did_prompt_for_new_path());
    let (title, detail) = cx.pending_prompt().unwrap();
    assert_eq!(title, "Cannot export SoundObject");
    assert!(detail.contains("startTime"), "{detail}");
    assert!(detail.contains("beat exceeds active meter"), "{detail}");
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        vec![id]
    );
    cx.simulate_prompt_answer("OK");
}

#[gpui::test]
fn copied_track_audio_replaces_only_the_captured_target_and_buffer(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, INTERLEAVED);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let row = |cx: &App| timeline.read(cx).groups[0].layers[0].clone();
    let original = cx.read(row);
    let other = "timeline-clip-0-0-1";
    click(&mut view, CLIP);
    open_menu_at(&mut view, CLIP);
    click(&mut view, "score-copy");
    click(&mut view, other);
    open_menu_at(&mut view, other);
    assert!(view.debug_bounds("score-replace-with-buffer").is_some());
    view.update(|_, cx| crate::workbench::library_transfer::clear(cx));
    click(&mut view, "score-replace-with-buffer");
    assert_eq!(cx.read(row).clips, original.clips);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    click(&mut view, CLIP);
    open_menu_at(&mut view, CLIP);
    click(&mut view, "score-copy");
    click(&mut view, other);
    open_menu_at(&mut view, other);
    click(&mut view, "score-replace-with-buffer");
    let edited = cx.read(row);
    assert_eq!(edited.objects, original.objects);
    assert_eq!(edited.clips[0], original.clips[0]);
    assert_ne!(edited.clips[1].key, original.clips[1].key);
    assert_eq!(edited.clips[1].start_beat, original.clips[1].start_beat);
    let inspected = |cx: &App| project.read(cx).selected_track_clip().map(str::to_owned);
    assert_eq!(cx.read(inspected), Some(edited.clips[1].key.to_opaque_id()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(row).clips, original.clips);
    assert_eq!(
        cx.read(inspected),
        Some(original.clips[1].key.to_opaque_id())
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(row).clips, edited.clips);
    assert_eq!(cx.read(inspected), Some(edited.clips[1].key.to_opaque_id()));
}

#[gpui::test]
fn copied_track_audio_rejects_foreign_or_retargeted_clip_menus(cx: &mut TestAppContext) {
    use crate::{project::Target, workbench::library_transfer};
    let (_dir, shell, project, mut view) = setup(cx, INTERLEAVED);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let clips = |cx: &App| timeline.read(cx).groups[0].layers[0].clips.clone();
    let original = cx.read(clips);
    let other = "timeline-clip-0-0-1";
    click(&mut view, CLIP);
    open_menu_at(&mut view, CLIP);
    click(&mut view, "score-copy");
    let mut copy = cx.read(library_transfer::clip).unwrap();
    click(&mut view, other);
    open_menu_at(&mut view, other);
    view.update(|window, cx| {
        project.update(cx, |p, cx| {
            p.accept_selection(
                &Target::TrackClip(original[0].key.to_opaque_id()),
                window,
                cx,
            )
        })
    });
    view.run_until_parked();
    if view.debug_bounds("score-replace-with-buffer").is_some() {
        click(&mut view, "score-replace-with-buffer");
    }
    assert_eq!(cx.read(clips), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    copy.document.push_str("-another-project");
    view.update(|_, cx| library_transfer::copy_clip(copy, None, cx));
    click(&mut view, other);
    open_menu_at(&mut view, other);
    assert!(view.debug_bounds("score-copy").is_some());
    assert!(view.debug_bounds("score-replace-with-buffer").is_none());
}

#[gpui::test]
fn export_blocks_a_valid_but_shifted_bar_before_the_picker(cx: &mut TestAppContext) {
    let xml = SINE
        .replacen(
            "<score>",
            concat!(
                "<score><timeContext><meterMap><measureMeterPair><measureNumber>1</measureNumber>",
                "<meter><numBeats>3</numBeats><beatLength>4</beatLength></meter>",
                "</measureMeterPair></meterMap></timeContext>"
            ),
            1,
        )
        .replacen(
            "<startTime type=\"BEATS\">\n            <csoundBeats>0</csoundBeats>\n          </startTime>",
            "<startTime type=\"BBT\"><bar>2</bar><beat>1</beat><ticks>0</ticks></startTime>",
            1,
        );
    let (dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let id =
        cx.read(|cx| super::selection::object_selection_target(&root_objects(&project, cx)[0]));
    select(&mut view, &timeline, vec![id.clone()]);
    open_menu(&mut view);
    click(&mut view, "score-export");
    assert!(!cx.did_prompt_for_new_path());
    let (title, detail) = cx.pending_prompt().unwrap();
    assert_eq!(title, "Cannot export SoundObject");
    assert!(detail.contains("4/4"), "{detail}");
    assert!(detail.contains("beat units"), "{detail}");
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        vec![id]
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        xml
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    cx.simulate_prompt_answer("OK");
}

const INTERLEAVED: &str =
    include_str!("../../../../../../../rust/fixtures/mixer-track-audio-interleaved.blue");
const CLIP: &str = "timeline-clip-0-0-0";

#[gpui::test]
fn interleaved_track_arrangement_from_clip_and_object_shares_selection_and_history(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx, INTERLEAVED);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    // Settle the startup picker before using Save. Arranging clips
    // requires no grant to read the source recordings.
    if let Some((message, _)) = view.pending_prompt() {
        assert!(message.contains("local audio"), "{message}");
        view.simulate_prompt_answer("Cancel");
        view.run_until_parked();
    }
    assert!(!cx.read(|cx| shell.read(cx).picking));
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let layer = |cx: &App| timeline.read(cx).groups[0].layers[0].clone();
    let original = cx.read(layer);
    let clip = original.clips[0].key.to_opaque_id();
    let phrase = super::selection::object_selection_target(&original.objects[0]);
    let ids = [clip.clone(), phrase.clone()];
    let selected = |cx: &App| project.read(cx).score_selection().to_vec();
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };

    click(&mut view, FIRST);
    assert_eq!(cx.read(selected), std::slice::from_ref(&phrase));
    let at = view.debug_bounds(CLIP).unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Left, shift);
    view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(selected), ids);
    open_menu_at(&mut view, CLIP);
    for selector in [
        "score-relink-audio",
        "score-copy",
        "score-set-objective-duration",
        "score-replace-with-buffer",
        "score-convert-polyobject",
        "score-export",
    ] {
        assert!(view.debug_bounds(selector).is_none(), "{selector}");
    }
    click(&mut view, "score-follow-leader");
    let moved = cx.read(layer);
    assert_eq!(moved.objects[0].start_beat, 3.);
    assert_eq!(moved.clips, original.clips);
    assert_eq!(cx.read(selected), ids);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer), original);

    // Object-side invocation must keep the clip in the minimum and the edit.
    open_menu(&mut view);
    click(&mut view, "score-shift");
    replace_field(&mut view, SHIFT, "-3");
    click(&mut view, "score-shift-ok");
    assert!(view.debug_bounds("score-shift-error").is_some());
    click(&mut view, "score-shift-cancel");
    assert_eq!(cx.read(layer), original);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_some()));

    open_menu(&mut view);
    click(&mut view, "score-shift");
    replace_field(&mut view, SHIFT, "1");
    select(&mut view, &timeline, vec![phrase.clone()]);
    select(&mut view, &timeline, ids.to_vec());
    click(&mut view, "score-shift-ok");
    assert_eq!(cx.read(layer), original);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer), moved);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    assert!(cx.read(dirty));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));

    open_menu(&mut view);
    click(&mut view, "score-reverse");
    let reversed = cx.read(layer);
    assert_eq!(reversed.clips[0].start_beat, Some(3.));
    assert_eq!(reversed.objects[0].start_beat, 2.);
    assert_eq!(reversed.clips[0].key, original.clips[0].key);
    assert_eq!(reversed.objects[0].key, original.objects[0].key);
    assert_eq!(cx.read(selected), ids);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer), moved);
    assert!(!cx.read(dirty));
    open_menu_at(&mut view, CLIP);
    click(&mut view, "score-shift");
    replace_field(&mut view, SHIFT, "1");
    click(&mut view, "score-shift-ok");
    let branch = cx.read(layer);
    assert_eq!(branch.objects[0].start_beat, 4.);
    assert_eq!(branch.clips[0].start_beat, Some(3.));
    assert!(cx.read(dirty));
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(layer), moved);
    assert!(!cx.read(dirty));
}

#[gpui::test]
fn track_clip_inspector_additive_selection_and_marquee_are_arrangement_only(
    cx: &mut TestAppContext,
) {
    use gpui::{MouseButton::Left, point, px};
    let (_dir, shell, project, mut view) = setup(cx, INTERLEAVED);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let row = cx.read(|cx| timeline.read(cx).groups[0].layers[0].clone());
    let clip = row.clips[0].key.to_opaque_id();
    let phrase = super::selection::object_selection_target(&row.objects[0]);
    let selected = |cx: &App| project.read(cx).score_selection().to_vec();
    click(&mut view, CLIP);
    assert!(cx.read(selected).is_empty());
    assert_eq!(
        cx.read(|cx| project.read(cx).selected_track_clip().map(str::to_owned)),
        Some(clip.clone())
    );
    open_menu_at(&mut view, CLIP);
    assert!(view.debug_bounds("score-copy").is_some());
    assert!(view.debug_bounds("score-relink-audio").is_some());
    assert!(view.debug_bounds("score-reverse").is_none());
    click(&mut view, "score-shift");
    replace_field(&mut view, SHIFT, "1");
    click(&mut view, "score-shift-ok");
    let moved = cx.read(|cx| timeline.read(cx).groups[0].layers[0].clone());
    assert_eq!(moved.clips[0].start_beat, Some(3.));
    assert_eq!(moved.objects, row.objects);
    assert_eq!(
        cx.read(|cx| project.read(cx).selected_track_clip().map(str::to_owned)),
        Some(clip.clone())
    );

    let check_inspector = |cx: &App| {
        let editor = project.read(cx);
        assert_eq!(editor.selected_track_clip(), Some(clip.as_str()));
        assert!(editor.score_selection().is_empty());
        timeline.read(cx).groups[0].layers[0].clone()
    };
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(check_inspector), row);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(check_inspector), moved);

    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    let at = view.debug_bounds(FIRST).unwrap().center();
    view.simulate_click(at, shift);
    view.run_until_parked();
    assert_eq!(cx.read(selected), [phrase.clone(), clip.clone()]);
    let audio = view.debug_bounds(CLIP).unwrap().center();
    let generation = cx.read(crate::workbench::library_transfer::generation);
    view.simulate_mouse_move(audio, None, shift);
    view.simulate_mouse_down(audio, Left, shift);
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).audio_gesture.is_some()));
    crate::workbench::timeline::tests::marker_project_key(&mut view, "c");
    assert_eq!(
        cx.read(crate::workbench::library_transfer::generation),
        generation
    );
    assert!(!cx.read(|cx| project.read(cx).has_score_clipboard()));
    view.simulate_mouse_up(audio, Left, shift);
    view.run_until_parked();
    assert_eq!(cx.read(selected), std::slice::from_ref(&phrase));

    view.update(|window, cx| {
        assert!(timeline.read(cx).surface_focus().is_focused(window));
    });
    crate::workbench::timeline::tests::marker_project_key(&mut view, "c");
    cx.read(|cx| {
        let editor = project.read(cx);
        let document = editor.history().unwrap().document();
        let expected = document
            .copy_score_selection(std::slice::from_ref(&phrase))
            .unwrap();
        assert_eq!(editor.score_clipboard(), Some(&expected));
    });

    let from = point(
        view.debug_bounds(CLIP).unwrap().left() - px(12.),
        audio.y - px(5.),
    );
    let to = point(
        view.debug_bounds(FIRST).unwrap().right() + px(12.),
        at.y + px(5.),
    );
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    view.simulate_mouse_up(to, Left, mods);
    view.run_until_parked();
    let group = cx.read(selected);
    assert_eq!(group.len(), 2);
    assert!(group.contains(&clip) && group.contains(&phrase));

    // The marquee adds waveforms to hit testing, not to phrase movement.
    let end = at + point(px(76.), px(0.));
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| timeline.read(cx).groups[0].layers[0].clone()),
        moved
    );
    assert_eq!(cx.read(selected), group);
}

#[gpui::test]
fn shifting_another_clip_restores_the_inspector_and_rejects_stale_presses(cx: &mut TestAppContext) {
    use crate::project::Target;
    let (_dir, shell, project, mut view) = setup(cx, INTERLEAVED);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let clips = |cx: &App| timeline.read(cx).groups[0].layers[0].clips.clone();
    let initial = cx.read(clips);
    let a = initial[0].key.to_opaque_id();
    let b = initial[1].key.to_opaque_id();
    let inspector = |cx: &App| project.read(cx).selected_track_clip().map(str::to_owned);
    click(&mut view, CLIP);
    assert_eq!(cx.read(inspector).as_ref(), Some(&a));
    open_menu_at(&mut view, "timeline-clip-0-0-1");
    click(&mut view, "score-shift");
    replace_field(&mut view, SHIFT, "1");
    click(&mut view, "score-shift-ok");
    let shifted = cx.read(clips);
    assert_eq!(shifted[0], initial[0]);
    assert_eq!(
        shifted[1].start_beat,
        Some(initial[1].start_beat.unwrap() + 1.)
    );
    assert_eq!(cx.read(inspector).as_ref(), Some(&b));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clips), initial);
    assert_eq!(cx.read(inspector).as_ref(), Some(&a));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(clips), shifted);
    assert_eq!(cx.read(inspector).as_ref(), Some(&b));
    for (id, next) in [(FIRST, &a), ("timeline-clip-0-0-1", &b)] {
        let pos = view.debug_bounds(id).unwrap().center();
        let mods = Modifiers {
            shift: true,
            ..Default::default()
        };
        view.simulate_mouse_move(pos, None, mods);
        view.simulate_mouse_down(pos, MouseButton::Left, mods);
        view.run_until_parked();
        view.update(|window, cx| {
            project.update(cx, |project, cx| {
                project.accept_selection(&Target::TrackClip(next.clone()), window, cx)
            })
        });
        view.run_until_parked();
        view.simulate_mouse_up(pos, MouseButton::Left, mods);
        view.run_until_parked();
        assert_eq!(cx.read(inspector).as_ref(), Some(next));
        assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));
    }
}

#[gpui::test]
fn track_arrangement_never_subsets_cross_canvas_or_partial_selections(cx: &mut TestAppContext) {
    let xml = INTERLEAVED.replace("</trackLayerGroup>", concat!(
        r#"</trackLayerGroup><soundObject type="blue.soundObject.PolyObject"><name>SoundObject Layer Group</name>"#,
        r#"<soundLayer name="Notes"><soundObject type="blue.soundObject.GenericScore">"#,
        "<name>First</name><startTime>1</startTime><subjectiveDuration>1</subjectiveDuration>",
        "<score>i1 0 1</score></soundObject></soundLayer></soundObject>"
    ));
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let (clip, phrase, other) = cx.read(|cx| {
        let groups = &timeline.read(cx).groups;
        let track = &groups[0].layers[0];
        (
            track.clips[0].key.to_opaque_id(),
            super::selection::object_selection_target(&track.objects[0]),
            super::selection::object_selection_target(&groups[1].layers[0].objects[0]),
        )
    });
    for ids in [
        vec![clip.clone(), other.clone()],
        vec![phrase.clone(), other],
    ] {
        select(&mut view, &timeline, ids.clone());
        assert_eq!(
            cx.read(|cx| project.read(cx).score_selection().to_vec()),
            ids
        );
        open_menu_at(&mut view, "timeline-block-1-0-0");
        for action in ["score-shift", "score-follow-leader", "score-reverse"] {
            assert!(view.debug_bounds(action).is_none(), "{action}");
        }
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
    cx.read(|cx| {
        let timeline = timeline.read(cx);
        for ids in [vec![clip.clone(), clip], vec![phrase, "clip:stale".into()]] {
            assert!(timeline.selection_transforms(&ids, None, cx).is_none());
        }
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}
