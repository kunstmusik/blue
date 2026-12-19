//! A drag owns its listeners and one detached preview. Cancellation drops
//! both. The release is the only point where the preview can enter history.
use super::{
    Binding, BsbSurface,
    layout::{Placed, Rect},
};
use crate::style::scale;
use blue_data::project::{BsbEdit, BsbKind};
use gpui_kit::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Frame {
    host: AnyWindowHandle,
    root: Option<EntityId>,
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    rem: Pixels,
}
impl Frame {
    pub(super) fn new(bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Self {
        Self {
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
            bounds,
            clip: window.content_mask().bounds,
            rem: window.rem_size(),
        }
    }
    fn point(self, p: Point<Pixels>) -> (f32, f32) {
        let origin = self.bounds.origin;
        let z = scale(self.rem);
        (f32::from(p.x - origin.x) / z, f32::from(p.y - origin.y) / z)
    }
}
pub(super) struct Drag {
    pub(super) frame: Frame,
    binding: Binding,
    pub(super) index: usize,
    pub(super) preview: Rc<Placed>,
    edit: Option<BsbEdit>,
    _guards: [Subscription; 3],
}

fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Electron's 270 degree clockwise arc starts at the lower left.
/// Moving into the gap retains the last value until the dial is re-entered.
fn dial(r: Rect, (x, y): (f32, f32)) -> Option<f64> {
    let angle = f64::from(r.y + r.h * 0.5 - y)
        .atan2(f64::from(x - r.x - r.w * 0.5))
        .to_degrees();
    let arc = (225. - angle).rem_euclid(360.);
    (arc <= 270.).then_some(arc / 270.)
}

impl Drag {
    fn update(&mut self, p: Point<Pixels>) {
        let item = Rc::make_mut(&mut self.preview);
        let pos = self.frame.point(p);
        if let BsbKind::Knob {
            value, min, max, ..
        } = &mut item.widget.kind
            && let Some(fraction) = dial(item.body, pos)
        {
            *value = *min + (*max - *min) * fraction;
            self.edit = Some(BsbEdit::SetValue {
                widget: item.widget.id.clone(),
                value: *value,
            });
        }
    }
}

impl BsbSurface {
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    fn guards(
        &self,
        frame: Frame,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
        let view = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == frame.host
                && view.update(cx, |s, cx| s.cancel(cx)).unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(focus, window, |s, _, cx| {
            s.cancel(cx);
        });
        let activation = cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() {
                s.cancel(cx);
            }
        });
        [escape, blur, activation]
    }

    pub(super) fn press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        let (Some(frame), Some(binding), Some(layout)) =
            (self.frame.get(), self.binding.clone(), self.layout.as_ref())
        else {
            return;
        };
        if !self.current(&binding, window, cx)
            || frame.rem != window.rem_size()
            || frame.host != window.window_handle()
            || frame.root != crate::window_content_id(window, cx)
        {
            return;
        }
        let pos = frame.point(event.position);
        let Some((index, item)) = layout
            .items
            .iter()
            .enumerate()
            .rev()
            .find(|(_, i)| contains(i.outer, pos))
        else {
            return;
        };
        if !matches!(&item.widget.kind,BsbKind::Knob{binding,..} if binding.lock.is_none())
            || !contains(item.body, pos)
        {
            return;
        }
        let preview = Rc::new(item.clone());
        window.prevent_default();
        cx.stop_propagation();
        let Some(stop) = self.stops.iter().find(|s| s.index == index) else {
            return;
        };
        window.focus(&stop.handle, cx);
        let mut drag = Drag {
            binding,
            frame,
            index,
            preview,
            edit: None,
            _guards: self.guards(frame, &stop.handle, window, cx),
        };
        drag.update(event.position);
        self.drag = Some(drag);
        cx.notify();
    }

    fn advance(
        &mut self,
        p: Point<Pixels>,
        release: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        if self.frame.get() == Some(drag.frame)
            && drag.frame.rem == window.rem_size()
            && drag.frame.root == crate::window_content_id(window, cx)
            && self
                .stops
                .iter()
                .any(|stop| stop.index == drag.index && stop.handle.is_focused(window))
            && self.current(&drag.binding, window, cx)
        {
            drag.update(p);
            if release {
                if let Some(edit) = drag.edit {
                    self.submit(&drag.binding, edit, window, cx);
                }
            } else {
                self.drag = Some(drag);
            }
            cx.stop_propagation();
        }
        cx.notify();
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = event.keystroke.modifiers;
        if m.platform || m.control || m.alt || self.drag.is_some() {
            return;
        }
        let Some(item) = self.layout.as_ref().and_then(|l| {
            l.items.get(
                self.stops
                    .iter()
                    .find(|s| s.handle.is_focused(window))?
                    .index,
            )
        }) else {
            return;
        };
        let BsbKind::Knob {
            value,
            min,
            max,
            binding,
            ..
        } = &item.widget.kind
        else {
            return;
        };
        if binding.lock.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let step = (max - min)
            * if m.shift || matches!(key, "pageup" | "pagedown") {
                0.1
            } else {
                0.01
            };
        let next = match key {
            "up" | "right" | "pageup" => value + step,
            "left" | "down" | "pagedown" => value - step,
            "home" => *min,
            "end" => *max,
            _ => return,
        };
        let next = if matches!(key, "home" | "end") {
            next
        } else {
            format!("{next:.4}").parse::<f64>().unwrap_or(next)
        };
        let edit = BsbEdit::SetValue {
            widget: item.widget.id.clone(),
            value: next.clamp(*min, *max),
        };
        if let Some(binding) = self.binding.clone() {
            cx.stop_propagation();
            self.submit(&binding, edit, window, cx);
        }
    }

    pub(super) fn capture(view: WeakEntity<Self>, window: &mut Window) {
        let moves = view.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && moves.upgrade().is_some_and(|v| v.read(cx).drag.is_some())
            {
                let _ = moves.update(cx, |s, cx| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.advance(e.position, false, window, cx);
                    } else {
                        s.cancel(cx);
                    }
                });
            }
        });
        let up = view.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && e.button == MouseButton::Left
                && up.upgrade().is_some_and(|v| v.read(cx).drag.is_some())
            {
                let _ = up.update(cx, |s, cx| s.advance(e.position, true, window, cx));
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                let _ = view.update(cx, |s, cx| s.cancel(cx));
            }
        });
    }
}
