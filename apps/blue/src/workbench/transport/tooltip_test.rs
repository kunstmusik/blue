use super::{live, palette};
use crate::style::TextRole;
use crate::style::probe::{Probe, named_nodes};
use gpui_kit::{self as gpui, base::test_support::find, component::Root};
use gpui_kit::{
    AppContext, Background, Context, FocusHandle, IntoElement, Modifiers, ParentElement, Render,
    Role, Styled, TestAppContext, VisualTestContext, Window, component::ActiveTheme, div, point,
    px, rgb, size,
};
use std::time::Duration;

struct Toolbar(FocusHandle);

impl Render for Toolbar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .justify_end()
            .items_start()
            .child(live(cx).track_focus(&self.0).on_click(|_, _, _| {}))
    }
}

#[gpui::test]
fn transient_overlay_managed_hint_fits_near_the_right_edge(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let probe = Probe::start();
    let (_, view) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let toolbar = cx.new(|_| Toolbar(focus));
        Root::new(toolbar, window, cx)
    });
    view.simulate_resize(size(px(340.), px(170.)));
    view.simulate_accessibility_activation();
    view.run_until_parked();
    let name = "All Notes Off";
    let buttons = named_nodes(view, Role::Button, name);
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0]["description"], "Release all managed notes");
    probe.assert_label(name, TextRole::Callout, rgb(palette::BRIGHT).into());
    let at = view.update(|window, _| find(window, &[], &name.into()).unwrap().bounds().center());
    let assert_tooltip = |view: &mut VisualTestContext, shown: bool| {
        view.executor().advance_clock(Duration::from_secs(1));
        view.run_until_parked();
        view.update(|window, cx| {
            window.draw(cx).clear(cx);
            let button = find(window, &[], &name.into()).unwrap();
            assert_eq!(button.focused(), Some(true));
            let fill: Background = cx.theme().tokens.popover.into();
            let viewport = window.viewport_size().scale(window.scale_factor());
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let tooltips = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "Tooltip")
                .count();
            assert_eq!(tooltips, usize::from(shown));
            // A rounded background can be painted as multiple quads.
            let mut painted = false;
            for q in window
                .painted_quads()
                .into_iter()
                .filter(|q| q.background == fill)
            {
                painted = true;
                let bounds = q.bounds;
                assert!(
                    bounds.left().0 >= 0.
                        && bounds.top().0 >= 0.
                        && bounds.right() <= viewport.width
                        && bounds.bottom() <= viewport.height
                        && !bounds.is_empty(),
                    "{bounds:?} in {viewport:?}"
                );
            }
            assert_eq!(painted, shown);
        })
    };
    assert_tooltip(view, false);
    view.simulate_mouse_move(at, None, Modifiers::default());
    assert_tooltip(view, true);
    // A press dismisses the hint until the pointer leaves and enters again.
    view.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::default());
    assert_tooltip(view, false);
    view.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::default());
    assert_tooltip(view, false);
    view.simulate_mouse_move(point(px(10.), px(155.)), None, Modifiers::default());
    view.simulate_mouse_move(at, None, Modifiers::default());
    assert_tooltip(view, true);
    view.simulate_mouse_move(point(px(10.), px(155.)), None, Modifiers::default());
    assert_tooltip(view, false);
}
