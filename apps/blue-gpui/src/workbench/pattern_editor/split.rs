//! Controlled split sizing for PatternObject's vertical (`pattern-object.layers`)
//! and horizontal (`pattern-object.score`) panes.
use super::PatternEditor;
use crate::{
    style::{palette, scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

pub(super) const LAYERS_DIVIDER: f32 = 10.;
pub(super) const SCORE_DIVIDER: f32 = 6.;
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

    fn divider(self) -> f32 {
        match self {
            Self::Layers => LAYERS_DIVIDER,
            Self::Score => SCORE_DIVIDER,
        }
    }

    fn mins(self) -> (f32, f32) {
        match self {
            Self::Layers => (MIN_LAYERS_FIRST, MIN_LAYERS_SECOND),
            Self::Score => (MIN_SCORE_FIRST, MIN_SCORE_SECOND),
        }
    }

    fn coordinate(self, position: Point<Pixels>) -> Pixels {
        match self {
            Self::Layers => position.y,
            Self::Score => position.x,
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
        let free = (f32::from(total / scale(self.rem)) - axis.divider()).max(0.);
        let (min_first, min_second) = axis.mins();
        crate::workbench::geometry::first_pane(extent, free, min_first, min_second)
    }
}

struct Resize {
    axis: SplitAxis,
    frame: Frame,
    origin: Pixels,
    baseline: f32,
    preview: f32,
    _guards: [Subscription; 3],
}

pub(super) struct Splits {
    layers_frame: Rc<Cell<Option<Frame>>>,
    score_frame: Rc<Cell<Option<Frame>>>,
    layers_focus: FocusHandle,
    score_focus: FocusHandle,
    layers_height: f32,
    score_width: f32,
    resize: Option<Resize>,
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
            .filter(|drag| drag.axis == axis && drag.frame == frame)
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
                            drag.axis == SplitAxis::Layers
                                && Some(drag.frame) != this.splits.layers_frame.get()
                        }) {
                            this.cancel_split(cx);
                        }
                        cx.notify();
                    });
                });
            })
            .child(first.h(unit(extent)).flex_none().min_h_0())
            .child(self.handle(SplitAxis::Layers, extent, cx))
            .child(second.flex_1().min_h_0())
            .child(Self::mouse_capture(cx))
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
                            drag.axis == SplitAxis::Score
                                && Some(drag.frame) != this.splits.score_frame.get()
                        }) {
                            this.cancel_split(cx);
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
        let base = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Splitter)
            .aria_label(label)
            .aria_value(format!("{extent:.0} pixels"))
            .track_focus(self.focus(axis))
            .tab_index(0)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette::SIDEBAR))
            .hover(|style| style.bg(rgb(palette::BUTTON)))
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)));
        let base = if vertical {
            base.h(unit(LAYERS_DIVIDER))
                .w_full()
                .cursor_row_resize()
                .child(div().w(unit(40.)).h(px(1.)).bg(rgba(palette::DIVIDER)))
        } else {
            base.w(unit(SCORE_DIVIDER))
                .h_full()
                .cursor_ew_resize()
                .child(div().w(px(1.)).h(unit(40.)).bg(rgba(palette::DIVIDER)))
        };
        base.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                this.press_split(axis, event.position, window, cx);
            }),
        )
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
            let delta = match (axis, event.keystroke.key.as_str()) {
                (SplitAxis::Layers, "up") | (SplitAxis::Score, "left") => -step,
                (SplitAxis::Layers, "down") | (SplitAxis::Score, "right") => step,
                (_, "home") => f32::NEG_INFINITY,
                (_, "end") => f32::INFINITY,
                _ => return,
            };
            cx.stop_propagation();
            this.cancel_split(cx);
            let frame = this.splits.frame(axis, window);
            let current = this.splits.extent(axis, frame);
            let next = frame.limit(axis, current + delta);
            if next != current {
                this.splits.commit(axis, next, cx);
                cx.notify();
            }
        }))
    }

    fn mouse_capture(cx: &Context<PatternEditor>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let move_view = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && move_view
                            .upgrade()
                            .is_some_and(|view| view.read(cx).splits.resize.is_some())
                    {
                        let _ = move_view.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.move_split(event.position, window, cx);
                            } else {
                                this.cancel_split(cx);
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
                            .is_some_and(|view| view.read(cx).splits.resize.is_some())
                    {
                        let _ = release_view.update(cx, |this, cx| {
                            if this.move_split(event.position, window, cx)
                                && let Some(drag) = this.splits.resize.take()
                            {
                                if drag.preview != drag.baseline {
                                    this.splits.commit(drag.axis, drag.preview, cx);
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
                        let _ = exit_view.update(cx, |this, cx| this.cancel_split(cx));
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

impl PatternEditor {
    fn press_split(
        &mut self,
        axis: SplitAxis,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        let frame = self.splits.frame(axis, window);
        let baseline = self.splits.extent(axis, frame);
        let focus = self.splits.focus(axis).clone();
        window.focus(&focus, cx);
        let view = cx.weak_entity();
        let host = frame.host;
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == host
                && view
                    .update(cx, |this, cx| this.cancel_split(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.cancel_split(cx);
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.cancel_split(cx);
            }
        });
        self.splits.resize = Some(Resize {
            axis,
            frame,
            origin: axis.coordinate(position),
            baseline,
            preview: baseline,
            _guards: [escape, blur, activation],
        });
        cx.notify();
    }

    fn move_split(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(axis) = self.splits.resize.as_ref().map(|d| d.axis) else {
            return false;
        };
        let frame = self.splits.frame(axis, window);
        let Some(drag) = self.splits.resize.as_mut() else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_split(cx);
            return false;
        }
        let delta = (axis.coordinate(position) - drag.origin) / scale(frame.rem);
        let next = frame.limit(axis, drag.baseline + f32::from(delta));
        if next != drag.preview {
            drag.preview = next;
            cx.notify();
        }
        cx.stop_propagation();
        true
    }

    fn cancel_split(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.splits.cancel();
        if changed {
            cx.notify();
        }
        changed
    }
}
