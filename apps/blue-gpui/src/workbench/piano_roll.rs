//! The inspected PianoRoll's viewport and one disposable note edit preview.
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

enum GestureMode {
    Move {
        index: usize,
        anchor_beat: f64,
        anchor_pitch: i64,
    },
    Resize {
        index: usize,
        edge: ResizeEdge,
    },
    Create(PianoNoteProjection),
}

#[derive(Clone, PartialEq)]
struct GridFrame {
    viewport: Size<Pixels>,
    dock: ScorePanelGeometry,
}

struct PointerCapture {
    space: Space,
    frame: GridFrame,
}

struct PendingEdit {
    binding: Rc<PianoRollBinding>,
    pointer: Option<PointerCapture>,
    _guards: [Subscription; 3],
}

struct Gesture {
    binding: Rc<PianoRollBinding>,
    mode: GestureMode,
    pointer: PointerCapture,
    pressed: Point<Pixels>,
    dragged: bool,
    preview: Option<PianoNoteProjection>,
    guards: [Subscription; 3],
}

impl Gesture {
    fn index(&self) -> Option<usize> {
        match self.mode {
            GestureMode::Move { index, .. } | GestureMode::Resize { index, .. } => Some(index),
            GestureMode::Create(_) => None,
        }
    }

    fn draw_preview(&self) -> Option<(Option<usize>, &PianoNoteProjection)> {
        self.preview.as_ref().map(|note| (self.index(), note))
    }

    fn candidate(&self, point: Point<Pixels>) -> Option<PianoNoteProjection> {
        let space = self.pointer.space;
        match &self.mode {
            GestureMode::Move {
                index,
                anchor_beat,
                anchor_pitch,
            } => {
                let source = &self.binding.roll.notes[*index];
                if point == self.pressed {
                    return Some(source.clone());
                }
                let delta = space.drag_beat(point.x) - anchor_beat;
                let start = source.start + delta;
                let pitch_delta = space.pitch_at(point.y) - anchor_pitch;
                let (octave, scale_degree) = space.displaced_pitch(source, pitch_delta);
                start.is_finite().then_some(PianoNoteProjection {
                    start,
                    octave,
                    scale_degree,
                    ..source.clone()
                })
            }
            GestureMode::Resize { index, edge } => {
                let source = &self.binding.roll.notes[*index];
                let (start, duration) =
                    space.resize_note(source, *edge, self.pressed.x, point.x)?;
                Some(PianoNoteProjection {
                    start,
                    duration,
                    ..source.clone()
                })
            }
            // A release can report a different coordinate without a drag event.
            GestureMode::Create(note) if !self.dragged => Some(note.clone()),
            GestureMode::Create(note) => Some(PianoNoteProjection {
                duration: space.creation_duration(note, self.pressed.x, point.x)?,
                ..note.clone()
            }),
        }
    }

    fn edit(&self, note: &PianoNoteProjection) -> Option<PianoRollEdit> {
        if self
            .index()
            .is_some_and(|i| self.binding.roll.notes[i] == *note)
        {
            return None;
        }
        let PianoNoteProjection {
            start,
            duration,
            octave,
            scale_degree,
        } = *note;
        Some(match self.mode {
            GestureMode::Move { index, .. } => PianoRollEdit::MoveNote {
                index,
                start,
                octave,
                scale_degree,
            },
            GestureMode::Resize { index, .. } => PianoRollEdit::ResizeNote {
                index,
                start,
                duration,
            },
            GestureMode::Create(_) => PianoRollEdit::AddNote {
                start,
                duration,
                octave,
                scale_degree,
            },
        })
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
        if !same_placement {
            self.selected = None;
            self.scroll.offset.set(Scroll::default());
            self.scroll.measured.set(None);
            self.center_on_measurement.set(true);
        } else {
            self.selected = self.selected.and_then(|index| {
                let key = before?.keys.get(index)?;
                after?.keys.iter().position(|candidate| candidate == key)
            });
        }
        if !unchanged {
            self.domain = after.map(|b| Domain::new(&b.roll));
        }
        self.cancel(cx);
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
        let (source, note) = self.gesture.as_ref()?.draw_preview()?;
        (source.unwrap_or(self.binding.as_ref()?.roll.notes.len()) == index)
            .then_some((note.start, note.duration))
    }

