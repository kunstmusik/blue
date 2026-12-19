use super::{Playback, ProjectEditor, click, show};
use crate::test_support::open_score;
use blue_data::project::{BsbInterface, BsbKind, BsbWidget};
use gpui_kit::{
    self as gpui, Entity, Modifiers, MouseButton::Left, Pixels, Point, TestAppContext,
    VisualTestContext, component::dock::DockPlacement, point, px,
};

const STUDY: &str = include_str!("../../../../../rust/crates/blue-data/tests/bsb-controls.blue");
const CANVAS: &str = "bsb-design-canvas";
const EDIT_MODE: &str = "bsb-edit-mode";
const ROOT: &str = "bsb-crumb-0";
const MOVE: &str = "Move BlueSynthBuilder widgets";
const RESIZE: &str = "Resize BlueSynthBuilder widget";
const GRID: &str = "Change BlueSynthBuilder grid";

fn setup(
    cx: &mut TestAppContext,
    source: &str,
) -> (tempfile::TempDir, Entity<ProjectEditor>, VisualTestContext) {
    let (dir, shell, mut view) = open_score(cx, source, true);
    view.update(|window, cx| {
        window.activate_window();
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx);
        });
    });
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    });
    assert!(view.debug_bounds("bsb-performance").is_some());
    click(&mut view, EDIT_MODE);
    assert!(view.debug_bounds(CANVAS).is_some());
    (dir, project, view)
}

fn interface(project: &ProjectEditor) -> BsbInterface {
    project
        .history()
        .unwrap()
        .document()
        .bsb_interface(&project.instruments()[0].id)
        .unwrap()
}

fn gain_mut(interface: &mut BsbInterface) -> &mut BsbWidget {
    let group = interface
        .widgets
        .iter_mut()
        .find(|widget| widget.id == "section")
        .unwrap();
    let BsbKind::Group { children, .. } = &mut group.kind else {
        panic!("expected Oscillator group");
    };
    children
        .iter_mut()
        .find(|widget| widget.id == "gain-control")
        .unwrap()
}

fn assert_history(
    project: &ProjectEditor,
    expected: &BsbInterface,
    undo: Option<&str>,
    dirty: bool,
) {
    assert_eq!(&interface(project), expected);
    let history = project.history().unwrap();
    assert_eq!(history.undo_label(), undo);
    assert_eq!(history.dirty(), dirty);
}

fn canvas_point(view: &mut VisualTestContext, x: f32, y: f32) -> Point<Pixels> {
    let canvas = view.debug_bounds(CANVAS).unwrap();
    let position = canvas.origin + point(px(x), px(y));
    assert!(
        canvas.contains(&position),
        "{position:?} outside {canvas:?}"
    );
    position
}

fn enter_oscillator(view: &mut VisualTestContext) {
    let heading = canvas_point(view, 48., 24.);
    let mods = Modifiers::none();
    view.simulate_click(heading, mods);
    view.run_until_parked();
    assert!(view.debug_bounds(ROOT).is_none());
    view.simulate_event(gpui::MouseDownEvent {
        button: Left,
        position: heading,
        modifiers: mods,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: Left,
        position: heading,
        modifiers: mods,
        click_count: 2,
    });
    view.run_until_parked();
    assert!(view.debug_bounds(ROOT).is_some());
}

fn drag(view: &mut VisualTestContext, (x, y): (f32, f32), (dx, dy): (f32, f32)) -> Point<Pixels> {
    let from = canvas_point(view, x, y);
    let to = canvas_point(view, x + dx, y + dy);
    let mods = Modifiers::none();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, Left, mods);
    view.simulate_mouse_move(to, Some(Left), mods);
    view.run_until_parked();
    to
}

fn release(view: &mut VisualTestContext, to: Point<Pixels>) {
    view.simulate_mouse_up(to, Left, Modifiers::none());
    view.run_until_parked();
}

