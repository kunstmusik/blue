use super::TimingMap;
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::{PanelKey, Playback, Workbench},
};
use blue_data::project::{ProjectOperation, ScoreTimingEdit};
use gpui_kit::{self as gpui, App, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::sync::atomic::Ordering;

const TIMING: &str = r#"<score>
    <timeContext>
      <tempoMap>
        <enabled>true</enabled>
        <visible>true</visible>
        <tempoPoint tempo="90" curve="LINEAR">
          <timePosition type="BEATS"><csoundBeats>0</csoundBeats></timePosition>
        </tempoPoint>
        <tempoPoint tempo="120" curve="CONSTANT">
          <timePosition type="BEATS"><csoundBeats>3</csoundBeats></timePosition>
        </tempoPoint>
      </tempoMap>
      <meterMap>
        <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>4</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
        <measureMeterPair><measureNumber>2</measureNumber><meter><numBeats>3</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
      </meterMap>
    </timeContext>"#;

fn project(shell: &Entity<Workbench>, cx: &App) -> Entity<ProjectEditor> {
    let Playback::Project(project) = &shell.read(cx).playback else {
        unreachable!()
    };
    project.clone()
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn replace(view: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(text);
    view.run_until_parked();
}

#[gpui::test]
fn tempo_map_validates_then_publishes_one_reversible_edit(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| project(&shell, cx));
    let time = |cx: &App| project.read(cx).transport().unwrap().seconds_at(5.);
    let before = cx.read(time);
    // Prepared playback must survive rejected draft text and invalidate on a commit.
    let token = view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    view.dispatch_action(crate::EditTempoMap);
    view.run_until_parked();
    assert!(view.debug_bounds("tempo-map-editor").is_some());
    replace(&mut view, "timing-value-0", "0");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("timing-map-error").is_some());
    assert!(view.debug_bounds("tempo-map-editor").is_some());
    assert!(!token.load(Ordering::Acquire));
    cx.read(|cx| {
        assert_eq!(time(cx), before);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
    replace(&mut view, "timing-value-0", "105");
    click(&mut view, "timing-map-add");
    replace(&mut view, "timing-coordinate-2", "5");
    replace(&mut view, "timing-value-2", "132");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("tempo-map-editor").is_none());
    assert!(token.load(Ordering::Acquire));
    let applied = cx.read(time);
    assert_ne!(applied, before);
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.undo_label(), Some("Edit Tempo Map"));
        let points = history.document().score_timing().unwrap().tempo_points;
        assert_eq!(points.len(), 3);
        assert_eq!((points[2].beat, points[2].bpm), (5., 132.));
        assert_eq!(points[0].curve, blue_data::time::Curve::Linear);
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert_eq!(
        ProjectEditor::open(dir.path().join("score.blue"), true)
            .transport()
            .unwrap()
            .seconds_at(5.),
        applied
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(time), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(time), applied);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn meter_map_cancel_retains_redo_and_initial_measure(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| project(&shell, cx));
    view.dispatch_action(crate::EditMeterMap);
    view.run_until_parked();
    assert!(view.debug_bounds("meter-map-editor").is_some());
    click(&mut view, "timing-delete-0");
    assert!(view.debug_bounds("timing-value-1").is_some());
    replace(&mut view, "timing-value-1", "7/3");
    click(&mut view, "timing-map-ok");
    assert!(view.debug_bounds("timing-map-error").is_some());
    replace(&mut view, "timing-value-1", "7/8");
    click(&mut view, "timing-map-ok");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.dispatch_action(crate::EditMeterMap);
    view.run_until_parked();
    replace(&mut view, "timing-value-0", "9/8");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("meter-map-editor").is_none());
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.redo_label(), Some("Edit Meter Map"));
        assert!(!history.dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let meter = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing()
            .unwrap()
            .meters;
        assert_eq!(
            (meter[0].bar, meter[0].numerator, meter[0].denominator),
            (1, 4, 4)
        );
        assert_eq!(
            (meter[1].bar, meter[1].numerator, meter[1].denominator),
            (2, 7, 8)
        );
    });
}

#[gpui::test]
fn changing_the_score_revision_retires_a_floating_map(cx: &mut TestAppContext) {
    let xml = SINE.replacen("<score>", TIMING, 1);
    let (_dir, shell, mut main) = open_score(cx, &xml, true);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    main.dispatch_action(crate::EditTempoMap);
    main.run_until_parked();
    child.run_until_parked();
    assert!(main.debug_bounds("tempo-map-editor").is_none());
    assert!(child.debug_bounds("tempo-map-editor").is_some());
    replace(&mut child, "timing-value-0", "144");

    main.update(|window, cx| {
        let project = project(&shell, cx);
        let operation = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing_patch(ScoreTimingEdit::SetTempoEnabled { enabled: false });
        shell.update(cx, |shell, cx| {
            shell.project_command(ProjectOperation::ScoreTiming(operation).into(), window, cx);
        });
    });
    main.run_until_parked();
    child.run_until_parked();
    assert!(child.debug_bounds("tempo-map-editor").is_none());
    cx.read(|cx| {
        let project = project(&shell, cx);
        let timing = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timing()
            .unwrap();
        assert!(!timing.tempo_enabled);
        assert_eq!(timing.tempo_points[0].bpm, 90.);
    });
    child.update(|window, cx| {
        let timeline = shell.read(cx).timeline.as_ref().unwrap().clone();
        timeline.update(cx, |timeline, cx| {
            timeline.show_timing_map(TimingMap::Meter, window, cx)
        });
    });
    child.run_until_parked();
    assert!(child.debug_bounds("meter-map-editor").is_some());
}
