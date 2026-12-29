//! The window frame for desktops that draw none, such as GNOME on Wayland.
//! The toolkit draws the border and shadow there. Blue adds the title bar and
//! covers the resize band so that the content below gets no press there.
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        ActiveTheme as _, TITLE_BAR_HEIGHT, Theme, TitleBar, WindowExt as _, window_paddings,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{collections::HashMap, rc::Rc};

const TITLE_BAR: f32 = 34.;
/// Each side of the visible frame edge, as the toolkit's resize cursor.
const RESIZE_BAND: Pixels = px(4.);
/// The toolkit's frame border.
const BORDER: Pixels = px(1.);
/// Ordinary menus may extend over the bar. Kit stacks modal backdrops above
/// those menus, so keep client-side window controls reachable during a dialog.
fn bar_priority(window: &mut Window, cx: &mut App) -> usize {
    if window.has_active_dialog(cx) {
        base::TOP_PRIORITY - 1
    } else {
        base::POPUP_PRIORITY - 1
    }
}

// GPUI cannot read a title back on Linux, so keep what each window was given.
#[derive(Default)]
struct Titles(HashMap<WindowId, SharedString>);
impl Global for Titles {}

pub(crate) fn forget_title(id: WindowId, cx: &mut App) {
    if cx.has_global::<Titles>() {
        cx.global_mut::<Titles>().0.remove(&id);
    }
}

pub(crate) fn set_title(window: &mut Window, cx: &mut App, title: &str) {
    window.set_window_title(title);
    cx.default_global::<Titles>()
        .0
        .insert(window.window_handle().window_id(), title.to_owned().into());
    window.refresh();
}

pub(crate) fn title(window: &Window, cx: &App) -> SharedString {
    cx.try_global::<Titles>()
        .and_then(|titles| titles.0.get(&window.window_handle().window_id()).cloned())
        .unwrap_or_else(|| "Blue".into())
}

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

// The toolkit draws its close button only on Linux, so tests keep the handler.
#[cfg(test)]
#[derive(Default)]
struct Closers(HashMap<WindowId, Close>);
#[cfg(test)]
impl Global for Closers {}

#[cfg(test)]
pub(crate) fn press_close(window: &mut Window, cx: &mut App) {
    let close = cx.global::<Closers>().0[&window.window_handle().window_id()].clone();
    close(window, cx);
}

// The test platform ignores resize requests, so tests keep them.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Requested(pub(crate) Vec<ResizeEdge>);
#[cfg(test)]
impl Global for Requested {}

fn requested(edge: ResizeEdge, _cx: &mut App) -> ResizeEdge {
    #[cfg(test)]
    _cx.default_global::<Requested>().0.push(edge);
    edge
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct TitlePresses(pub(crate) usize);
#[cfg(test)]
impl Global for TitlePresses {}

fn title_text(title: SharedString) -> Div {
    let text = div()
        .debug_selector(|| "window-title".into())
        .flex_1()
        .min_w_0()
        .truncate()
        .blue_text(TextRole::Body)
        .child(title);
    #[cfg(test)]
    let text = text.on_mouse_down(MouseButton::Left, |_, _, cx| {
        cx.default_global::<TitlePresses>().0 += 1;
    });
    text
}

/// Wrap a window's whole content. `close` must ask what closing otherwise asks.
pub(crate) fn frame(
    content: impl IntoElement,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    place_notifications(window, cx);
    if !matches!(window.window_decorations(), Decorations::Client { .. }) {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .blue_text(TextRole::Body)
            .child(content)
            .into_any_element();
    }
    let close: Close = Rc::new(close);
    #[cfg(test)]
    cx.default_global::<Closers>()
        .0
        .insert(window.window_handle().window_id(), close.clone());
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            // The toolkit's dialog layer covers the whole window. Draw the bar
            // above it so the window can still be moved and minimized. Closing
            // stays as with the system's button, which a project dialog refuses.
            deferred(
                div().flex_shrink_0().occlude().child(
                    TitleBar::new()
                        .h(unit(TITLE_BAR))
                        // The colors of the menu row below it.
                        .bg(rgb(palette::SURFACE))
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .on_close_window(move |_, window, cx| close(window, cx))
                        .child(title_text(title(window, cx))),
                ),
            )
            .with_priority(bar_priority(window, cx)),
        )
        .child(
            div()
                .debug_selector(|| "window-content".into())
                .blue_text(TextRole::Body)
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(content),
        )
        .when(window.is_resizable(), |frame| {
            frame.child(resize_band(window))
        })
        .into_any_element()
}

// The toolkit measures notifications from inside the frame and allows for a
// title bar at 100% zoom.
fn place_notifications(window: &Window, cx: &mut App) {
    const GAP: Pixels = px(16.);
    let top = match window.window_decorations() {
        Decorations::Client { .. } => bar_height(window) + GAP,
        Decorations::Server => TITLE_BAR_HEIGHT + GAP,
    };
    if cx.theme().notification.margins.top != top {
        Theme::global_mut(cx).notification.margins.top = top;
    }
}

