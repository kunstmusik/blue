//! Controlled split sizing for the SoundFont viewer's Instruments and Presets
//! tables. Horizontal (`>= 640 px`) and vertical (`< 640 px`) extents persist
//! independently without overwriting each other when the viewport narrows.
use super::SoundFontViewer;
use crate::{
    style::{palette, scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, prelude::FluentBuilder, *};
use std::{cell::Cell, rc::Rc};

pub(super) const WIDE_BREAKPOINT: f32 = 640.;
pub(super) const DIVIDER: f32 = 6.;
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

    fn coordinate(self, position: Point<Pixels>) -> Pixels {
        if self.wide { position.x } else { position.y }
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
                            this.cancel_split(cx);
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
            .child(Self::mouse_capture(cx))
    }

    fn handle(&self, frame: Frame, extent: f32, cx: &Context<SoundFontViewer>) -> impl IntoElement {
        let wide = frame.wide;
        div()
            .id("soundfont-tables-divider")
            .debug_selector(|| "soundfont-tables-divider".into())
            .role(Role::Splitter)
            .aria_label("Resize instruments and presets tables")
            .aria_value(format!("{extent:.0} pixels"))
            .track_focus(&self.focus)
            .tab_index(0)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette::SIDEBAR))
            .hover(|style| style.bg(rgb(palette::BUTTON)))
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            .when_else(
                wide,
                |el| el.w(unit(DIVIDER)).h_full().cursor_ew_resize(),
                |el| el.h(unit(DIVIDER)).w_full().cursor_row_resize(),
            )
            .child(div().bg(rgba(palette::DIVIDER)).when_else(
                wide,
                |el| el.w(px(1.)).h(unit(40.)),
                |el| el.h(px(1.)).w(unit(40.)),
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.press_split_divider(event.position, window, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let frame = this.split.frame(this.wide, window);
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                let delta = match (frame.wide, event.keystroke.key.as_str()) {
                    (true, "left") | (false, "up") => -step,
                    (true, "right") | (false, "down") => step,
                    (_, "home") => f32::NEG_INFINITY,
                    (_, "end") => f32::INFINITY,
                    _ => return,
                };
                cx.stop_propagation();
                this.cancel_split(cx);
                let extent = this.split.extent(frame);
                let next = frame.limit(extent + delta);
                if next != extent {
                    this.split.commit(frame, next, cx);
                    cx.notify();
                }
            }))
    }

    fn mouse_capture(cx: &Context<SoundFontViewer>) -> impl IntoElement + use<> {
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
                                this.move_split_divider(event.position, window, cx);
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
                            .is_some_and(|view| view.read(cx).split.resize.is_some())
                    {
                        let _ = release_view.update(cx, |this, cx| {
                            if this.move_split_divider(event.position, window, cx)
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

impl SoundFontViewer {
    fn press_split_divider(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_split(cx);
        let frame = self.split.frame(self.wide, window);
        let baseline = self.split.extent(frame);
        let focus = self.split.focus.clone();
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
        self.split.resize = Some(Resize {
            frame,
            origin: frame.coordinate(position),
            baseline,
            preview: baseline,
            _guards: [escape, blur, activation],
        });
        cx.notify();
    }

    fn move_split_divider(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let frame = self.split.frame(self.wide, window);
        let Some(drag) = self.split.resize.as_mut() else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_split(cx);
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

    fn cancel_split(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.split.resize.take().is_some();
        if changed {
            cx.notify();
        }
        changed
    }
}
