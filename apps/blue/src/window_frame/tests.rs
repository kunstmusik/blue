//! Resize zones and presses at the edges of a client-decorated window. Linux
//! keeps a 20 px shadow around the frame and other test platforms keep none, so
//! positions come from the window's own paddings.
use super::{Requested, TitlePresses, frame, resize_zones};
use gpui_kit::{
    self as gpui, Anchor, AppContext as _, Bounds, Context, Decorations, Edges,
    InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Render,
    ResizeEdge, Styled as _, TestAppContext, Tiling, VisualTestContext, Window, WindowBounds,
    WindowOptions, anchored,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::Button,
        menu::{DropdownMenu as _, PopupMenuItem},
        window_paddings,
    },
    deferred, div, point,
    prelude::FluentBuilder as _,
    px, size,
};
use std::{cell::Cell, cmp::Ordering, rc::Rc};

/// The dialog that `view` shows starts below the title bar and notifications
/// do too, in low windows and at high zoom. The window must be decorated.
pub(crate) fn assert_dialog_stays_below_the_bar(view: &mut VisualTestContext) {
    for (height, percent) in [(600., 100), (400., 100), (800., 150), (600., 150)] {
        for _ in 0..10 {
            let now = view.update(|_, cx| crate::zoom::percent(cx));
            match now.cmp(&percent) {
                Ordering::Less => view.dispatch_action(crate::zoom::ZoomIn),
                Ordering::Greater => view.dispatch_action(crate::zoom::ActualSize),
                Ordering::Equal => break,
            }
            view.run_until_parked();
        }
        view.simulate_resize(size(px(1100.), px(height)));
        view.update(|window, _| window.refresh());
        view.run_until_parked();
        let content = view.debug_bounds("window-content").unwrap().top();
        let dialog = view.debug_bounds("dialog-0").expect("an open dialog");
        assert!(dialog.top() >= content, "{height} {percent}% {dialog:?}");
        view.update(|window, cx| {
            // Measured from inside the frame, below its shadow and border.
            let bar = content - window_paddings(window).top - px(1.);
            assert_eq!(
                cx.theme().notification.margins.top,
                bar + px(16.),
                "{percent}%"
            );
        });
    }
}

#[test]
fn each_side_and_corner_resizes_from_both_halves_of_the_band() {
    use ResizeEdge::*;
    let window = size(px(440.), px(340.));
    let shadow = Edges::all(px(20.));
    let edge = |x: f32, y: f32, tiling| {
        resize_zones(window, shadow, tiling)
            .into_iter()
            .rev()
            .find(|(_, zone)| zone.contains(&point(px(x), px(y))))
            .map(|(edge, _)| edge)
    };
    // The frame spans 20..420 by 20..320.
    for offset in [-3., 3.] {
        for (x, y, expected) in [
            (20. + offset, 170., Left),
            (420. + offset, 170., Right),
            (220., 20. + offset, Top),
            (220., 320. + offset, Bottom),
            (20. + offset, 20. + offset, TopLeft),
            (420. + offset, 20. + offset, TopRight),
            (20. + offset, 320. + offset, BottomLeft),
            (420. + offset, 320. + offset, BottomRight),
        ] {
            assert_eq!(edge(x, y, Tiling::default()), Some(expected), "{x} {y}");
        }
    }
    for (x, y) in [(15., 170.), (25., 170.), (220., 25.), (5., 5.), (20., 335.)] {
        assert_eq!(edge(x, y, Tiling::default()), None, "{x} {y}");
    }
    let tiled_left = Tiling {
        left: true,
        ..Tiling::default()
    };
    assert_eq!(edge(20., 170., tiled_left), None);
    assert_eq!(edge(20., 20., tiled_left), Some(Top));
}

/// Content that keeps every press, as a scrollbar at the window's edge does.
/// With `covering` it also lies over the title bar and the whole window.
struct Greedy {
    presses: Rc<Cell<usize>>,
    covering: bool,
}

