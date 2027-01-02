//! One scroll position per group. Kit still owns tab layout, focus and dragging.
use crate::style::{palette, unit};
use gpui_kit::{
    component::{ActiveTheme, Icon, IconName, tab::TabBar},
    *,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Default)]
pub(super) struct Overflow {
    handle: ScrollHandle,
    active: Rc<Cell<Option<ActiveTab>>>,
    count: Rc<Cell<usize>>,
}

// Only changes to these inputs should override manual tab browsing.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ActiveTab {
    pub panel: EntityId,
    pub index: usize,
    pub rem_size: Pixels,
    pub request: u64,
}

#[derive(Clone, Copy)]
enum Edge {
    Left,
    Right,
}

impl Overflow {
    pub(super) fn wrap(
        &self,
        bar: TabBar,
        active: ActiveTab,
        count: usize,
    ) -> impl IntoElement + use<> {
        let strip = self.clone();
        div()
            .relative()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .debug_selector(|| "dock-tabs-strip".into())
            .child(self.wheel_listener())
            .child(bar.track_scroll(&self.handle))
            .child(
                canvas(
                    move |_, window, cx| {
                        strip.count.set(count);
                        strip.edges(active, window, cx)
                    },
                    |_, buttons, window, cx| {
                        for mut button in buttons {
                            button.paint(window, cx);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
    }

    // Register before Kit's line-wheel capture and native horizontal scroller.
    // Claim even a delta into a hard stop, but leave menus and the toolbar alone.
    fn wheel_listener(&self) -> impl IntoElement + use<> {
        let strip = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let owner = window.current_view();
                let line = window.line_height();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if !phase.capture()
                        || !hitbox.should_handle_scroll(window)
                        || !strip.handle.bounds().contains(&event.position)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    let delta = event.delta.pixel_delta(line);
                    let step = if delta.x.abs() >= delta.y.abs() {
                        delta.x
                    } else {
                        delta.y
                    };
                    if f32::from(step).is_finite() && strip.scroll(strip.start() - step) {
                        cx.notify(owner);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    // Work in positive distances from the beginning of the unscrolled row.
    fn start(&self) -> Pixels {
        -self.handle.offset().x
    }

    fn end(&self) -> Pixels {
        // Kit's final child is a flexible drop target, not another tab.
        let Some(last) = self
            .count
            .get()
            .checked_sub(1)
            .and_then(|ix| self.handle.bounds_for_item(ix))
        else {
            return px(0.);
        };
        (last.right() - self.handle.bounds().right()).clamp(px(0.), self.handle.max_offset().x)
    }

    fn scroll(&self, start: Pixels) -> bool {
        let next = start.clamp(px(0.), self.end());
        if self.start() == next {
            return false;
        }
        self.handle.set_offset(point(-next, px(0.)));
        true
    }

    fn inset(&self, window: &Window) -> Pixels {
        window
            .pixel_snap(unit(22.).to_pixels(window.rem_size()))
            .min(self.handle.bounds().size.width / 3.)
    }

    fn reveal_tab(&self, index: usize, window: &Window) -> bool {
        let Some(tab) = self.handle.bounds_for_item(index) else {
            return false;
        };
        let viewport = self.handle.bounds();
        let inset = self.inset(window);
        // Reserve space for the overlays, allowing the nearest one to vanish
        // when clamped to the first or last tab.
        let left = tab.left() - viewport.left() - inset;
        let right = tab.right() - viewport.right() + inset;
        self.scroll(self.start().max(right).min(left))
    }

    pub(super) fn tab_bounds(&self, index: usize) -> Option<Bounds<Pixels>> {
        if index >= self.count.get() {
            return None;
        }
        let mut tab = self.handle.bounds_for_item(index)?;
        tab.origin += self.handle.offset();
        Some(tab)
    }

    pub(super) fn reveal(&self, index: usize, window: &mut Window) {
        if index < self.count.get() && self.reveal_tab(index, window) {
            window.refresh();
        }
    }

    fn browse(&self, edge: Edge, window: &Window) -> bool {
        let viewport = self.handle.bounds();
        let start = self.start();
        let inset = self.inset(window);
        // Compare the offsets that would align each tab with the inside
        // edge of the chevron. Strict progress skips an already aligned
        // edge, even when a tab is wider than the unobscured viewport.
        let tabs = (0..self.count.get()).filter_map(|i| self.handle.bounds_for_item(i));
        let target = match edge {
            Edge::Left => tabs
                .map(|tab| tab.left() - viewport.left() - inset)
                .rfind(|&offset| offset < start)
                .unwrap_or(px(0.)),
            Edge::Right => tabs
                .map(|tab| tab.right() - viewport.right() + inset)
                .find(|&offset| offset > start)
                .unwrap_or_else(|| self.end()),
        };
        self.scroll(target)
    }

    fn edges(&self, active: ActiveTab, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let viewport = self.handle.bounds();
        if viewport.size.width <= px(0.) {
            return Vec::new();
        }
        let start = self.start();
        let end = self.end();
        let changed = self.active.replace(Some(active)) != Some(active);
        if (changed && self.reveal_tab(active.index, window)) || self.scroll(start) {
            // The handle has this frame's exact item bounds only after Kit's
            // prepaint. Invalidate once to lay out the row at its new offset.
            window.request_animation_frame();
        }
        if cx.has_active_drag() {
            return Vec::new();
        }
        let mut buttons = Vec::new();
        if start > px(0.) {
            buttons.push(self.button(Edge::Left, window, cx));
        }
        if start < end {
            buttons.push(self.button(Edge::Right, window, cx));
        }
        buttons
    }

    fn button(&self, edge: Edge, window: &mut Window, cx: &mut App) -> AnyElement {
        let viewport = self.handle.bounds();
        let width = self.inset(window);
        let (id, label, icon, x, angle) = match edge {
            Edge::Left => (
                "dock-tabs-left",
                "Scroll tabs left",
                IconName::ChevronLeft,
                viewport.left(),
                90.,
            ),
            Edge::Right => (
                "dock-tabs-right",
                "Scroll tabs right",
                IconName::ChevronRight,
                viewport.right() - width,
                270.,
            ),
        };
        let strip = self.clone();
        let owner = window.current_view();
        let color = rgb(palette::PANEL_HEADER);
        let mut button = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(accesskit::Role::Button)
            .aria_label(label)
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .cursor_pointer()
            .bg(linear_gradient(
                angle,
                linear_color_stop(color, 0.68),
                linear_color_stop(color.opacity(0.), 1.),
            ))
            .border_b_1()
            .border_color(cx.theme().border)
            .hover(|s| s.bg(rgb(palette::BUTTON_HOVER)))
            .text_color(rgb(palette::FOREGROUND))
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if strip.browse(edge, window) {
                    cx.notify(owner);
                }
            })
            .child(Icon::new(icon).size(unit(14.)))
            .into_any_element();
        button.prepaint_as_root(
            point(x, viewport.top()),
            size(width, viewport.size.height).into(),
            window,
            cx,
        );
        button
    }
}
