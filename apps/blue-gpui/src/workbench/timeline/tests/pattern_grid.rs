mod live;
mod rows;
mod sources;
mod text;
use super::*;
use gpui::MouseButton::Left;
use std::sync::atomic::Ordering;

const PATTERN: &str = "timeline-block-0-0-2";
const GRID: &str = "pattern-grid";

const PATTERN_XML: &str = r#"<soundObject type="blue.soundObject.PatternObject">
        <startTime type="BEATS"><csoundBeats>4</csoundBeats></startTime>
        <subjectiveDuration type="BEATS"><csoundBeats>4</csoundBeats></subjectiveDuration>
        <name>Pattern C</name>
        <timeBehavior>3</timeBehavior>
        <beats>4</beats><subDivisions>4</subDivisions>
        <patterns>
            <pattern><patternName>Pulse</patternName><patternScore>i1 0 0.25 196 0.10</patternScore>
                <muted>false</muted><solo>false</solo><values>1000100010001000</values></pattern>
            <pattern><patternName>Bass</patternName><patternScore>i1 0 0.25 110 0.10</patternScore>
                <muted>true</muted><solo>false</solo><values>1010010010100100</values></pattern>
        </patterns>
    </soundObject>"#;
fn fixture() -> String {
    TARGETS.replace(
        "\n      </soundLayer>",
        &format!("\n{PATTERN_XML}</soundLayer>"),
    )
}

fn stroke(view: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let bounds = view.debug_bounds(GRID).unwrap();
    let from = bounds.origin + point(px(30.), px(10.));
    let to = bounds.origin + point(px(70.), px(10.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Left, mods);
    view.run_until_parked();
    to
}

#[gpui::test]
fn pattern_paint_and_mute_reach_history_playback_and_saved_xml(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    assert!(view.debug_bounds("score-properties-name").is_some());
    let binding = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let csd = |cx: &App| project.read(cx).csd().unwrap();
    let original = cx.read(binding);
    let initial = cx.read(csd);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    let to = stroke(&mut view);
    assert!(!token.load(Ordering::Acquire));
    assert_eq!(cx.read(binding), original);
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    let painted = cx.read(binding);
    assert_eq!(painted.grid.id, original.grid.id);
    assert_eq!(painted.revision, original.revision + 1);
    assert_eq!(painted.grid.rows[0].steps, "1111100010001000");
    assert_ne!(cx.read(csd), initial);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Set Pattern Steps")
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, original.grid);
    assert_eq!(cx.read(csd), initial);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).grid, painted.grid);
    click(&mut view, "pattern-row-mute-0");
    let muted = cx.read(binding);
    assert!(muted.grid.rows[0].muted);
    assert_eq!(muted.grid.rows[1], original.grid.rows[1]);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let id = &doc.pattern_grid_targets()[0].id;
    assert_eq!(doc.pattern_grid(id).unwrap().rows, muted.grid.rows);
    assert_eq!(reopened.csd(), Some(cx.read(csd)));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    click(&mut view, FIRST);
    assert!(view.debug_bounds(GRID).is_none());
    assert!(view.debug_bounds("project-score").is_some());
}

#[gpui::test]
fn pattern_selection_protects_pending_text_and_cancels_incomplete_paint(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, FIRST);
    edit(&mut view, &project, "i1 0 2 330 0.2");
    click(&mut view, PATTERN);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    assert!(view.debug_bounds(GRID).is_none());
    click(&mut view, PATTERN);
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    let current = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let before = cx.read(current);
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .text
            .clone()),
        "i1 0 2 330 0.2"
    );
    let to = stroke(&mut view);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(current), before);
    stroke(&mut view);
    let outside = view.debug_bounds(FIRST).unwrap().center();
    view.simulate_mouse_up(outside, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(current), before);
    let to = stroke(&mut view);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(current), before);
}

#[gpui::test]
fn undo_while_mute_is_held_preserves_redo(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    let mute = "pattern-row-mute-0";
    click(&mut view, mute);
    let pos = view.debug_bounds(mute).unwrap().center();
    view.simulate_mouse_down(pos, Left, Modifiers::default());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.simulate_mouse_up(pos, Left, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.inspected_pattern().unwrap().grid.rows[0].muted);
        assert_eq!(p.history().unwrap().redo_label(), Some("Mute Pattern Row"));
    });
}

