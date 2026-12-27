//! The inspected PianoRoll's viewport, selection and one disposable gesture.
//! ProjectEditor and history remain the owners of committed note coordinates.
mod audition;
mod clipboard;
mod drawing;
mod field_lane;
mod geometry;
mod gesture;
mod menu;
mod resource;
pub(super) use resource::{ResourceChange, ResourceView};
mod settings;
mod template;
mod timing;
use crate::style::{BlueTypography, TextRole};
pub(crate) use settings::{
    PianoFieldRequest, PianoPropertiesRequest, PianoScaleCompletion, PianoScaleRequest,
};
pub(crate) use template::TemplateRequest;
pub(crate) use timing::PianoTimingRequest;

use super::score_panel::{ScorePanelDock, ScorePanelGeometry};
use crate::{
    project::{PianoRollBinding, PianoRollChange, ProjectEditor},
    style::{palette, scale, unit},
};
use blue_data::project::{PianoNoteProjection, PianoRollEdit, PianoRollProjection};
use clipboard::{NoteCommand, NoteEdit, NotePasteTarget};
use field_lane::{FieldLane, LaneFrame};
use geometry::{Domain, NotePart, ResizeEdge, RollScroll, SCROLLBAR_WIDTH, Scroll, Space, pixels};
use gesture::{Gesture, GestureMode, Preview};
use gpui_kit::{
    base::{Disableable, ElementExt},
    component::{
        ActiveTheme, input,
        scroll::{Scrollbar, ScrollbarMode},
    },
    prelude::FluentBuilder,
    *,
};
use settings::{RollTab, ScalePress, SettingsDraft};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

pub(crate) struct PianoRollEditor {
    resource: Option<resource::ResourceMount>,
    project: Entity<ProjectEditor>,
    player: Entity<crate::engine::Player>,
    audition: Option<audition::Audition>,
    header_pitch: Option<i64>,
    pitch_focus: FocusHandle,
    _project_observer: Subscription,
    _audition_observer: Subscription,
    host: AnyWindowHandle,
    inputs_host: AnyWindowHandle,
    dock: ScorePanelDock,
    binding: Option<Rc<PianoRollBinding>>,
    domain: Option<Domain>,
    editable: bool,
    prompt_epoch: Option<u64>,
    inspector_pending: bool,
    selected: Rc<NoteSelection>,
    scroll: RollScroll,
    field_lane: FieldLane,
    pane_height: Rc<Cell<Option<Pixels>>>,
    measured_frame: Rc<RefCell<Option<GridFrame>>>,
    hover_resize: Rc<Cell<bool>>,
    #[cfg(test)]
    painted_cursor: Rc<Cell<Option<CursorStyle>>>,
    center_on_measurement: Rc<Cell<bool>>,
    focus: FocusHandle,
    gesture: Option<Gesture>,
    pending: Option<PendingEdit>,
    menu: Option<menu::NoteMenu>,
    paste_target: Option<NotePasteTarget>,
    tab: RollTab,
    properties: Option<SettingsDraft>,
    template: Option<template::TemplateDraft>,
    timing: timing::TimingState,
    property_generation: u64,
    field_generation: u64,
    scale_generation: u64,
    scale_press: Option<ScalePress>,
    property_scroll: ScrollHandle,
    _property_keys: Subscription,
    _timing_keys: Subscription,
    generation: u64,
}

#[derive(Clone)]
pub(crate) struct NoteEditRequest {
    generation: u64,
}

impl EventEmitter<NoteEditRequest> for PianoRollEditor {}

#[derive(Clone, Default)]
struct NoteSelection {
    order: Vec<usize>,
    members: HashSet<usize>,
    pitches: HashSet<i64>,
}

impl NoteSelection {
    fn new(mut order: Vec<usize>, binding: &PianoRollBinding, domain: Domain) -> Rc<Self> {
        // Keep authored notes outside the grid out of edit commands.
        order.retain(|&index| domain.row(&binding.roll.notes[index]).is_some());
        let mut selection = Self {
            members: order.iter().copied().collect(),
            order,
            pitches: HashSet::new(),
        };
        selection.refresh_pitches(binding, domain);
        Rc::new(selection)
    }

