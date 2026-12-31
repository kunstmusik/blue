//! Controlled split sizing for PatternObject's vertical (`pattern-object.layers`)
//! and horizontal (`pattern-object.score`) panes.
use super::PatternEditor;
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use crate::{
    style::{scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

const DEFAULT_SIZE: f32 = 200.;
const MIN_LAYERS_FIRST: f32 = 60.;
const MIN_LAYERS_SECOND: f32 = 50.;
const MIN_SCORE_FIRST: f32 = 80.;
const MIN_SCORE_SECOND: f32 = 100.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SplitAxis {
    /// Vertical split between the pattern grid (first) and score text (second).
    Layers,
    /// Horizontal split between the row labels (first) and step grid (second).
    Score,
}

impl SplitAxis {
    fn key(self) -> SplitKey {
        match self {
            Self::Layers => SplitKey::PatternObjectLayers,
            Self::Score => SplitKey::PatternObjectScore,
        }
    }

    fn mins(self) -> (f32, f32) {
        match self {
            Self::Layers => (MIN_LAYERS_FIRST, MIN_LAYERS_SECOND),
            Self::Score => (MIN_SCORE_FIRST, MIN_SCORE_SECOND),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Frame {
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

    fn limit(self, axis: SplitAxis, extent: f32) -> f32 {
        let total = match axis {
            SplitAxis::Layers => self.bounds.size.height,
            SplitAxis::Score => self.bounds.size.width,
        };
        let free = (f32::from(total / scale(self.rem)) - DIVIDER).max(0.);
        let (min_first, min_second) = axis.mins();
        crate::workbench::geometry::first_pane(extent, free, min_first, min_second)
    }
}

pub(super) struct Splits {
    layers_frame: Rc<Cell<Option<Frame>>>,
    score_frame: Rc<Cell<Option<Frame>>>,
    layers_focus: FocusHandle,
    score_focus: FocusHandle,
    layers_height: f32,
    score_width: f32,
    resize: Option<Resize<Frame, SplitAxis>>,
}

impl Splits {
    pub(super) fn new(cx: &mut Context<PatternEditor>) -> Self {
        Self {
            layers_frame: Rc::default(),
            score_frame: Rc::default(),
            layers_focus: cx.focus_handle().tab_stop(true),
            score_focus: cx.focus_handle().tab_stop(true),
            layers_height: window_layout::split(SplitKey::PatternObjectLayers, cx)
                .unwrap_or(DEFAULT_SIZE),
            score_width: window_layout::split(SplitKey::PatternObjectScore, cx)
                .unwrap_or(DEFAULT_SIZE),
            resize: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.resize = None;
        self.layers_height = DEFAULT_SIZE;
        self.score_width = DEFAULT_SIZE;
    }

    pub(super) fn clear_frames(&mut self) {
        self.layers_frame.set(None);
        self.score_frame.set(None);
        self.resize = None;
    }

    pub(super) fn cancel(&mut self) -> bool {
        self.resize.take().is_some()
    }

    fn measured(&self, axis: SplitAxis) -> &Rc<Cell<Option<Frame>>> {
        match axis {
            SplitAxis::Layers => &self.layers_frame,
            SplitAxis::Score => &self.score_frame,
        }
    }

    fn focus(&self, axis: SplitAxis) -> &FocusHandle {
        match axis {
            SplitAxis::Layers => &self.layers_focus,
            SplitAxis::Score => &self.score_focus,
        }
    }

    fn committed(&self, axis: SplitAxis) -> f32 {
        match axis {
            SplitAxis::Layers => self.layers_height,
            SplitAxis::Score => self.score_width,
        }
    }

    fn commit(&mut self, axis: SplitAxis, value: f32, cx: &mut App) {
        match axis {
            SplitAxis::Layers => self.layers_height = value,
            SplitAxis::Score => self.score_width = value,
        }
        window_layout::save_split(axis.key(), Some(value), cx);
    }

    fn frame(&self, axis: SplitAxis, window: &Window) -> Frame {
        self.measured(axis)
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

    fn extent(&self, axis: SplitAxis, frame: Frame) -> f32 {
        self.resize
            .as_ref()
            .filter(|drag| drag.key == axis && drag.frame == frame)
            .map_or_else(
                || frame.limit(axis, self.committed(axis)),
                |drag| drag.preview,
            )
    }

    pub(super) fn layers_container(
        &self,
        first: Div,
        second: Div,
        window: &Window,
        cx: &Context<PatternEditor>,
    ) -> Div {
        let frame = self.frame(SplitAxis::Layers, window);
        let extent = self.extent(SplitAxis::Layers, frame);
        let measured = self.layers_frame.clone();
        let view = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let next = Frame::new(bounds, window);
                if measured.replace(Some(next)) == Some(next) {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.splits.resize.as_ref().is_some_and(|drag| {
                            drag.key == SplitAxis::Layers
                                && Some(drag.frame) != this.splits.layers_frame.get()
                        }) {
                            this.cancel_resize(cx);
                        }
                        cx.notify();
                    });
                });
            })
            .child(first.h(unit(extent)).flex_none().min_h_0())
            .child(self.handle(SplitAxis::Layers, extent, cx))
            .child(second.flex_1().min_h_0())
            .child(PatternEditor::capture(cx))
    }

    pub(super) fn score_container(
        &self,
        first: Div,
        second: Div,
        window: &Window,
        cx: &Context<PatternEditor>,
    ) -> Div {
        let frame = self.frame(SplitAxis::Score, window);
        let extent = self.extent(SplitAxis::Score, frame);
        let measured = self.score_frame.clone();
        let view = cx.weak_entity();
        div()
            .flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .on_scroll(cx.listener(PatternEditor::scroll))
            .on_prepaint(move |bounds, window, cx| {
                let next = Frame::new(bounds, window);
                if measured.replace(Some(next)) == Some(next) {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.splits.resize.as_ref().is_some_and(|drag| {
                            drag.key == SplitAxis::Score
                                && Some(drag.frame) != this.splits.score_frame.get()
                        }) {
                            this.cancel_resize(cx);
                        }
                        cx.notify();
                    });
                });
            })
            .child(first.w(unit(extent)).flex_none().min_w_0())
            .child(self.handle(SplitAxis::Score, extent, cx))
            .child(second.flex_1().min_w_0())
    }

    fn handle(
        &self,
        axis: SplitAxis,
        extent: f32,
        cx: &Context<PatternEditor>,
    ) -> impl IntoElement {
        let (id, label, vertical) = match axis {
            SplitAxis::Layers => (
                "pattern-layers-divider",
                "Pattern grid and score text splitter",
                true,
            ),
            SplitAxis::Score => (
                "pattern-score-divider",
                "Pattern list and pattern canvas splitter",
                false,
            ),
        };

        PatternEditor::handle(
            Handle {
                id,
                label,
                focus: self.focus(axis),
                extent,
                stacked: vertical,
                dragging: self.resize.as_ref().is_some_and(|drag| drag.key == axis),
                key: axis,
            },
            cx,
        )
    }
}

impl Editor<Frame, SplitAxis> for PatternEditor {
    fn resizing(&self) -> bool {
        self.splits.resize.is_some()
    }
    fn resize(&mut self) -> &mut Option<Resize<Frame, SplitAxis>> {
        &mut self.splits.resize
    }
    fn split_frame(&self, key: SplitAxis, window: &Window, _: &App) -> Frame {
        self.splits.frame(key, window)
    }
    fn extent(&self, key: SplitAxis, frame: Frame) -> f32 {
        self.splits.extent(key, frame)
    }
    fn limit(key: SplitAxis, frame: Frame, extent: f32) -> f32 {
        frame.limit(key, extent)
    }
    fn commit(&mut self, key: SplitAxis, _: Frame, extent: f32, cx: &mut Context<Self>) {
        self.splits.commit(key, extent, cx);
    }
    fn prepare_resize(&mut self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        self.cancel(cx);
        true
    }
}
