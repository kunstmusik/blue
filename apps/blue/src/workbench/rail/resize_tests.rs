use super::Workbench;
use crate::{
    test_support::{self, SINE, open_score},
    workbench::{PanelKey, Playback, locations, preferences::storage},
    zoom,
};
use gpui_kit::{
    self as gpui, App, Bounds, Context, Entity, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, Window,
    component::dock::{DockPlacement, PanelId},
    point, px, size,
};

const MIXER: &str = "blue-rail-Mixer";
const OUTPUT: &str = "blue-rail-Output";
const PIN: &str = "blue-slideout-pin";
const GRIP: &str = "blue-slideout-resize";
const BOTTOM: DockPlacement = DockPlacement::Bottom;

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let at = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn edit(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    f: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>),
) {
    view.update(|w, cx| shell.update(cx, |s, cx| f(s, w, cx)));
    view.run_until_parked();
}

fn id(s: &Workbench, key: PanelKey, cx: &App) -> PanelId {
    s.pane_for(key, cx).unwrap().entity_id().into()
}

fn preview(view: &mut VisualTestContext) -> Bounds<Pixels> {
    view.debug_bounds("blue-slideout").expect("open preview")
}

fn drag(view: &mut VisualTestContext, dx: f32, dy: f32) -> Point<Pixels> {
    let start = view
        .debug_bounds(GRIP)
        .expect("preview has its own splitter")
        .center();
    let end = start + point(px(dx), px(dy));
    view.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    view.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    end
}

fn release(view: &mut VisualTestContext, end: Point<Pixels>) {
    view.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn mixer_resizes_over_three_tabs_without_moving_the_coincident_dock(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.simulate_resize(size(px(1200.), px(900.)));
    test_support::open_editor_and_output(&mut view);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    edit(&shell, &mut view, |s, w, cx| {
        s.move_panels(id(s, PanelKey::Properties, cx), false, BOTTOM, w, cx);
    });
    let dock = |cx: &App| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        assert!(area.is_dock_open(BOTTOM));
        let tabs = area.layout(BOTTOM).unwrap().panels().collect::<Vec<_>>();
        assert_eq!(tabs.len(), 3);
        let active = tabs
            .iter()
            .copied()
            .find(|&id| locations::selected(area, id))
            .unwrap();
        let extent = s.extents.iter().find(|e| e.placement == BOTTOM).unwrap();
        (
            area.bounds(),
            area.dock_size(BOTTOM).unwrap(),
            tabs,
            active,
            extent.desired,
            extent.resized_at,
        )
    };
    let before = cx.read(dock);
    // Put the two splitter hit regions exactly on top of each other.
    edit(&shell, &mut view, |s, _, cx| {
        s.save_preview_size(PanelKey::Mixer, BOTTOM, f32::from(before.1), cx);
    });
    click(&mut view, MIXER);
    let original = preview(&mut view);
    assert_eq!(original.bottom(), before.0.bottom());
    assert_eq!(original.size.height, before.1);
    let end = drag(&mut view, 0., -92.);
    assert!(!original.contains(&end));
    let enlarged = preview(&mut view);
    assert_eq!(enlarged.top(), original.top() - px(92.));
    assert_eq!(enlarged.bottom(), original.bottom());
    assert_eq!(cx.read(dock), before);
    release(&mut view, end);
    assert_eq!(preview(&mut view), enlarged);
    assert_eq!(cx.read(dock), before);
    click(&mut view, MIXER);
    assert!(view.debug_bounds("blue-slideout").is_none());
    assert_eq!(cx.read(dock), before);
    click(&mut view, MIXER);
    assert_eq!(preview(&mut view), enlarged);
    assert_eq!(cx.read(dock), before);
    cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            unreachable!()
        };
        let history = p.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
    });
}