    fn toggle(&mut self, index: usize, binding: &PianoRollBinding, domain: Domain) {
        if self.members.insert(index) {
            self.order.push(index);
        } else {
            self.members.remove(&index);
            self.order.retain(|&selected| selected != index);
        }
        self.refresh_pitches(binding, domain);
    }

    fn refresh_pitches(&mut self, binding: &PianoRollBinding, domain: Domain) {
        self.pitches.clear();
        self.pitches.extend(self.order.iter().filter_map(|&index| {
            domain
                .row(&binding.roll.notes[index])
                .map(|row| domain.pitch_at_row(row))
        }));
    }

    fn after_refresh(
        &self,
        before: &PianoRollBinding,
        after: &PianoRollBinding,
        domain: Domain,
    ) -> Rc<Self> {
        let by_key: HashMap<_, _> = after
            .keys
            .iter()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        Self::new(
            self.order
                .iter()
                .filter_map(|&index| by_key.get(&before.keys[index]).copied())
                .collect(),
            after,
            domain,
        )
    }
}

#[derive(Clone, PartialEq)]
struct GridFrame {
    viewport: Size<Pixels>,
    dock: ScorePanelGeometry,
}

#[derive(Clone)]
struct EditGeometry {
    space: Space,
    frame: GridFrame,
    lane: Option<LaneFrame>,
}

struct PendingEdit {
    action: NoteEdit,
    binding: Rc<PianoRollBinding>,
    selection: Rc<NoteSelection>,
    geometry: EditGeometry,
    _guards: [Subscription; 3],
}

fn is_resize_hit(space: Space, notes: &[PianoNoteProjection], point: Point<Pixels>) -> bool {
    matches!(
        space.hit_note_at(point, notes).map(|hit| hit.part),
        Some(NotePart::Left | NotePart::Right)
    )
}

fn same_target(a: &PianoRollBinding, b: &PianoRollBinding) -> bool {
    a.document == b.document && a.owner == b.owner && a.roll.id == b.roll.id
}

// Row/column edits can move a surviving Live cell. Keep view state by
// identity, but require exact coordinates for draft and gesture callbacks.
fn same_view(a: &PianoRollBinding, b: &PianoRollBinding) -> bool {
    use crate::project::RollOwner;
    same_target(a, b)
        || (matches!(
            (&a.owner, &b.owner),
            (RollOwner::Live(_), RollOwner::Live(_))
        ) && a.document == b.document
            && a.roll.id == b.roll.id)
}