impl Render for Greedy {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let presses = self.presses.clone();
        let keep = move |_: &_, _: &mut Window, cx: &mut gpui::App| {
            presses.set(presses.get() + 1);
            cx.stop_propagation();
        };
        let viewport = window.viewport_size();
        let content = div()
            .size_full()
            .child(Button::new("menu").label("Menu").dropdown_menu_with_anchor(
                Anchor::TopLeft,
                |menu, _, _| {
                    menu.item(PopupMenuItem::element(|_, _| {
                        div().debug_selector(|| "open-item".into()).child("Item")
                    }))
                },
            ))
            .when(self.covering, |content| {
                content.child(
                    deferred(
                        anchored().position(point(px(0.), px(0.))).child(
                            div()
                                .w(viewport.width)
                                .h(viewport.height)
                                .occlude()
                                .on_mouse_down(MouseButton::Left, keep.clone())
                                .on_mouse_down(MouseButton::Right, keep.clone())
                                .on_mouse_down(MouseButton::Middle, keep),
                        ),
                    )
                    .with_priority(gpui::base::POPUP_PRIORITY),
                )
            });
        frame(content, |_, _| {}, window, cx)
    }
}

fn open(
    cx: &mut TestAppContext,
    covering: bool,
    resizable: bool,
) -> (Rc<Cell<usize>>, VisualTestContext) {
    crate::test_support::init(cx);
    let presses = Rc::new(Cell::new(0));
    let counted = presses.clone();
    let handle = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                size(px(600.), px(400.)),
            ))),
            is_resizable: resizable,
            ..Default::default()
        };
        gpui::open_window(options, cx, move |_, cx| {
            cx.new(|_| Greedy {
                presses: counted,
                covering,
            })
        })
    });
    let handle = cx.foreground_executor().block_test(handle).unwrap().0;
    let mut view = VisualTestContext::from_window(handle, cx);
    decorate(&mut view, Tiling::default());
    (presses, view)
}

pub(crate) fn decorate(view: &mut VisualTestContext, tiling: Tiling) {
    let handle = view.update(|window, _| window.window_handle());
    view.simulate_window_decorations_change(handle, Decorations::Client { tiling });
    view.update(|window, _| window.refresh());
    view.run_until_parked();
}

/// A point 2 px inside each side and corner of the visible frame.
fn band(view: &mut VisualTestContext) -> [(f32, f32, ResizeEdge); 8] {
    use ResizeEdge::*;
    view.update(|window, _| {
        let pad = window_paddings(window);
        let viewport = window.viewport_size();
        let (left, top) = (f32::from(pad.left) + 2., f32::from(pad.top) + 2.);
        let right = f32::from(viewport.width - pad.right) - 2.;
        let bottom = f32::from(viewport.height - pad.bottom) - 2.;
        [
            (left, 200., Left),
            (right, 200., Right),
            (300., top, Top),
            (300., bottom, Bottom),
            (left, top, TopLeft),
            (right, top, TopRight),
            (left, bottom, BottomLeft),
            (right, bottom, BottomRight),
        ]
    })
}

fn press(view: &mut VisualTestContext, x: f32, y: f32, button: MouseButton) -> Vec<ResizeEdge> {
    let at = point(px(x), px(y));
    view.simulate_mouse_down(at, button, Modifiers::default());
    view.simulate_mouse_up(at, button, Modifiers::default());
    view.run_until_parked();
    view.update(|_, cx| std::mem::take(&mut cx.default_global::<Requested>().0))
}

#[gpui::test]
fn presses_in_the_resize_band_never_reach_the_content(cx: &mut TestAppContext) {
    let (presses, mut view) = open(cx, true, true);
    assert_eq!(press(&mut view, 300., 200., MouseButton::Left), []);
    assert_eq!(presses.replace(0), 1);
    for (x, y, edge) in band(&mut view) {
        assert_eq!(press(&mut view, x, y, MouseButton::Left), [edge], "{x} {y}");
        for button in [MouseButton::Right, MouseButton::Middle] {
            assert_eq!(press(&mut view, x, y, button), [], "{x} {y}");
        }
        assert_eq!(presses.get(), 0, "{x} {y}");
    }
}

#[gpui::test]
fn a_fixed_window_has_no_resize_band(cx: &mut TestAppContext) {
    let (presses, mut view) = open(cx, true, false);
    for (x, y, _) in band(&mut view) {
        assert_eq!(press(&mut view, x, y, MouseButton::Left), [], "{x} {y}");
        assert_eq!(presses.replace(0), 1, "{x} {y}");
    }
}