#[gpui::test]
fn distinct_preview_heights_survive_pinning_group_resize_and_reopening(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_dir, shell, mut view) = test_support::open_score_in_app(cx, SINE, true);
    view.simulate_resize(size(px(1200.), px(900.)));
    view.run_until_parked();
    click(&mut view, MIXER);
    let default_mixer = preview(&mut view).size.height;
    let channels = view.debug_bounds("mixer-main").unwrap();
    let strip = view.debug_bounds("mixer-strip-0").unwrap();
    assert!(
        strip.top() >= channels.top() && strip.bottom() <= channels.bottom() + px(1.),
        "{strip:?} in {channels:?}"
    );
    click(&mut view, MIXER);
    let heights = [(MIXER, 88.), (OUTPUT, 32.)].map(|(rail, dy)| {
        click(&mut view, rail);
        let height = preview(&mut view).size.height;
        let end = drag(&mut view, 0., dy);
        release(&mut view, end);
        assert_eq!(preview(&mut view).size.height, height - px(dy));
        click(&mut view, PIN);
        height - px(dy)
    });
    let bottom_size = |cx: &App| shell.read(cx).area.read(cx).dock_size(BOTTOM).unwrap();
    let initial = cx.read(bottom_size);
    edit(&shell, &mut view, |s, w, cx| {
        s.resize_group(s.output, Some(40.), w, cx)
    });
    assert_eq!(cx.read(bottom_size), initial + px(40.));
    for key in [PanelKey::Mixer, PanelKey::Output] {
        edit(&shell, &mut view, |s, w, cx| {
            s.minimize(id(s, key, cx), false, w, cx)
        });
    }
    let verify = |view: &mut VisualTestContext| {
        for (rail, expected) in [MIXER, OUTPUT].into_iter().zip(heights) {
            click(view, rail);
            assert_eq!(preview(view).size.height, expected);
        }
    };
    verify(&mut view);
    let (_other, _restored, mut fresh) = test_support::open_score_in_app(cx, SINE, true);
    fresh.simulate_resize(size(px(1200.), px(900.)));
    fresh.run_until_parked();
    assert!(fresh.debug_bounds("blue-slideout").is_none());
    verify(&mut fresh);
    fresh.dispatch_action(crate::ResetLayout);
    fresh.run_until_parked();
    click(&mut fresh, MIXER);
    assert_eq!(preview(&mut fresh).size.height, default_mixer);
}

#[gpui::test]
fn opposing_widths_follow_one_panel_independently_of_bottom_height(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    click(&mut view, OUTPUT);
    let initial = preview(&mut view).size.height;
    click(&mut view, PIN);
    let mut expected = [None, None];
    for (index, edge, dx) in [
        (0, DockPlacement::Left, 103.),
        (1, DockPlacement::Right, -83.),
        (0, DockPlacement::Left, 0.),
        (1, DockPlacement::Right, 0.),
    ] {
        edit(&shell, &mut view, |s, w, cx| {
            s.move_panels(s.output, false, edge, w, cx)
        });
        edit(&shell, &mut view, |s, w, cx| {
            s.minimize(s.output, false, w, cx)
        });
        click(&mut view, OUTPUT);
        let before = preview(&mut view);
        if let Some(width) = expected[index] {
            assert_eq!(before.size.width, width);
        } else {
            let end = drag(&mut view, dx, 0.);
            let after = preview(&mut view);
            assert_eq!(after.size.width, before.size.width + px(dx.abs()));
            if edge == DockPlacement::Left {
                assert_eq!(after.left(), before.left());
            } else {
                assert_eq!(after.right(), before.right());
            }
            release(&mut view, end);
            assert_eq!(preview(&mut view), after);
            expected[index] = Some(after.size.width);
        }
        click(&mut view, PIN);
    }
    assert_ne!(expected[0], expected[1]);
    edit(&shell, &mut view, |s, w, cx| {
        s.move_panels(s.output, false, BOTTOM, w, cx)
    });
    edit(&shell, &mut view, |s, w, cx| {
        s.minimize(s.output, false, w, cx)
    });
    click(&mut view, OUTPUT);
    assert_eq!(preview(&mut view).size.height, initial);
}

