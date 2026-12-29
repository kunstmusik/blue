//! The UDO divider previews a local height in the window that owns its press.
use super::OpcodePanel;
use crate::style::{scale, unit};
use crate::workbench::geometry::splitter::{DIVIDER, Editor, Handle, Resize};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

const DEFAULT_TABLE: f32 = 200.;
// Allow more space for the signature when there is no second row to select.
const ONE_ROW: f32 = 120.;
const TWO_ROWS: f32 = 156.;
const MIN_DEFINITION: f32 = 192.;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Frame {
    min_table: f32,
    height: Pixels,
    rem: Pixels,
    host: AnyWindowHandle,
    root: Option<EntityId>,
}

impl Frame {
    fn new(height: Pixels, window: &Window, cx: &App) -> Self {
        Self {
            height,
            min_table: TWO_ROWS,
            rem: window.rem_size(),
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
        }
    }

    fn min_height(self) -> f32 {
        self.min_table + DIVIDER + MIN_DEFINITION
    }

    fn constrain(self, height: f32) -> f32 {
        let available = f32::from(self.height / scale(self.rem)).max(self.min_height());
        height.clamp(self.min_table, available - DIVIDER - MIN_DEFINITION)
    }
}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    height: f32,
    resize: Option<Resize<Frame>>,
}

impl Split {
    pub(super) fn new(cx: &mut Context<OpcodePanel>) -> Self {
        Self {
            measured: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            height: crate::window_layout::split(
                crate::window_layout::SplitKey::UdoWorkspaceOuter,
                cx,
            )
            .unwrap_or(DEFAULT_TABLE),
            resize: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.resize = None;
        self.height = DEFAULT_TABLE;
    }

    pub(super) fn layout(
        &self,
        id: &'static str,
        multiple: bool,
        table: Div,
        definition: Div,
        window: &Window,
        cx: &Context<OpcodePanel>,
    ) -> Stateful<Div> {
        let frame = self.frame(window, cx);
        let extent = self.extent(frame);
        let view = cx.weak_entity();
        let measured = self.measured.clone();
        div()
            .debug_selector(move || id.into())
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .on_prepaint(move |bounds, window, cx| {
                let mut next = Frame::new(bounds.size.height, window, cx);
                if !multiple {
                    next.min_table = ONE_ROW;
                }
                if measured.replace(Some(next)) == Some(next) {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |panel, cx| {
                        if panel
                            .split
                            .resize
                            .as_ref()
                            .is_some_and(|drag| panel.split.measured.get() != Some(drag.frame))
                        {
                            panel.cancel_split(cx);
                        }
                        cx.notify();
                    });
                });
            })
            .child(
                div()
                    .size_full()
                    .min_h(unit(frame.min_height()))
                    .flex()
                    .flex_col()
                    .child(table.h(unit(extent)))
                    .child(self.divider(extent, cx))
                    .child(definition),
            )
            .child(OpcodePanel::capture(cx))
    }

    fn frame(&self, window: &Window, cx: &App) -> Frame {
        let fallback = Frame::new(crate::window_frame::content_size(window).height, window, cx);
        self.measured
            .get()
            .filter(|frame| {
                frame.host == fallback.host
                    && frame.root == fallback.root
                    && frame.rem == fallback.rem
            })
            .unwrap_or(fallback)
    }

    fn extent(&self, frame: Frame) -> f32 {
        self.resize
            .as_ref()
            .filter(|drag| drag.frame == frame)
            .map_or_else(|| frame.constrain(self.height), |drag| drag.preview)
    }

    fn divider(&self, extent: f32, cx: &Context<OpcodePanel>) -> impl IntoElement {
        OpcodePanel::handle(
            Handle {
                id: "opcode-divider",
                label: "Resize UDO list and definition",
                focus: &self.focus,
                extent,
                stacked: true,
                dragging: self.resize.is_some(),
                key: (),
            },
            cx,
        )
    }
}

impl Editor<Frame> for OpcodePanel {
    fn resizing(&self) -> bool {
        self.split.resize.is_some()
    }
    fn resize(&mut self) -> &mut Option<Resize<Frame>> {
        &mut self.split.resize
    }
    fn split_frame(&self, _: (), window: &Window, cx: &App) -> Frame {
        self.split.frame(window, cx)
    }
    fn extent(&self, _: (), frame: Frame) -> f32 {
        self.split.extent(frame)
    }
    fn limit(_: (), frame: Frame, extent: f32) -> f32 {
        frame.constrain(extent)
    }
    fn commit(&mut self, _: (), _: Frame, extent: f32, cx: &mut Context<Self>) {
        self.split.height = extent;
        crate::window_layout::save_split(
            crate::window_layout::SplitKey::UdoWorkspaceOuter,
            Some(extent),
            cx,
        );
    }
    fn prepare_resize(&mut self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        !self.composing(cx)
    }
}
impl OpcodePanel {
    pub(in crate::workbench) fn cancel_split(&mut self, cx: &mut Context<Self>) -> bool {
        self.cancel_resize(cx)
    }
}