#[gpui::test]
fn tiled_and_maximized_sides_do_not_resize(cx: &mut TestAppContext) {
    let (presses, mut view) = open(cx, true, true);
    decorate(
        &mut view,
        Tiling {
            left: true,
            ..Tiling::default()
        },
    );
    let [left, right, ..] = band(&mut view);
    assert_eq!(press(&mut view, left.0, left.1, MouseButton::Left), []);
    assert_eq!(presses.replace(0), 1);
    assert_eq!(
        press(&mut view, right.0, right.1, MouseButton::Left),
        [right.2]
    );
    // A maximized window reports every side as tiled.
    decorate(&mut view, Tiling::tiled());
    for (x, y, _) in band(&mut view) {
        assert_eq!(press(&mut view, x, y, MouseButton::Left), [], "{x} {y}");
        assert_eq!(presses.replace(0), 1, "{x} {y}");
    }
}

#[gpui::test]
fn a_press_at_the_edge_closes_an_open_menu_and_resizes(cx: &mut TestAppContext) {
    let (_presses, mut view) = open(cx, false, true);
    let [left, ..] = band(&mut view);
    let button = view.debug_bounds("window-content").unwrap().origin + point(px(20.), px(10.));
    view.simulate_click(button, Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds("open-item").is_some());
    assert_eq!(
        press(&mut view, left.0, left.1, MouseButton::Left),
        [left.2]
    );
    assert!(view.debug_bounds("open-item").is_none());
}

#[gpui::test]
fn the_title_bar_stays_usable_while_a_dialog_is_open(cx: &mut TestAppContext) {
    let (_presses, mut view) = open(cx, false, true);
    view.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog.title("Open")));
    view.run_until_parked();
    let title = view.debug_bounds("window-title").unwrap().center();
    view.simulate_click(title, Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(cx.default_global::<TitlePresses>().0, 1);
        assert!(window.has_active_dialog(cx));
    });
}

#[gpui::test]
fn a_dialog_keeps_a_usable_height_without_room(cx: &mut TestAppContext) {
    let (_, mut view) = open(cx, true, true);
    view.simulate_resize(size(px(600.), px(120.)));
    view.update(|window, _| {
        let rem = window.rem_size();
        let least = |units| crate::style::unit(units).to_pixels(rem);
        let part = super::dialog_height(px(900.), crate::style::unit(200.), window);
        assert_eq!(part, least(96.));
        assert_eq!(super::dialog_height(px(900.), px(0.), window), least(240.));
        assert_eq!(super::dialog_height(px(50.), px(0.), window), px(50.));
    });
}

#[gpui::test]
fn rendered_window_body_sets_inherited_text_on_each_frame(cx: &mut TestAppContext) {
    use crate::style::{BlueTypography, TextRole, measured, palette, probe::Probe};
    struct Content;
    impl Render for Content {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .size_full()
                .font_family("Roboto")
                .blue_text(TextRole::Title2)
                .text_color(gpui::rgb(palette::FOREGROUND))
                .child(frame(measured("Window body"), |_, _| {}, window, cx))
        }
    }
    crate::test_support::init(cx);
    let probe = Probe::start();
    // Match the desktop root so the client frame can observe modal layers.
    let handle = cx.open_window(gpui::size(px(760.), px(590.)), |window, cx| {
        let content = cx.new(|_| Content);
        gpui::component::Root::new(content, window, cx)
    });
    cx.run_until_parked();
    probe.assert_label(
        "Window body",
        TextRole::Body,
        gpui::rgb(palette::FOREGROUND).into(),
    );
    drop(probe);
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    let probe = Probe::start();
    decorate(&mut view, Tiling::default());
    probe.assert_label(
        "Window body",
        TextRole::Body,
        gpui::rgb(palette::FOREGROUND).into(),
    );
}

#[gpui::test]
fn rendered_empty_markers_use_muted_body(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    let (_folder, _shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let probe = Probe::start();
    view.simulate_keystrokes("shift-f4");
    view.run_until_parked();
    probe.assert_label(
        "No markers defined.",
        TextRole::Body,
        gpui::rgb(palette::MUTED).into(),
    );
}