impl PianoRollEditor {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        player: Entity<crate::engine::Player>,
        dock: ScorePanelDock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut editor = Self::initialize(project, player, dock, window, cx);
        editor.sync_project(window, cx);
        editor
    }

    fn initialize(
        project: Entity<ProjectEditor>,
        player: Entity<crate::engine::Player>,
        dock: ScorePanelDock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project_observer =
            super::listeners::follow_project(cx, &project, |view| view.host, Self::sync_project);
        let audition_observer =
            cx.observe(&player, |editor: &mut Self, _, cx| editor.sync_audition(cx));
        Self {
            resource: None,
            project,
            player,
            audition: None,
            header_pitch: None,
            pitch_focus: cx.focus_handle().tab_stop(true),
            _project_observer: project_observer,
            _audition_observer: audition_observer,
            host: window.window_handle(),
            inputs_host: window.window_handle(),
            dock,
            binding: None,
            domain: None,
            editable: false,
            prompt_epoch: None,
            inspector_pending: false,
            selected: Rc::default(),
            scroll: RollScroll::default(),
            field_lane: FieldLane::new(cx),
            pane_height: Rc::new(Cell::new(None)),
            measured_frame: Rc::new(RefCell::new(None)),
            hover_resize: Rc::new(Cell::new(false)),
            #[cfg(test)]
            painted_cursor: Rc::new(Cell::new(None)),
            center_on_measurement: Rc::new(Cell::new(true)),
            focus: cx.focus_handle(),
            gesture: None,
            pending: None,
            menu: None,
            paste_target: None,
            tab: RollTab::Notes,
            properties: None,
            template: None,
            timing: timing::TimingState::new(cx),
            property_generation: 0,
            field_generation: 0,
            scale_generation: 0,
            scale_press: None,
            property_scroll: ScrollHandle::new(),
            _property_keys: Self::watch_property_keys(cx),
            _timing_keys: Self::watch_timing_keys(cx),
            generation: 0,
        }
    }

    pub(super) fn set_host(&mut self, host: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.host != host {
            self.host = host;
            self.pane_height.set(None);
            self.measured_frame.borrow_mut().take();
            self.hover_resize.set(false);
            self.property_generation += 1;
            self.cancel(cx);
            cx.notify();
        }
    }

    pub(super) fn rehost_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Native transfers settle drafts before Kit's window-bound inputs move.
        if self.inputs_host != window.window_handle() && !self.has_property_draft(cx) {
            self.inputs_host = window.window_handle();
            self.properties = None;
            self.template = None;
            self.sync_properties(true, false, window, cx);
            self.sync_template(window, cx);
            cx.notify();
        }
    }

    pub(super) fn sync_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let binding = if self.resource.is_some() {
            self.binding.clone()
        } else {
            self.project.read(cx).inspected_piano_roll()
        };
        self.refresh(binding, window, cx);
    }

    fn refresh(
        &mut self,
        binding: Option<Rc<PianoRollBinding>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let prompt_epoch = project.prompt_epoch();
        let editable = binding.is_some() && project.can_set_range(cx);
        let before = self.binding.as_ref();
        let after = binding.as_ref();
        let same_projection = before.zip(after).is_some_and(|(a, b)| Rc::ptr_eq(a, b));
        let same_placement = before
            .zip(after)
            .is_some_and(|(a, b)| same_view(a, b) && (same_projection || a.revision != b.revision));
        let pitch_changed = before.zip(after).is_some_and(|(before, after)| {
            before.roll.pch_generation_method != after.roll.pch_generation_method
                || before.roll.degrees != after.roll.degrees
                || before.roll.scale_name != after.roll.scale_name
        });
        let unchanged = before.is_none() && after.is_none() || same_projection;
        if unchanged && editable == self.editable && prompt_epoch == self.prompt_epoch {
            return;
        }
        let domain = if unchanged {
            self.domain
        } else {
            after.map(|b| Domain::new(&b.roll))
        };
        if !same_placement {
            self.header_pitch = None;
            self.paste_target = None;
            self.selected = Rc::default();
            self.scroll.offset.set(Scroll::default());
            self.scroll.measured.set(None);
            self.center_on_measurement.set(true);
        } else if !same_projection
            && !self.selected.order.is_empty()
            && let Some(((before, after), domain)) = before.zip(after).zip(domain)
        {
            self.selected = self.selected.after_refresh(before, after, domain);
        }
        if pitch_changed {
            self.header_pitch = None;
            self.paste_target = None;
            self.scroll.measured.set(None);
            self.measured_frame.borrow_mut().take();
            self.center_on_measurement.set(true);
        }
        self.field_lane.refresh(
            before.map(Rc::as_ref),
            after.map(Rc::as_ref),
            same_placement,
        );
        let prompt_changed = self.prompt_epoch != prompt_epoch;
        self.domain = domain;
        self.cancel(cx);
        self.binding = binding;
        self.editable = editable;
        self.prompt_epoch = prompt_epoch;
        self.sync_properties(same_placement, prompt_changed, window, cx);
        cx.notify();
    }

    pub(in crate::workbench) fn reset_field_split(&mut self, cx: &mut Context<Self>) {
        self.field_lane.reset_height();
        cx.notify();
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let scale_pressed = self.invalidate_scale();
        let timing = self.timing.cancel(cx);
        let split = self.field_lane.cancel_split();
        let field_menu = self.invalidate_fields();
        let pending = self.pending.take().is_some();
        let gesture = self.gesture.take().is_some();
        let audition = self.audition.take().is_some();
        let active = gesture || audition;
        let menu = self.menu.take().is_some();
        if active || pending || menu || scale_pressed || field_menu || split || timing {
            cx.notify();
        }
        active || pending || menu || scale_pressed || field_menu || split || timing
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
    pub(crate) fn audition_active(&self) -> bool {
        self.audition.is_some()
    }

    #[cfg(test)]
    pub(crate) fn selected_note(&self) -> Option<usize> {
        self.selected_notes().first().copied()
    }

    #[cfg(test)]
    pub(crate) fn selected_notes(&self) -> &[usize] {
        &self.selected.order
    }

    #[cfg(test)]
    pub(crate) fn cursor_style(&self) -> Option<CursorStyle> {
        self.painted_cursor.get()
    }

    /// Locate a visible pitch row in the measured editor, including an empty roll.
    #[cfg(test)]
    pub(in crate::workbench) fn grid_point(
        &self,
        beat: f64,
        octave: i64,
        degree: i64,
    ) -> Option<Point<Pixels>> {
        let space = self.scroll.measured.get()?;
        let pitch = octave * space.domain.degrees + degree;
        let row = space
            .rows()
            .find(|&row| space.domain.pitch_at_row(row) == pitch)?;
        let at = space.bounds.origin
            + point(
                px(space.x(beat) as f32),
                px((space.y(row) + space.row_px / 2.) as f32),
            );
        space.contains_grid(at).then_some(at)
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
        let count = self.binding.as_ref()?.roll.notes.len();
        let note = self.gesture.as_ref()?.preview_note(index, count)?;
        Some((note.start, note.duration))
    }

    #[cfg(test)]
    pub(crate) fn marquee(&self) -> Option<Bounds<Pixels>> {
        match self.gesture.as_ref()?.overlay()? {
            drawing::Overlay::Marquee(bounds) => Some(bounds),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn paint_order(&self) -> Option<Vec<usize>> {
        let binding = self.binding.as_ref()?;
        let overlay = self
            .gesture
            .as_ref()
            .filter(|drag| Rc::ptr_eq(&drag.binding, binding))
            .and_then(Gesture::overlay);
        Some(
            drawing::notes_to_paint(&binding.roll.notes, &self.selected.members, overlay)
                .map(|(index, _, _)| index)
                .collect(),
        )
    }

    #[cfg(test)]
    pub(crate) fn extent_end(&self) -> Option<f64> {
        Some(self.scroll.measured.get()?.extent_end())
    }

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
                Rc::ptr_eq(&self.selected, &pending.selection)
                    && self.valid_target(&pending.binding, pending.action.is_mutation(), window, cx)
                    && self.valid_geometry(&pending.geometry, window, cx)
            })
    }

    fn captured_geometry(&self) -> Option<&EditGeometry> {
        if let Some(geometry) = self
            .audition
            .as_ref()
            .and_then(audition::Audition::header_geometry)
        {
            return Some(geometry);
        }
        self.gesture
            .as_ref()
            .map(|drag| &drag.geometry)
            .or_else(|| self.pending.as_ref().map(|pending| &pending.geometry))
            .or_else(|| self.menu.as_ref().map(|menu| menu.geometry()))
    }

    pub(super) fn cancel_if_dock_changed(&mut self, cx: &mut Context<Self>) {
        let dock = self.dock.geometry(cx);
        if self
            .captured_geometry()
            .is_some_and(|geometry| dock.as_ref() != Some(&geometry.frame.dock))
            || self.field_lane.resize_dock_changed(dock.as_ref())
        {
            self.cancel(cx);
        }
    }

    fn frame(&self, window: &Window, cx: &App) -> Option<GridFrame> {
        let dock = self.dock.geometry(cx)?;
        (dock.window == window.window_handle()).then(|| GridFrame {
            viewport: window.viewport_size(),
            dock,
        })
    }

    fn measured_geometry(&self, window: &Window, cx: &App) -> Option<EditGeometry> {
        let space = self.space(window.rem_size())?;
        let frame = self.frame(window, cx)?;
        (self.scroll.measured.get() == Some(space)
            && self.measured_frame.borrow().as_ref() == Some(&frame)
            && cx.theme().font_size == space.rem)
            .then_some(EditGeometry {
                space,
                frame,
                lane: None,
            })
    }

    fn current_binding(&self, binding: &Rc<PianoRollBinding>, cx: &App) -> bool {
        self.binding_available(binding, true, cx)
    }

    fn binding_available(
        &self,
        binding: &Rc<PianoRollBinding>,
        needs_edit: bool,
        cx: &App,
    ) -> bool {
        if self.resource.is_some() {
            return self
                .binding
                .as_ref()
                .is_some_and(|b| Rc::ptr_eq(b, binding))
                && self.item(binding, needs_edit, cx).is_some();
        }
        self.project
            .read(cx)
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
        let extend = event.modifiers == shift;
        let quick_paste = (event.modifiers.control || event.modifiers.platform)
            && !event.modifiers.alt
            && !event.modifiers.shift;
        let Some(geometry) = self.measured_geometry(window, cx) else {
            return;
        };
        let space = geometry.space;
        if !space.contains_grid(event.position)
            || !self.binding_available(&binding, false, cx)
            || self
                .binding
                .as_ref()
                .is_none_or(|b| !Rc::ptr_eq(&binding, b))
        {
            return;
        }
        let target = NotePasteTarget::at(space, event.position);
        self.paste_target = Some(target);
        if !extend && !quick_paste && event.modifiers != Modifiers::default() {
            return;
        }
        let hit = space.hit_note_at(event.position, &binding.roll.notes);
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
        if quick_paste {
            if let Some(hit) = hit {
                self.start_field_drag(binding, hit.index, geometry, event, window, cx);
            } else {
                self.run_note_command(NoteCommand::Paste, target, window, cx);
            }
            return;
        }
        let mode = match (hit, extend) {
            (Some(hit), true) => {
                Rc::make_mut(&mut self.selected).toggle(hit.index, &binding, space.domain);
                return;
            }
            (None, true) => GestureMode::Create(space.new_note_at(event.position)),
            (None, false) => {
                self.selected = Rc::default();
                GestureMode::Marquee
            }
            (Some(hit), false) => {
                if !self.selected.members.contains(&hit.index) {
                    self.selected = NoteSelection::new(vec![hit.index], &binding, space.domain);
                }
                match hit.part {
                    NotePart::Left | NotePart::Right => GestureMode::Resize {
                        index: hit.index,
                        edge: if hit.part == NotePart::Left {
                            ResizeEdge::Left
                        } else {
                            ResizeEdge::Right
                        },
                    },
                    NotePart::Body => GestureMode::Move {
                        anchor_beat: space.press_beat(event.position.x),
                        anchor_pitch: space.pitch_at(event.position.y),
                    },
                }
            }
        };
        if !self.valid_target(&binding, !mode.is_marquee(), window, cx) {
            return;
        }
        let mut indices = Vec::new();
        if matches!(mode, GestureMode::Move { .. } | GestureMode::Resize { .. }) {
            indices.clone_from(&self.selected.order);
            indices.sort_unstable();
        }
        let preview = match &mode {
            GestureMode::Create(note) => Some(Preview::Create(note.clone())),
            _ => None,
        };
        self.gesture = Some(Gesture {
            binding,
            selection: self.selected.clone(),
            indices,
            mode,
            geometry,
            pressed: event.position,
            dragged: false,
            preview,
            guards: self.edit_guards(window, cx),
        });
        if self.resource.is_none() {
            self.begin_canvas_audition(hit.map(|hit| hit.index), cx);
        }
    }

    fn edit_guards(&self, window: &mut Window, cx: &mut Context<Self>) -> [Subscription; 3] {
        self.gesture_guards(&self.focus, window, cx)
    }

    fn gesture_guards(
        &self,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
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
        let blur = cx.on_blur(focus, window, |editor, _, cx| {
            editor.cancel(cx);
        });
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() {
                editor.cancel(cx);
            }
        });

        [escape, blur, activation]
    }

    fn valid_target(
        &self,
        binding: &Rc<PianoRollBinding>,
        needs_edit: bool,
        window: &Window,
        cx: &App,
    ) -> bool {
        let project = self.project.read(cx);
        self.focus.is_focused(window)
            && window.is_window_active()
            && self.binding_available(binding, needs_edit, cx)
            && project.can_read_piano_notes()
            && project.prompt_epoch() == self.prompt_epoch
            && (!needs_edit || (!self.inspector_pending && project.can_set_range(cx)))
    }

    fn valid_geometry(&self, geometry: &EditGeometry, window: &Window, cx: &App) -> bool {
        let EditGeometry { space, frame, lane } = geometry;
        // Theme and viewport changes can precede measurement of the next frame.
        cx.theme().font_size == space.rem
            && window.viewport_size() == frame.viewport
            && self.dock.geometry(cx).as_ref() == Some(&frame.dock)
            && self.space(window.rem_size()) == Some(*space)
            && lane.is_none_or(|lane| self.field_lane.measured_is(lane))
    }

    fn valid_gesture(&self, drag: &Gesture, window: &Window, cx: &App) -> bool {
        Rc::ptr_eq(&self.selected, &drag.selection)
            && self.valid_target(&drag.binding, !drag.mode.is_marquee(), window, cx)
            && self.valid_geometry(&drag.geometry, window, cx)
    }

    fn drag_note(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.field_lane.resizing() {
            self.drag_lane_split(event, window, cx);
            return;
        }
        if self
            .audition
            .as_ref()
            .is_some_and(audition::Audition::is_pointer)
        {
            self.header_drag(event, window, cx);
            return;
        }
        let Some(drag) = &self.gesture else { return };
        if event.pressed_button != Some(MouseButton::Left) || !self.valid_gesture(drag, window, cx)
        {
            self.cancel(cx);
            return;
        }
        let unchanged = event.position == drag.pressed && drag.preview.is_none();
        if unchanged || (!drag.mode.is_marquee() && !drag.accepts_cursor(event.position)) {
            return;
        }
        let drag = self.gesture.as_mut().unwrap();
        drag.dragged |= event.position != drag.pressed;
        let preview = drag.candidate(event.position);
        if preview != drag.preview {
            drag.preview = preview;
            cx.notify();
        }
        self.replace_canvas_audition(event.position.y, cx);
    }

    fn queue_pending(&mut self, pending: PendingEdit) -> NoteEditRequest {
        self.generation += 1;
        // Keep invalidation listeners alive until delivery or cancellation.
        self.pending = Some(pending);
        NoteEditRequest {
            generation: self.generation,
        }
    }

    fn queue_gesture(&mut self, drag: Gesture, op: PianoRollEdit) -> NoteEditRequest {
        self.queue_pending(PendingEdit {
            action: NoteEdit::Operation(op),
            binding: drag.binding,
            selection: drag.selection,
            geometry: drag.geometry,
            _guards: drag.guards,
        })
    }

    #[cfg(test)]
    pub(crate) fn defer_gesture_for_test(&mut self) -> NoteEditRequest {
        let drag = self.gesture.take().expect("active gesture");
        let preview = drag.preview.as_ref().expect("drag preview");
        let op = drag.edit(preview).expect("changed note");
        self.queue_gesture(drag, op)
    }

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.field_lane.resizing() {
            self.release_lane_split(event, window, cx);
            return;
        }
        if self
            .audition
            .as_ref()
            .is_some_and(audition::Audition::is_pointer)
        {
            self.audition = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let Some(drag) = self.gesture.take() else {
            return;
        };
        self.audition = None;
        cx.notify();
        cx.stop_propagation();
        if (!drag.dragged && !matches!(drag.mode, GestureMode::Create(_) | GestureMode::Field(_)))
            || !self.valid_gesture(&drag, window, cx)
            || !drag.accepts_cursor(event.position)
        {
            return;
        }
        if drag.mode.is_marquee() {
            let space = drag.geometry.space;
            self.selected = NoteSelection::new(
                space.notes_in_rect(&drag.binding.roll.notes, drag.pressed, event.position),
                &drag.binding,
                space.domain,
            );
            return;
        }
        if let Some(op) = drag
            .candidate(event.position)
            .and_then(|next| drag.edit(&next))
        {
            let request = self.queue_gesture(drag, op);
            self.submit(request, window, cx);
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
            .order
            .first()
            .and_then(|&index| binding.roll.notes.get(index))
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
                // A restored resource can have a selection and an offset
                // from another frame, but no measurement in this one yet.
                if !center
                    && let Some(note) = &selected
                    && scroll
                        .measured
                        .get()
                        .is_none_or(|previous| space.viewport_changed(previous))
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
                            if editor.captured_geometry().is_some_and(|geometry| {
                                Some(geometry.space) != editor.scroll.measured.get()
                                    || Some(&geometry.frame)
                                        != editor.measured_frame.borrow().as_ref()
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
                        && drag.geometry.space == space
                        && Rc::ptr_eq(&drag.binding, &binding)
                });
                let dragging_field = editor
                    .gesture
                    .as_ref()
                    .is_some_and(|drag| matches!(drag.mode, GestureMode::Field(_)));
                let cursor = if dragging_field || editor.field_lane.resizing() {
                    window.set_window_cursor_style(CursorStyle::ResizeUpDown);
                    Some(CursorStyle::ResizeUpDown)
                } else if dragging_resize {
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
                        drag.geometry.space == space && Rc::ptr_eq(&drag.binding, &binding)
                    })
                    .and_then(Gesture::overlay);
                drawing::paint(
                    space,
                    &binding.roll,
                    &editor.selected.members,
                    preview,
                    window,
                );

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

    fn single_note_preview_pitch(
        &self,
        binding: &PianoRollBinding,
        space: Option<Space>,
    ) -> Option<i64> {
        let drag = self.gesture.as_ref()?;
        let domain = self.domain?;
        if Some(drag.geometry.space) == space
            && std::ptr::eq(drag.binding.as_ref(), binding)
            && let Some(Preview::Group(notes)) = &drag.preview
            && let [note] = notes.as_slice()
        {
            // Single-note moves have shown a live pitch mark since Phase 27.
            return domain.row(note).map(|row| domain.pitch_at_row(row));
        }
        None
    }
}

