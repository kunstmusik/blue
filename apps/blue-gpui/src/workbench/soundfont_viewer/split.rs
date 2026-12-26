//! Controlled split sizing for the SoundFont viewer's Instruments and Presets
//! tables. Horizontal (`>= 640 px`) and vertical (`< 640 px`) extents persist
//! independently without overwriting each other when the viewport narrows.
use super::SoundFontViewer;
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use crate::{
    style::{scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, prelude::FluentBuilder, *};
use std::{cell::Cell, rc::Rc};

pub(super) const WIDE_BREAKPOINT: f32 = 640.;
pub(super) const INITIAL_SPLIT: f32 = 200.;
pub(super) const MIN_TABLE_EXTENT: f32 = 140.;

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    host: AnyWindowHandle,
    wide: bool,
}

impl Frame {
    fn new(bounds: Bounds<Pixels>, wide: bool, window: &Window) -> Self {
        Self {
            bounds,
            rem: window.rem_size(),
            host: window.window_handle(),
            wide,
        }
    }

    fn limits(self) -> (f32, f32) {
        let factor = scale(self.rem);
        let total = if self.wide {
            self.bounds.size.width
        } else {
            self.bounds.size.height
        };
        let free = (f32::from(total / factor) - DIVIDER).max(0.);
        let min = MIN_TABLE_EXTENT.min(free * 0.5);
        let max = (free - MIN_TABLE_EXTENT).max(min);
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
    pub(super) fn new(cx: &mut Context<SoundFontViewer>) -> Self {
        Self {
            measured: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            width: window_layout::split(SplitKey::SoundFontViewerTablesH, cx)
                .unwrap_or(INITIAL_SPLIT),
            height: window_layout::split(SplitKey::SoundFontViewerTablesV, cx)
                .unwrap_or(INITIAL_SPLIT),
            resize: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.resize = None;
        self.width = INITIAL_SPLIT;
        self.height = INITIAL_SPLIT;
    }

    fn frame(&self, wide: bool, window: &Window) -> Frame {
        self.measured
            .get()
            .filter(|frame| {
                frame.host == window.window_handle()
                    && frame.rem == window.rem_size()
                    && frame.wide == wide
            })
            .unwrap_or_else(|| {
                Frame::new(
                    Bounds::new(
                        point(px(0.), px(0.)),
                        crate::window_frame::content_size(window),
                    ),
                    wide,
                    window,
                )
            })
    }

    fn extent(&self, frame: Frame) -> f32 {
        let committed = if frame.wide { self.width } else { self.height };
        self.resize
            .as_ref()
            .filter(|drag| drag.frame == frame)
            .map_or_else(|| frame.limit(committed), |drag| drag.preview)
    }

    fn commit(&mut self, frame: Frame, extent: f32, cx: &mut App) {
        let key = if frame.wide {
            self.width = extent;
            SplitKey::SoundFontViewerTablesH
        } else {
            self.height = extent;
            SplitKey::SoundFontViewerTablesV
        };
        window_layout::save_split(key, Some(extent), cx);
    }

    pub(super) fn element(
        &self,
        wide: bool,
        first: impl IntoElement,
        second: impl IntoElement,
        window: &Window,
        cx: &Context<SoundFontViewer>,
    ) -> Div {
        let frame = self.frame(wide, window);
        let extent = self.extent(frame);
        let measured = self.measured.clone();
        let view = cx.weak_entity();
        div()
            .size_full()
            .min_h(unit(if wide {
                MIN_TABLE_EXTENT
            } else {
                2. * MIN_TABLE_EXTENT + DIVIDER
            }))
            .flex()
            .when(!wide, |el| el.flex_col())
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let next = Frame::new(bounds, wide, window);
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
                            this.cancel_resize(cx);
                        }
                        cx.notify();
                    });
                });
            })
            .child(
                div()
                    .flex_none()
                    .min_w_0()
                    .min_h_0()
                    .when_else(
                        wide,
                        |el| el.w(unit(extent)).h_full(),
                        |el| el.h(unit(extent)).w_full(),
                    )
                    .child(first),
            )
            .child(self.handle(frame, extent, cx))
            .child(div().flex_1().min_w_0().min_h_0().child(second))
            .child(SoundFontViewer::capture(cx))
    }

    fn handle(&self, frame: Frame, extent: f32, cx: &Context<SoundFontViewer>) -> impl IntoElement {
        SoundFontViewer::handle(
            Handle {
                id: "soundfont-tables-divider",
                label: "Resize instruments and presets tables",
                focus: &self.focus,
                extent,
                stacked: !frame.wide,
                dragging: self.resize.is_some(),
                key: (),
            },
            cx,
        )
    }
}

impl Editor<Frame> for SoundFontViewer {
    fn resizing(&self) -> bool {
        self.split.resize.is_some()
    }
    fn resize(&mut self) -> &mut Option<Resize<Frame>> {
        &mut self.split.resize
    }
    fn split_frame(&self, _: (), window: &Window, _: &App) -> Frame {
        self.split.frame(self.wide, window)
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
