//! View-only split sizing. A press captures one host and geometry and changes
//! the remembered extent only on release.
use super::Orchestra;
use crate::style::{palette, scale, unit};
use gpui_kit::{base::ElementExt, component::scroll::ScrollableElement, prelude::FluentBuilder, *};
use std::{cell::Cell, rc::Rc};

const DIVIDER: f32 = 12.;
const ARRANGEMENT_WIDTH: f32 = 300.;
const ARRANGEMENT_HEIGHT: f32 = 145.;
// Keep a scrollable minimum when the docks or high zoom leave less than
// the two tab strips, one code row and one selectable assignment.
const STACK_HEIGHT: f32 = 360.;
const EDITOR_HEIGHT: f32 = 202.;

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

    fn coordinate(self, position: Point<Pixels>) -> Pixels {
        if self.stacked() {
            position.y
        } else {
            position.x
        }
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

struct Resize {
    frame: Frame,
    origin: Pixels,
    baseline: f32,
    preview: f32,
    _guards: [Subscription; 3],
}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    width: f32,
    height: f32,
    resize: Option<Resize>,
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
        window: &Window,
        cx: &Context<Orchestra>,
    ) -> Div {
        let frame = self.frame(window);
        let stacked = frame.stacked();
        let extent = unit(self.extent(frame));
        let measured = self.measured.clone();
        let view = cx.weak_entity();
        let content = div()
            .w(frame.bounds.size.width)
            .h(frame.bounds.size.height)
            .min_w(unit(258.))
            .min_h(unit(if stacked { STACK_HEIGHT } else { EDITOR_HEIGHT }))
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
            .child(Self::mouse_capture(cx))
    }

    fn handle(&self, frame: Frame, cx: &Context<Orchestra>) -> impl IntoElement {
        let stacked = frame.stacked();
        div()
            .id("orchestra-divider")
            .debug_selector(|| "orchestra-divider".into())
            .role(Role::Splitter)
            .aria_label("Resize arrangement and instrument editor panels")
            .aria_value(format!("{:.0} pixels", self.extent(frame)))
            .track_focus(&self.focus)
            .tab_index(0)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette::SIDEBAR))
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            .hover(|style| style.bg(rgb(palette::BUTTON)))
            .when_else(
                stacked,
                |el| el.h(unit(DIVIDER)).w_full().cursor_row_resize(),
                |el| el.w(unit(DIVIDER)).h_full().cursor_ew_resize(),
            )
            .child(div().bg(rgba(palette::DIVIDER)).when_else(
                stacked,
                |el| el.h(px(1.)).w(unit(40.)),
                |el| el.w(px(1.)).h(unit(40.)),
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.press_divider(event.position, window, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let frame = this.split.frame(window);
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                let delta = match (frame.stacked(), event.keystroke.key.as_str()) {
                    (false, "left") | (true, "up") => -step,
                    (false, "right") | (true, "down") => step,
                    (_, "home") => f32::NEG_INFINITY,
                    (_, "end") => f32::INFINITY,
                    _ => return,
                };
                cx.stop_propagation();
                this.cancel_resize(cx);
                let extent = this.split.extent(frame);
                let next = frame.limit(extent + delta);
                if next != extent {
                    this.split.commit(frame, next, cx);
                    cx.notify();
                }
            }))
    }

    fn mouse_capture(cx: &Context<Orchestra>) -> impl IntoElement + use<> {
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
                                this.move_divider(event.position, window, cx);
                            } else {
                                this.cancel_resize(cx);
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
                            if this.move_divider(event.position, window, cx)
                                && let Some(drag) = this.split.resize.take()
                            {
                                if drag.preview != drag.baseline {
                                    this.split.commit(drag.frame, drag.preview, cx);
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
                        let _ = exit_view.update(cx, |this, cx| this.cancel_resize(cx));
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

impl Orchestra {
    fn press_divider(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_resize(cx);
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
        self.split.resize = Some(Resize {
            frame,
            origin: frame.coordinate(position),
            baseline,
            preview: baseline,
            _guards: [escape, blur, activation],
        });
        cx.notify();
    }

    fn move_divider(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let frame = self.split.frame(window);
        let Some(drag) = self.split.resize.as_mut() else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_resize(cx);
            return false;
        }
        let delta = (frame.coordinate(position) - drag.origin) / scale(frame.rem);
        let next = frame.limit(drag.baseline + f32::from(delta));
        if next != drag.preview {
            drag.preview = next;
            cx.notify();
        }
        cx.stop_propagation();
        true
    }

    fn cancel_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.split.resize.take().is_some();
        if changed {
            cx.notify();
        }
        changed
    }
}
