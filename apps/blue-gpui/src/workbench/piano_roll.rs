//! The inspected PianoRoll's viewport and one disposable note move preview.
//! ProjectEditor and history remain the owners of committed note coordinates.
mod drawing;
mod geometry;

use crate::{
    project::{PianoRollBinding, ProjectEditor},
    style::{palette, scale, unit},
};
use blue_data::project::{PianoNoteProjection, PianoRollEdit, PianoRollPatch, PianoRollProjection};
use geometry::{Domain, RollScroll, SCROLLBAR_WIDTH, Scroll, Space, pixels};
use gpui_kit::{
    base::ElementExt,
    component::{
        ActiveTheme,
        scroll::{Scrollbar, ScrollbarMode},
    },
    *,
};
use std::{cell::Cell, rc::Rc};

pub(crate) struct PianoRollEditor {
    project: Entity<ProjectEditor>,
    binding: Option<Rc<PianoRollBinding>>,
    domain: Option<Domain>,
    editable: bool,
    inspector_pending: bool,
    selected: Option<usize>,
    scroll: RollScroll,
    pane_height: Rc<Cell<Option<Pixels>>>,
    center_on_measurement: Rc<Cell<bool>>,
    focus: FocusHandle,
    gesture: Option<Move>,
    generation: u64,
}

pub(crate) struct NoteMoveRequest {
    binding: Rc<PianoRollBinding>,
    generation: u64,
    space: Space,
    op: PianoRollEdit,
}