fn active_gesture(view: &WeakEntity<PianoRollEditor>, cx: &App) -> Option<Entity<PianoRollEditor>> {
    view.upgrade().filter(|view| {
        let editor = view.read(cx);
        editor.gesture.is_some()
            || editor.field_lane.resizing()
            || editor
                .audition
                .as_ref()
                .is_some_and(audition::Audition::is_pointer)
    })
}

fn active_edit(view: &WeakEntity<PianoRollEditor>, cx: &App) -> Option<Entity<PianoRollEditor>> {
    view.upgrade().filter(|view| {
        let editor = view.read(cx);
        editor.gesture.is_some()
            || editor.pending.is_some()
            || editor.field_lane.resizing()
            || editor
                .audition
                .as_ref()
                .is_some_and(audition::Audition::is_pointer)
    })
}

impl EventEmitter<super::score_preview::Request> for PianoRollEditor {}

fn details(
    editor: &PianoRollEditor,
    binding: &PianoRollBinding,
    cx: &Context<PianoRollEditor>,
) -> Div {
    use super::score_preview;
    let target = binding.roll.id.clone();
    let revision = binding.revision;
    let roll = &binding.roll;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(8.))
        .h(unit(30.))
        .px(unit(8.))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .child(editor.template_controls(roll, cx))
        .child(editor.timing_controls(roll, cx))
        .child(
            score_preview::button("piano-roll-score-test", &target, revision)
                .when(!binding.placed(), |button| {
                    button
                        .disabled(true)
                        .tooltip("Test requires a placed PianoRoll")
                })
                .on_click(cx.listener(move |_, _, window, cx| {
                    score_preview::Request::emit(
                        score_preview::EditorKind::PianoRoll,
                        &target,
                        revision,
                        window,
                        cx,
                    );
                })),
        )
}

