use super::super::header_context::menu;
use super::*;
use crate::workbench::pattern_editor::PatternGridRequest;
use blue_data::project::{PatternGridEdit, ProjectOperation, StructureEdit};

fn sources() -> String {
    let row = |hz| {
        format!(
            r#"<patternLayer name="Twin">
        <soundObject type="blue.soundObject.PatternObject">
          <name>Source</name><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
          <beats>4</beats><subDivisions>4</subDivisions>
          <patterns><pattern><patternName>Pulse</patternName>
            <patternScore>i1 0 0.25 {hz} 0.1</patternScore>
            <muted>false</muted><solo>false</solo><values>1000000000000000</values>
          </pattern></patterns>
        </soundObject><patternData>101</patternData></patternLayer>"#
        )
    };
    TARGETS.replace(
        "  </score>",
        &format!(
            r#"
      <patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength>
        <patternLayers>{}{}</patternLayers>
      </patternsLayerGroup></score>"#,
            row(547),
            row(659)
        ),
    )
}

#[gpui::test]
fn embedded_pattern_grid_preserves_outer_triggers_and_reopens(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &sources());
    let binding = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Edit Sound Object");
    let second = cx.read(binding);
    assert!(second.grid.rows[0].score.contains("659"));
    assert!(view.debug_bounds(GRID).is_some());
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.inspected_placement().is_none());
        assert!(p.score_selection().is_empty());
        assert!(!shell.read(cx).can_audition(cx));
        assert!(!p.history().unwrap().dirty());
    });
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Push Up");
    menu(&mut view, "timeline-layer-name-1-0");
    click(&mut view, "score-header-Properties");
    let moved = cx.read(binding);
    assert_eq!(moved.grid, second.grid);
    assert_eq!(moved.source_row, second.source_row);
    let before = cx.read(csd);
    let to = stroke(&mut view);
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    let painted = cx.read(binding);
    assert_eq!(painted.revision, moved.revision + 1);
    assert_eq!(painted.grid.rows[0].steps, "1111000000000000");
    assert_ne!(cx.read(csd), before);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, second.grid);
    assert_eq!(cx.read(csd), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, painted.grid);
    replace_field(&mut view, "pattern-row-score", "i1 0 0.25 673 0.1");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let groups = doc.keyed_score_timeline();
    let rows = &groups[1].layers;
    let grid = |i: usize| {
        doc.pattern_source_grid(
            &rows[i].key.to_opaque_id(),
            &rows[i].objects[0].key.to_opaque_id(),
        )
        .unwrap()
    };
    assert_eq!(rows[0].active_steps, [0, 2]);
    assert_eq!(grid(0).rows, cx.read(binding).grid.rows);
    assert_eq!(grid(0).rows[0].score, "i1 0 0.25 673 0.1");
    assert_eq!(grid(1).rows[0].steps, "1000000000000000");
    assert!(grid(1).rows[0].score.contains("547"));
    let saved = cx.read(csd);
    assert_eq!(reopened.csd(), Some(saved.clone()));
    assert_eq!(
        saved
            .lines()
            .filter(|line| line.split_whitespace().any(|v| v == "673"))
            .count(),
        8
    );
}

#[gpui::test]
fn embedded_pattern_switch_and_late_edit_require_the_original_row(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &sources());
    click(&mut view, FIRST);
    edit(&mut view, &project, "i1 0 2 330 0.2");
    // Header menus are disabled during a project draft. Exercise a source
    // request delivered after the draft began at the selection boundary.
    let request = |view: &mut VisualTestContext| {
        view.update(|w, cx| {
            project.update(cx, |p, cx| {
                let groups = p.history().unwrap().document().keyed_score_timeline();
                let row = &groups[1].layers[1];
                p.request_switch(
                    crate::project::Target::PatternSource(
                        row.key.to_opaque_id(),
                        row.objects[0].key.clone(),
                    ),
                    w,
                    cx,
                );
            });
        });
        view.run_until_parked();
    };
    request(&mut view);
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    assert!(view.debug_bounds(GRID).is_none());
    request(&mut view);
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    let binding = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let second = cx.read(binding);
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().pattern.clone());
    let late = |view: &mut VisualTestContext| {
        view.update(|w, cx| {
            panel.update(cx, |_, cx| {
                cx.emit(PatternGridRequest {
                    window: w.window_handle(),
                    binding: second.clone(),
                    edit: PatternGridEdit::SetRowMute {
                        row: 0,
                        muted: true,
                    },
                })
            })
        });
        view.run_until_parked();
    };
    menu(&mut view, "timeline-layer-name-1-0");
    click(&mut view, "score-header-Properties");
    let first = cx.read(binding);
    assert_ne!(first.grid.id, second.grid.id);
    late(&mut view);
    assert_eq!(cx.read(binding), first);
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Properties");
    // Same source, revision and window, but a new inspection.
    assert_eq!(cx.read(binding), second);
    late(&mut view);
    assert_eq!(cx.read(binding), second);
    view.update(|w, cx| {
        let document = project.read(cx).history().unwrap().document();
        let remove = document.structure_patch(StructureEdit::RemoveLayer {
            layer: second.source_row.clone().unwrap(),
        });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(ProjectOperation::Structure(remove).into(), w, cx))
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).inspected_pattern().is_none()));
    late(&mut view);
    assert!(cx.read(|cx| project.read(cx).inspected_pattern().is_none()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    menu(&mut view, "timeline-layer-name-1-1");
    click(&mut view, "score-header-Properties");
    let restored = cx.read(binding);
    assert_eq!(restored.grid, second.grid);
    late(&mut view);
    assert_eq!(cx.read(binding), restored);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn repeated_source_properties_release_the_outer_cell(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &sources());
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let cursor = |cx: &App| {
        let t = timeline.read(cx);
        t.focused_cell(&t.groups[1].layers[1].key, cx)
    };
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    for _ in 0..2 {
        let lane = view.debug_bounds("timeline-lane-1-1").unwrap();
        let at = point(lane.left() + px(5.), lane.center().y);
        let mods = Modifiers::default();
        view.simulate_mouse_move(at, None, mods);
        view.simulate_mouse_down(at, gpui::MouseButton::Right, mods);
        view.simulate_mouse_up(at, gpui::MouseButton::Right, mods);
        view.run_until_parked();
        assert_eq!(cx.read(cursor), Some(0));
        click(&mut view, "score-header-Properties");
        assert!(view.debug_bounds(GRID).is_some());
        assert_eq!(cx.read(cursor), None);
        view.simulate_keystrokes("delete");
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(timeline.read(cx).groups[1].layers[1].active_steps, [0, 2]);
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    }
}
