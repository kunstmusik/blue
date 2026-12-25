//! Controlled split sizing for `LineObject` (`line-object.lines`) and
//! `ZakLineObject` (`zak-line-object.lines`).
use super::SoundObjectEditor;
use crate::{
    style::{palette, scale, unit},
    window_layout::{self, SplitKey},
};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

pub(super) const DIVIDER: f32 = 6.;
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

struct Resize {
    frame: Frame,
    origin: Pixels,
    baseline: f32,
    preview: f32,
    _guards: [Subscription; 3],
}

pub(in crate::workbench::sound_object_editor) struct LineSplits {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    line_width: f32,
    zak_width: f32,
    resize: Option<Resize>,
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

    pub(in crate::workbench::sound_object_editor) fn cancel(&mut self) -> bool {
        self.resize.take().is_some()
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
                                this.cancel_line_split(cx);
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
            .child(Self::mouse_capture(cx))
    }

    fn handle(&self, zak: bool, extent: f32, cx: &Context<SoundObjectEditor>) -> impl IntoElement {
        let label = if zak {
            "Zak line definitions and line canvas splitter"
        } else {
            "Line definitions and line canvas splitter"
        };
        div()
            .id("score-line-divider")
            .debug_selector(|| "score-line-divider".into())
            .role(Role::Splitter)
            .aria_label(label)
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
            .child(div().w(px(1.)).h(unit(40.)).bg(rgba(palette::DIVIDER)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.press_line_split(zak, event.position.x, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                let delta = match event.keystroke.key.as_str() {
                    "left" => -step,
                    "right" => step,
                    "home" => f32::NEG_INFINITY,
                    "end" => f32::INFINITY,
                    _ => return,
                };
                cx.stop_propagation();
                this.cancel_line_split(cx);
                let frame = this.line_splits.frame(zak, window);
                let current = this.line_splits.extent(zak, frame);
                let next = frame.limit(current + delta);
                if next != current {
                    this.line_splits.commit(zak, next, cx);
                    cx.notify();
                }
            }))
    }

    fn mouse_capture(cx: &Context<SoundObjectEditor>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let move_view = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && move_view
                            .upgrade()
                            .is_some_and(|view| view.read(cx).line_splits.resize.is_some())
                    {
                        let _ = move_view.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.move_line_split(event.position.x, window, cx);
                            } else {
                                this.cancel_line_split(cx);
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
                            .is_some_and(|view| view.read(cx).line_splits.resize.is_some())
                    {
                        let _ = release_view.update(cx, |this, cx| {
                            if this.move_line_split(event.position.x, window, cx)
                                && let Some(drag) = this.line_splits.resize.take()
                            {
                                if drag.preview != drag.baseline {
                                    this.line_splits.commit(drag.frame.zak, drag.preview, cx);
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
                        let _ = exit_view.update(cx, |this, cx| this.cancel_line_split(cx));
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

impl SoundObjectEditor {
    fn press_line_split(
        &mut self,
        zak: bool,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_line_drag();
        self.cancel_line_split(cx);
        let frame = self.line_splits.frame(zak, window);
        let baseline = self.line_splits.extent(zak, frame);
        let focus = self.line_splits.focus.clone();
        window.focus(&focus, cx);
        let view = cx.weak_entity();
        let host = frame.host;
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == host
                && view
                    .update(cx, |this, cx| this.cancel_line_split(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.cancel_line_split(cx);
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.cancel_line_split(cx);
            }
        });
        self.line_splits.resize = Some(Resize {
            frame,
            origin: x,
            baseline,
            preview: baseline,
            _guards: [escape, blur, activation],
        });
        cx.notify();
    }

    fn move_line_split(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(zak) = self.line_splits.resize.as_ref().map(|d| d.frame.zak) else {
            return false;
        };
        let frame = self.line_splits.frame(zak, window);
        let Some(drag) = self.line_splits.resize.as_mut() else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_line_split(cx);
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

    pub(in crate::workbench::sound_object_editor) fn cancel_line_split(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.line_splits.cancel();
        if changed {
            cx.notify();
        }
        changed
    }
}