impl EventEmitter<NoteMoveRequest> for PianoRollEditor {}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Position {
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

struct Move {
    binding: Rc<PianoRollBinding>,
    index: usize,
    space: Space,
    viewport: Size<Pixels>,
    pressed: Point<Pixels>,
    anchor_beat: f64,
    anchor_pitch: i64,
    preview: Option<Position>,
    _subscriptions: [Subscription; 3],
}

impl Move {
    fn candidate(&self, pointer: Point<Pixels>) -> Option<Position> {
        let source = &self.binding.roll.notes[self.index];
        if pointer == self.pressed {
            return Some(source.into());
        }
        let delta = self.space.drag_beat(pointer.x) - self.anchor_beat;
        let start = source.start + delta;
        let pitch_delta = self.space.pitch_at(pointer.y) - self.anchor_pitch;
        let (octave, scale_degree) = self.space.displaced_pitch(source, pitch_delta);
        start.is_finite().then_some(Position {
            start,
            octave,
            scale_degree,
        })
    }
}

fn same_target(a: &PianoRollBinding, b: &PianoRollBinding) -> bool {
    a.document == b.document && a.roll.id == b.roll.id
}

impl PianoRollEditor {
    pub(crate) fn new(
        project: Entity<ProjectEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&project, window, |editor, _, window, cx| {
            editor.sync_project(window, cx);
        })
        .detach();
        let mut editor = Self {
            project,
            binding: None,
            domain: None,
            editable: false,
            inspector_pending: false,
            selected: None,
            scroll: RollScroll::default(),
            pane_height: Rc::new(Cell::new(None)),
            center_on_measurement: Rc::new(Cell::new(true)),
            focus: cx.focus_handle(),
            gesture: None,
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
        self.generation += 1;
        let active = self.gesture.take().is_some();
        if active {
            cx.notify();
        }
        active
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
    pub(crate) fn note_bounds(&self, index: usize) -> Option<Bounds<Pixels>> {
        let note = self.binding.as_ref()?.roll.notes.get(index)?;
        self.scroll.measured.get()?.note_bounds(note)
    }

    pub(crate) fn move_request(&self, op: PianoRollEdit) -> Option<NoteMoveRequest> {
        let PianoRollEdit::MoveNote { index, .. } = &op;
        let binding = self.binding.as_ref()?;
        if self.selected != Some(*index) || *index >= binding.roll.notes.len() {
            return None;
        }
        Some(NoteMoveRequest {
            binding: binding.clone(),
            generation: self.generation,
            space: self.scroll.measured.get()?,
            op,
        })
    }

    pub(crate) fn current_move(
        &self,
        request: &NoteMoveRequest,
        cx: &App,
    ) -> Option<PianoRollPatch> {
        let PianoRollEdit::MoveNote { index, .. } = request.op;
        (self.selected == Some(index)
            && self.generation == request.generation
            && self.space(cx.theme().font_size) == Some(request.space)
            && self
                .binding
                .as_ref()
                .is_some_and(|binding| Rc::ptr_eq(binding, &request.binding))
            && self.valid_binding(&request.binding, cx))
        .then(|| request.binding.patch(request.op.clone()))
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

    fn press(
        &mut self,
        binding: Rc<PianoRollBinding>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        let Some(space) = self.space(window.rem_size()) else {
            return;
        };
        if self.scroll.measured.get() != Some(space)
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
        self.selected = binding
            .roll
            .notes
            .iter()
            .rposition(|note| space.hit_note(event.position, note));
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
        let Some(index) = self.selected.filter(|_| self.valid_binding(&binding, cx)) else {
            return;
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
        let activation = cx.observe_window_activation(window, |editor, _, cx| {
            editor.cancel(cx);
        });

        self.gesture = Some(Move {
            binding,
            index,
            space,
            viewport: window.viewport_size(),
            pressed: event.position,
            anchor_beat: space.press_beat(event.position.x),
            anchor_pitch: space.pitch_at(event.position.y),
            preview: None,
            _subscriptions: [escape, blur, activation],
        });
    }

    fn valid_move(&self, drag: &Move, window: &Window, cx: &App) -> bool {
        self.selected == Some(drag.index)
            && self.focus.is_focused(window)
            // Theme and window changes can precede the next measured paint.
            && cx.theme().font_size == drag.space.rem
            && window.viewport_size() == drag.viewport
            && self.valid_binding(&drag.binding, cx)
            && self.space(window.rem_size()) == Some(drag.space)
    }

    fn move_note(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.gesture else { return };
        if event.pressed_button != Some(MouseButton::Left) || !self.valid_move(drag, window, cx) {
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

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.gesture.take() else {
            return;
        };
        cx.notify();
        cx.stop_propagation();
        if drag.preview.is_none()
            || !self.valid_move(&drag, window, cx)
            || !drag.space.contains_grid(event.position)
        {
            return;
        }
        if let Some(next) = drag.candidate(event.position)
            && next != (&drag.binding.roll.notes[drag.index]).into()
            && let Some(request) = self.move_request(PianoRollEdit::MoveNote {
                index: drag.index,
                start: next.start,
                octave: next.octave,
                scale_degree: next.scale_degree,
            })
        {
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
                if scroll.measured.replace(Some(space)) != Some(space) {
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |editor, cx| {
                            if editor.gesture.as_ref().is_some_and(|drag| {
                                Some(drag.space) != editor.scroll.measured.get()
                            }) {
                                editor.cancel(cx);
                            }
                            cx.notify();
                        });
                    });
                }
                space
            },
            move |_, space, window, cx| {
                let Some(view) = view.upgrade() else { return };
                let editor = view.read(cx);
                let preview = editor
                    .gesture
                    .as_ref()
                    .filter(|drag| drag.space == space && Rc::ptr_eq(&drag.binding, &binding))
                    .and_then(|drag| drag.preview.map(|position| (drag.index, position)));
                drawing::paint(space, &binding.roll, editor.selected, preview, window);

                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_move(&pointer, cx)
                    {
                        view.update(cx, |editor, cx| editor.move_note(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(view) = active_move(&pointer, cx)
                    {
                        view.update(cx, |editor, cx| editor.release(event, window, cx));
                    }
                });
                let pointer = view.downgrade();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(view) = active_move(&pointer, cx)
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
            && let Some(position) = drag.preview
        {
            preview.octave = position.octave;
            preview.scale_degree = position.scale_degree;
        }
        domain.row(&preview).map(|row| domain.pitch_at_row(row))
    }
}

fn active_move(view: &WeakEntity<PianoRollEditor>, cx: &App) -> Option<Entity<PianoRollEditor>> {
    view.upgrade()
        .filter(|view| view.read(cx).gesture.is_some())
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
