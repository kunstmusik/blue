use super::{MachineParameter, Plot, ScoreLinePoint, ensure_points, insert_point, move_point};
use crate::{
    test_support::{SINE, open_score},
    workbench::Playback,
};
use blue_data::project::AutomationCurve;
use gpui_kit::{
    self as gpui, App, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
    component::dock::DockPlacement, px,
};

fn fixture() -> String {
    let voice = |start| {
        format!(
            r#"<soundObject type="Machine"><name>Same</name>
       <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
       <timeBehavior>2</timeBehavior><outputMode>AUDIO</outputMode>
       <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
         <instrumentText>kGain = &lt;gain&gt;
aTone poscil kGain * 0.1, 330
outs aTone, aTone</instrumentText>
         <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
           <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
             <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
           </bsbObject>
         </bsbObject></graphicInterface>
         <parameterList><parameter uniqueId="same" name="gain" min="0" max="1" value="0.25" automationEnabled="true">
           <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
         </parameter></parameterList>
       </instrument>
       <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
       <comment/></soundObject>"#
        )
    };
    let mut xml = SINE.to_owned();
    let start = xml
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let end = start + xml[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    xml.replace_range(start..end, &format!("{}{}", voice(0), voice(4)));
    xml
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let target = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(target.center(), Modifiers::default());
    view.run_until_parked();
}

fn press(view: &mut VisualTestContext, position: Point<Pixels>) {
    let modifiers = Modifiers::default();
    view.simulate_mouse_move(position, None, modifiers);
    view.simulate_mouse_down(position, MouseButton::Left, modifiers);
    view.run_until_parked();
}

fn release(view: &mut VisualTestContext, position: Point<Pixels>) {
    view.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn machine_envelope_drag_commits_once_and_keeps_the_other_placement(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, &fixture(), true);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("Machine project");
        };
        project.clone()
    });
    view.update(|window, cx| {
        window.activate_window();
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "machine-tab-automation");
    let pair = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        let groups = doc.keyed_score_timeline();
        let objects = &groups[0].layers[0].objects;
        let sounds = [0, 1].map(|index| {
            doc.machine_sound(&objects[index].key.to_opaque_id())
                .unwrap()
        });
        (doc.revision(), sounds)
    };
    let schedules = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        doc.to_realtime_engine_plan()
            .unwrap()
            .controls
            .into_iter()
            .filter_map(|control| control.automation.map(|automation| automation.points))
            .collect::<Vec<_>>()
    };
    let original = cx.read(pair);
    let start_schedules = cx.read(schedules);
    assert_eq!(start_schedules.len(), 2);
    let graph = view.debug_bounds("machine-automation-graph").unwrap();
    let plot = view.update(|window, _| Plot::new(graph, window).unwrap());
    let start = plot.area.center();
    let last = gpui::point(plot.area.right(), plot.area.top());
    let beyond_top = gpui::point(
        start.x + plot.area.size.width * 0.25,
        plot.area.top() - px(8.),
    );
    let mods = Modifiers::default();

    // An untouched endpoint is not a history entry.
    press(&mut view, last);
    release(&mut view, last);
    assert_eq!(cx.read(pair), original);

    press(&mut view, start);
    view.simulate_mouse_move(beyond_top, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(pair), original);
    view.simulate_keystrokes("escape");
    release(&mut view, beyond_top);
    assert_eq!(cx.read(pair), original);

    press(&mut view, start);
    view.simulate_mouse_move(
        gpui::point(start.x, start.y - px(18.)),
        MouseButton::Left,
        mods,
    );
    view.simulate_mouse_move(beyond_top, MouseButton::Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(pair), original);
    release(&mut view, beyond_top);

    let edited = cx.read(pair);
    assert_eq!(edited.0, original.0 + 1);
    let points = &edited.1[0].parameters[0].points;
    assert_eq!(points.len(), 3);
    assert!((points[1].x - 0.75).abs() < 0.00001);
    assert_eq!(points[1].y, 1.);
    assert_eq!(edited.1[1], original.1[1]);
    let updated_schedules = cx.read(schedules);
    assert_ne!(updated_schedules[0], start_schedules[0]);
    assert_eq!(updated_schedules[1], start_schedules[1]);
    assert!(
        updated_schedules[0]
            .iter()
            .any(|(time, value)| (*time - 1.5).abs() < 0.0001 && *value == 1.)
    );

    // Undo invalidates the in-flight gesture before its mouse-up arrives.
    press(&mut view, start);
    view.simulate_mouse_move(beyond_top, MouseButton::Left, mods);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    release(&mut view, beyond_top);
    assert_eq!(cx.read(pair).1, original.1);
    assert_eq!(cx.read(schedules), start_schedules);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(pair).1, edited.1);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = crate::project::ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let objects = &doc.keyed_score_timeline()[0].layers[0].objects;
    assert_eq!(
        doc.machine_sound(&objects[0].key.to_opaque_id()).unwrap(),
        edited.1[0]
    );
    assert_eq!(
        doc.machine_sound(&objects[1].key.to_opaque_id()).unwrap(),
        original.1[1]
    );
}

#[test]
fn envelope_edits_clamp_between_neighbors_and_sample_the_visible_curve() {
    let parameter = MachineParameter {
        id: "gain".into(),
        name: "Gain".into(),
        enabled: true,
        curve: "EXPONENTIAL".into(),
        resolution: "-1".into(),
        min: 0.,
        max: 1.,
        value: 0.25,
        points: Vec::new(),
        value_editable: true,
    };
    assert_eq!(
        ensure_points(&parameter, vec![]),
        [
            ScoreLinePoint { x: 0., y: 0.25 },
            ScoreLinePoint { x: 1., y: 0.25 }
        ]
    );
    let mut points = vec![
        ScoreLinePoint { x: 0., y: 0.01 },
        ScoreLinePoint { x: 0.7, y: 0.25 },
        ScoreLinePoint { x: 1., y: 1. },
    ];
    let curve = AutomationCurve::from_snapshot("EXPONENTIAL", "-1");
    let index = insert_point(
        &mut points,
        ScoreLinePoint { x: 0.35, y: 0. },
        Some(&curve),
        &parameter,
    );
    assert_eq!(index, 1);
    assert!((points[1].y - 0.05).abs() < 1e-12);
    move_point(&mut points, 1, ScoreLinePoint { x: 1., y: 0.5 });
    assert_eq!(points[1], ScoreLinePoint { x: 0.7, y: 0.5 });
    move_point(&mut points, 0, ScoreLinePoint { x: 1., y: 0.2 });
    assert_eq!(points[0], ScoreLinePoint { x: 0., y: 0.2 });
    move_point(&mut points, 3, ScoreLinePoint { x: 0., y: 0.8 });
    assert_eq!(points[3], ScoreLinePoint { x: 1., y: 0.8 });
}
