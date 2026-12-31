//! Local lane choice, measured split and field drags on the inspected roll.
mod view;

use super::*;
use blue_data::project::{PianoFieldDefinition, PianoFieldType, PianoFieldValue};

const MIN_LANE: f32 = 40.;
pub(super) const SPLITTER: f32 = 12.;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct LaneFrame {
    bounds: Bounds<Pixels>,
    visible: Bounds<Pixels>,
}

pub(super) struct FieldLane {
    field: Option<usize>,
    height: f32,
    split_focus: FocusHandle,
    limit: Cell<Option<f32>>,
    measured: Rc<Cell<Option<LaneFrame>>>,
    resize: Option<LaneResize>,
}

impl FieldLane {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            field: None,
            height: crate::window_layout::split(
                crate::window_layout::SplitKey::PianoRollFieldEditor,
                cx,
            )
            .unwrap_or(MIN_LANE),
            split_focus: cx.focus_handle().tab_stop(true),
            limit: Cell::new(None),
            measured: Rc::default(),
            resize: None,
        }
    }

    pub(super) fn selected_name(&self, roll: &PianoRollProjection) -> Option<String> {
        Some(roll.field_definitions.get(self.field?)?.field_name.clone())
    }

    pub(super) fn restore_name(&mut self, roll: &PianoRollProjection, name: &str) {
        if let Some(index) = roll
            .field_definitions
            .iter()
            .position(|field| field.field_name == name)
        {
            self.field = Some(index);
        }
    }

    pub(super) fn reset_height(&mut self) {
        self.resize = None;
        self.height = MIN_LANE;
    }
}

impl FieldLane {
    pub(super) fn refresh(
        &mut self,
        before: Option<&PianoRollBinding>,
        after: Option<&PianoRollBinding>,
        same_placement: bool,
    ) {
        let next = after.map(|binding| &binding.roll.field_definitions);
        let previous = before.map(|binding| &binding.roll.field_definitions);
        self.field = next.filter(|fields| !fields.is_empty()).map(|fields| {
            if same_placement
                && let Some((index, previous)) = self.field.zip(previous)
                && let Some(field) = previous.get(index)
            {
                fields
                    .iter()
                    .position(|next| next.field_name == field.field_name)
                    .unwrap_or({
                        if fields.len() == previous.len() {
                            index
                        } else {
                            0
                        }
                    })
            } else {
                0
            }
        });
    }

    pub(super) fn height(&self, available: Option<f64>, minimum_grid: f64) -> Option<f32> {
        let largest = available.unwrap_or(200.) - f64::from(SPLITTER) - minimum_grid;
        let limit = (self.field.is_some() && largest >= f64::from(MIN_LANE)).then(|| {
            let full = available.unwrap_or(200.) - f64::from(SPLITTER) - 80_f64.max(minimum_grid);
            (full as f32).max(MIN_LANE)
        });
        self.limit.set(limit);
        if limit.is_none() {
            self.measured.set(None);
        }
        limit.map(|max| {
            self.resize
                .as_ref()
                .map_or(self.height, |resize| resize.next)
                .clamp(MIN_LANE, max)
        })
    }

    pub(super) fn cancel_split(&mut self) -> bool {
        self.resize.take().is_some()
    }

    pub(super) fn resizing(&self) -> bool {
        self.resize.is_some()
    }

    pub(super) fn resize_dock_changed(&self, dock: Option<&ScorePanelGeometry>) -> bool {
        self.resize
            .as_ref()
            .is_some_and(|drag| dock != Some(&drag.frame.dock))
    }

    pub(super) fn measured_is(&self, frame: LaneFrame) -> bool {
        self.limit.get().is_some() && self.measured.get() == Some(frame)
    }
}

struct LaneResize {
    binding: Rc<PianoRollBinding>,
    frame: GridFrame,
    rem: Pixels,
    start: Pixels,
    height: f32,
    next: f32,
    _guards: [Subscription; 3],
}

pub(super) struct FieldDrag {
    pub(super) field: usize,
    grabbed: usize,
    lane: Option<LaneFrame>,
}

impl FieldDrag {
    pub(super) fn candidate(&self, drag: &Gesture, y: Pixels) -> Vec<PianoFieldValue> {
        let rem = drag.geometry.space.rem;
        let fraction_delta = if let Some(lane) = self.lane {
            (lane.clamped_y(drag.pressed.y, rem) - lane.clamped_y(y, rem))
                / pixels(lane.usable(rem))
        } else {
            (pixels(drag.pressed.y) - pixels(y)) / pixels(unit(200.).to_pixels(rem))
        };
        let roll = &drag.binding.roll;
        let field = &roll.field_definitions[self.field];
        drag.indices
            .iter()
            .filter_map(|&index| {
                let before = value(roll, index, self.field)?;
                let value = changed_value(field, before, fraction_delta)?;
                Some(PianoFieldValue { index, value })
            })
            .collect()
    }

