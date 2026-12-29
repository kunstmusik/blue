use super::{
    MachineParameter, PAINTED, Plot, ScoreLinePoint, background, ensure_points, insert_point,
    move_point,
};
use crate::{
    test_support::{SINE, open_score},
    workbench::Playback,
};
use blue_data::{
    project::{AutomationCurve, ProjectDocument, ProjectOperation, ScoreTimingEdit},
    time::{Curve, TempoPoint},
};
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

fn cx_project(
    shell: &gpui::Entity<crate::workbench::Workbench>,
    view: &mut VisualTestContext,
) -> gpui::Entity<crate::project::ProjectEditor> {
    view.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("Machine project");
        };
        project.clone()
    })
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

#[gpui::test]
fn machine_cursor_follows_only_the_placement_playback_is_inside(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, cx| {
        window.activate_window();
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    let player = view.update(|_, cx| shell.read(cx).player.clone());
    let at = |view: &mut VisualTestContext, seconds| {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_pass(seconds);
                cx.notify();
            })
        });
        view.run_until_parked();
        view.debug_bounds("machine-automation-cursor")
    };
    for (block, inside, phase, outside) in [
        ("timeline-block-0-0-0", 0.5, 0.25, 3.),
        ("timeline-block-0-0-1", 5.5, 0.75, 1.),
    ] {
        click(&mut view, block);
        click(&mut view, "machine-tab-automation");
        let graph = view.debug_bounds("machine-automation-graph").unwrap();
        let plot = view.update(|window, _| Plot::new(graph, window).unwrap());
        let line = at(&mut view, inside).expect("cursor");
        let expected = plot.area.left() + plot.area.size.width * phase;
        assert!((line.left() - expected).abs() <= px(1.), "{line:?}");
        // It spans the plot and leaves the ruler clear, as in Electron.
        assert!((line.top() - plot.area.top()).abs() <= px(1.));
        assert!((line.bottom() - plot.area.bottom()).abs() <= px(1.));
        assert_eq!(at(&mut view, outside), None, "{block}");
    }
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.stop();
            player.set_test_elapsed(Some(5.5));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(view.debug_bounds("machine-automation-cursor"), None);
}

#[gpui::test]
fn a_pass_keeps_the_start_and_tempo_that_it_was_compiled_with(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, cx| {
        window.activate_window();
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    let player = view.update(|_, cx| shell.read(cx).player.clone());
    let project = cx_project(&shell, &mut view);
    let document = |view: &mut VisualTestContext| {
        view.update(|_, cx| project.read(cx).history().unwrap().document().clone())
    };
    // The pass runs from beat 0 at 60 and has sounded half a second.
    let compiled = document(&mut view);
    let _performance = view.update(|_, cx| {
        player.update(cx, |player, cx| {
            let kind = crate::engine::TestPerformance::Ordinary;
            let performance = player.install_test_performance(kind, &compiled, dir.path());
            player.set_test_elapsed(Some(0.5));
            cx.notify();
            performance
        })
    });
    click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "machine-tab-automation");
    let cursor = |view: &mut VisualTestContext| {
        view.run_until_parked();
        view.debug_bounds("machine-automation-cursor")
            .expect("cursor")
    };
    let before = cursor(&mut view);

    for tempo in [false, true] {
        let now = document(&mut view);
        let operation = if tempo {
            let points = vec![TempoPoint {
                beat: 0.,
                bpm: 240.,
                curve: Curve::Constant,
            }];
            let edit = ScoreTimingEdit::ReplaceTempo { points };
            ProjectOperation::ScoreTiming(now.score_timing_patch(edit))
        } else {
            let mut patch = now.transport().unwrap().patch;
            patch.range.start = 1.;
            ProjectOperation::Transport(patch)
        };
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.script_edit(operation, window, cx));
            });
        });
        assert_eq!(cursor(&mut view), before, "tempo {tempo}");
    }

    // A value set now is recorded where the pass is, a quarter of the way in.
    let points = |document: ProjectDocument| {
        let groups = document.keyed_score_timeline();
        let key = groups[0].layers[0].objects[0].key.to_opaque_id();
        document.machine_sound(&key).unwrap().parameters[0]
            .points
            .clone()
    };
    click(&mut view, "machine-tab-interface");
    click(&mut view, "bsb-edit-mode");
    click(&mut view, "bsb-stop-0");
    let recorded = points(document(&mut view));
    assert!(
        recorded.iter().any(|p| (p.x - 0.25).abs() < 1e-6),
        "{recorded:?}"
    );
}

#[gpui::test]
fn a_cursor_drawn_while_paused_is_removed_on_stop(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, cx| {
        window.activate_window();
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    let player = view.update(|_, cx| shell.read(cx).player.clone());
    // The pass holds still before any graph is on screen.
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_test_pass(5.5);
            cx.notify();
        })
    });
    view.run_until_parked();
    // Opening the graph, or choosing another Machine, draws the line without
    // any word from the player.
    for (block, tab) in [
        ("timeline-block-0-0-0", false),
        ("timeline-block-0-0-1", true),
    ] {
        click(&mut view, block);
        click(&mut view, "machine-tab-automation");
        assert_eq!(
            view.debug_bounds("machine-automation-cursor").is_some(),
            tab
        );
    }
    // The editor asks to be drawn again itself. Nothing else need redraw it.
    let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
    let _watch = view.update(|_, cx| {
        let editor = shell.read(cx).score_panel().unwrap().sound_object.clone();
        let redraws = redraws.clone();
        cx.observe(&editor, move |_, _| redraws.set(redraws.get() + 1))
    });
    view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.stop();
            cx.notify();
        })
    });
    view.run_until_parked();
    assert!(redraws.get() > 0, "the drawn line was left to chance");
    assert_eq!(view.debug_bounds("machine-automation-cursor"), None);
}