    #[cfg(test)]
    pub(crate) fn paint_order(&self) -> Option<Vec<usize>> {
        let binding = self.binding.as_ref()?;
        let preview = self
            .gesture
            .as_ref()
            .filter(|drag| Rc::ptr_eq(&drag.binding, binding))
            .and_then(Gesture::draw_preview);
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
                self.valid_target(&pending.binding, window, cx)
                    && match request.op {
                        PianoRollEdit::MoveNote { index, .. }
                        | PianoRollEdit::ResizeNote { index, .. }
                        | PianoRollEdit::RemoveNote { index } => self.selected == Some(index),
                        PianoRollEdit::AddNote { .. } => true,
                    }
                    && pending.pointer.as_ref().map_or_else(
                        || self.dock.geometry(cx).is_some(),
                        |pointer| self.valid_pointer(pointer, window, cx),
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
            .map(|drag| &drag.pointer)
            .or_else(|| self.pending.as_ref()?.pointer.as_ref())
            .map(|pointer| (pointer.space, &pointer.frame))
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
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let create = event.modifiers == shift;
        let Some((space, frame)) = self.space(window.rem_size()).zip(self.frame(window, cx)) else {
            return;
        };
        if self.scroll.measured.get() != Some(space)
            || self.measured_frame.borrow().as_ref() != Some(&frame)
            || cx.theme().font_size != space.rem
            || !space.contains_grid(event.position)
            || (!create && event.modifiers != Modifiers::default())
            || self
                .binding
                .as_ref()
                .is_none_or(|b| !Rc::ptr_eq(&binding, b))
        {
            return;
        }
        let hit = space.hit_note_at(event.position, &binding.roll.notes);
        if !create {
            self.selected = hit.map(|hit| hit.index);
        }
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
        if !self.valid_target(&binding, window, cx) {
            return;
        }
        let mode = match (hit, create) {
            (None, true) => GestureMode::Create(space.new_note_at(event.position)),
            (Some(hit), false) => match hit.part {
                NotePart::Left => GestureMode::Resize {
                    index: hit.index,
                    edge: ResizeEdge::Left,
                },
                NotePart::Right => GestureMode::Resize {
                    index: hit.index,
                    edge: ResizeEdge::Right,
                },
                NotePart::Body => GestureMode::Move {
                    index: hit.index,
                    anchor_beat: space.press_beat(event.position.x),
                    anchor_pitch: space.pitch_at(event.position.y),
                },
            },
            _ => return,
        };
        let preview = match &mode {
            GestureMode::Create(note) => Some(note.clone()),
            _ => None,
        };
        self.gesture = Some(Gesture {
            binding,
            mode,
            pointer: PointerCapture { space, frame },
            pressed: event.position,
            dragged: false,
            preview,
            guards: self.edit_guards(window, cx),
        });
    }

    fn edit_guards(&self, window: &mut Window, cx: &mut Context<Self>) -> [Subscription; 3] {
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

        [escape, blur, activation]
    }

    fn valid_target(&self, binding: &Rc<PianoRollBinding>, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window)
            && window.is_window_active()
            && self.valid_binding(binding, cx)
    }

    fn valid_pointer(&self, pointer: &PointerCapture, window: &Window, cx: &App) -> bool {
        let PointerCapture { space, frame } = pointer;
        // Theme and viewport changes can precede measurement of the next frame.
        cx.theme().font_size == space.rem
            && window.viewport_size() == frame.viewport
            && self.dock.geometry(cx).as_ref() == Some(&frame.dock)
            && self.space(window.rem_size()) == Some(*space)
    }

