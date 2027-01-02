use crate::test_support::{SINE, open_score};
use crate::workbench::{PanelKey, Workbench};
use gpui_kit::{
    self as gpui, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, component::dock::DockPlacement, point, px,
};

const FIRST: &str = "blue-tab-Score Object Properties";
const MIDDLE: &str = "blue-tab-Undo History";
const LAST: &str = "blue-tab-Libraries";
const LEFT: &str = "dock-tabs-left";
const RIGHT: &str = "dock-tabs-right";

fn width(view: &mut VisualTestContext, shell: &Entity<Workbench>, width: f32) {
    view.update(|window, cx| {
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Right, px(width), window, cx)
        });
    });
    view.run_until_parked();
}

fn right_group(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    view.dispatch_action(crate::ShowUndoHistory);
    view.run_until_parked();
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    width(&mut view, &shell, 366.);
    (dir, shell, view)
}

fn scroll(view: &mut VisualTestContext, position: Point<Pixels>, delta: ScrollDelta) {
    view.simulate_event(ScrollEvent {
        position,
        delta,
        ..Default::default()
    });
    view.run_until_parked();
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let position = view.debug_bounds(selector).unwrap().center();
    view.simulate_click(position, Modifiers::default());
    view.run_until_parked();
}

fn next_frame(view: &mut VisualTestContext) {
    // The headless window has no platform frame loop for offset changes queued in prepaint.
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.run_until_parked();
}

#[gpui::test]
fn app_zoom_keeps_the_selected_bottom_tab_visible(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    view.simulate_resize(gpui::size(px(840.), px(920.)));
    view.run_until_parked();
    view.dispatch_action(crate::ShowOutput);
    view.dispatch_action(crate::ShowScoreEditor);
    view.dispatch_action(crate::ShowVirtualKeyboard);
    view.dispatch_action(crate::ShowJavaScriptConsole);
    view.dispatch_action(crate::ShowPythonConsole);
    view.dispatch_action(crate::ShowClojureConsole);
    view.run_until_parked();
    next_frame(&mut view);

    for percent in [100, 300] {
        if percent == 300 {
            for _ in 0..20 {
                view.dispatch_action(crate::zoom::ZoomIn);
            }
            view.run_until_parked();
            next_frame(&mut view);
        }
        view.update(|_, cx| {
            assert_eq!(crate::zoom::percent(cx), percent);
            let shell = shell.read(cx);
            let pane = shell.pane_for(PanelKey::ClojureConsole, cx).unwrap();
            assert!(shell.active_panel(pane.entity_id().into(), cx));
        });
        let label = view.debug_bounds("blue-tab-label-Clojure REPL").unwrap();
        let prefix = view.debug_bounds("dock-toggle-Bottom").unwrap();
        let suffix = view.debug_bounds("dock-tab-bar-suffix").unwrap();
        let same_row = |bounds: &gpui::Bounds<Pixels>| {
            bounds.top() <= label.center().y && label.center().y <= bounds.bottom()
        };
        assert!(same_row(&suffix), "{prefix:?} {suffix:?} {label:?}");
        let left = view.debug_bounds(LEFT).filter(same_row);
        let right = view.debug_bounds(RIGHT).filter(same_row);
        assert!(percent != 300 || left.is_some());
        let start = left.map_or(prefix.right(), |edge| edge.right());
        let end = right.map_or(suffix.left(), |edge| edge.left());
        assert!(
            label.left() >= start && label.right() <= end,
            "Clojure REPL label {label:?} outside {start:?}..{end:?} at {percent}%"
        );
    }
}

fn group_with_hidden_selection(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    let (dir, shell, mut view) = right_group(cx);
    view.dispatch_action(crate::ShowMarkers);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScratchPad);
    view.run_until_parked();
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    next_frame(&mut view);
    (dir, shell, view)
}

fn hide_selected_tab_and_refresh(view: &mut VisualTestContext) -> gpui::Bounds<Pixels> {
    let start = view.debug_bounds(FIRST).unwrap();
    scroll(
        view,
        start.center(),
        ScrollDelta::Pixels(point(px(-1000.), px(0.))),
    );
    let hidden = view.debug_bounds(FIRST).unwrap();
    let edge = view.debug_bounds(LEFT).unwrap();
    assert!(hidden.right() <= edge.left(), "{hidden:?} {edge:?}");
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    next_frame(view);
    assert_eq!(view.debug_bounds(FIRST), Some(hidden));
    assert_eq!(view.debug_bounds(LEFT), Some(edge));
    start
}

#[gpui::test]
fn window_shortcut_reveals_the_already_selected_tab(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = group_with_hidden_selection(cx);
    width(&mut view, &shell, 250.);
    let start = hide_selected_tab_and_refresh(&mut view);
    view.update(|_, cx| {
        let shell = shell.read(cx);
        let pane = shell.pane_for(PanelKey::Properties, cx).unwrap();
        assert!(shell.active_panel(pane.entity_id().into(), cx));
    });
    view.simulate_keystrokes(PanelKey::Properties.shortcut().unwrap());
    view.run_until_parked();
    next_frame(&mut view);
    assert_eq!(view.debug_bounds(FIRST), Some(start));
    assert!(view.debug_bounds(LEFT).is_none());
}

