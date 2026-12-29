//! A drag owns its listeners, local display and optional sounding preview.
//! Cancellation drops them. Only the release can submit a history command.
use super::{Binding, BsbSurface, layout::Placed, line, numeric};
use crate::engine::Preview;
use crate::style::scale;
use blue_data::project::{BsbEdit, BsbKind};
use gpui_kit::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub(super) host: AnyWindowHandle,
    root: Option<EntityId>,
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    rem: Pixels,
    viewport: Size<Pixels>,
}
impl Frame {
    pub(super) fn new(bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Self {
        Self {
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
            bounds,
            clip: window.content_mask().bounds,
            rem: window.rem_size(),
            viewport: window.viewport_size(),
        }
    }
    pub(super) fn current(self, window: &Window, cx: &App) -> bool {
        self.rem == window.rem_size()
            && self.host == window.window_handle()
            && self.root == crate::window_content_id(window, cx)
            && self.viewport == window.viewport_size()
    }

    /// A design preview can grow the scroll content while its coordinate
    /// origin and viewport stay in place. Scrolling or reflow still cancels.
    pub(super) fn same_canvas_coordinates(self, other: Self) -> bool {
        self == Self {
            bounds: Bounds::new(other.bounds.origin, self.bounds.size),
            ..other
        }
    }
    pub(super) fn logical_size(self) -> (f32, f32) {
        let zoom = scale(self.rem);
        (
            f32::from(self.bounds.size.width) / zoom,
            f32::from(self.bounds.size.height) / zoom,
        )
    }

    pub(super) fn point(self, p: Point<Pixels>) -> (f32, f32) {
        canvas_point(p, self.bounds.origin, scale(self.rem))
    }
}

pub(super) fn canvas_point(p: Point<Pixels>, origin: Point<Pixels>, zoom: f32) -> (f32, f32) {
    let axis = |position: Pixels, start: Pixels| {
        let logical = f32::from(position - start) / zoom;
        // Centered knobs and handles can have half-unit edges. At 120%,
        // 72 / 1.2 falls just below 60, reversing a half-open hit test.
        // Painting scales the origin and size separately. Permit one
        // representable step either side of the directly scaled edge.
        let edge = (logical * 2.).round() * 0.5;
        let painted = f32::from(start + px(edge * zoom));
        if (painted.next_down()..=painted.next_up()).contains(&f32::from(position)) {
            edge
        } else {
            logical
        }
    };
    (axis(p.x, origin.x), axis(p.y, origin.y))
}

pub(super) struct Drag {
    pub(super) frame: Frame,
    binding: Binding,
    machine_phase: Option<f64>,
    pub(super) index: usize,
    pub(super) preview: Rc<Placed>,
    edit: Option<BsbEdit>,
    kind: DragKind,
    sounding: Sounding,
    focus: FocusHandle,
    _guards: [Subscription; 3],
}

enum DragKind {
    Numeric(usize),
    Line(line::LineDrag),
    Toggle(bool),
}

enum Sounding {
    Waiting,
    Active(Preview),
    Unavailable,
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

