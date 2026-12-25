//! View-only split sizing between the score layer headers and the timeline.
//! A press captures one host and geometry and commits only on release.
use super::Timeline;
use crate::style::{palette, scale, unit};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

pub(super) const DIVIDER: f32 = 12.;
// ScorePanel uses a 200-point first pane and a 12-point handle.
const DEFAULT_HEADER: f32 = 200.;
const MIN_HEADER: f32 = 80.;
const MIN_TIMELINE: f32 = 200.;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Frame {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    host: AnyWindowHandle,
}

impl Frame {
    fn new(bounds: Bounds<Pixels>, window: &Window) -> Self {
        Self {
            bounds,
            rem: window.rem_size(),
            host: window.window_handle(),
        }
    }

    fn limits(self) -> (f32, f32) {
        Self::width_limits(self.bounds.size.width, self.rem)
    }

    fn width_limits(width: Pixels, rem: Pixels) -> (f32, f32) {
        let total = f32::from(width / scale(rem));
        let free = (total - DIVIDER).max(0.);
        let min = MIN_HEADER.min(free);
        let max = (free - MIN_TIMELINE).max(min);
        (min, max)
    }

    fn limit(self, extent: f32) -> f32 {
        let (min, max) = self.limits();
        extent.clamp(min, max)
    }
}

struct Resize {
    frame: Frame,
    origin: Pixels,
    baseline: f32,
    preview: f32,
    _guards: [Subscription; 3],
}

pub(in crate::workbench) struct SplitWidthChanged;

impl EventEmitter<SplitWidthChanged> for Timeline {}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    width: f32,
    resize: Option<Resize>,
}

impl Split {
    pub(super) fn new(cx: &mut Context<Timeline>) -> Self {
        Self {
            measured: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            width: crate::window_layout::split(crate::window_layout::SplitKey::ScoreMain, cx)
                .unwrap_or(DEFAULT_HEADER),
            resize: None,
        }
    }

    pub(super) fn header_rem(&self, window: &Window) -> f32 {
        crate::style::rem_value(self.extent(self.frame(window)))
    }

    pub(super) fn width(&self) -> f32 {
        self.width
    }

    pub(super) fn set_width(&mut self, width: f32) {
        self.resize = None;
        self.width = width;
    }

    pub(super) fn reset_width(&mut self) {
        self.resize = None;
        self.width = DEFAULT_HEADER;
    }

    #[cfg(test)]
    pub(super) fn width_px(&self, window: &Window) -> f32 {
        self.extent(self.frame(window))
    }

    fn frame(&self, window: &Window) -> Frame {
        self.measured
            .get()
            .filter(|frame| frame.host == window.window_handle() && frame.rem == window.rem_size())
            .unwrap_or_else(|| {
                Frame::new(
                    Bounds::new(
                        point(px(0.), px(0.)),
                        crate::window_frame::content_size(window),
                    ),
                    window,
                )
            })
    }

    fn extent(&self, frame: Frame) -> f32 {
        self.resize
            .as_ref()
            .filter(|resize| resize.frame == frame)
            .map_or_else(|| frame.limit(self.width), |resize| resize.preview)
    }

