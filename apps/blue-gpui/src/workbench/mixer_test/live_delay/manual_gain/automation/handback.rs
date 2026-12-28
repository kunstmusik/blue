use super::*;

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_point_playback_hands_back_the_authored_amount(cx: &mut TestAppContext) {
    const FIXED: f64 = 0.75;
    const FIRST: f64 = 0.125;
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, POST);
    // Keep the entire rising line below the authored amount and unity.
    let gain = automated_gain().replace(r#"x="0" y="0.75""#, r#"x="0" y="0.125""#);
    let base = seed_gain(&mut view, &project, &gain);
    let path = dir.path().join("gain-handback.pcm");
    let pass = Performance::start(&shell, &mut view, &path);
    insertion::command(&mut view, POST, "mixer-paste");
    let admitted = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    let mut windows = vec![adopted_curve(admitted, Some(FIRST))];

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
    let mut check = |view: &mut VisualTestContext, stage, assigned: bool, len: usize| {
        revision += 1;
        let label = if assigned {
            "Assign Automation"
        } else {
            "Remove Automation"
        };
        assert_history(cx, &project, true, Some(label));
        let plan = cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            let pos = history.position();
            assert_eq!(pos.revision, revision, "{stage}");
            assert_eq!(pos.cursor, if assigned { 2 } else { 3 }, "{stage}");
            assert_eq!(pos.len, len, "{stage}");
            history.document().to_realtime_engine_plan().unwrap()
        });
        let control = plan
            .controls
            .iter()
            .find(|c| c.owner == owner && c.parameter_id == id)
            .unwrap();
        assert_eq!(control.manual_locked, assigned, "{stage}");
        if assigned {
            assert_eq!(
                control.automation.as_ref().unwrap().points,
                [(0., FIRST), (4., 0.25)]
            );
        } else {
            assert!(control.automation.is_none());
            assert_eq!(control.value, FIXED);
        }

        // The installed pair stays private even when the document is manual.
        // Measure settled samples because control replies lack an adoption frame.
        let (_, end, _) = sample_window(&pass, view, stage, [FIXED; 2]);
        view.update(|_, cx| {
            let target = (owner.clone(), id.clone(), 0.5);
            assert!(
                pass.player
                    .read(cx)
                    .preview(&plan.document, plan.revision, vec![target])
                    .is_none(),
                "{stage}"
            );
        });
        windows.push(CurveWindow {
            stage,
            frames: end - RATE / 10..end,
            initial: assigned.then_some(FIRST),
            scale: if assigned { 1. } else { FIXED },
        });
    };

    edit(
        &mut view,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    check(&mut view, "Assign", true, 2);
    edit(
        &mut view,
        AutomationEdit::Remove {
            owner: owner.clone(),
            id: id.clone(),
        },
    );
    check(&mut view, "Remove", false, 3);
    project_key(&mut view, "z");
    check(&mut view, "Undo", true, 3);
    project_key(&mut view, "shift-z");
    check(&mut view, "Redo", false, 3);
    pass.finish(&mut view, 6.1);
    verify_curve(&path, windows);
}
