//! Internal SplitPane controls. Kit still owns dock edges.
//! The editor retains the preview and its subscriptions until release or cancellation.
use crate::style::{palette, scale, unit};
use gpui_kit::{prelude::FluentBuilder, *};

pub(in crate::workbench) const DIVIDER: f32 = 12.;

pub(in crate::workbench) struct Handle<'a, K = ()> {
    pub id: &'static str,
    pub label: &'static str,
    pub focus: &'a FocusHandle,
    pub extent: f32,
    pub stacked: bool,
    pub dragging: bool,
    pub key: K,
}

fn key_delta(stacked: bool, key: &str, shift: bool) -> Option<f32> {
    let step = super::split_step(shift);
    match (stacked, key) {
        (false, "left") | (true, "up") => Some(-step),
        (false, "right") | (true, "down") => Some(step),
        (_, "home") => Some(f32::NEG_INFINITY),
        (_, "end") => Some(f32::INFINITY),
        _ => None,
    }
}

pub(in crate::workbench) struct Resize<F, K = ()> {
    pub frame: F,
    pub key: K,
    pub preview: f32,
    baseline: f32,
    stacked: bool,
    origin: Point<Pixels>,
    _guards: [Subscription; 3],
}

/// A frame compares host, zoom, measured bounds and any editor-specific constraints.
/// K identifies the control when one editor owns multiple splits.
pub(in crate::workbench) trait Editor<F: Copy + PartialEq + 'static, K: Copy + 'static = ()>:
    Sized + 'static
{
    fn resizing(&self) -> bool;
    fn resize(&mut self) -> &mut Option<Resize<F, K>>;
    fn split_frame(&self, key: K, window: &Window, cx: &App) -> F;
    fn extent(&self, key: K, frame: F) -> f32;
    fn limit(key: K, frame: F, extent: f32) -> f32;
    fn commit(&mut self, key: K, frame: F, extent: f32, cx: &mut Context<Self>);
    fn prepare_resize(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        true
    }

    fn cancel_resize(&mut self, cx: &mut Context<Self>) -> bool {
        if self.resize().take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    // The trailing pane grows when the pointer moves toward the leading edge.
    fn extent_delta(_key: K, delta: f32) -> f32 {
        delta
    }

    fn current_handle(
        &self,
        _key: K,
        _focus: &FocusHandle,
        _window: &Window,
        _cx: &Context<Self>,
    ) -> bool {
        true
    }

    fn handle(handle: Handle<K>, cx: &Context<Self>) -> Stateful<Div> {
        let Handle {
            id,
            label,
            focus,
            extent,
            stacked,
            dragging,
            key,
        } = handle;
        // The grip stays a hairline. The focus outline scales inside the hit area.
        let grip = div()
            .debug_selector(move || format!("{id}-grip"))
            .rounded_full()
            .bg(if dragging {
                rgb(palette::PRIMARY)
            } else {
                rgb(palette::MUTED)
            })
            .group_hover(id, |style| style.bg(rgb(palette::PRIMARY)))
            .when_else(
                stacked,
                |el| el.h(px(1.)).w(unit(40.)),
                |el| el.w(px(1.)).h(unit(40.)),
            );
        let element = div()
            .id(id)
            .debug_selector(move || id.into())
            .group(id)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_value(format!("{extent:.0} pixels"))
            .track_focus(focus)
            .tab_index(0)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when_else(
                dragging,
                |el| el.bg(rgb(palette::BUTTON_HOVER)),
                |el| {
                    el.bg(rgb(palette::SIDEBAR))
                        .hover(|style| style.bg(rgb(palette::DIALOG_DIVIDER)))
                },
            )
            .focus_visible(|style| style.border(unit(2.)).border_color(rgb(palette::FOCUS)))
            .when_else(
                stacked,
                |el| el.h(unit(DIVIDER)).w_full().cursor_row_resize(),
                |el| el.w(unit(DIVIDER)).h_full().cursor_ew_resize(),
            )
            .child(grip);
        Self::bind_handle(element, key, focus, stacked, cx)
    }

    fn bind_handle(
        element: Stateful<Div>,
        key: K,
        focus: &FocusHandle,
        stacked: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let focus = focus.clone();
        let keyboard = focus.clone();
        element
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if !this.current_handle(key, &focus, window, cx)
                        || !this.prepare_resize(window, cx)
                    {
                        return;
                    }
                    this.cancel_resize(cx);
                    let frame = this.split_frame(key, window, cx);
                    let baseline = this.extent(key, frame);
                    window.focus(&focus, cx);
                    let view = cx.weak_entity();
                    let host = window.window_handle();
                    let escape = cx.intercept_keystrokes(move |event, window, cx| {
                        if event.keystroke.key == "escape"
                            && window.window_handle() == host
                            && view
                                .update(cx, |this, cx| this.cancel_resize(cx))
                                .unwrap_or(false)
                        {
                            cx.stop_propagation();
                        }
                    });
                    let blur = cx.on_blur(&focus, window, |this, _, cx| {
                        this.cancel_resize(cx);
                    });
                    let activation = cx.observe_window_activation(window, |this, window, cx| {
                        if !window.is_window_active() {
                            this.cancel_resize(cx);
                        }
                    });
                    *this.resize() = Some(Resize {
                        key,
                        frame,
                        baseline,
                        preview: baseline,
                        stacked,
                        origin: event.position,
                        _guards: [escape, blur, activation],
                    });
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if !this.current_handle(key, &keyboard, window, cx) {
                    return;
                }
                let Some(delta) = key_delta(
                    stacked,
                    &event.keystroke.key,
                    event.keystroke.modifiers.shift,
                ) else {
                    return;
                };
                cx.stop_propagation();
                this.cancel_resize(cx);
                let frame = this.split_frame(key, window, cx);
                let current = this.extent(key, frame);
                let next = Self::limit(key, frame, current + Self::extent_delta(key, delta));
                if next != current {
                    this.commit(key, frame, next, cx);
                    cx.notify();
                }
            }))
    }

    fn update_resize(
        &mut self,
        position: Point<Pixels>,
        release: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.resize().as_ref().map(|drag| drag.key) else {
            return;
        };
        let frame = self.split_frame(key, window, cx);
        let Some(drag) = self.resize().as_mut() else {
            return;
        };
        if drag.frame != frame {
            self.cancel_resize(cx);
            return;
        }
        cx.stop_propagation();
        let delta = if drag.stacked {
            position.y - drag.origin.y
        } else {
            position.x - drag.origin.x
        };
        let next = Self::limit(
            key,
            frame,
            drag.baseline + Self::extent_delta(key, f32::from(delta / scale(window.rem_size()))),
        );
        if release {
            let changed = drag.baseline != next;
            *self.resize() = None;
            if changed {
                self.commit(key, frame, next, cx);
            }
            cx.notify();
        } else if next != drag.preview {
            drag.preview = next;
            cx.notify();
        }
    }

    fn capture(cx: &Context<Self>) -> impl IntoElement + use<Self, F, K> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moving = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = moving.upgrade().filter(|v| v.read(cx).resizing())
                    {
                        view.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.update_resize(event.position, false, window, cx);
                            } else {
                                this.cancel_resize(cx);
                            }
                        });
                    }
                });
                let releasing = view.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(view) = releasing.upgrade().filter(|v| v.read(cx).resizing())
                    {
                        view.update(cx, |this, cx| {
                            this.update_resize(event.position, true, window, cx)
                        });
                    }
                });
                let leaving = view.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = leaving.update(cx, |this, cx| this.cancel_resize(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::key_delta;

    #[test]
    fn keyboard_moves_only_on_the_split_axis_and_preserves_endpoints() {
        for (stacked, back, forward, other) in [
            (true, "up", "down", "right"),
            (false, "left", "right", "up"),
        ] {
            assert_eq!(key_delta(stacked, back, true), Some(-96.));
            assert_eq!(key_delta(stacked, forward, false), Some(24.));
            assert_eq!(key_delta(stacked, other, false), None);
            assert_eq!(key_delta(stacked, "home", false), Some(f32::NEG_INFINITY));
            assert_eq!(key_delta(stacked, "end", true), Some(f32::INFINITY));
        }
    }
}
