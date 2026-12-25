//! The UDO divider previews a local height in the window that owns its press.
use super::OpcodePanel;
use crate::style::{palette, scale, unit};
use gpui_kit::{base::ElementExt, *};
use std::{cell::Cell, rc::Rc};

const DIVIDER: f32 = 12.;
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

struct Resize {
    frame: Frame,
    press: Pixels,
    baseline: f32,
    preview: f32,
    _guards: [Subscription; 3],
}

pub(super) struct Split {
    measured: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    height: f32,
    resize: Option<Resize>,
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
            .child(Self::capture(cx))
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
        div()
            .id("opcode-divider")
            .debug_selector(|| "opcode-divider".into())
            .role(Role::Splitter)
            .aria_label("Resize UDO list and definition")
            .aria_value(format!("{extent:.0} pixels"))
            .track_focus(&self.focus)
            .tab_index(0)
            .flex_none()
            .h(unit(DIVIDER))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette::SIDEBAR))
            .cursor_row_resize()
            .hover(|style| style.bg(rgb(palette::BUTTON)))
            .focus_visible(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            .child(div().w(unit(40.)).h(px(1.)).bg(rgba(palette::DIVIDER)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|panel, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    panel.press_split(event.position.y, window, cx);
                }),
            )
            .on_key_down(cx.listener(|panel, event: &KeyDownEvent, window, cx| {
                let step = crate::workbench::geometry::split_step(event.keystroke.modifiers.shift);
                let delta = match event.keystroke.key.as_str() {
                    "up" => -step,
                    "down" => step,
                    "home" => f32::NEG_INFINITY,
                    "end" => f32::INFINITY,
                    _ => return,
                };
                let frame = panel.split.frame(window, cx);
                panel.cancel_split(cx);
                let extent = panel.split.extent(frame);
                let next = frame.constrain(extent + delta);
                if next != extent {
                    panel.split.height = next;
                    crate::window_layout::save_split(
                        crate::window_layout::SplitKey::UdoWorkspaceOuter,
                        Some(next),
                        cx,
                    );
                    cx.notify();
                }
                cx.stop_propagation();
            }))
    }

    fn capture(cx: &Context<OpcodePanel>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moving = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let Some(view) = moving
                        .upgrade()
                        .filter(|view| view.read(cx).split.resize.is_some())
                    else {
                        return;
                    };
                    view.update(cx, |panel, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            panel.move_split(event.position.y, window, cx);
                        } else {
                            panel.cancel_split(cx);
                        }
                    });
                });
                let releasing = view.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let Some(view) = releasing
                        .upgrade()
                        .filter(|view| view.read(cx).split.resize.is_some())
                    else {
                        return;
                    };
                    view.update(cx, |panel, cx| {
                        if panel.move_split(event.position.y, window, cx)
                            && let Some(drag) = panel.split.resize.take()
                        {
                            if drag.preview != drag.baseline {
                                panel.split.height = drag.preview;
                                crate::window_layout::save_split(
                                    crate::window_layout::SplitKey::UdoWorkspaceOuter,
                                    Some(drag.preview),
                                    cx,
                                );
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }
                    });
                });
                let leaving = view.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = leaving.update(cx, |panel, cx| panel.cancel_split(cx));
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

impl OpcodePanel {
    fn press_split(&mut self, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        self.cancel_split(cx);
        let frame = self.split.frame(window, cx);
        let baseline = self.split.extent(frame);
        let focus = self.split.focus.clone();
        window.focus(&focus, cx);
        let view = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == frame.host
                && view
                    .update(cx, |panel, cx| panel.cancel_split(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus, window, |panel, _, cx| {
            panel.cancel_split(cx);
        });
        let deactivate = cx.observe_window_activation(window, |panel, _, cx| {
            panel.cancel_split(cx);
        });
        self.split.resize = Some(Resize {
            frame,
            press: y,
            baseline,
            preview: baseline,
            _guards: [escape, blur, deactivate],
        });
    }

    fn move_split(&mut self, y: Pixels, window: &Window, cx: &mut Context<Self>) -> bool {
        let frame = self.split.frame(window, cx);
        let Some(drag) = &mut self.split.resize else {
            return false;
        };
        if drag.frame != frame {
            self.cancel_split(cx);
            return false;
        }
        let next = frame.constrain(drag.baseline + f32::from((y - drag.press) / scale(frame.rem)));
        if drag.preview != next {
            drag.preview = next;
            cx.notify();
        }
        cx.stop_propagation();
        true
    }

    pub(in crate::workbench) fn cancel_split(&mut self, cx: &mut Context<Self>) -> bool {
        let cancelled = self.split.resize.take().is_some();
        if cancelled {
            cx.notify();
        }
        cancelled
    }
}