    pub(super) fn container(
        &self,
        left: Div,
        right: Div,
        cx: &Context<Timeline>,
        extent_rem: f32,
    ) -> Div {
        let measured = self.measured.clone();
        let view = cx.weak_entity();
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let next = Frame::new(bounds, window);
                if measured.replace(Some(next)) == Some(next) {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this
                            .split
                            .resize
                            .as_ref()
                            .is_some_and(|drag| Some(drag.frame) != this.split.measured.get())
                        {
                            this.split.resize = None;
                        }
                        cx.notify();
                    });
                });
            })
            .child(
                div()
                    .id("score-header-viewport")
                    .w(rems(extent_rem))
                    .h_full()
                    .flex_none()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .child(
                        left.w(rems(extent_rem))
                            .min_w(unit(MIN_HEADER))
                            .h_full()
                            .flex_none(),
                    ),
            )
            .child(self.handle(extent_rem / crate::style::rem_value(1.), cx))
            .child(right.flex_1().min_w_0().h_full())
            .child(Self::mouse_capture(cx))
    }

    fn handle(&self, extent: f32, cx: &Context<Timeline>) -> impl IntoElement {
        div()
            .id("score-split-divider")
            .debug_selector(|| "score-split-divider".into())
            .role(Role::Splitter)
            .aria_label("Resize score layer headers and timeline")
            .aria_value(format!("{extent:.0} pixels"))
            .track_focus(&self.focus)
            .tab_index(0)
            .w(unit(DIVIDER))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette::SIDEBAR))
            .cursor_ew_resize()
            .hover(|style| style.bg(rgb(palette::BUTTON)))
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            .child(div().w(px(1.)).h_full().bg(rgba(palette::DIVIDER)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.press_score_divider(event.position.x, window, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                let delta = match event.keystroke.key.as_str() {
                    "left" => -step,
                    "right" => step,
                    "home" => f32::NEG_INFINITY,
                    "end" => f32::INFINITY,
                    _ => return,
                };
                cx.stop_propagation();
                this.cancel_score_resize(cx);
                let frame = this.split.frame(window);
                let extent = this.split.extent(frame);
                let next = frame.limit(extent + delta);
                if next != extent {
                    this.split.width = next;
                    cx.emit(SplitWidthChanged);
                    cx.notify();
                }
            }))
    }

    fn mouse_capture(cx: &Context<Timeline>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let move_view = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && move_view
                            .upgrade()
                            .is_some_and(|view| view.read(cx).split.resize.is_some())
                    {
                        let _ = move_view.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.move_score_divider(event.position.x, window, cx);
                            } else {
                                this.cancel_score_resize(cx);
                            }
                        });
                    }
                });
                let release_view = view.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && release_view
                            .upgrade()
                            .is_some_and(|view| view.read(cx).split.resize.is_some())
                    {
                        let _ = release_view.update(cx, |this, cx| {
                            if this.move_score_divider(event.position.x, window, cx)
                                && let Some(drag) = this.split.resize.take()
                            {
                                if drag.preview != drag.baseline {
                                    this.split.width = drag.preview;
                                    cx.emit(SplitWidthChanged);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }
                        });
                    }
                });
                let exit_view = view.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = exit_view.update(cx, |this, cx| this.cancel_score_resize(cx));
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

impl Timeline {
    fn press_score_divider(&mut self, origin: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if self.settle_timeline_draft_on_press(window, cx) {
            return;
        }
        self.cancel_score_resize(cx);
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_tempo_drag(cx);
        self.cancel_placement(cx);
        self.cancel_layer_activity(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        let frame = self.split.frame(window);
        let baseline = self.split.extent(frame);
        let focus = self.split.focus.clone();
        window.focus(&focus, cx);
        let view = cx.weak_entity();
        let host = frame.host;
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == host
                && view
                    .update(cx, |this, cx| this.cancel_score_resize(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.cancel_score_resize(cx);
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.cancel_score_resize(cx);
            }
        });
        self.split.resize = Some(Resize {
            frame,
            origin,
            baseline,
            preview: baseline,
            _guards: [escape, blur, activation],
        });
        cx.notify();
    }

    fn move_score_divider(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) -> bool {
        let frame = self.split.frame(window);
        let Some(drag) = self.split.resize.as_mut() else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_score_resize(cx);
            return false;
        }
        let delta = (x - drag.origin) / scale(frame.rem);
        let next = frame.limit(drag.baseline + f32::from(delta));
        if next != drag.preview {
            drag.preview = next;
            cx.notify();
        }
        cx.stop_propagation();
        true
    }

    fn cancel_score_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.split.resize.take().is_some();
        if changed {
            cx.notify();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, px};

    #[test]
    fn constrained_viewport_preserves_header_at_double_zoom() {
        let rem = px(crate::style::BASE_REM * 2.);
        assert_eq!(Frame::width_limits(px(320.), rem), (80., 80.));
        assert_eq!(Frame::width_limits(px(120.), rem), (48., 48.));
        assert_eq!(Frame::width_limits(px(800.), rem), (80., 188.));
    }
}