#[gpui::test]
fn pattern_grid_keeps_a_full_step_at_maximum_zoom(cx: &mut TestAppContext) {
    let (_dir, _, _, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    view.simulate_resize(size(px(780.), px(640.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 300);
    let grid = view.debug_bounds(GRID).unwrap();
    assert!(
        grid.size.height >= px(60.) && grid.size.width >= px(60.),
        "{grid:?}"
    );
    assert!(view.debug_bounds("pattern-row-mute-0").is_some());
}

#[gpui::test]
fn mute_settles_layer_name_without_dropping_the_rename(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx, &fixture());
    click(&mut view, PATTERN);
    double_click(&mut view, "timeline-layer-name-0-0");
    view.simulate_input("Drums");
    click(&mut view, "pattern-row-mute-0");
    cx.read(|cx| {
        let editor = project.read(cx);
        let doc = editor.history().unwrap().document();
        assert_eq!(doc.keyed_score_timeline()[0].layers[0].name, "Drums");
        assert!(!editor.inspected_pattern().unwrap().grid.rows[0].muted);
    });
}

#[gpui::test]
fn invalid_duration_keeps_back_navigation_and_pattern_selection_together(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "          </soundLayer>",
        &format!("{PATTERN_XML}</soundLayer>"),
        1,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    open_group(&mut view, SECOND);
    click(&mut view, SECOND);
    let before = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    click(&mut view, "score-properties-duration");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("0");
    view.run_until_parked();
    click(&mut view, "timeline-back");
    assert!(view.debug_bounds("timeline-back").is_some());
    assert_eq!(
        cx.read(|cx| project.read(cx).inspected_pattern().unwrap()),
        before
    );
    assert!(view.debug_bounds(GRID).is_some());
}

#[gpui::test]
fn a_pattern_can_be_edited_without_a_generic_score(cx: &mut TestAppContext) {
    let (prefix, _) = TARGETS
        .split_once("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let xml = format!("{prefix}{PATTERN_XML}</soundLayer></soundObject></score></blueData>");
    let (_dir, _, project, mut view) = setup(cx, &xml);
    click(&mut view, FIRST);
    assert!(view.debug_bounds("project-score").is_none());
    click(&mut view, "pattern-row-mute-0");
    cx.read(|cx| {
        let editor = project.read(cx);
        assert!(editor.selected_score().is_none());
        assert!(editor.inspected_pattern().unwrap().grid.rows[0].muted);
    });
}

#[gpui::test]
fn pattern_layers_and_score_splitters_drag_cancel_keyboard_persist_and_keep_history_clean(
    cx: &mut TestAppContext,
) {
    use crate::window_layout::{self, SplitKey};

    let layout_dir = tempfile::tempdir().unwrap();
    let (_dir, _shell, project, mut view) = setup(cx, &fixture());
    cx.update(|cx| window_layout::storage::install(cx, Some(layout_dir.path().to_owned())));
    click(&mut view, PATTERN);
    view.run_until_parked();

    let dirty_before = cx.read(|cx| project.read(cx).history().unwrap().dirty());
    let mods = Modifiers::default();

    // 1. pattern-object.score (horizontal divider)
    let score_divider = view.debug_bounds("pattern-score-divider").unwrap().center();
    view.simulate_mouse_move(score_divider, None, mods);
    view.simulate_mouse_down(score_divider, Left, mods);
    view.simulate_mouse_move(score_divider + point(px(40.), px(0.)), Left, mods);
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(score_divider + point(px(40.), px(0.)), Left, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx)),
        None
    );

    view.simulate_mouse_move(score_divider, None, mods);
    view.simulate_mouse_down(score_divider, Left, mods);
    view.simulate_mouse_move(score_divider + point(px(30.), px(0.)), Left, mods);
    view.simulate_mouse_up(score_divider + point(px(30.), px(0.)), Left, mods);
    view.run_until_parked();
    let after_drag = cx
        .read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx))
        .expect("committed score split persisted");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let score_expected = cx
        .read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx))
        .unwrap();
    assert!(score_expected > after_drag);

    // 2. pattern-object.layers (vertical divider)
    let layers_divider = view
        .debug_bounds("pattern-layers-divider")
        .unwrap()
        .center();
    view.simulate_mouse_move(layers_divider, None, mods);
    view.simulate_mouse_down(layers_divider, Left, mods);
    view.simulate_mouse_move(layers_divider + point(px(0.), px(-40.)), Left, mods);
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(layers_divider + point(px(0.), px(-40.)), Left, mods);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx)),
        None
    );

    view.simulate_mouse_move(layers_divider, None, mods);
    view.simulate_mouse_down(layers_divider, Left, mods);
    view.simulate_mouse_move(layers_divider + point(px(0.), px(-24.)), Left, mods);
    view.simulate_mouse_up(layers_divider + point(px(0.), px(-24.)), Left, mods);
    view.run_until_parked();
    let layers_after_drag = cx
        .read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx))
        .expect("committed layers split persisted");
    view.simulate_keystrokes("down");
    view.run_until_parked();
    let layers_expected = cx
        .read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx))
        .unwrap();
    assert!(layers_expected > layers_after_drag);

    // Narrowing the window clamps display only; persisted logical sizes stay intact.
    view.simulate_resize(gpui::size(px(400.), px(360.)));
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx)),
        Some(score_expected)
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx)),
        Some(layers_expected)
    );

    // Persisted values survive reload and split resizing never dirties project history.
    cx.read(window_layout::storage::flush);
    cx.update(|cx| window_layout::storage::install(cx, Some(layout_dir.path().to_owned())));
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx)),
        Some(score_expected)
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx)),
        Some(layers_expected)
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().dirty()),
        dirty_before
    );

    // Reset Windows clears both persisted entries.
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectScore, cx)),
        None
    );
    assert_eq!(
        cx.read(|cx| window_layout::split(SplitKey::PatternObjectLayers, cx)),
        None
    );
}