#[gpui::test]
fn nested_move_commits_once_and_ignores_cancelled_or_stale_releases(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = setup(cx, STUDY);
    let (before, csd) = cx.read(|cx| {
        let project = project.read(cx);
        (interface(project), project.csd().unwrap())
    });
    enter_oscillator(&mut view);
    let to = drag(&mut view, (40., 56.), (34., 125.));
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, to);
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));

    let to = drag(&mut view, (40., 56.), (34., 125.));
    release(&mut view, to);
    release(&mut view, to);
    let mut moved = before.clone();
    let gain = gain_mut(&mut moved);
    assert_eq!((gain.x, gain.y), (10, 10));
    (gain.x, gain.y) = (44, 135);
    cx.read(|cx| {
        let project = project.read(cx);
        assert_history(project, &moved, Some(MOVE), true);
        assert_eq!(project.csd().unwrap(), csd);
    });

    let stale = drag(&mut view, (74., 181.), (32., 19.));
    cx.read(|cx| assert_history(project.read(cx), &moved, Some(MOVE), true));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    release(&mut view, stale);
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &moved, Some(MOVE), true));

    click(&mut view, ROOT);
    assert!(view.debug_bounds(ROOT).is_none());
    click(&mut view, EDIT_MODE);
    assert!(view.debug_bounds(CANVAS).is_none());
    assert!(view.debug_bounds("bsb-performance").is_some());
    cx.read(|cx| assert_history(project.read(cx), &moved, Some(MOVE), true));
}

#[gpui::test]
fn nested_resize_preserves_binding_and_tracks_the_saved_revision(cx: &mut TestAppContext) {
    let (dir, project, mut view) = setup(cx, STUDY);
    let before = cx.read(|cx| interface(project.read(cx)));
    enter_oscillator(&mut view);
    let knob = canvas_point(&mut view, 40., 56.);
    view.simulate_click(knob, Modifiers::none());
    view.run_until_parked();

    // The 60 px knob begins at x=10. Its caption and readout are each 16 px high.
    let to = drag(&mut view, (68., 56.), (20., 0.));
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    release(&mut view, to);
    let mut resized = before.clone();
    let BsbKind::Knob { width, .. } = &mut gain_mut(&mut resized).kind else {
        panic!("expected a knob");
    };
    assert_eq!(*width, 60);
    *width = 80;
    cx.read(|cx| assert_history(project.read(cx), &resized, Some(RESIZE), true));

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &resized, Some(RESIZE), false));
    let reloaded = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(interface(&reloaded), resized);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, true));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &resized, Some(RESIZE), false));
}

#[gpui::test]
fn grid_width_draft_cancels_and_committed_width_snaps_nested_moves(cx: &mut TestAppContext) {
    let source = STUDY.replace(
        r#"<graphicInterface editEnabled="false">"#,
        r#"<graphicInterface editEnabled="false">
          <gridSettings><gridStyle>NONE</gridStyle><snapGridEnabled>true</snapGridEnabled></gridSettings>"#,
    );
    let (_dir, project, mut view) = setup(cx, &source);
    let before = cx.read(|cx| interface(project.read(cx)));
    assert!(before.grid.snap);
    assert_eq!(before.grid.width, 10);
    click(&mut view, "bsb-grid-tab");

    click(&mut view, "bsb-grid-width");
    view.simulate_input("27");
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));

    click(&mut view, "bsb-grid-width");
    view.simulate_input("16");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    let mut grid_changed = before.clone();
    grid_changed.grid.width = 16;
    cx.read(|cx| assert_history(project.read(cx), &grid_changed, Some(GRID), true));

    click(&mut view, "bsb-properties-tab");
    enter_oscillator(&mut view);
    let to = drag(&mut view, (40., 56.), (26., 14.));
    cx.read(|cx| assert_history(project.read(cx), &grid_changed, Some(GRID), true));
    release(&mut view, to);
    let mut moved = grid_changed.clone();
    let gain = gain_mut(&mut moved);
    (gain.x, gain.y) = (42, 20);
    cx.read(|cx| assert_history(project.read(cx), &moved, Some(MOVE), true));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &grid_changed, Some(GRID), true));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &before, None, false));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &grid_changed, Some(GRID), true));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_history(project.read(cx), &moved, Some(MOVE), true));
}