    fn sound(&mut self, surface: &BsbSurface, cx: &App) {
        if matches!(self.sounding, Sounding::Unavailable) {
            return;
        }
        if surface.source.is_definition() || !surface.project.read(cx).can_set_range(cx) {
            self.sounding = Sounding::Unavailable;
            return;
        }
        let Some(edit) = self.edit.as_ref() else {
            // A press in the gap of a dial must not acquire a later run.
            self.sounding = Sounding::Unavailable;
            return;
        };
        let Some(targets) = surface
            .interface
            .as_ref()
            .and_then(|interface| numeric::preview_targets(interface, &self.binding.target, edit))
        else {
            self.sounding = Sounding::Unavailable;
            return;
        };
        if let Sounding::Active(preview) = &self.sounding {
            if !preview.update(targets) {
                self.sounding = Sounding::Unavailable;
            }
            return;
        }
        let preview = surface.owner.upgrade().and_then(|owner| {
            let transport = &surface.project.read(cx).transport()?.patch;
            if transport.revision != self.binding.revision {
                return None;
            }
            owner.read(cx).player.read(cx).preview(
                &transport.document,
                self.binding.revision,
                targets,
            )
        });
        self.sounding = preview.map_or(Sounding::Unavailable, Sounding::Active);
    }
}

impl BsbSurface {
    pub(in crate::workbench) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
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
        guards(frame, focus, window, cx, Self::cancel)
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
            if source.fixed_target() {
                let Some(binding) = surface.read(cx).binding.clone() else {
                    return;
                };
                if !surface.read(cx).current(&binding, window, cx)
                    || !source.settle(&owner, window, cx)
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
        let phase = self.machine_phase(&binding, cx);
        let preview = self.machine_preview(phase);
        let sampled = preview.as_ref().map(|preview| preview.item(item));
        let item = sampled.as_deref().unwrap_or(item);
        let right = event.button == MouseButton::Right;
        if !right && self.press_field(item, pos, event, phase, window, cx) {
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
            BsbKind::XyController { x_axis, y_axis, .. }
                if x_axis.binding.lock.is_some() || y_axis.binding.lock.is_some() =>
            {
                return;
            }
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
            machine_phase: phase,
            binding,
            frame,
            index,
            kind,
            sounding: if window.is_window_active() {
                Sounding::Waiting
            } else {
                Sounding::Unavailable
            },
            preview: Rc::new(item.clone()),
            edit: None,
            _guards: self.guards(frame, &focus, window, cx),
            focus,
        };
        drag.update(event.position, event.modifiers, false);
        drag.sound(self, cx);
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
        if (window.is_window_active() || !matches!(drag.sounding, Sounding::Active(_)))
            && self.frame.get() == Some(drag.frame)
            && drag.frame.rem == window.rem_size()
            && drag.frame.root == crate::window_content_id(window, cx)
            && drag.focus.is_focused(window)
            && self.current(&drag.binding, window, cx)
        {
            drag.update(p, modifiers, release);
            if release {
                if let Some(edit) = drag.edit
                    && let Some(op) =
                        self.operation_at_phase(&drag.binding, edit, drag.machine_phase, window, cx)
                {
                    self.emit_edit(&drag.binding, op, None, window, cx);
                    if let Sounding::Active(preview) = drag.sounding {
                        // Workbench can replace this lease with a committed
                        // value. Orchestra forwards the operation in another
                        // effect turn. A rejected operation leaves Drop to
                        // restore the committed value.
                        cx.defer(move |cx| cx.defer(move |_| drop(preview)));
                    }
                }
            } else {
                drag.sound(self, cx);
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
        let Some(binding) = self.binding.clone() else {
            return;
        };
        let phase = self.machine_phase(&binding, cx);
        let preview = self.machine_preview(phase);
        let sampled = preview.as_ref().map(|preview| preview.item(item));
        let item = sampled.as_deref().unwrap_or(item);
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
        if let Some(edit) = edit {
            cx.stop_propagation();
            if let Some(op) = self.operation_at_phase(&binding, edit, phase, window, cx) {
                self.emit_edit(&binding, op, None, window, cx);
            }
        }
    }

    pub(in crate::workbench) fn dragging(&self) -> bool {
        self.drag.is_some() || self.designer.dragging()
    }

    pub(super) fn capture(view: WeakEntity<Self>, window: &mut Window) {
        capture(view, window, Self::dragging, Self::advance, Self::cancel);
    }
}

pub(super) fn guards<T: 'static>(
    frame: Frame,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<T>,
    cancel: fn(&mut T, &mut Context<T>) -> bool,
) -> [Subscription; 3] {
    let view = cx.weak_entity();
    let escape = cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key == "escape"
            && window.window_handle() == frame.host
            && view.update(cx, cancel).unwrap_or(false)
        {
            cx.stop_propagation();
        }
    });
    let blur = cx.on_blur(focus, window, move |s, _, cx| {
        cancel(s, cx);
    });
    let activation = cx.observe_window_activation(window, move |s, w, cx| {
        if !w.is_window_active() {
            cancel(s, cx);
        }
    });
    [escape, blur, activation]
}

pub(super) fn capture<T: 'static>(
    view: WeakEntity<T>,
    window: &mut Window,
    dragging: fn(&T) -> bool,
    advance: fn(&mut T, Point<Pixels>, Modifiers, bool, &mut Window, &mut Context<T>),
    cancel: fn(&mut T, &mut Context<T>) -> bool,
) {
    let moves = view.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && moves.upgrade().is_some_and(|v| dragging(v.read(cx)))
        {
            let _ = moves.update(cx, |s, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    advance(s, e.position, e.modifiers, false, window, cx);
                } else {
                    cancel(s, cx);
                }
            });
        }
    });
    let up = view.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && e.button == MouseButton::Left
            && up.upgrade().is_some_and(|v| dragging(v.read(cx)))
        {
            let _ = up.update(cx, |s, cx| {
                advance(s, e.position, e.modifiers, true, window, cx)
            });
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            let _ = view.update(cx, cancel);
        }
    });
}
