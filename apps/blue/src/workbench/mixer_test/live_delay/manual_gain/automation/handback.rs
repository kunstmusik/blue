use super::*;

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_point_playback_hands_back_the_authored_amount(cx: &mut TestAppContext) {
    handback_playback(cx, FollowUp::ReplayRemoval);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn released_inserted_gain_follows_committed_knob_history_and_reassignment(cx: &mut TestAppContext) {
    handback_playback(cx, FollowUp::EditAmount);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn released_inserted_gain_previews_cancels_and_commits_without_a_bounce(cx: &mut TestAppContext) {
    handback_playback(cx, FollowUp::DragAmount);
}

enum FollowUp {
    ReplayRemoval,
    EditAmount,
    DragAmount,
}

fn handback_playback(cx: &mut TestAppContext, follow_up: FollowUp) {
    const EDITED: f64 = 0.5;
    const FIXED: f64 = 0.75;
    const LINE_START: f64 = 0.125;
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, POST);
    // Keep the entire rising line below the authored amount and unity.
    let gain = automated_gain().replace(r#"x="0" y="0.75""#, r#"x="0" y="0.125""#);
    let base = seed_gain(&mut view, &project, &gain);
    let path = dir.path().join("gain-handback.pcm");
    let pass = Performance::start(&shell, &mut view, &path);
    insertion::command(&mut view, POST, "mixer-paste");
    let admitted = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    let mut windows = vec![adopted_curve(admitted, Some(LINE_START))];

    let owner = mixer(cx, &project).channels[1].post[0].id.clone();
    let (layer, id) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let snapshot = doc.automation_snapshot();
        let parameter = snapshot
            .parameters
            .iter()
            .find(|p| p.owner == owner)
            .unwrap();
        (snapshot.layers[0].id.clone(), parameter.id.clone())
    });
    let edit = |view: &mut VisualTestContext, edit| {
        apply_typed(view, &shell, &project, |doc| {
            ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit))
        });
    };
    let mut revision = base + 1;
    let mut check = |view: &mut VisualTestContext, stage, amount: Option<f64>, position, label| {
        revision += 1;
        let assigned = amount.is_none();
        assert_history(cx, &project, true, Some(label));
        let plan = cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            let pos = history.position();
            assert_eq!(pos.revision, revision, "{stage}");
            assert_eq!((pos.cursor, pos.len), position, "{stage}");
            history.document().to_realtime_engine_plan().unwrap()
        });
        let control = plan
            .controls
            .iter()
            .find(|c| c.owner == owner && c.parameter_id == id)
            .unwrap();
        assert_eq!(control.manual_locked, assigned, "{stage}");
        if let Some(expected) = amount {
            assert!(control.automation.is_none());
            assert_eq!(control.value, expected, "{stage}");
        } else {
            assert_eq!(
                control.automation.as_ref().unwrap().points,
                [(0., LINE_START), (4., 0.25)]
            );
        }

        // Never acquire a second preview while testing a real gesture.
        // A reassigned line must reject the current owner at the current revision.
        let (_, end, _) = sample_window(&pass, view, stage, [amount.unwrap_or(LINE_START); 2]);
        if assigned {
            view.update(|_, cx| {
                let target = (owner.clone(), id.clone(), 0.375);
                assert!(
                    pass.player
                        .read(cx)
                        .preview(&plan.document, plan.revision, vec![target])
                        .is_none(),
                    "{stage}"
                );
            });
        }
        CurveWindow {
            stage,
            frames: end - RATE / 10..end,
            initial: assigned.then_some(LINE_START),
            scale: amount.unwrap_or(1.),
        }
    };

    let assign = |view: &mut VisualTestContext| {
        edit(
            view,
            AutomationEdit::Assign {
                owner: owner.clone(),
                id: id.clone(),
                enable: true,
            },
        );
    };
    let assignment = "Assign Automation";
    let removal = "Remove Automation";
    assign(&mut view);
    windows.push(check(&mut view, "Assign", None, (2, 2), assignment));
    edit(
        &mut view,
        AutomationEdit::Remove {
            owner: owner.clone(),
            id: id.clone(),
        },
    );
    windows.push(check(&mut view, "Remove", Some(FIXED), (3, 3), removal));
    match follow_up {
        FollowUp::ReplayRemoval => {
            project_key(&mut view, "z");
            windows.push(check(&mut view, "Undo", None, (2, 3), assignment));
            project_key(&mut view, "shift-z");
            windows.push(check(&mut view, "Redo", Some(FIXED), (3, 3), removal));
        }
        FollowUp::EditAmount | FollowUp::DragAmount => {
            let mut child = open_knob(cx, &shell, &mut view, FIRST, &owner);
            let top = windows::dial_top(&mut child);
            let dragging = matches!(follow_up, FollowUp::DragAmount);
            if dragging {
                let mut listen = |child: &mut VisualTestContext, stage, scale| {
                    // Neither a held preview nor a cancelled release publishes an edit.
                    let (_, end, _) = sample_window(&pass, child, stage, [scale; 2]);
                    assert_history(cx, &project, true, Some(removal));
                    cx.read(|cx| {
                        let history = project.read(cx).history().unwrap();
                        let pos = history.position();
                        assert_eq!(
                            (pos.revision, pos.cursor, pos.len),
                            (base + 3, 3, 3),
                            "{stage}"
                        );
                        let plan = history.document().to_realtime_engine_plan().unwrap();
                        let gain = plan
                            .controls
                            .iter()
                            .find(|c| c.owner == owner && c.parameter_id == id)
                            .unwrap();
                        assert_eq!(gain.value, FIXED, "{stage}");
                        assert!(!gain.manual_locked && gain.automation.is_none(), "{stage}");
                    });
                    windows.push(CurveWindow {
                        stage,
                        frames: end - RATE / 10..end,
                        initial: None,
                        scale,
                    });
                };
                let zoom = child.update(|window, _| f32::from(window.rem_size()) / 16.);
                let left = top + point(px(-18. * zoom), px(14. * zoom));
                let mods = Modifiers::default();
                let button = MouseButton::Left;
                for cancel in [true, false] {
                    child.simulate_mouse_down(left, button, mods);
                    child.run_until_parked();
                    listen(&mut child, "Held left", 1. / 6.);
                    child.simulate_mouse_move(top, Some(button), mods);
                    child.run_until_parked();
                    listen(&mut child, "Held top", EDITED);
                    if cancel {
                        key(&mut child, "escape");
                        listen(&mut child, "Escape", FIXED);
                    }
                    child.simulate_mouse_up(top, button, mods);
                    child.run_until_parked();
                }
            } else {
                child.simulate_click(top, Modifiers::default());
                child.run_until_parked();
            }
            view.update(|window, _| window.activate_window());
            let knob = "Edit Project Effect";
            let mut commit = check(&mut view, "Commit knob", Some(EDITED), (4, 4), knob);
            if dragging {
                // Include every intervening frame on both channels. A settled
                // observation alone would miss a restore during mouse-up.
                commit.frames.start = windows.last().unwrap().frames.end;
            }
            windows.push(commit);
            project_key(&mut view, "z");
            windows.push(check(&mut view, "Undo knob", Some(FIXED), (3, 4), removal));
            project_key(&mut view, "shift-z");
            windows.push(check(&mut view, "Redo knob", Some(EDITED), (4, 4), knob));
            // Reassign explicitly after Redo. The retained line must pick up
            // on the original Score clock, independent of the new fixed value.
            assign(&mut view);
            windows.push(check(&mut view, "Reassign", None, (5, 5), assignment));
        }
    }
    pass.finish(&mut view, 6.1);
    verify_curve(&path, windows);
}