    pub(super) fn operation(
        &self,
        roll: &PianoRollProjection,
        values: &[PianoFieldValue],
    ) -> Option<PianoRollEdit> {
        let values: Vec<_> = values
            .iter()
            .filter(|p| value(roll, p.index, self.field) != Some(p.value))
            .copied()
            .collect();
        (!values.is_empty()).then_some(PianoRollEdit::SetFieldValues {
            field: self.field,
            values,
        })
    }
}

fn value(roll: &PianoRollProjection, note: usize, field: usize) -> Option<f64> {
    roll.note_details
        .get(note)?
        .field_values
        .get(field)
        .copied()
}

fn normalized(field: &PianoFieldDefinition, value: f64) -> f64 {
    let span = field.max_value - field.min_value;
    if span == 0. {
        0.5
    } else if span.is_finite() {
        ((value - field.min_value) / span).clamp(0., 1.)
    } else {
        ((value * 0.5 - field.min_value * 0.5) / (field.max_value * 0.5 - field.min_value * 0.5))
            .clamp(0., 1.)
    }
}

fn changed_value(field: &PianoFieldDefinition, value: f64, delta: f64) -> Option<f64> {
    if delta == 0. || field.min_value == field.max_value {
        return Some(value);
    }
    let min = field.min_value;
    let max = field.max_value;
    let span = max - min;
    let value = if span.is_finite() {
        value + delta * span
    } else {
        let fraction = (normalized(field, value) + delta).clamp(0., 1.);
        min * (1. - fraction) + max * fraction
    }
    .clamp(min, max);
    match field.field_type {
        PianoFieldType::Continuous => Some(value),
        PianoFieldType::Discrete => {
            let low = min.ceil();
            let high = max.floor();
            if low > high {
                return None;
            }
            let rounded = if value.fract() == -0.5 {
                value.ceil()
            } else {
                value.round()
            };
            Some(rounded.clamp(low, high))
        }
    }
}

impl LaneFrame {
    fn usable(self, rem: Pixels) -> Pixels {
        (self.bounds.size.height - unit(10.).to_pixels(rem)).max(px(1.))
    }

    fn clamped_y(self, y: Pixels, rem: Pixels) -> f64 {
        let padding = unit(5.).to_pixels(rem);
        let snap = unit(1.5).to_pixels(rem);
        let top = self.bounds.top() + padding;
        let bottom = self.bounds.bottom() - padding;
        if y <= top + snap {
            pixels(top)
        } else if y >= bottom - snap {
            pixels(bottom)
        } else {
            pixels(y)
        }
    }

    fn y(self, fraction: f64, rem: Pixels) -> Pixels {
        self.bounds.top() + unit(5.).to_pixels(rem) + self.usable(rem) * (1. - fraction) as f32
    }

    fn pin(
        self,
        space: Space,
        roll: &PianoRollProjection,
        note: usize,
        field: usize,
        current: f64,
    ) -> Option<Point<Pixels>> {
        let projection = roll.notes.get(note)?;
        space.domain.row(projection)?;
        let x = self.bounds.left()
            + px(space.x(projection.start) as f32)
            + unit(3.).to_pixels(space.rem);
        let y = self.y(
            normalized(roll.field_definitions.get(field)?, current),
            space.rem,
        );
        let radius = unit(3.).to_pixels(space.rem);
        (x + radius > self.visible.left()
            && x - radius < self.visible.right()
            && y + radius > self.visible.top()
            && y - radius < self.visible.bottom())
        .then_some(point(x, y))
    }
}

impl PianoRollEditor {
    pub(super) fn start_field_drag(
        &mut self,
        binding: Rc<PianoRollBinding>,
        index: usize,
        mut geometry: EditGeometry,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.field_lane.field else {
            return;
        };
        let Some(lane) = self
            .field_lane
            .measured
            .get()
            .filter(|&lane| self.field_lane.measured_is(lane))
        else {
            return;
        };
        if !self.valid_target(&binding, true, window, cx)
            || value(&binding.roll, index, field)
                .and_then(|value| lane.pin(geometry.space, &binding.roll, index, field, value))
                .is_none()
        {
            return;
        }
        let lane_input = geometry.lane;
        geometry.lane = Some(lane);
        if !self.selected.members.contains(&index) {
            self.selected = NoteSelection::new(vec![index], &binding, geometry.space.domain);
        }
        let mut indices = self.selected.order.clone();
        indices.sort_unstable();
        if indices.is_empty() {
            return;
        }
        self.gesture = Some(Gesture {
            binding,
            selection: self.selected.clone(),
            indices,
            mode: GestureMode::Field(FieldDrag {
                field,
                grabbed: index,
                lane: lane_input,
            }),
            geometry,
            pressed: event.position,
            dragged: false,
            preview: None,
            guards: self.edit_guards(window, cx),
        });
        cx.notify();
    }