#[gpui::test]
fn escape_switch_focus_loss_and_reset_reject_stale_releases(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(&mut view, OUTPUT);
    let original = preview(&mut view);
    let end = drag(&mut view, 0., -70.);
    assert_ne!(preview(&mut view), original);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(preview(&mut view), original);
    release(&mut view, end);
    assert_eq!(preview(&mut view), original);
    let end = drag(&mut view, 0., -70.);
    edit(&shell, &mut view, |s, w, cx| {
        s.toggle_slideout(id(s, PanelKey::Mixer, cx), w, cx);
        s.toggle_slideout(s.output, w, cx);
    });
    release(&mut view, end);
    assert_eq!(preview(&mut view), original);
    let end = drag(&mut view, 0., -70.);
    view.deactivate_window();
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).preview_focus.resize.is_none()));
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(&mut view, OUTPUT);
    release(&mut view, end);
    assert_eq!(preview(&mut view), original);
    let end = drag(&mut view, 0., -70.);
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    release(&mut view, end);
    assert!(view.debug_bounds(GRIP).is_none());
    click(&mut view, OUTPUT);
    assert_eq!(preview(&mut view), original);
}

#[gpui::test]
fn zoom_and_window_changes_cancel_drag_without_overwriting_the_unclipped_extent(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.simulate_accessibility_activation();
    click(&mut view, MIXER);
    // Leave room for zoom below the 80% cap, including with the in-window menu.
    let initial = preview(&mut view);
    let end = drag(&mut view, 0., 80.);
    release(&mut view, end);
    let original = preview(&mut view);
    assert_eq!(original.size.height, initial.size.height - px(80.));
    let end = drag(&mut view, 0., -50.);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).preview_focus.resize.is_none()));
    release(&mut view, end);
    let scaled = preview(&mut view);
    assert!(scaled.size.height > original.size.height);
    let end = drag(&mut view, 0., -40.);
    view.simulate_resize(size(px(550.), px(490.)));
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).preview_focus.resize.is_none()));
    release(&mut view, end);
    let small = preview(&mut view);
    assert!(small.size.height < scaled.size.height);
    let area = cx.read(|cx| shell.read(cx).area.read(cx).bounds());
    assert!(small.size.height <= area.size.height * 0.8 + px(1.));
    assert_eq!(small.bottom(), area.bottom());
    view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let splitter = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|node| &node["aria"])
            .find(|aria| aria["role"] == "Splitter" && aria["label"] == "Resize panel preview")
            .unwrap();
        let value = splitter["value"]
            .as_str()
            .unwrap()
            .strip_suffix(" pixels")
            .unwrap()
            .parse::<f32>()
            .unwrap();
        let visible = f32::from(small.size.height) / crate::style::scale(window.rem_size());
        // Both the rendered bounds and the announced logical size round.
        assert!((value - visible).abs() <= 1., "{value} vs {visible}");
    });
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    assert_eq!(preview(&mut view), scaled);
    view.dispatch_action(zoom::ZoomOut);
    view.run_until_parked();
    assert_eq!(preview(&mut view), original);
}

#[gpui::test]
fn pin_close_and_float_retire_the_gesture_before_release(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    for action in ["pin", "close", "float"] {
        click(&mut view, OUTPUT);
        let end = drag(&mut view, 0., -60.);
        assert!(cx.read(|cx| shell.read(cx).preview_focus.resize.is_some()));
        edit(&shell, &mut view, |s, w, cx| match action {
            "pin" => s.pin_slideout(s.output, w, cx),
            "close" => s.close_slideout(s.output, w, cx),
            _ => s.float_panels(s.output, false, w, cx),
        });
        release(&mut view, end);
        cx.read(|cx| {
            let s = shell.read(cx);
            assert!(s.slideout(cx).is_none());
            assert!(s.preview_focus.resize.is_none());
            assert_eq!(s.preview_size(PanelKey::Output, BOTTOM), None);
            if action == "float" {
                assert!(s.frames.host(s.output).is_some());
            }
        });
        if action != "float" {
            view.dispatch_action(crate::ResetLayout);
            view.run_until_parked();
        }
    }
}

#[gpui::test]
fn keyboard_moves_the_focused_top_edge_and_escape_keeps_the_committed_height(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, mut view) = open_score(cx, SINE, true);
    click(&mut view, OUTPUT);
    let before = preview(&mut view);
    click(&mut view, GRIP);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    let after = preview(&mut view);
    assert_eq!(after.top(), before.top() - px(24.));
    let end = drag(&mut view, 0., -50.);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    release(&mut view, end);
    assert_eq!(preview(&mut view), after);
    click(&mut view, OUTPUT);
    click(&mut view, OUTPUT);
    assert_eq!(preview(&mut view), after);
}
