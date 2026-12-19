//! A drag owns its listeners and one detached preview. Cancellation drops
//! both. The release is the only point where the preview can enter history.
use super::{Binding, BsbSurface, Source, layout::Placed, line, numeric};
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
    pub(super) fn current(self, window: &Window, cx: &App) -> bool {
        self.rem == window.rem_size()
            && self.host == window.window_handle()
            && self.root == crate::window_content_id(window, cx)
    }
    pub(super) fn point(self, p: Point<Pixels>) -> (f32, f32) {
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
    kind: DragKind,
    focus: FocusHandle,
    _guards: [Subscription; 3],
}

enum DragKind {
    Numeric(usize),
    Line(line::LineDrag),
    Toggle(bool),
}

impl Drag {
    fn update(&mut self, p: Point<Pixels>, modifiers: Modifiers, release: bool) {
        let pos = self.frame.point(p);
        let item = Rc::make_mut(&mut self.preview);
        match &self.kind {
            DragKind::Numeric(part) => {
                // The knob gap and an unrepresentable step retain the last valid value.
                if let Some(edit) = numeric::pointer(item, *part, pos) {
                    self.edit = Some(edit);
                }
            }
            DragKind::Toggle(initial) => {
                let inside = item.outer.contains(pos);
                let next = *initial ^ inside;
                if let BsbKind::CheckBox { selected, .. } = &mut item.widget.kind {
                    *selected = next;
                }
                self.edit = inside.then(|| BsbEdit::SetChecked {
                    widget: item.widget.id.clone(),
                    checked: next,
                });
            }
            DragKind::Line(gesture) if !release => {
                self.edit = gesture.update(item, pos, modifiers);
            }
            DragKind::Line(_) => {}
        }
    }
}

impl BsbSurface {
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let design = self.designer.cancel_drag();
        if self.drag.take().is_some() || design {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(super) fn guards(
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

    pub(super) fn press_handler(
        &self,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
        let receiver = cx.weak_entity();
        let owner = self.owner.clone();
        let source = self.source.clone();
        move |event, window, cx| {
            let (Some(surface), Some(owner)) = (receiver.upgrade(), owner.upgrade()) else {
                return;
            };
            if let Source::Effect { target, .. } = &source {
                let Some(binding) = surface.read(cx).binding.clone() else {
                    return;
                };
                if !surface.read(cx).current(&binding, window, cx)
                    || !owner.update(cx, |w, cx| w.settle_effect(target, window, cx))
                    || !surface.read(cx).matches_binding(&binding, cx)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                surface.update(cx, |s, cx| s.press(event, window, cx));
                return;
            }
            // An arrangement cell may still own focus. Settle it before
            // borrowing the surface so its late Blur cannot consume the
            // new input. Rename/renumber does not move the widget.
            let table_edit = owner
                .read(cx)
                .orchestra
                .as_ref()
                .is_some_and(|v| v.read(cx).current_field().is_some());
            if table_edit && !owner.update(cx, |w, cx| w.settle_arrangement(window, cx)) {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            surface.update(cx, |s, cx| {
                if table_edit {
                    let frame = s.frame.get();
                    let previous = s.binding.clone();
                    s.refresh(cx);
                    if s.binding.as_ref().map(|b| &b.target) != previous.as_ref().map(|b| &b.target)
                    {
                        return;
                    }
                    s.frame.set(frame);
                }
                s.press(event, window, cx);
            });
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel(cx);
        if self.file_pick.is_some() || self.settle_field_press(window, cx) {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let (Some(frame), Some(binding), Some(layout)) =
            (self.frame.get(), self.binding.clone(), self.layout.clone())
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
        if self.designer.active {
            self.design_press(event, frame, binding, window, cx);
            return;
        }
        let pos = frame.point(event.position);
        let Some((index, item)) = layout
            .items
            .iter()
            .enumerate()
            .rev()
            .find(|(_, i)| i.outer.contains(pos))
        else {
            return;
        };
        let right = event.button == MouseButton::Right;
        if !right && self.press_field(item, pos, event, window, cx) {
            return;
        }
        let (kind, focus) = match &item.widget.kind {
            BsbKind::LineObject { .. } => {
                let selected = self.lines.get(index).copied().unwrap_or(0);
                let Some(action) = line::press(item, selected, pos, right, event.modifiers) else {
                    return;
                };
                window.prevent_default();
                cx.stop_propagation();
                window.focus(&self.focus, cx);
                match action {
                    line::Action::Select(next) => {
                        Rc::make_mut(&mut self.lines)[index] = next;
                        cx.notify();
                        return;
                    }
                    line::Action::Delete(edit) => {
                        self.submit(&binding, edit, window, cx);
                        return;
                    }
                    line::Action::Drag(line) => (DragKind::Line(line), self.focus.clone()),
                }
            }
            _ if right => return,
            _ => {
                let Some(stop) = self
                    .stops
                    .iter()
                    .find(|s| s.index == index && s.rect.contains(pos))
                else {
                    return;
                };
                let kind = match item.widget.kind {
                    BsbKind::CheckBox { selected, .. } => DragKind::Toggle(selected),
                    _ => DragKind::Numeric(stop.part),
                };
                (kind, stop.handle.clone())
            }
        };
        window.prevent_default();
        cx.stop_propagation();
        window.focus(&focus, cx);
        let mut drag = Drag {
            binding,
            frame,
            index,
            kind,
            preview: Rc::new(item.clone()),
            edit: None,
            _guards: self.guards(frame, &focus, window, cx),
            focus,
        };
        drag.update(event.position, event.modifiers, false);
        self.drag = Some(drag);
        cx.notify();
    }

    fn advance(
        &mut self,
        p: Point<Pixels>,
        modifiers: Modifiers,
        release: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.designer.active {
            self.advance_design(p, release, window, cx);
            return;
        }
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        if self.frame.get() == Some(drag.frame)
            && drag.frame.rem == window.rem_size()
            && drag.frame.root == crate::window_content_id(window, cx)
            && drag.focus.is_focused(window)
            && self.current(&drag.binding, window, cx)
        {
            drag.update(p, modifiers, release);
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
        if self.field.is_some() || self.file_pick.is_some() {
            return;
        }
        let Some(stop) = self.stops.iter().find(|s| s.handle.is_focused(window)) else {
            return;
        };
        let Some(item) = self.layout.as_ref().and_then(|l| l.items.get(stop.index)) else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let edit = match item.widget.kind {
            BsbKind::CheckBox { selected, .. } if matches!(key, "space" | "enter") => {
                Some(BsbEdit::SetChecked {
                    widget: item.widget.id.clone(),
                    checked: !selected,
                })
            }
            _ => numeric::key(item, stop.part, key, m.shift),
        };
        if let (Some(binding), Some(edit)) = (self.binding.clone(), edit) {
            cx.stop_propagation();
            self.submit(&binding, edit, window, cx);
        }
    }

    fn dragging(&self) -> bool {
        self.drag.is_some() || self.designer.dragging()
    }

    pub(super) fn capture(view: WeakEntity<Self>, window: &mut Window) {
        let moves = view.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && moves.upgrade().is_some_and(|v| v.read(cx).dragging())
            {
                let _ = moves.update(cx, |s, cx| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.advance(e.position, e.modifiers, false, window, cx);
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
                && up.upgrade().is_some_and(|v| v.read(cx).dragging())
            {
                let _ = up.update(cx, |s, cx| {
                    s.advance(e.position, e.modifiers, true, window, cx)
                });
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                let _ = view.update(cx, |s, cx| s.cancel(cx));
            }
        });
    }
}
