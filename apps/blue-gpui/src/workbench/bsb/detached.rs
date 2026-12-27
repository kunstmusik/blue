//! A Library Item owns one surface per mount and authenticates its emitted
//! requests. This surface owns only focus, geometry and a disposable preview.
use super::{
    ControlFocus, Frame, INTERFACE_FILL, Layout, gesture, layout::Placed, numeric, paint, palette,
    scale, unit,
};
use blue_data::project::{BsbEdit, BsbInterface, BsbKind};
use gpui_kit::{
    component::{input, scroll::ScrollableElement},
    *,
};
use std::{cell::Cell, rc::Rc};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::workbench) enum KnobAction {
    Set { widget: String, value: f64 },
    Undo,
    Redo,
}

// Refresh keeps the entity alive for focus. A queued request still belongs
// to the exact generation that was displayed when it was emitted.
pub(in crate::workbench) struct KnobRequest {
    pub generation: u32,
    pub action: KnobAction,
}

pub(in crate::workbench) struct DetachedKnobs {
    generation: u32,
    layout: Rc<Layout>,
    stops: Vec<ControlFocus>,
    frame: Rc<Cell<Option<Frame>>>,
    drag: Option<Preview>,
}

impl EventEmitter<KnobRequest> for DetachedKnobs {}

struct Preview {
    frame: Frame,
    index: usize,
    item: Rc<Placed>,
    focus: FocusHandle,
    _guards: [Subscription; 3],
}

impl DetachedKnobs {
    pub(in crate::workbench) fn new(
        interface: &BsbInterface,
        generation: u32,
        cx: &mut Context<Self>,
    ) -> Self {
        let layout = Rc::new(Layout::new(interface, cx));
        Self {
            generation,
            stops: Self::stops(&layout, cx),
            layout,
            frame: Rc::default(),
            drag: None,
        }
    }

    pub(in crate::workbench) fn preferred_focus(&self, window: &Window) -> Option<FocusHandle> {
        self.stops
            .iter()
            .find(|stop| stop.handle.is_focused(window))
            .or_else(|| self.stops.first())
            .map(|stop| stop.handle.clone())
    }

    pub(in crate::workbench) fn focused_widget(&self, window: &Window) -> Option<&str> {
        let stop = self
            .stops
            .iter()
            .find(|stop| stop.handle.is_focused(window))?;
        Some(&self.layout.items[stop.index].widget.id)
    }

    pub(in crate::workbench) fn widget_focus(&self, widget: &str) -> Option<FocusHandle> {
        self.stops
            .iter()
            .find(|stop| self.layout.items[stop.index].widget.id == widget)
            .map(|stop| stop.handle.clone())
    }

    fn stops(layout: &Layout, cx: &App) -> Vec<ControlFocus> {
        layout
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let BsbKind::Knob { binding, .. } = &item.widget.kind else {
                    return None;
                };
                binding.manual_id()?;
                let (part, rect) = numeric::regions(item).pop()?;
                Some(ControlFocus {
                    index,
                    part,
                    rect,
                    handle: cx.focus_handle().tab_stop(true),
                })
            })
            .collect()
    }

    /// Refresh only within one item. Even a return to identical values
    /// invalidates the old press and its canvas callbacks.
    pub(in crate::workbench) fn refresh(
        &mut self,
        interface: &BsbInterface,
        generation: u32,
        cx: &mut Context<Self>,
    ) {
        let mut next = Self::new(interface, generation, cx);
        for (stop, old) in next.stops.iter_mut().zip(&self.stops) {
            if next.layout.items[stop.index].widget.id == self.layout.items[old.index].widget.id {
                stop.handle = old.handle.clone();
            }
        }
        *self = next;
        cx.notify();
    }

    pub(in crate::workbench) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel(cx);
        let Some(frame) = self.frame.get().filter(|f| f.current(window, cx)) else {
            return;
        };
        let pos = frame.point(event.position);
        // A read-only control covering a dial still occludes it.
        let Some(index) = self
            .layout
            .items
            .iter()
            .rposition(|item| item.outer.contains(pos))
        else {
            return;
        };
        let Some(stop) = self
            .stops
            .iter()
            .find(|s| s.index == index && s.rect.contains(pos))
        else {
            return;
        };
        window.prevent_default();
        cx.stop_propagation();
        window.focus(&stop.handle, cx);
        let mut item = self.layout.items[index].clone();
        numeric::pointer(&mut item, stop.part, pos);
        self.drag = Some(Preview {
            frame,
            index,
            item: Rc::new(item),
            focus: stop.handle.clone(),
            _guards: gesture::guards(frame, &stop.handle, window, cx, Self::cancel),
        });
        cx.notify();
    }

    fn advance(
        &mut self,
        point: Point<Pixels>,
        _: Modifiers,
        release: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        if self.frame.get() != Some(drag.frame)
            || !drag.frame.current(window, cx)
            || !drag.focus.is_focused(window)
        {
            return;
        }
        cx.stop_propagation();
        // The dead zone retains the last valid value, including on release.
        numeric::pointer(Rc::make_mut(&mut drag.item), 0, drag.frame.point(point));
        if !release {
            self.drag = Some(drag);
        } else if let BsbKind::Knob { value, .. } = drag.item.widget.kind {
            self.submit(drag.index, value, cx);
        }
    }

    fn submit(&self, index: usize, value: f64, cx: &mut Context<Self>) {
        let original = &self.layout.items[index].widget;
        if let BsbKind::Knob { value: before, .. } = original.kind
            && value.is_finite()
            && before != value
        {
            cx.emit(KnobRequest {
                generation: self.generation,
                action: KnobAction::Set {
                    widget: original.id.clone(),
                    value,
                },
            });
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        if m.platform
            || m.control
            || m.alt
            || self.drag.is_some()
            || !self.frame.get().is_some_and(|f| f.current(window, cx))
        {
            return;
        }
        if let Some(stop) = self.stops.iter().find(|s| s.handle.is_focused(window))
            && let Some(BsbEdit::SetValue { value, .. }) = numeric::key(
                &self.layout.items[stop.index],
                stop.part,
                &event.keystroke.key,
                m.shift,
            )
        {
            cx.stop_propagation();
            self.submit(stop.index, value, cx);
        }
    }

    fn replay(&mut self, action: KnobAction, window: &Window, cx: &mut Context<Self>) {
        if !self.cancel(cx) && self.frame.get().is_some_and(|f| f.current(window, cx)) {
            cx.emit(KnobRequest {
                generation: self.generation,
                action,
            });
        }
    }
}

