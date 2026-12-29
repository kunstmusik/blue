//! Controlled split sizing for `LineObject` (`line-object.lines`) and
//! `ZakLineObject` (`zak-line-object.lines`).
use super::SoundObjectEditor;
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use crate::{
    style::{scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

const DEFAULT_WIDTH: f32 = 200.;
const MIN_LINE_FIRST: f32 = 220.;
const MIN_ZAK_FIRST: f32 = 240.;
const MIN_SECOND: f32 = 200.;

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    bounds: Bounds<Pixels>,
    rem: Pixels,
    host: AnyWindowHandle,
    zak: bool,
}

impl Frame {
    fn new(bounds: Bounds<Pixels>, zak: bool, window: &Window) -> Self {
        Self {
            bounds,
            rem: window.rem_size(),
            host: window.window_handle(),
            zak,
        }
    }

    fn limit(self, width: f32) -> f32 {
        let free = (f32::from(self.bounds.size.width / scale(self.rem)) - DIVIDER).max(0.);
        let min_first = if self.zak {
            MIN_ZAK_FIRST
        } else {
            MIN_LINE_FIRST
        };
        crate::workbench::geometry::first_pane(width, free, min_first, MIN_SECOND)
    }
}

pub(in crate::workbench::sound_object_editor) struct LineSplits {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    line_width: f32,
    zak_width: f32,
    resize: Option<Resize<Frame, bool>>,
}

impl LineSplits {
    pub(in crate::workbench::sound_object_editor) fn new(
        cx: &mut Context<SoundObjectEditor>,
    ) -> Self {
        Self {
            measured: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            line_width: window_layout::split(SplitKey::LineObjectLines, cx)
                .unwrap_or(DEFAULT_WIDTH),
            zak_width: window_layout::split(SplitKey::ZakLineObjectLines, cx)
                .unwrap_or(DEFAULT_WIDTH),
            resize: None,
        }
    }

    pub(in crate::workbench::sound_object_editor) fn reset(&mut self) {
        self.resize = None;
        self.line_width = DEFAULT_WIDTH;
        self.zak_width = DEFAULT_WIDTH;
    }

    fn key(zak: bool) -> SplitKey {
        if zak {
            SplitKey::ZakLineObjectLines
        } else {
            SplitKey::LineObjectLines
        }
    }

    fn committed(&self, zak: bool) -> f32 {
        if zak { self.zak_width } else { self.line_width }
    }

    fn commit(&mut self, zak: bool, width: f32, cx: &mut App) {
        if zak {
            self.zak_width = width;
        } else {
            self.line_width = width;
        }
        window_layout::save_split(Self::key(zak), Some(width), cx);
    }

    fn frame(&self, zak: bool, window: &Window) -> Frame {
        self.measured
            .get()
            .filter(|frame| {
                frame.host == window.window_handle()
                    && frame.rem == window.rem_size()
                    && frame.zak == zak
            })
            .unwrap_or_else(|| {
                Frame::new(
                    Bounds::new(
                        point(px(0.), px(0.)),
                        crate::window_frame::content_size(window),
                    ),
                    zak,
                    window,
                )
            })
    }

    fn extent(&self, zak: bool, frame: Frame) -> f32 {
        self.resize
            .as_ref()
            .filter(|drag| drag.frame == frame)
            .map_or_else(|| frame.limit(self.committed(zak)), |drag| drag.preview)
    }

    pub(super) fn container(
        &self,
        zak: bool,
        sidebar: Div,
        graph: Div,
        window: &Window,
        cx: &Context<SoundObjectEditor>,
    ) -> Div {
        let frame = self.frame(zak, window);
        let extent = self.extent(zak, frame);
        let measured = self.measured.clone();
        let view = cx.weak_entity();
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let next = Frame::new(bounds, zak, window);
                if measured.replace(Some(next)) == Some(next) {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ =
                        view.update(cx, |this, cx| {
                            if this.line_splits.resize.as_ref().is_some_and(|drag| {
                                Some(drag.frame) != this.line_splits.measured.get()
                            }) {
                                this.cancel_resize(cx);
                            }
                            cx.notify();
                        });
                });
            })
            .child(
                sidebar
                    .w(unit(extent))
                    .min_w_0()
                    .flex_none()
                    .overflow_hidden(),
            )
            .child(self.handle(zak, extent, cx))
            .child(graph.flex_1().min_w_0())
            .child(SoundObjectEditor::capture(cx))
    }

    fn handle(&self, zak: bool, extent: f32, cx: &Context<SoundObjectEditor>) -> impl IntoElement {
        let label = if zak {
            "Zak line definitions and line canvas splitter"
        } else {
            "Line definitions and line canvas splitter"
        };

        SoundObjectEditor::handle(
            Handle {
                id: "score-line-divider",
                label,
                focus: &self.focus,
                extent,
                stacked: false,
                dragging: self.resize.is_some(),
                key: zak,
            },
            cx,
        )
    }
}

impl Editor<Frame, bool> for SoundObjectEditor {
    fn resizing(&self) -> bool {
        self.line_splits.resize.is_some()
    }
    fn resize(&mut self) -> &mut Option<Resize<Frame, bool>> {
        &mut self.line_splits.resize
    }
    fn split_frame(&self, key: bool, window: &Window, _: &App) -> Frame {
        self.line_splits.frame(key, window)
    }
    fn extent(&self, key: bool, frame: Frame) -> f32 {
        self.line_splits.extent(key, frame)
    }
    fn limit(_: bool, frame: Frame, extent: f32) -> f32 {
        frame.limit(extent)
    }
    fn commit(&mut self, key: bool, _: Frame, extent: f32, cx: &mut Context<Self>) {
        self.line_splits.commit(key, extent, cx);
    }
    fn prepare_resize(&mut self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.cancel_line_drag();
        true
    }
}