    fn valid_gesture(&self, drag: &Gesture, window: &Window, cx: &App) -> bool {
        drag.index()
            .is_none_or(|index| self.selected == Some(index))
            && self.valid_target(&drag.binding, window, cx)
            && self.valid_pointer(&drag.pointer, window, cx)
    }

    fn drag_note(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.gesture else { return };
        if event.pressed_button != Some(MouseButton::Left) || !self.valid_gesture(drag, window, cx)
        {
            self.cancel(cx);
            return;
        }
        let unchanged = event.position == drag.pressed && drag.preview.is_none();
        if unchanged || !drag.pointer.space.contains_grid(event.position) {
            return;
        }
        let drag = self.gesture.as_mut().unwrap();
        drag.dragged |= event.position != drag.pressed;
        let preview = drag.candidate(event.position);
        if preview != drag.preview {
            drag.preview = preview;
            cx.notify();
        }
    }

    fn queue_pending(&mut self, pending: PendingEdit, op: PianoRollEdit) -> NoteEditRequest {
        self.generation += 1;
        // Keep invalidation listeners alive until delivery or cancellation.
        self.pending = Some(pending);
        NoteEditRequest {
            generation: self.generation,
            op,
        }
    }

    fn queue_gesture(&mut self, drag: Gesture, op: PianoRollEdit) -> NoteEditRequest {
        self.queue_pending(
            PendingEdit {
                binding: drag.binding,
                pointer: Some(drag.pointer),
                _guards: drag.guards,
            },
            op,
        )
    }

    #[cfg(test)]
    pub(crate) fn defer_gesture_for_test(&mut self) -> NoteEditRequest {
        let drag = self.gesture.take().expect("active gesture");
        let preview = drag.preview.as_ref().expect("drag preview");
        let op = drag.edit(preview).expect("changed note");
        self.queue_gesture(drag, op)
    }

    fn editor_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if !self.focus.is_focused(window)
            || !matches!(key.key.as_str(), "backspace" | "delete")
            || key.modifiers.alt
            || key.modifiers.control
            || key.modifiers.platform
        {
            return;
        }
        cx.stop_propagation();
        if let Some(request) = self.removal_request(window, cx) {
            cx.emit(request);
        }
    }

    pub(crate) fn removal_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteEditRequest> {
        self.cancel(cx);
        let (binding, index) = self.binding.clone().zip(self.selected)?;
        if self.dock.geometry(cx).is_none()
            || !self.valid_target(&binding, window, cx)
            || index >= binding.roll.notes.len()
        {
            return None;
        }
        Some(self.queue_pending(
            PendingEdit {
                binding,
                pointer: None,
                _guards: self.edit_guards(window, cx),
            },
            PianoRollEdit::RemoveNote { index },
        ))
    }

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.gesture.take() else {
            return;
        };
        cx.notify();
        cx.stop_propagation();
        if drag.preview.is_none()
            || !self.valid_gesture(&drag, window, cx)
            || !drag.pointer.space.contains_grid(event.position)
        {
            return;
        }
        if let Some(op) = drag
            .candidate(event.position)
            .and_then(|next| drag.edit(&next))
        {
            let request = self.queue_gesture(drag, op);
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
                    matches!(drag.mode, GestureMode::Resize { .. })
                        && drag.pointer.space == space
                        && Rc::ptr_eq(&drag.binding, &binding)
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
                    .filter(|drag| {
                        drag.pointer.space == space && Rc::ptr_eq(&drag.binding, &binding)
                    })
                    .and_then(Gesture::draw_preview);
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
        let index = self.selected?;
        let note = binding.roll.notes.get(index)?;
        let domain = self.domain?;
        let preview = self
            .gesture
            .as_ref()
            .filter(|drag| Some(drag.pointer.space) == space && drag.index() == Some(index))
            .and_then(|drag| drag.preview.as_ref())
            .unwrap_or(note);
        domain.row(preview).map(|row| domain.pitch_at_row(row))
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
                            .on_key_down(cx.listener(Self::editor_key))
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