#[gpui::test]
fn window_shortcut_reveals_the_already_selected_floating_tab(cx: &mut TestAppContext) {
    use crate::workbench::locations::selected;
    let (_dir, shell, mut main) = group_with_hidden_selection(cx);
    let id = main.update(|window, cx| {
        let id = shell
            .read(cx)
            .pane_for(PanelKey::Properties, cx)
            .unwrap()
            .entity_id()
            .into();
        shell.update(cx, |shell, cx| shell.float_panels(id, true, window, cx));
        id
    });
    main.run_until_parked();
    let (handle, area) = cx.read(|cx| shell.read(cx).frames.host(id).unwrap());
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(gpui::size(px(300.), px(500.)));
    child.run_until_parked();
    next_frame(&mut child);
    let start = hide_selected_tab_and_refresh(&mut child);
    assert!(cx.read(|cx| selected(area.read(cx), id)));
    main.simulate_keystrokes(PanelKey::Properties.shortcut().unwrap());
    main.run_until_parked();
    next_frame(&mut child);
    assert_eq!(child.debug_bounds(FIRST), Some(start));
    assert!(child.debug_bounds(LEFT).is_none());
}

#[gpui::test]
fn vertical_horizontal_and_diagonal_scrolling_stops_at_real_edges(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = right_group(cx);
    let start = view.debug_bounds(FIRST).unwrap();
    let score = view.debug_bounds("blue-tab-Score");
    let right = view.debug_bounds(RIGHT).unwrap();
    assert!(view.debug_bounds(LEFT).is_none());
    let at = start.center();
    for (x, y, total) in [(5., -12.5, 12.5), (-8., -1., 20.5), (0., 8., 12.5)] {
        scroll(&mut view, at, ScrollDelta::Pixels(point(px(x), px(y))));
        assert_eq!(
            view.debug_bounds(FIRST).unwrap().left(),
            start.left() - px(total)
        );
        assert_eq!(view.debug_bounds(RIGHT), Some(right));
        assert_eq!(
            view.debug_bounds(LEFT).unwrap().left() + px(1.),
            start.left()
        );
    }
    scroll(
        &mut view,
        right.center(),
        ScrollDelta::Lines(point(0., -50.)),
    );
    assert!(view.debug_bounds(RIGHT).is_none());
    assert!((view.debug_bounds(LAST).unwrap().right() - right.right()).abs() <= px(1.));
    assert_eq!(view.debug_bounds("blue-tab-Score"), score);
    scroll(&mut view, at, ScrollDelta::Lines(point(0., 50.)));
    assert_eq!(view.debug_bounds(FIRST), Some(start));
    assert!(view.debug_bounds(LEFT).is_none());
    width(&mut view, &shell, 580.);
    assert!(view.debug_bounds(RIGHT).is_none() && view.debug_bounds(LEFT).is_none());
}

#[gpui::test]
fn chevrons_browse_without_selecting_and_new_selection_reveals(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = right_group(cx);
    let assert_selected = |view: &mut VisualTestContext, key| {
        view.update(|_, cx| {
            let owner = shell.read(cx);
            let pane = owner.pane_for(key, cx).unwrap();
            assert!(
                owner.active_panel(pane.entity_id().into(), cx),
                "expected {key:?}"
            );
        });
    };
    let start = view.debug_bounds(FIRST).unwrap();
    let edge = view.debug_bounds(RIGHT).unwrap().right();
    // Stop with the trailing close target underneath the right chevron.
    let overlap = view.debug_bounds(MIDDLE).unwrap().right() - edge + px(5.);
    scroll(
        &mut view,
        start.center(),
        ScrollDelta::Pixels(point(-overlap, px(0.))),
    );
    click(&mut view, RIGHT);
    assert!(view.debug_bounds(LEFT).is_some());
    assert_eq!(
        view.debug_bounds(MIDDLE).unwrap().right() + px(1.),
        view.debug_bounds(RIGHT).unwrap().left()
    );
    click(&mut view, RIGHT);
    assert!(view.debug_bounds(RIGHT).is_none());
    assert!((view.debug_bounds(LAST).unwrap().right() - edge).abs() <= px(1.));
    assert!(view.debug_bounds("blue-tab-divider-Undo History").is_some());
    assert_selected(&mut view, crate::workbench::PanelKey::Properties);
    // Narrow the viewport until the middle tab can hide on the left too.
    width(&mut view, &shell, 250.);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let left = view.debug_bounds(LEFT).unwrap().left();
    let overlap = view.debug_bounds(MIDDLE).unwrap().left() - left - px(5.);
    scroll(
        &mut view,
        point(left + px(55.), start.center().y),
        ScrollDelta::Pixels(point(-overlap, px(0.))),
    );
    click(&mut view, LEFT);
    assert_eq!(
        view.debug_bounds(MIDDLE).unwrap().left() - px(1.),
        view.debug_bounds(LEFT).unwrap().right()
    );
    click(&mut view, LEFT);
    width(&mut view, &shell, 366.);
    assert_eq!(view.debug_bounds(FIRST), Some(start));
    assert_selected(&mut view, crate::workbench::PanelKey::Libraries);
    view.dispatch_action(crate::ShowUndoHistory);
    view.run_until_parked();
    assert_selected(&mut view, crate::workbench::PanelKey::UndoHistory);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    assert_selected(&mut view, crate::workbench::PanelKey::Libraries);
    // Overflow::edges updates the offset in prepaint and requests the next
    // frame. The headless window has no platform frame loop to deliver it.
    view.update(|window, cx| window.simulate_next_frame(cx));
    view.run_until_parked();
    let last = view.debug_bounds(LAST).unwrap().right();
    assert!(
        (last - edge).abs() <= px(1.),
        "last {last:?}, edge {edge:?}"
    );
    width(&mut view, &shell, 580.);
    assert!(view.debug_bounds(RIGHT).is_none() && view.debug_bounds(LEFT).is_none());
}