impl Render for PianoRollEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = self.pane_height.clone();
        let measure = cx.weak_entity();
        let panel = div()
            .debug_selector(|| "piano-roll".into())
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .on_prepaint(move |bounds, _, cx| {
                if height.replace(Some(bounds.size.height)) != Some(bounds.size.height) {
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |_, cx| cx.notify());
                    });
                }
            });
        let resource = self.resource.is_some();
        if !resource {
            self.sync_template(window, cx);
        }
        let (Some(binding), Some(domain)) = (&self.binding, self.domain) else {
            return panel
                .items_center()
                .justify_center()
                .child("No PianoRoll selected.");
        };
        let visual_scale = scale(window.rem_size());
        let height = self
            .pane_height
            .get()
            .map(|height| pixels(height) / f64::from(visual_scale));
        // Leave room for a useful grid at high zoom without hiding navigation.
        // The minimum tab height depends on the pane, not imported note heights.
        let tab_height = if resource {
            0.
        } else {
            height.map_or(30., |height| (height - 25.).clamp(14., 30.))
        };
        if self.tab == RollTab::Properties {
            return panel
                .child(self.property_tabs(tab_height as f32, cx))
                .children(self.property_form(window, cx));
        }
        let space = self.space(window.rem_size());
        let pressed = binding.clone();
        let fits_with_grid = |controls: f64| {
            height.is_none_or(|height| {
                height >= tab_height + controls + domain.row_height + f64::from(SCROLLBAR_WIDTH)
            })
        };
        let primary = &binding.roll.effective_primary_time_display;
        let secondary = binding.roll.effective_secondary_time_display.as_deref();
        // Keep the configuration button reachable if the dock is too
        // shallow for both rows. Restore the saved second row on expansion.
        let show_details = !resource && fits_with_grid(50.);
        if !show_details {
            self.hide_timing_controls(window, cx);
        }
        let show_ruler = fits_with_grid(20.);
        let secondary = secondary.filter(|_| fits_with_grid(if show_details { 70. } else { 40. }));
        let controls = if show_details {
            50.
        } else if show_ruler {
            20.
        } else {
            0.
        } + if secondary.is_some() { 20. } else { 0. };
        let lane_height = self.field_lane.height(
            height.map(|height| height - tab_height - controls),
            domain.row_height + f64::from(SCROLLBAR_WIDTH),
        );
        let transport = self.project.read(cx).transport();
        let primary_row = show_ruler.then(|| drawing::ruler(space, transport, primary, false));
        let secondary_row = secondary.map(|format| drawing::ruler(space, transport, format, true));
        panel
            .children(self.render_note_menu(cx))
            .when(!resource, |panel| {
                panel.child(self.property_tabs(tab_height as f32, cx))
            })
            .children(show_details.then(|| details(self, binding, cx)))
            .children(primary_row)
            .children(secondary_row)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_scroll(cx.listener(Self::scroll_wheel))
                    .child(
                        drawing::pitch_header(
                            space,
                            &self.selected.pitches,
                            self.single_note_preview_pitch(binding, space).or_else(|| {
                                self.pitch_focus
                                    .is_focused(window)
                                    .then_some(self.header_pitch)
                                    .flatten()
                            }),
                        )
                        .id("piano-roll-pitch")
                        .role(Role::Group)
                        .aria_label("Piano Roll pitches")
                        .when(!resource, |header| {
                            header
                                .track_focus(&self.pitch_focus)
                                .on_mouse_down(MouseButton::Left, cx.listener(Self::header_press))
                                .on_key_down(cx.listener(Self::header_key_down))
                                .on_key_up(cx.listener(Self::header_key_up))
                        }),
                    )
                    .child(
                        div()
                            .id("piano-roll-grid")
                            .debug_selector(|| "piano-roll-grid".into())
                            .role(Role::Group)
                            .aria_label("Piano roll notes")
                            .track_focus(&self.focus)
                            .on_key_down(cx.listener(Self::editor_key))
                            .when(resource, |grid| {
                                grid.on_action(cx.listener(
                                    |editor, _: &input::Undo, window, cx| {
                                        editor.replay_resource(false, window, cx)
                                    },
                                ))
                                .on_action(cx.listener(|editor, _: &input::Redo, window, cx| {
                                    editor.replay_resource(true, window, cx)
                                }))
                                .on_action(cx.listener(
                                    |editor, _: &crate::UndoProject, window, cx| {
                                        editor.replay_resource(false, window, cx)
                                    },
                                ))
                                .on_action(cx.listener(
                                    |editor, _: &crate::RedoProject, window, cx| {
                                        editor.replay_resource(true, window, cx)
                                    },
                                ))
                            })
                            .on_action(cx.listener(|editor, _: &input::SelectAll, window, cx| {
                                editor.focused_note_command(NoteCommand::SelectAll, window, cx);
                            }))
                            .on_action(cx.listener(|editor, _: &input::Copy, window, cx| {
                                editor.focused_note_command(NoteCommand::Copy, window, cx);
                            }))
                            .on_action(cx.listener(|editor, _: &input::Cut, window, cx| {
                                editor.focused_note_command(NoteCommand::Cut, window, cx);
                            }))
                            .on_action(cx.listener(|editor, _: &input::Paste, window, cx| {
                                editor.focused_note_command(NoteCommand::Paste, window, cx);
                            }))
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
                            .on_mouse_down(MouseButton::Right, cx.listener(Self::open_note_menu))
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
            .children(lane_height.map(|height| self.field_lane_view(binding, height, cx)))
    }
}