#[test]
fn other_enabled_lines_sit_behind_in_name_order_with_darkened_colors() {
    let parameter = |id: &str, name: &str, enabled| MachineParameter {
        id: id.into(),
        name: name.into(),
        value: 0.5,
        min: 0.,
        max: 1.,
        enabled,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: vec![
            ScoreLinePoint { x: 0., y: 0. },
            ScoreLinePoint { x: 1., y: 1. },
        ],
        value_editable: false,
    };
    let parameters = [
        parameter("z", "tone", true),
        parameter("a", "Attack", true),
        parameter("b", "muted", false),
        parameter("c", "level", true),
    ];
    let drawn = |selected| {
        background(&parameters, selected)
            .into_iter()
            .map(|(parameter, color)| (parameter.id.as_str(), color))
            .collect::<Vec<_>>()
    };
    // Java's first three colors, at seven tenths.
    assert_eq!(drawn("c"), [("a", 0x169a00), ("z", 0xb27300)]);
    assert_eq!(drawn("a"), [("c", 0x0000b2), ("z", 0xb27300)]);
}

#[gpui::test]
fn a_machine_knob_drag_previews_every_channel_of_its_placement_only(cx: &mut TestAppContext) {
    let xml = fixture().replace("automationEnabled=\"true\"", "automationEnabled=\"false\"");
    // Perform rather than lay out the interface.
    let xml = xml.replace(
        "<graphicInterface>",
        "<graphicInterface editEnabled=\"false\">",
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.update(|window, cx| {
        window.activate_window();
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(480.), window, cx)
        });
    });
    view.run_until_parked();
    let player = view.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("Machine project");
        };
        let project = project.clone();
        player.update(cx, |player, cx| {
            player.enable_preview_test(project.read(cx).history().unwrap().document())
        });
        player
    });
    click(&mut view, "timeline-block-0-0-1");
    let interface = view.debug_bounds("bsb-performance").unwrap();
    let zoom = view.update(|window, _| crate::style::scale(window.rem_size()));
    let at = interface.origin + gpui::point(px(60. * zoom), px(8. * zoom));
    press(&mut view, at);
    let previewed = view.update(|_, cx| player.read(cx).preview_values());
    assert_eq!(previewed.len(), 1, "{previewed:?}");
    assert_ne!(previewed[0].2, 0.25);
    release(&mut view, at);
    assert!(
        view.update(|_, cx| player.read(cx).preview_values())
            .is_empty()
    );
    // The second placement's channel, not the first's.
    let committed = view.update(|_, cx| player.read(cx).take_committed_values());
    assert_eq!(
        committed,
        Some(vec![vec![("private:1".into(), previewed[0].2)]])
    );
}

#[gpui::test]
fn a_line_drawn_behind_takes_no_pointer_input(cx: &mut TestAppContext) {
    let xml = fixture()
        .replace(
            "</bsbObject>\n         </bsbObject></graphicInterface>",
            "</bsbObject>\n           <bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBHSlider\" uniqueId=\"other\">\
             <objectName>tone</objectName><automationAllowed>true</automationAllowed><value>0.75</value>\
             </bsbObject></bsbObject></graphicInterface>",
        )
        .replace(
            "</parameterList>",
            "<parameter uniqueId=\"behind\" name=\"tone\" min=\"0\" max=\"1\" value=\"0.75\" automationEnabled=\"true\">\
             <line min=\"0\" max=\"1\" version=\"2\"><linePoint x=\"0\" y=\"0.75\"/><linePoint x=\"0.5\" y=\"0.75\"/>\
             <linePoint x=\"1\" y=\"0.75\"/></line></parameter></parameterList>",
        );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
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
    let lines = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("Machine project");
            };
            let doc = project.read(cx).history().unwrap().document();
            let target = doc.keyed_score_timeline()[0].layers[0].objects[0]
                .key
                .to_opaque_id();
            doc.machine_sound(&target).unwrap().parameters
        })
    };
    let original = lines(&mut view);
    assert_eq!(original.len(), 2);
    let graph = view.debug_bounds("machine-automation-graph").unwrap();
    let plot = view.update(|window, _| Plot::new(graph, window).unwrap());
    // The middle point of the line behind, which the selected line passes under.
    // It is on screen under the pointer.
    assert_eq!(
        PAINTED.with_borrow(|lines| lines.last().cloned()),
        Some("behind".into())
    );
    let at = plot.position(&original[1], &original[1].points[1]);
    press(&mut view, at);
    release(&mut view, at);
    let edited = lines(&mut view);
    assert_eq!(edited[0].points.len(), 3);
    assert_eq!(edited[1], original[1]);
}
