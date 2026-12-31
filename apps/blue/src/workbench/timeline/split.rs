//! View-only split sizing between the score layer headers and the timeline.
//! A press captures one host and geometry and commits only on release.
use super::Timeline;
use crate::style::{scale, unit};
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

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

pub(in crate::workbench) struct SplitWidthChanged;

impl EventEmitter<SplitWidthChanged> for Timeline {}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    width: f32,
    resize: Option<Resize<Frame>>,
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
            .child(Timeline::capture(cx))
    }

    fn handle(&self, extent: f32, cx: &Context<Timeline>) -> impl IntoElement {
        Timeline::handle(
            Handle {
                id: "score-split-divider",
                label: "Resize score layer headers and timeline",
                focus: &self.focus,
                extent,
                stacked: false,
                dragging: self.resize.is_some(),
                key: (),
            },
            cx,
        )
    }
}

impl Editor<Frame> for Timeline {
    fn resizing(&self) -> bool {
        self.split.resize.is_some()
    }
    fn resize(&mut self) -> &mut Option<Resize<Frame>> {
        &mut self.split.resize
    }
    fn split_frame(&self, _: (), window: &Window, _: &App) -> Frame {
        self.split.frame(window)
    }
    fn extent(&self, _: (), frame: Frame) -> f32 {
        self.split.extent(frame)
    }
    fn limit(_: (), frame: Frame, extent: f32) -> f32 {
        frame.limit(extent)
    }
    fn commit(&mut self, _: (), _: Frame, extent: f32, cx: &mut Context<Self>) {
        self.split.width = extent;
        cx.emit(SplitWidthChanged);
    }
    fn prepare_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.settle_timeline_draft_on_press(window, cx) {
            return false;
        }
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_tempo_drag(cx);
        self.cancel_placement(cx);
        self.cancel_layer_activity(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        true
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
