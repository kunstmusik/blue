//! The inspected PianoRoll's viewport and one disposable note move or resize preview.
//! ProjectEditor and history remain the owners of committed note coordinates.
mod drawing;
mod geometry;

use super::score_panel::{ScorePanelDock, ScorePanelGeometry};
use crate::{
    project::{PianoRollBinding, ProjectEditor},
    style::{palette, scale, unit},
};
use blue_data::project::{PianoNoteProjection, PianoRollEdit, PianoRollPatch, PianoRollProjection};
use geometry::{Domain, NotePart, ResizeEdge, RollScroll, SCROLLBAR_WIDTH, Scroll, Space, pixels};
use gpui_kit::{
    base::ElementExt,
    component::{
        ActiveTheme,
        scroll::{Scrollbar, ScrollbarMode},
    },
    *,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) struct PianoRollEditor {
    project: Entity<ProjectEditor>,
    dock: ScorePanelDock,
    binding: Option<Rc<PianoRollBinding>>,
    domain: Option<Domain>,
    editable: bool,
    inspector_pending: bool,
    selected: Option<usize>,
    scroll: RollScroll,
    pane_height: Rc<Cell<Option<Pixels>>>,
    measured_frame: Rc<RefCell<Option<GridFrame>>>,
    hover_resize: Rc<Cell<bool>>,
    #[cfg(test)]
    painted_cursor: Rc<Cell<Option<CursorStyle>>>,
    center_on_measurement: Rc<Cell<bool>>,
    focus: FocusHandle,
    gesture: Option<Gesture>,
    pending: Option<PendingEdit>,
    generation: u64,
}

#[derive(Clone)]
pub(crate) struct NoteEditRequest {
    generation: u64,
    op: PianoRollEdit,
}