    fn press_field_pin(
        &mut self,
        binding: Rc<PianoRollBinding>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel(cx);
        let Some((field, lane)) = self.field_lane.field.zip(self.field_lane.measured.get()) else {
            return;
        };
        let Some(mut geometry) = self.measured_geometry(window, cx) else {
            return;
        };
        let shift = event.modifiers.shift;
        if (event.modifiers != Modifiers::default()
            && event.modifiers
                != (Modifiers {
                    shift: true,
                    ..Modifiers::default()
                }))
            || !lane.visible.contains(&event.position)
            || !self.current_binding(&binding, cx)
        {
            return;
        }
        let radius = unit(8.).to_pixels(geometry.space.rem);
        let index = (0..binding.roll.notes.len()).rev().find(|&index| {
            value(&binding.roll, index, field)
                .and_then(|value| lane.pin(geometry.space, &binding.roll, index, field, value))
                .is_some_and(|pin| (pin - event.position).magnitude() < pixels(radius))
        });
        let Some(index) = index else { return };
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        if !self.valid_target(&binding, false, window, cx) {
            return;
        }
        if shift {
            Rc::make_mut(&mut self.selected).toggle(index, &binding, geometry.space.domain);
            cx.notify();
            if !self.selected.members.contains(&index) {
                return;
            }
        } else if !self.selected.members.contains(&index) {
            self.selected = NoteSelection::new(vec![index], &binding, geometry.space.domain);
            cx.notify();
        }
        geometry.lane = Some(lane);
        self.start_field_drag(binding, index, geometry, event, window, cx);
    }

    fn start_lane_resize(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.modifiers != Modifiers::default() {
            return;
        }
        self.cancel(cx);
        let Some(binding) = self.binding.clone() else {
            return;
        };
        let Some(frame) = self.frame(window, cx) else {
            return;
        };
        let Some(lane) = self.field_lane.measured.get() else {
            return;
        };
        let rem = window.rem_size();
        let height = lane.bounds.size.height.as_f32() / scale(rem);
        let focus = self.field_lane.split_focus.clone();
        window.focus(&focus, cx);
        if !window.is_window_active() || !self.current_binding(&binding, cx) {
            return;
        }
        let guards = self.gesture_guards(&focus, window, cx);
        self.field_lane.resize = Some(LaneResize {
            binding,
            frame,
            rem,
            start: event.position.y,
            height,
            next: height,
            _guards: guards,
        });
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn drag_lane_split(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let next = (event.pressed_button == Some(MouseButton::Left))
            .then(|| self.split_height(event.position.y, window, cx))
            .flatten();
        if let Some((drag, next)) = self.field_lane.resize.as_mut().zip(next) {
            drag.next = next;
        } else {
            self.field_lane.cancel_split();
        }
        cx.notify();
    }

    pub(super) fn release_lane_split(
        &mut self,
        event: &MouseUpEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let baseline = self.field_lane.resize.as_ref().map(|d| d.height);
        if let Some(next) = self.split_height(event.position.y, window, cx)
            && baseline != Some(next)
        {
            self.field_lane.height = next;
            crate::window_layout::save_split(
                crate::window_layout::SplitKey::PianoRollFieldEditor,
                Some(next),
                cx,
            );
        }
        self.field_lane.cancel_split();
        cx.notify();
        cx.stop_propagation();
    }

    fn split_height(&self, y: Pixels, window: &Window, cx: &App) -> Option<f32> {
        let drag = self.field_lane.resize.as_ref()?;
        let max = self.field_lane.limit.get()?;
        (self.field_lane.split_focus.is_focused(window)
            && window.is_window_active()
            && self.current_binding(&drag.binding, cx)
            && window.rem_size() == drag.rem
            && cx.theme().font_size == drag.rem
            && self.frame(window, cx).as_ref() == Some(&drag.frame))
        .then(|| (drag.height + (drag.start - y).as_f32() / scale(drag.rem)).clamp(MIN_LANE, max))
    }

    fn step_lane_split(&mut self, delta: f32, window: &Window, cx: &mut Context<Self>) {
        let Some(max) = self.field_lane.limit.get() else {
            return;
        };
        let Some(binding) = self.binding.clone() else {
            return;
        };
        if !window.is_window_active() || !self.current_binding(&binding, cx) {
            return;
        }
        self.field_lane.cancel_split();
        let current = self.field_lane.height.clamp(MIN_LANE, max);
        let next = (current + delta).clamp(MIN_LANE, max);
        if next != current {
            self.field_lane.height = next;
            crate::window_layout::save_split(
                crate::window_layout::SplitKey::PianoRollFieldEditor,
                Some(next),
                cx,
            );
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn field_pin(&self, index: usize) -> Option<Point<Pixels>> {
        let binding = self.binding.as_ref()?;
        let space = self.scroll.measured.get()?;
        let field = self.field_lane.field?;
        self.field_lane.measured.get()?.pin(
            space,
            &binding.roll,
            index,
            field,
            value(&binding.roll, index, field)?,
        )
    }

    #[cfg(test)]
    pub(crate) fn field_preview(&self, index: usize) -> Option<f64> {
        let Preview::Field(values) = self.gesture.as_ref()?.preview.as_ref()? else {
            return None;
        };
        values
            .iter()
            .find(|value| value.index == index)
            .map(|value| value.value)
    }
}