fn bar_height(window: &Window) -> Pixels {
    unit(TITLE_BAR).to_pixels(window.rem_size())
}

/// The height for a part of a centered dialog that would otherwise be `wanted`
/// high, in a dialog that adds `chrome` around it. A dialog is centered in the
/// whole window, so it keeps the bar's height free at both ends. With desktop
/// frames this is `wanted`. Without the room, the dialog stays usable and may
/// reach under the bar.
pub(crate) fn dialog_height(
    wanted: Pixels,
    chrome: impl Into<AbsoluteLength>,
    window: &Window,
) -> Pixels {
    if !matches!(window.window_decorations(), Decorations::Client { .. }) {
        return wanted;
    }
    let pad = window_paddings(window);
    let bar = bar_height(window) + BORDER;
    let room = window.viewport_size().height - pad.top - pad.bottom - bar - bar;
    let chrome = chrome.into().to_pixels(window.rem_size());
    let least = |units| unit(units).to_pixels(window.rem_size());
    wanted.min((room - chrome).max(least(240.) - chrome).max(least(96.)))
}

/// What the frame and title bar take from the window.
pub(crate) fn overhead(window: &Window) -> Size<Pixels> {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return Size::default();
    };
    let pad = window_paddings(window);
    let border = |tiled| if tiled { px(0.) } else { BORDER };
    let title = bar_height(window);
    size(
        pad.left + pad.right + border(tiling.left) + border(tiling.right),
        pad.top + pad.bottom + border(tiling.top) + border(tiling.bottom) + title,
    )
}

/// The space the content has: the window without the frame and title bar.
pub(crate) fn content_size(window: &Window) -> Size<Pixels> {
    window.viewport_size() - overhead(window)
}

// The toolkit starts a resize only when a press bubbles up to its frame, so a
// scrollbar or control at the edge keeps it. Cover the band instead: what is
// behind is not hovered, and open menus still see a press outside themselves.
fn resize_band(window: &Window) -> impl IntoElement {
    let viewport = window.viewport_size();
    let layer = canvas(
        |_, window, _| {
            let Decorations::Client { tiling } = window.window_decorations() else {
                return Vec::new();
            };
            resize_zones(window.viewport_size(), window_paddings(window), tiling)
                .into_iter()
                .map(|(edge, bounds)| {
                    let hitbox =
                        window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll);
                    (edge, hitbox)
                })
                .collect()
        },
        |_, zones: Vec<(ResizeEdge, Hitbox)>, window, _| {
            for (edge, hitbox) in &zones {
                window.set_cursor_style(resize_cursor(*edge), hitbox);
            }
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let Some((edge, _)) = zones.iter().find(|(_, zone)| zone.is_hovered(window)) else {
                    return;
                };
                if phase != DispatchPhase::Bubble {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                if event.button == MouseButton::Left {
                    base::TextSelection::end(window, cx);
                    cx.stop_active_drag(window);
                    window.start_window_resize(requested(*edge, cx));
                }
            });
        },
    )
    .w(viewport.width)
    .h(viewport.height);
    deferred(anchored().position(Point::default()).child(layer)).with_priority(usize::MAX)
}

/// The sides and corners that resize, corners last so that they are on top.
/// Tiled sides do not resize.
fn resize_zones(
    window: Size<Pixels>,
    insets: Edges<Pixels>,
    tiling: Tiling,
) -> Vec<(ResizeEdge, Bounds<Pixels>)> {
    let band = RESIZE_BAND + RESIZE_BAND;
    let (left, top) = (insets.left - RESIZE_BAND, insets.top - RESIZE_BAND);
    let right = window.width - insets.right - RESIZE_BAND;
    let bottom = window.height - insets.bottom - RESIZE_BAND;
    let (width, height) = (right - left + band, bottom - top + band);
    let (l, t, r, b) = (!tiling.left, !tiling.top, !tiling.right, !tiling.bottom);
    [
        (t, ResizeEdge::Top, left, top, width, band),
        (b, ResizeEdge::Bottom, left, bottom, width, band),
        (l, ResizeEdge::Left, left, top, band, height),
        (r, ResizeEdge::Right, right, top, band, height),
        (t && l, ResizeEdge::TopLeft, left, top, band, band),
        (t && r, ResizeEdge::TopRight, right, top, band, band),
        (b && l, ResizeEdge::BottomLeft, left, bottom, band, band),
        (b && r, ResizeEdge::BottomRight, right, bottom, band, band),
    ]
    .into_iter()
    .filter(|zone| zone.0)
    .map(|(_, edge, x, y, w, h)| (edge, Bounds::new(point(x, y), size(w, h))))
    .collect()
}

fn resize_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

#[cfg(test)]
pub(crate) mod tests;
