use super::*;
use gpui_kit::component::WindowExt as _;

const COMMAND: &str = "score-header-Set Step Length…";
const FIELD: &str = "pattern-step-beats";
const ERROR: &str = "pattern-step-error";
const APPLY: &str = "pattern-step-apply";

fn project_xml() -> String {
    TARGETS.replace("  </score>",r#"
      <patternsLayerGroup name="Parts"><patternLayers>
        <patternLayer name="Pulse">
          <soundObject type="blue.soundObject.GenericScore"><name>Source</name><score>i1 0 1 550 0.2</score></soundObject>
          <patternData>101</patternData>
        </patternLayer>
      </patternLayers></patternsLayerGroup>
      <patternsLayerGroup name="Parts">
        <patternBeatsLength>7</patternBeatsLength><patternLayers/>
      </patternsLayerGroup>
    </score>"#)
}

fn open(view: &mut VisualTestContext, spacer: &'static str, expected: &str) {
    menu(view, spacer);
    click(view, COMMAND);
    crate::style::probe::Probe::assert_named_dialog(view, "Set Step Length");
    assert!(view.debug_bounds(FIELD).is_some());
    view.update(|window, cx| {
        let focused = window.focused_input(cx).unwrap();
        let input = focused.as_input().unwrap().read(cx);
        assert_eq!(input.value().as_ref(), expected);
    });
}

#[gpui::test]
fn pattern_step_length_validates_live_and_commits_one_change_on_enter(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &project_xml());
    let groups = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
    };
    let before = cx.read(groups);
    menu(&mut view, "timeline-add-layer-0");
    assert!(view.debug_bounds(COMMAND).is_none());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    open(&mut view, "timeline-add-layer-1", "4");
    for text in ["abc", "0", "-1", "2.5", "2147483648"] {
        replace_field(&mut view, FIELD, text);
        assert!(view.debug_bounds(ERROR).is_some(), "{text}");
        view.simulate_keystrokes("enter");
        view.run_until_parked();
        click(&mut view, APPLY);
        assert!(view.debug_bounds(FIELD).is_some());
        assert_eq!(cx.read(groups), before);
    }
    replace_field(&mut view, FIELD, "3");
    assert!(view.debug_bounds(ERROR).is_none());
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    let changed = cx.read(groups);
    assert_eq!(changed[1].pattern_beats_length, Some(3));
    assert_eq!(changed[1].key, before[1].key);
    let mut expected_rows = before[1].layers.clone();
    assert_eq!(expected_rows[0].pattern_end_beat, 12);
    expected_rows[0].pattern_end_beat = 9;
    assert_eq!(changed[1].layers, expected_rows);
    assert_eq!(changed[2], before[2]);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Set Pattern Step Length")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(groups), before);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(groups), changed);
}

#[gpui::test]
fn empty_group_step_length_cancel_escape_apply_and_stale_dismissal(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &project_xml());
    let state = |cx: &App| {
        let h = project.read(cx).history().unwrap();
        (
            h.document().keyed_score_timeline(),
            h.document().revision(),
            h.dirty(),
            h.undo_label(),
            h.redo_label(),
        )
    };
    let before = cx.read(state);
    let empty = "timeline-add-layer-2";
    open(&mut view, empty, "7");
    replace_field(&mut view, FIELD, "9");
    click(&mut view, "pattern-step-cancel");
    assert_eq!(cx.read(state), before);
    open(&mut view, empty, "7");
    replace_field(&mut view, FIELD, "bad");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    assert_eq!(cx.read(state), before);

    open(&mut view, empty, "7");
    replace_field(&mut view, FIELD, "9");
    click(&mut view, APPLY);
    let changed = cx.read(state);
    assert_eq!(changed.0[1], before.0[1]);
    assert_eq!(changed.0[2].pattern_beats_length, Some(9));
    assert!(changed.0[2].layers.is_empty());
    assert_eq!(changed.1, before.1 + 1);
    open(&mut view, empty, "9");
    replace_field(&mut view, FIELD, "11");
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(crate::project::Command::Undo, w, cx))
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    let undone = cx.read(state);
    assert_eq!(undone.0, before.0);
    assert_eq!(undone.1, changed.1 + 1);
    assert!(!undone.2);
    assert_eq!(undone.4, changed.3);
}

#[gpui::test]
fn pending_properties_block_pattern_paint_and_step_length(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &project_xml());
    click(&mut view, "timeline-block-0-0-1");
    replace_field(&mut view, "score-properties-duration", "0");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    let lane = view.debug_bounds("timeline-lane-1-0").unwrap();
    let pos = point(lane.left() + px(6.), lane.center().y);
    view.simulate_mouse_down(pos, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    assert!(cx.read(|cx| {
        shell
            .read(cx)
            .timeline
            .as_ref()
            .unwrap()
            .read(cx)
            .stroke
            .is_none()
    }));
    view.simulate_mouse_up(pos, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    menu(&mut view, "timeline-add-layer-1");
    click(&mut view, COMMAND);
    assert!(view.debug_bounds(FIELD).is_none());
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
