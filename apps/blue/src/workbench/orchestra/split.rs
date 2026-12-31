//! View-only split sizing. A press captures one host and geometry and changes
//! the remembered extent only on release.
use super::Orchestra;
use crate::style::{scale, unit};
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use gpui_kit::{base::ElementExt, component::scroll::ScrollableElement, prelude::FluentBuilder, *};
use std::{cell::Cell, rc::Rc};

const ARRANGEMENT_WIDTH: f32 = 300.;
const ARRANGEMENT_HEIGHT: f32 = 145.;
// Keep a scrollable minimum when the docks or high zoom leave less than
// the two tab strips, one code row and one selectable assignment.
const STACK_HEIGHT: f32 = 360.;
const EDITOR_HEIGHT: f32 = 202.;
// At the minimum width, allow two rows on each of the three Builder strips,
// the full Apply diagnostic and a padded code viewport. Keep this stable
// across receipts so the outer scrollbar does not jump on failure.
const APPLY_EDITOR_HEIGHT: f32 = 3. * 69. + 54. + 84.;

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

    fn stacked(self) -> bool {
        let factor = scale(self.rem);
        self.bounds.size.width < px(420.) * factor
    }

    fn limits(self) -> (f32, f32) {
        let factor = scale(self.rem);
        let (total, minimum, editor): (Pixels, f32, f32) = if self.stacked() {
            (
                self.bounds.size.height.max(px(STACK_HEIGHT) * factor),
                115.,
                EDITOR_HEIGHT,
            )
        } else {
            (self.bounds.size.width, 180., 280.)
        };
        let free = (f32::from(total / factor) - DIVIDER).max(0.);
        let min = minimum.min(free * 0.35);
        let max = (free - editor).max(free * 0.43);
        (min, max)
    }

    fn limit(self, extent: f32) -> f32 {
        let (min, max) = self.limits();
        extent.clamp(min, max)
    }
}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    width: f32,
    height: f32,
    resize: Option<Resize<Frame>>,
}

impl Split {
    pub(super) fn new(cx: &mut Context<Orchestra>) -> Self {
        Self {
            measured: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            width: crate::window_layout::split(crate::window_layout::SplitKey::OrchestraOuterH, cx)
                .unwrap_or(ARRANGEMENT_WIDTH),
            height: crate::window_layout::split(
                crate::window_layout::SplitKey::OrchestraOuterV,
                cx,
            )
            .unwrap_or(ARRANGEMENT_HEIGHT),
            resize: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.resize = None;
        self.width = ARRANGEMENT_WIDTH;
        self.height = ARRANGEMENT_HEIGHT;
    }

    pub(super) fn editor_width(&self, window: &Window) -> f32 {
        let frame = self.frame(window);
        let width = f32::from(frame.bounds.size.width / scale(frame.rem));
        if frame.stacked() {
            width
        } else {
            width - DIVIDER - self.extent(frame)
        }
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
        let committed = if frame.stacked() {
            self.height
        } else {
            self.width
        };
        self.resize
            .as_ref()
            .filter(|resize| resize.frame == frame)
            .map_or_else(|| frame.limit(committed), |resize| resize.preview)
    }

    fn commit(&mut self, frame: Frame, extent: f32, cx: &mut App) {
        let key = if frame.stacked() {
            self.height = extent;
            crate::window_layout::SplitKey::OrchestraOuterV
        } else {
            self.width = extent;
            crate::window_layout::SplitKey::OrchestraOuterH
        };
        crate::window_layout::save_split(key, Some(extent), cx);
    }

    pub(super) fn element(
        &self,
        arrangement: Div,
        editor: Div,
        shows_apply: bool,
        window: &Window,
        cx: &Context<Orchestra>,
    ) -> Div {
        let frame = self.frame(window);
        let stacked = frame.stacked();
        let extent = self.extent(frame);
        let min_height = match (stacked, shows_apply) {
            (true, true) => STACK_HEIGHT.max(extent + DIVIDER + APPLY_EDITOR_HEIGHT),
            (true, false) => STACK_HEIGHT,
            (false, true) => APPLY_EDITOR_HEIGHT,
            (false, false) => EDITOR_HEIGHT,
        };
        let extent = unit(extent);
        let measured = self.measured.clone();
        let view = cx.weak_entity();
        let content = div()
            .w(frame.bounds.size.width)
            .h(frame.bounds.size.height)
            .min_w(unit(258.))
            .min_h(unit(min_height))
            .flex()
            .flex_none()
            .when(stacked, |el| el.flex_col())
            .child(arrangement.flex_none().when_else(
                stacked,
                |el| el.h(extent).w_full(),
                |el| el.w(extent).h_full(),
            ))
            .child(self.handle(frame, cx))
            .child(editor.flex_1().min_w_0().min_h_0());
        div()
            .size_full()
            .overflow_hidden()
            .debug_selector(|| "orchestra".into())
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
            .child(div().size_full().child(content).overflow_scrollbar())
            .child(Orchestra::capture(cx))
    }

    fn handle(&self, frame: Frame, cx: &Context<Orchestra>) -> impl IntoElement {
        Orchestra::handle(
            Handle {
                id: "orchestra-divider",
                label: "Resize arrangement and instrument editor panels",
                focus: &self.focus,
                extent: self.extent(frame),
                stacked: frame.stacked(),
                dragging: self.resize.is_some(),
                key: (),
            },
            cx,
        )
    }
}

impl Editor<Frame> for Orchestra {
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
    fn commit(&mut self, _: (), frame: Frame, extent: f32, cx: &mut Context<Self>) {
        self.split.commit(frame, extent, cx);
    }
}