#[gpui::test]
fn keyboard_reveals_focused_tabs_without_selecting(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) = right_group(cx);
    let start = view.debug_bounds(FIRST).unwrap();
    click(&mut view, FIRST);
    for key in ["end", "home", "left", "right"] {
        view.simulate_keystrokes(key);
        view.run_until_parked();
        let last = matches!(key, "end" | "left");
        assert_eq!(view.debug_bounds(RIGHT).is_none(), last, "{key}");
        assert_eq!(view.debug_bounds(LEFT).is_some(), last, "{key}");
        assert!(view.debug_bounds("blue-tab-divider-Undo History").is_some());
    }
    assert_eq!(view.debug_bounds(FIRST), Some(start));
}

#[gpui::test]
fn dragging_trailing_half_appends_while_scrolled(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) = right_group(cx);
    let at = view.debug_bounds(FIRST).unwrap().center();
    scroll(&mut view, at, ScrollDelta::Pixels(point(px(-500.), px(0.))));
    let from = view.debug_bounds(MIDDLE).unwrap().center();
    let last = view.debug_bounds(LAST).unwrap();
    let to = point(last.right() - px(12.), from.y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(point(from.x + px(12.), from.y), MouseButton::Left, mods);
    view.run_until_parked();
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.run_until_parked();
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    assert!(view.debug_bounds(MIDDLE).unwrap().left() > view.debug_bounds(LAST).unwrap().left());
}

#[gpui::test]
fn floating_group_clamps_after_resize_and_close(cx: &mut TestAppContext) {
    use crate::workbench::{locations::selected, registry::PanelKey};
    let (_dir, shell, mut main) = right_group(cx);
    let id = main.update(|window, cx| {
        let id = shell
            .read(cx)
            .pane_for(PanelKey::Properties, cx)
            .unwrap()
            .entity_id()
            .into();
        shell.update(cx, |shell, cx| shell.float_panels(id, true, window, cx));
        id
    });
    main.run_until_parked();
    let (handle, area) = cx.read(|cx| shell.read(cx).frames.host(id).unwrap());
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(gpui::size(px(330.), px(500.)));
    child.run_until_parked();
    let edge = child.debug_bounds(RIGHT).unwrap();
    let suffix = child.debug_bounds("dock-tab-bar-suffix").unwrap();
    assert_eq!(suffix.left(), edge.right());
    assert_eq!(suffix.size.height, edge.size.height);
    scroll(
        &mut child,
        edge.center(),
        ScrollDelta::Pixels(point(px(0.), px(-1000.))),
    );
    assert!(child.debug_bounds(RIGHT).is_none() && child.debug_bounds(LEFT).is_some());
    assert!(cx.read(|cx| selected(area.read(cx), id)));
    assert_eq!(child.debug_bounds("dock-tab-bar-suffix"), Some(suffix));
    assert!(main.debug_bounds(LEFT).is_none());
    let last = child.debug_bounds(LAST).unwrap();
    child.simulate_mouse_move(last.center(), None, Modifiers::default());
    child.run_until_parked();
    click(&mut child, "blue-close-tab-Libraries");
    assert!(child.debug_bounds(LAST).is_none());
    assert!((child.debug_bounds(MIDDLE).unwrap().right() - suffix.left()).abs() <= px(1.));
    child.simulate_resize(gpui::size(px(620.), px(500.)));
    child.run_until_parked();
    assert!(child.debug_bounds(LEFT).is_none() && child.debug_bounds(RIGHT).is_none());
}