impl Render for DetachedKnobs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.layout.clone();
        let frame = self.frame.clone();
        let view = cx.weak_entity();
        let preview = self.drag.as_ref().map(|d| (d.index, d.item.clone()));
        let stops = self.stops.iter().map(|s| {
            let item = &self.layout.items[s.index];
            let id = item.widget.id.clone();
            div()
                .id(("library-knob", s.index))
                .debug_selector(move || format!("library-knob-{id}"))
                .absolute()
                .left(unit(s.rect.x))
                .top(unit(s.rect.y))
                .w(unit(s.rect.w))
                .h(unit(s.rect.h))
                .track_focus(&s.handle)
                .tab_index(0)
                .aria_label(numeric::focus_label(item, s.part))
                .cursor_pointer()
                .focus_visible(|s| s.border_1().border_color(rgb(palette::FOCUS)))
        });
        let content = div()
            .id("library-bsb-interface")
            .debug_selector(|| "library-bsb-interface".into())
            .relative()
            .flex_none()
            .w(unit(layout.width))
            .h(unit(layout.height))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_key_down(cx.listener(Self::key))
            .on_action(cx.listener(|s, _: &input::Undo, w, cx| s.replay(KnobAction::Undo, w, cx)))
            .on_action(cx.listener(|s, _: &input::Redo, w, cx| s.replay(KnobAction::Redo, w, cx)))
            .on_action(
                cx.listener(|s, _: &crate::UndoProject, w, cx| s.replay(KnobAction::Undo, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &crate::RedoProject, w, cx| s.replay(KnobAction::Redo, w, cx)),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let space = Frame::new(bounds, window, cx);
                        if frame.replace(Some(space)) != Some(space) && preview.is_some() {
                            let pending = view.clone();
                            cx.defer(move |cx| {
                                let _ = pending.update(cx, |s, cx| {
                                    if s.drag
                                        .as_ref()
                                        .is_some_and(|d| Some(d.frame) != s.frame.get())
                                    {
                                        s.cancel(cx);
                                    }
                                });
                            });
                        }
                        paint::paint(
                            &layout,
                            bounds.origin,
                            scale(window.rem_size()),
                            paint::Overlay {
                                drag: preview
                                    .as_ref()
                                    .map(|(index, item)| (*index, item.as_ref())),
                                ..Default::default()
                            },
                            window,
                            cx,
                        );
                        gesture::capture(
                            view,
                            window,
                            |s| s.drag.is_some(),
                            Self::advance,
                            Self::cancel,
                        );
                    },
                )
                .size_full(),
            )
            .children(stops);
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .bg(rgb(INTERFACE_FILL))
            .child(content)
            .overflow_scrollbar()
    }
}