impl EventEmitter<NoteEditRequest> for PianoRollEditor {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Position {
    start: f64,
    octave: i64,
    scale_degree: i64,
}

impl From<&PianoNoteProjection> for Position {
    fn from(note: &PianoNoteProjection) -> Self {
        Self {
            start: note.start,
            octave: note.octave,
            scale_degree: note.scale_degree,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Preview {
    Move(Position),
    Resize { start: f64, duration: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GestureMode {
    Body,
    Resize(ResizeEdge),
}

#[derive(Clone, PartialEq)]
struct GridFrame {
    viewport: Size<Pixels>,
    dock: ScorePanelGeometry,
}

struct PendingEdit {
    binding: Rc<PianoRollBinding>,
    space: Space,
    frame: GridFrame,
    _guards: [Subscription; 3],
}

struct Gesture {
    binding: Rc<PianoRollBinding>,
    index: usize,
    mode: GestureMode,
    space: Space,
    frame: GridFrame,
    pressed: Point<Pixels>,
    anchor_beat: f64,
    anchor_pitch: i64,
    preview: Option<Preview>,
    guards: [Subscription; 3],
}

impl Gesture {
    fn is_resize(&self) -> bool {
        matches!(self.mode, GestureMode::Resize(_))
    }

    fn candidate(&self, pointer: Point<Pixels>) -> Option<Preview> {
        let source = &self.binding.roll.notes[self.index];
        match self.mode {
            GestureMode::Body => {
                if pointer == self.pressed {
                    return Some(Preview::Move(source.into()));
                }
                let delta = self.space.drag_beat(pointer.x) - self.anchor_beat;
                let start = source.start + delta;
                let pitch_delta = self.space.pitch_at(pointer.y) - self.anchor_pitch;
                let (octave, scale_degree) = self.space.displaced_pitch(source, pitch_delta);
                start.is_finite().then_some(Preview::Move(Position {
                    start,
                    octave,
                    scale_degree,
                }))
            }
            GestureMode::Resize(edge) => self
                .space
                .resize_note(source, edge, self.pressed.x, pointer.x)
                .map(|(start, duration)| Preview::Resize { start, duration }),
        }
    }

    fn edit(&self, preview: Preview) -> Option<PianoRollEdit> {
        let source = &self.binding.roll.notes[self.index];
        match (self.mode, preview) {
            (GestureMode::Body, Preview::Move(next)) if next != source.into() => {
                Some(PianoRollEdit::MoveNote {
                    index: self.index,
                    start: next.start,
                    octave: next.octave,
                    scale_degree: next.scale_degree,
                })
            }
            (GestureMode::Resize(_), Preview::Resize { start, duration })
                if (start, duration) != (source.start, source.duration) =>
            {
                Some(PianoRollEdit::ResizeNote {
                    index: self.index,
                    start,
                    duration,
                })
            }
            _ => None,
        }
    }
}

fn edit_index(op: &PianoRollEdit) -> usize {
    match op {
        PianoRollEdit::MoveNote { index, .. } | PianoRollEdit::ResizeNote { index, .. } => *index,
    }
}

fn is_resize_hit(space: Space, notes: &[PianoNoteProjection], point: Point<Pixels>) -> bool {
    matches!(
        space.hit_note_at(point, notes).map(|hit| hit.part),
        Some(NotePart::Left | NotePart::Right)
    )
}

fn same_target(a: &PianoRollBinding, b: &PianoRollBinding) -> bool {
    a.document == b.document && a.roll.id == b.roll.id
}

impl PianoRollEditor {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        dock: ScorePanelDock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&project, window, |editor, _, window, cx| {
            editor.sync_project(window, cx);
        })
        .detach();
        let mut editor = Self {
            project,
            dock,
            binding: None,
            domain: None,
            editable: false,
            inspector_pending: false,
            selected: None,
            scroll: RollScroll::default(),
            pane_height: Rc::new(Cell::new(None)),
            measured_frame: Rc::new(RefCell::new(None)),
            hover_resize: Rc::new(Cell::new(false)),
            #[cfg(test)]
            painted_cursor: Rc::new(Cell::new(None)),
            center_on_measurement: Rc::new(Cell::new(true)),
            focus: cx.focus_handle(),
            gesture: None,
            pending: None,
            generation: 0,
        };
        editor.sync_project(window, cx);
        editor
    }

    pub(super) fn sync_project(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let binding = project.inspected_piano_roll();
        let editable = binding.is_some() && project.can_set_range(cx);
        let before = self.binding.as_ref();
        let after = binding.as_ref();
        let same_projection = before.zip(after).is_some_and(|(a, b)| Rc::ptr_eq(a, b));
        let same_placement = before.zip(after).is_some_and(|(a, b)| {
            same_target(a, b) && (same_projection || a.revision != b.revision)
        });
        let unchanged = before.is_none() && after.is_none() || same_projection;
        if unchanged && editable == self.editable {
            return;
        }
        self.cancel(cx);
        if !same_placement {
            self.selected = None;
            self.scroll.offset.set(Scroll::default());
            self.scroll.measured.set(None);
            self.center_on_measurement.set(true);
        } else {
            self.selected = self
                .selected
                .filter(|&i| after.is_some_and(|b| i < b.roll.notes.len()));
        }
        if !unchanged {
            self.domain = after.map(|b| Domain::new(&b.roll));
        }
        self.binding = binding;
        self.editable = editable;
        cx.notify();
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let pending = self.pending.take().is_some();
        let active = self.gesture.take().is_some();
        if active || pending {
            cx.notify();
        }
        active || pending
    }

    pub(crate) fn set_inspector_pending(&mut self, pending: bool, cx: &mut Context<Self>) {
        if self.inspector_pending != pending {
            self.inspector_pending = pending;
            if pending {
                self.cancel(cx);
            }
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn selected_note(&self) -> Option<usize> {
        self.selected
    }

    #[cfg(test)]
    pub(crate) fn cursor_style(&self) -> Option<CursorStyle> {
        self.painted_cursor.get()
    }

    #[cfg(test)]
    pub(crate) fn note_bounds(&self, index: usize) -> Option<Bounds<Pixels>> {
        let note = self.binding.as_ref()?.roll.notes.get(index)?;
        self.scroll.measured.get()?.note_bounds(note)
    }

    #[cfg(test)]
    pub(crate) fn note_hit_bounds(&self, index: usize) -> Option<Bounds<Pixels>> {
        let note = self.binding.as_ref()?.roll.notes.get(index)?;
        self.scroll.measured.get()?.note_hit_bounds(note)
    }

    #[cfg(test)]
    pub(crate) fn preview_note(&self, index: usize) -> Option<(f64, f64)> {
        let drag = self.gesture.as_ref()?;
        if drag.index != index {
            return None;
        }
        match drag.preview? {
            Preview::Move(position) => {
                Some((position.start, drag.binding.roll.notes[index].duration))
            }
            Preview::Resize { start, duration } => Some((start, duration)),
        }
    }

    #[cfg(test)]
    pub(crate) fn paint_order(&self) -> Option<Vec<usize>> {
        let binding = self.binding.as_ref()?;
        let preview = self
            .gesture
            .as_ref()
            .filter(|drag| Rc::ptr_eq(&drag.binding, binding))
            .and_then(|drag| drag.preview.map(|preview| (drag.index, preview)));
        Some(
            drawing::ordered_notes(&binding.roll.notes, preview)
                .map(|(index, _)| index)
                .collect(),
        )
    }

    #[cfg(test)]
    pub(crate) fn extent_end(&self) -> Option<f64> {
        Some(self.scroll.measured.get()?.extent_end())
    }

    #[cfg(test)]
    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    #[cfg(test)]
    pub(crate) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn request_is_current(
        &self,
        request: &NoteEditRequest,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.generation == request.generation
            && self.pending.as_ref().is_some_and(|pending| {
                self.dock.geometry(cx).as_ref() == Some(&pending.frame.dock)
                    && self.valid_edit(
                        edit_index(&request.op),
                        &pending.binding,
                        pending.space,
                        &pending.frame,
                        window,
                        cx,
                    )
            })
    }

    pub(crate) fn take_request(
        &mut self,
        request: &NoteEditRequest,
        owns_window: bool,
        window: &Window,
        cx: &App,
    ) -> Option<PianoRollPatch> {
        if self.generation != request.generation {
            return None;
        }
        let valid = owns_window && self.request_is_current(request, window, cx);
        let pending = self.pending.take()?;
        valid.then(|| pending.binding.patch(request.op.clone()))
    }

    fn captured_geometry(&self) -> Option<(Space, &GridFrame)> {
        self.gesture
            .as_ref()
            .map(|drag| (drag.space, &drag.frame))
            .or_else(|| {
                self.pending
                    .as_ref()
                    .map(|pending| (pending.space, &pending.frame))
            })
    }

    pub(super) fn cancel_if_dock_changed(&mut self, cx: &mut Context<Self>) {
        if self
            .captured_geometry()
            .is_some_and(|(_, frame)| self.dock.geometry(cx).as_ref() != Some(&frame.dock))
        {
            self.cancel(cx);
        }
    }

    fn frame(&self, window: &Window, cx: &App) -> Option<GridFrame> {
        Some(GridFrame {
            viewport: window.viewport_size(),
            dock: self.dock.geometry(cx)?,
        })
    }

    fn valid_binding(&self, binding: &Rc<PianoRollBinding>, cx: &App) -> bool {
        let project = self.project.read(cx);
        !self.inspector_pending
            && project.can_set_range(cx)
            && project
                .inspected_piano_roll()
                .is_some_and(|b| Rc::ptr_eq(binding, &b))
    }

    fn space(&self, rem: Pixels) -> Option<Space> {
        let measured = self.scroll.measured.get()?;
        Some(Space::new(
            measured.bounds,
            measured.visible,
            rem,
            self.domain?,
            self.scroll.offset.get(),
            false,
        ))
    }

    fn scroll_wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(space) = self.space(window.rem_size()) else {
            return;
        };
        let delta = event.delta.pixel_delta(px(space.row_px as f32));
        let delta = if event.modifiers.shift && delta.x == px(0.) {
            point(delta.y, px(0.))
        } else {
            delta
        };
        let next = space.clamped_scroll(Scroll {
            beat: space.scroll.beat - pixels(delta.x) / space.beat_px,
            row: space.scroll.row - pixels(delta.y) / space.row_px,
        });
        if next != space.scroll {
            self.cancel(cx);
            self.scroll.offset.set(next);
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn hover_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.gesture.is_some() {
            return;
        }
        let next = self.editable
            && !self.inspector_pending
            && self
                .binding
                .as_ref()
                .zip(self.space(window.rem_size()))
                .is_some_and(|(binding, space)| {
                    is_resize_hit(space, &binding.roll.notes, event.position)
                });
        if self.hover_resize.replace(next) != next {
            cx.notify();
        }
    }

    fn press(
        &mut self,
        binding: Rc<PianoRollBinding>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        let Some((space, frame)) = self.space(window.rem_size()).zip(self.frame(window, cx)) else {
            return;
        };
        if self.scroll.measured.get() != Some(space)
            || self.measured_frame.borrow().as_ref() != Some(&frame)
            || cx.theme().font_size != space.rem
            || !space.contains_grid(event.position)
            || event.modifiers != Modifiers::default()
            || self
                .binding
                .as_ref()
                .is_none_or(|b| !Rc::ptr_eq(&binding, b))
        {
            return;
        }
        let hit = space.hit_note_at(event.position, &binding.roll.notes);
        self.selected = hit.map(|hit| hit.index);
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
        let Some(hit) =
            hit.filter(|_| window.is_window_active() && self.valid_binding(&binding, cx))
        else {
            return;
        };
        let mode = match hit.part {
            NotePart::Left => GestureMode::Resize(ResizeEdge::Left),
            NotePart::Right => GestureMode::Resize(ResizeEdge::Right),
            NotePart::Body => GestureMode::Body,
        };
        let view = cx.weak_entity();
        let owner = crate::window_content_id(window, cx);
        let own_window = window.window_handle();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && window.window_handle() == own_window
                && crate::window_content_id(window, cx) == owner
                && view
                    .update(cx, |editor, cx| editor.cancel(cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&self.focus, window, |editor, _, cx| {
            editor.cancel(cx);
        });
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() {
                editor.cancel(cx);
            }
        });

        self.gesture = Some(Gesture {
            binding,
            index: hit.index,
            mode,
            space,
            frame,
            pressed: event.position,
            anchor_beat: space.press_beat(event.position.x),
            anchor_pitch: space.pitch_at(event.position.y),
            preview: None,
            guards: [escape, blur, activation],
        });
    }

    fn valid_edit(
        &self,
        index: usize,
        binding: &Rc<PianoRollBinding>,
        space: Space,
        frame: &GridFrame,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.selected == Some(index)
            && self.focus.is_focused(window)
            && window.is_window_active()
            // Theme and viewport changes can precede measurement of the next frame.
            && cx.theme().font_size == space.rem
            && window.viewport_size() == frame.viewport
            && self.valid_binding(binding, cx)
            && self.space(window.rem_size()) == Some(space)
    }

    fn valid_gesture(&self, drag: &Gesture, window: &Window, cx: &App) -> bool {
        self.valid_edit(
            drag.index,
            &drag.binding,
            drag.space,
            &drag.frame,
            window,
            cx,
        )
    }

    fn drag_note(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.gesture else { return };
        if event.pressed_button != Some(MouseButton::Left) || !self.valid_gesture(drag, window, cx)
        {
            self.cancel(cx);
            return;
        }
        let unchanged = event.position == drag.pressed && drag.preview.is_none();
        if unchanged || !drag.space.contains_grid(event.position) {
            return;
        }
        let preview = drag.candidate(event.position);
        if preview != drag.preview {
            self.gesture.as_mut().unwrap().preview = preview;
            cx.notify();
        }
    }

    fn queue_pending(&mut self, drag: Gesture, op: PianoRollEdit) -> NoteEditRequest {
        self.generation += 1;
        // Keep invalidation listeners alive until delivery or cancellation.
        self.pending = Some(PendingEdit {
            binding: drag.binding,
            space: drag.space,
            frame: drag.frame,
            _guards: drag.guards,
        });
        NoteEditRequest {
            generation: self.generation,
            op,
        }
    }

    #[cfg(test)]
    pub(crate) fn defer_gesture_for_test(&mut self) -> NoteEditRequest {
        let drag = self.gesture.take().expect("active gesture");
        let preview = drag.preview.expect("drag preview");
        let op = drag.edit(preview).expect("changed note");
        self.queue_pending(drag, op)
    }

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.gesture.take() else {
            return;
        };
        cx.notify();
        cx.stop_propagation();
        if drag.preview.is_none()
            || self.dock.geometry(cx).as_ref() != Some(&drag.frame.dock)
            || !self.valid_gesture(&drag, window, cx)
            || !drag.space.contains_grid(event.position)
        {
            return;
        }
        if let Some(op) = drag
            .candidate(event.position)
            .and_then(|next| drag.edit(next))
        {
            let request = self.queue_pending(drag, op);
            cx.emit(request);
        }
    }

    fn canvas(
        &self,
        binding: Rc<PianoRollBinding>,
        domain: Domain,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let scroll = self.scroll.clone();
        let measured_frame = self.measured_frame.clone();
        let hover_resize = self.hover_resize.clone();
        #[cfg(test)]
        let painted_cursor = self.painted_cursor.clone();
        let needs_center = self.center_on_measurement.clone();
        let pane_measured = self.pane_height.get().is_some();
        let selected = self
            .selected
            .and_then(|index| binding.roll.notes.get(index))
            .cloned();
        let measure = cx.weak_entity();
        let view = cx.weak_entity();
        canvas(
            move |bounds, window, cx| {
                let visible = bounds.intersect(&window.content_mask().bounds);
                let center =
                    pane_measured && bounds.size.height > px(0.) && needs_center.replace(false);
                let mut space = Space::new(
                    bounds,
                    visible,
                    window.rem_size(),
                    domain,
                    scroll.offset.get(),
                    center,
                );
                if !center
                    && let Some(previous) = scroll.measured.get()
                    && space.viewport_changed(previous)
                    && let Some(note) = &selected
                {
                    space = space.reveal_note(note);
                }
                scroll.offset.set(space.scroll);
                let frame = measure
                    .upgrade()
                    .and_then(|view| view.read(cx).frame(window, cx));
                let frame_changed = *measured_frame.borrow() != frame;
                if frame_changed {
                    measured_frame.replace(frame);
                }
                if scroll.measured.replace(Some(space)) != Some(space) || frame_changed {
                    let measure = measure.clone();
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |editor, cx| {
                            if editor.captured_geometry().is_some_and(|(space, frame)| {
                                Some(space) != editor.scroll.measured.get()
                                    || Some(frame) != editor.measured_frame.borrow().as_ref()
                            }) {
                                editor.cancel(cx);
                            } else {
                                cx.notify();
                            }
                        });
                    });
                }
                let hitbox = window.insert_hitbox(space.visible_grid(), HitboxBehavior::Normal);
                (space, hitbox)
            },
            move |_, (space, hitbox), window, cx| {
                let Some(view) = view.upgrade() else { return };
                let editor = view.read(cx);
                let dragging_resize = editor.gesture.as_ref().is_some_and(|drag| {
                    drag.is_resize() && drag.space == space && Rc::ptr_eq(&drag.binding, &binding)
                });
                let cursor = if dragging_resize {
                    window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                    Some(CursorStyle::ResizeLeftRight)
                } else if editor.gesture.is_none()
                    && editor.editable
                    && !editor.inspector_pending
                    && is_resize_hit(space, &binding.roll.notes, window.mouse_position())
                {
                    window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
                    Some(CursorStyle::ResizeLeftRight)
                } else {
                    None
                };
                hover_resize.set(cursor.is_some() && !dragging_resize);
                #[cfg(test)]
                painted_cursor.set(cursor);
                let preview = editor
                    .gesture
                    .as_ref()
                    .filter(|drag| drag.space == space && Rc::ptr_eq(&drag.binding, &binding))
                    .and_then(|drag| drag.preview.map(|preview| (drag.index, preview)));
                drawing::paint(space, &binding.roll, editor.selected, preview, window);

                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_gesture(&pointer, cx)
                    {
                        view.update(cx, |editor, cx| editor.drag_note(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(view) = active_gesture(&pointer, cx)
                    {
                        view.update(cx, |editor, cx| editor.release(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_edit(&pointer, cx)
                    {
                        view.update(cx, |editor, cx| editor.cancel(cx));
                    }
                });
            },
        )
        .size_full()
    }

    fn selected_pitch(&self, binding: &PianoRollBinding, space: Option<Space>) -> Option<i64> {
        let snapshot = self
            .selected
            .and_then(|index| binding.roll.notes.get(index))?;
        let domain = self.domain?;
        let mut preview = snapshot.clone();
        if let Some(drag) = &self.gesture
            && Some(drag.space) == space
            && let Some(Preview::Move(position)) = drag.preview
        {
            preview.octave = position.octave;
            preview.scale_degree = position.scale_degree;
        }
        domain.row(&preview).map(|row| domain.pitch_at_row(row))
    }
}

fn active_gesture(view: &WeakEntity<PianoRollEditor>, cx: &App) -> Option<Entity<PianoRollEditor>> {
    view.upgrade()
        .filter(|view| view.read(cx).gesture.is_some())
}

fn active_edit(view: &WeakEntity<PianoRollEditor>, cx: &App) -> Option<Entity<PianoRollEditor>> {
    view.upgrade().filter(|view| {
        let editor = view.read(cx);
        editor.gesture.is_some() || editor.pending.is_some()
    })
}

fn snap_label(roll: &PianoRollProjection) -> &'static str {
    if roll.snap_enabled {
        super::snap::snap_label(&roll.snap_value).1
    } else {
        "Off"
    }
}

fn notes_header() -> Div {
    div()
        .h(unit(30.))
        .flex()
        .flex_none()
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .child(
            div()
                .flex()
                .items_center()
                .px(unit(16.))
                .border_b(px(2.))
                .border_color(rgb(palette::PRIMARY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette::PRIMARY))
                .child("Notes"),
        )
}

fn details(roll: &PianoRollProjection, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(8.))
        .h(unit(30.))
        .px(unit(8.))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .child(div().child("Template"))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(unit(8.))
                .py(unit(2.))
                .rounded(unit(4.))
                .border_1()
                .border_color(rgba(palette::DIVIDER))
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(rgb(palette::MUTED))
                .truncate()
                .child(roll.template.clone()),
        )
        .child(
            div()
                .flex_none()
                .px(unit(6.))
                .py(unit(2.))
                .rounded(unit(4.))
                .border_1()
                .border_color(rgba(palette::SELECTION_EDGE))
                .bg(rgba(palette::SELECTION))
                .child(format!("Snap: {}", snap_label(roll))),
        )
}

impl Render for PianoRollEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .debug_selector(|| "piano-roll".into())
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .text_size(unit(13.))
            .line_height(unit(16.))
            .text_color(rgb(palette::FOREGROUND));
        let (Some(binding), Some(domain)) = (&self.binding, self.domain) else {
            return panel
                .items_center()
                .justify_center()
                .child("No PianoRoll selected.");
        };
        let space = self.space(window.rem_size());
        let pressed = binding.clone();
        let visual_scale = scale(window.rem_size());
        let height = self.pane_height.clone();
        let measure = cx.weak_entity();
        let fits_with_grid = |controls: f64| {
            height.get().is_none_or(|measured| {
                pixels(measured)
                    >= (controls + domain.row_height + f64::from(SCROLLBAR_WIDTH))
                        * f64::from(visual_scale)
            })
        };
        let show_notes = fits_with_grid(50.);
        let show_details = fits_with_grid(80.);
        let show_ruler = fits_with_grid(20.);
        panel
            .on_prepaint(move |bounds, _, cx| {
                if height.replace(Some(bounds.size.height)) != Some(bounds.size.height) {
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |_, cx| cx.notify());
                    });
                }
            })
            .children(show_notes.then(notes_header))
            .children(show_details.then(|| details(&binding.roll, cx)))
            .children(show_ruler.then(|| drawing::ruler(space)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_scroll(cx.listener(Self::scroll_wheel))
                    .child(drawing::pitch_header(
                        space,
                        self.selected_pitch(binding, space),
                    ))
                    .child(
                        div()
                            .id("piano-roll-grid")
                            .debug_selector(|| "piano-roll-grid".into())
                            .role(Role::Group)
                            .aria_label("Piano roll notes")
                            .track_focus(&self.focus)
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .on_mouse_move(cx.listener(Self::hover_move))
                            .on_hover(cx.listener(|editor, hovered, _, cx| {
                                if !hovered
                                    && editor.hover_resize.replace(false)
                                    && editor.gesture.is_none()
                                {
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |editor, event, window, cx| {
                                    editor.press(pressed.clone(), event, window, cx);
                                }),
                            )
                            .child(self.canvas(binding.clone(), domain, cx))
                            .child(
                                div().absolute().top_0().left_0().size_full().child(
                                    Scrollbar::new(&self.scroll)
                                        .viewport_from_layout()
                                        .mode(ScrollbarMode::Always)
                                        .styles(|styles| {
                                            styles
                                                .track(|style| {
                                                    style
                                                        .bg(transparent_black())
                                                        .width(px(SCROLLBAR_WIDTH * visual_scale))
                                                })
                                                .thumb(|style| {
                                                    style
                                                        .bg(rgb(palette::MUTED))
                                                        .width(px(6. * visual_scale))
                                                        .inset(px(4. * visual_scale))
                                                        .min_length(px(22. * visual_scale))
                                                })
                                        }),
                                ),
                            ),
                    ),
            )
    }
}
