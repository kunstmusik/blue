use super::*;
use gpui::MouseButton::Left;
use std::sync::atomic::Ordering;

pub(in crate::workbench::timeline) fn fixture() -> String {
    TARGETS.replace("  </score>", r#"
    <patternsLayerGroup name="Parts"><patternBeatsLength>1</patternBeatsLength>
        <patternLayers>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.GenericScore"><name>First</name><score>i1 0 1 550 0.2</score></soundObject>
          <patternData>1000000000000001</patternData></patternLayer>
          <patternLayer name="Twin">
          <soundObject type="blue.soundObject.GenericScore"><name>Second</name><score>i1 0 1 660 0.2</score></soundObject>
          <patternData>0000000000000000</patternData></patternLayer>
        </patternLayers>
    </patternsLayerGroup></score>"#)
}

#[gpui::test]
fn pattern_stroke_owns_row_skips_reverses_and_erases_in_one_operation(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = |cx: &App| timeline.read(cx).groups[1].layers.clone();
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let initial = cx.read(state);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    let upper = view.debug_bounds("timeline-lane-1-0").unwrap();
    let lower = view.debug_bounds("timeline-lane-1-1").unwrap();
    assert!(view.debug_bounds("timeline-block-1-0-0").is_none());
    let (axis, rem) = view.update(|window, cx| {
        let t = timeline.read(cx);
        let rem = window.rem_size();
        (
            t.axis(
                t.sections().iter().flat_map(|s| s.layers),
                t.project.read(cx).transport(),
                None,
                t.scroll.bounds().size.width / rem,
                t.header_width(window),
            ),
            rem,
        )
    });
    let at = |beat: f64, y| point(upper.left() + rem * axis.x(beat), y);
    let start = at(2.5, upper.center().y);
    let turn = at(6.5, lower.center().y);
    let finish = at(4.5, lower.center().y);
    let mods = Modifiers::default();
    let press = |view: &mut VisualTestContext| {
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, Left, mods);
        view.simulate_mouse_move(turn, Left, mods);
        view.run_until_parked();
    };
    click(&mut view, "timeline-block-0-0-0");
    let selected = cx.read(|cx| project.read(cx).score_selection().to_vec());
    assert_eq!(selected.len(), 1);
    press(&mut view);
    view.simulate_keystrokes("delete");
    view.run_until_parked();
    assert!(cx.read(|cx| timeline.read(cx).stroke.is_some()));
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(cx.read(state), initial);
    view.simulate_mouse_up(finish, Left, mods);
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    view.simulate_keystrokes("delete");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        selected
    );
    let painted = cx.read(state);
    assert_eq!(painted[0].active_steps, [0, 2, 3, 4, 5, 6, 15]);
    assert_eq!(painted[0].key, initial[0].key);
    assert_eq!(painted[1], initial[1]);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Edit Pattern Cells")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), initial);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), painted);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[1]
            .layers[0]
            .active_steps,
        painted[0].active_steps
    );
    press(&mut view);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(finish, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(state), painted);
    press(&mut view);
    view.simulate_mouse_up(finish, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(state), initial);
    press(&mut view);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.simulate_mouse_up(finish, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(state), painted);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pattern_abort_and_late_release_preserve_history_and_pending_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let mods = Modifiers::default();
    for interrupted in ["blur", "frame", "deactivate", "zoom", "text"] {
        view.update(|w, _| w.activate_window());
        view.run_until_parked();
        if interrupted == "text" {
            edit(&mut view, &project, "i1 0 2 660 0.2");
        }
        let lane = view.debug_bounds("timeline-lane-1-0").unwrap();
        let at = point(lane.left() + px(5.), lane.center().y);
        view.simulate_mouse_move(at, None, mods);
        view.simulate_mouse_down(at, Left, mods);
        view.run_until_parked();
        if interrupted != "text" {
            assert!(
                cx.read(|cx| timeline.read(cx).stroke.is_some()),
                "{interrupted}"
            );
        }
        match interrupted {
            "blur" => view.update(|w, cx| w.blur(cx)),
            "frame" => view.update(|w, cx| {
                timeline.update(cx, |s, cx| {
                    s.structure_host_changed(None, cx);
                    s.structure_host_changed(Some(w.window_handle()), cx);
                })
            }),
            "deactivate" => view.deactivate_window(),
            "zoom" => view.dispatch_action(zoom::ZoomIn),
            _ => assert!(cx.read(|cx| project.read(cx).pending(cx))),
        }
        view.run_until_parked();
        view.simulate_mouse_up(at, Left, mods);
        view.run_until_parked();
        assert!(
            !cx.read(|cx| project.read(cx).history().unwrap().dirty()),
            "{interrupted}"
        );
        assert!(cx.read(|cx| timeline.read(cx).stroke.is_none()));
    }
}

#[gpui::test]
fn pattern_extent_tracks_farthest_row_without_storage_padding(cx: &mut TestAppContext) {
    use blue_data::project::{LayerEdit, PatternCellUpdate, ProjectOperation};
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let initial = cx.read(|cx| timeline.read(cx).groups[1].clone());
    let width =
        |view: &mut VisualTestContext| view.debug_bounds("timeline-lane-1-0").unwrap().size.width;
    let apply = |op, view: &mut VisualTestContext| {
        view.update(|w, cx| {
            let doc = project.read(cx).history().unwrap().document();
            let op = ProjectOperation::Layer(doc.layer_patch(initial.key.to_opaque_id(), op));
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(op.into(), w, cx))
            });
        });
        view.run_until_parked();
    };
    let write = |row: usize, index, active| LayerEdit::SetPatternCells {
        updates: vec![PatternCellUpdate {
            layer: initial.layers[row].key.to_opaque_id(),
            index,
            active,
        }],
    };
    let before = width(&mut view);
    apply(write(0, 128, true), &mut view);
    let far = width(&mut view);
    assert!(far > before);
    apply(write(1, 200, true), &mut view);
    let longer = width(&mut view);
    assert!(longer > far);
    apply(write(1, 200, false), &mut view);
    assert_eq!(width(&mut view), far);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(width(&mut view), longer);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(width(&mut view), far);
    apply(LayerEdit::SetPatternBeatsLength { length: 2 }, &mut view);
    assert!(width(&mut view) > longer);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let rows = &reopened
        .history()
        .unwrap()
        .document()
        .keyed_score_timeline()[1]
        .layers;
    assert_eq!(rows[0].pattern_end_beat, 258);
    assert_eq!(rows[1].pattern_end_beat, 0);
}
