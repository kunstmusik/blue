//! Performance value edits on the builder detached by the document operation.
mod bindings;
mod preset;
#[cfg(test)]
mod tests;

use super::super::{Line, Preset};
use super::multi_value::slider_value;
use super::{Dial, Settings, Widget, binding_name};
use crate::project::mixer::{Parameter, Resolution};
use crate::project::xml::valid_text;
use crate::project::{BsbEdit, EditError};
pub(super) use bindings::Bindings;
use std::borrow::Cow;

impl Widget {
    pub(in crate::project) fn edit_controls(
        &mut self,
        parameters: &mut [Parameter],
        presets: &mut Option<Preset>,
        channels: &[String],
        edit: &BsbEdit,
    ) -> Result<bool, EditError> {
        self.edit_with_phase(parameters, presets, channels, edit, None)
    }

    // Ordinary performance edits never write to automated parameters. A Machine
    // gesture explicitly supplies the placement-local phase captured on press.
    pub(in crate::project) fn edit_with_phase(
        &mut self,
        parameters: &mut [Parameter],
        presets: &mut Option<Preset>,
        channels: &[String],
        edit: &BsbEdit,
        phase: Option<f64>,
    ) -> Result<bool, EditError> {
        let mut context = EditContext {
            phase,
            bindings: Bindings::new(self, parameters),
            parameters,
            channels,
        };
        let (id, value) = match edit {
            BsbEdit::SetValue { widget, value } => (widget, Value::Number(*value)),
            BsbEdit::SetChecked { widget, checked } => (widget, Value::Checked(*checked)),
            BsbEdit::SelectItem { widget, item } => (widget, Value::Choice(Choice::Id(item))),
            BsbEdit::SetText { widget, value } => (widget, Value::Text(value)),
            BsbEdit::SetChannel { widget, channel } => (widget, Value::Channel(channel)),
            BsbEdit::SetSlider {
                widget,
                index,
                value,
            } => (widget, Value::Slider(*index, *value)),
            BsbEdit::SetX { widget, value } => (widget, Value::X(*value)),
            BsbEdit::SetY { widget, value } => (widget, Value::Y(*value)),
            BsbEdit::SetXy { widget, x, y } => (widget, Value::Xy(*x, *y)),
            BsbEdit::SetLine {
                widget,
                index,
                points,
            } => (widget, Value::Line(*index, Cow::Borrowed(points))),
            BsbEdit::Recall { preset } => {
                return preset::recall(self, presets, preset, &mut context);
            }
            _ => return Err(EditError::InvalidBsbDesign),
        };
        let widget = self.find_control(id).ok_or(EditError::MissingBsbWidget)?;
        let changed = widget
            .settings
            .apply(&widget.meta.name, value, &mut context, false)?;
        if changed
            && let Some(Preset::Group {
                selected, modified, ..
            }) = presets
            && !selected.is_empty()
        {
            *modified = true;
        }
        Ok(changed)
    }

    fn find_control(&mut self, id: &str) -> Option<&mut Self> {
        let Settings::Group { children, .. } = &mut self.settings else {
            return None;
        };
        for child in children {
            if child.meta.id.as_deref() == Some(id) {
                return Some(child);
            }
            if let Some(widget) = child.find_control(id) {
                return Some(widget);
            }
        }
        None
    }
}

struct EditContext<'a> {
    phase: Option<f64>,
    bindings: Bindings,
    parameters: &'a mut [Parameter],
    channels: &'a [String],
}

impl EditContext<'_> {
    fn set_bound(
        &mut self,
        name: &str,
        suffix: &str,
        authored_changed: bool,
        next: f64,
    ) -> Result<bool, EditError> {
        let parameter = self.bindings.resolve(name, suffix, true)?;
        if let Some(index) = parameter {
            let (min, max) = self.parameters[index].control().bounds;
            let automation = &mut self.parameters[index].automation;
            if automation.enabled {
                if let Some(phase) = self.phase {
                    // A control has its own resolution. The stored envelope can
                    // use a different one and must already match XML reload.
                    let (_, resolution) = automation.stored_curve();
                    let value = resolution.normalize_line_value(next, min, max);
                    if !resolution.is_stable_line_value(value, min, max) {
                        return Err(EditError::InvalidMachineAutomation);
                    }
                    let points = &mut automation.points;
                    let index = points.partition_point(|point| point.0 <= phase);
                    // Preserve a discontinuity and replace the effective (last)
                    // point at this phase, as in Electron editMachinePoint.
                    let changed = if index > 0 && points[index - 1].0 == phase {
                        std::mem::replace(&mut points[index - 1].1, value) != value
                    } else {
                        points.insert(index, (phase, value));
                        true
                    };
                    let fixed_changed = std::mem::replace(&mut automation.fixed, next) != next;
                    return Ok(changed || fixed_changed || authored_changed);
                }
                if authored_changed {
                    return Err(EditError::BsbAutomation);
                }
            } else if automation.fixed != next {
                automation.fixed = next;
                return Ok(true);
            }
        }
        Ok(authored_changed)
    }
}

enum Choice<'a> {
    Id(&'a str),
    Index(usize),
}

enum Value<'a> {
    Number(f64),
    Checked(bool),
    Choice(Choice<'a>),
    Text(&'a str),
    Channel(&'a str),
    Slider(usize, f64),
    X(f64),
    Y(f64),
    Xy(f64, f64),
    Line(usize, Cow<'a, [(f64, f64)]>),
}

impl Settings {
    fn apply(
        &mut self,
        name: &str,
        edit: Value<'_>,
        context: &mut EditContext<'_>,
        recalling: bool,
    ) -> Result<bool, EditError> {
        let invalid = EditError::InvalidBsbValue;
        match (self, edit) {
            (Self::Number { min, max, value }, Value::Number(next)) => {
                set_number(context, name, "", value, bounded(next, *min, *max)?)
            }
            (
                Self::Dial {
                    min,
                    max,
                    value,
                    style,
                    ..
                },
                Value::Number(next),
            ) => {
                let next = match style {
                    Dial::Knob { .. } => bounded(next, *min, *max)?,
                    Dial::Slider { resolution, .. } => slider(next, *min, *max, resolution)?,
                };
                set_number(context, name, "", value, next)
            }
            (Self::Check { selected, .. }, Value::Checked(next)) => {
                let changed = context.set_bound(name, "", *selected != next, f64::from(next))?;
                *selected = next;
                Ok(changed)
            }
            (Self::Dropdown(dropdown), Value::Choice(choice)) => {
                let next = match choice {
                    Choice::Id(id) => dropdown
                        .items
                        .iter()
                        .position(|item| item.id == id)
                        .ok_or(invalid)?,
                    Choice::Index(index) if index < dropdown.items.len() => index,
                    Choice::Index(0) if dropdown.items.is_empty() && recalling => 0,
                    Choice::Index(_) => return Err(invalid),
                };
                let changed =
                    context.set_bound(name, "", dropdown.selected != next, next as f64)?;
                dropdown.selected = next;
                Ok(changed)
            }
            (Self::Text(text, _) | Self::File { path: text, .. }, Value::Text(next)) => {
                set_text(context, name, text, next)
            }
            (Self::Channel(channel), Value::Channel(next)) => {
                if !context.channels.iter().any(|channel| channel == next) {
                    return Err(EditError::InvalidBsbChannel);
                }
                set_text(context, name, channel, next)
            }
            (Self::SliderBank(bank), Value::Slider(index, next)) => {
                let value = &mut bank.sliders.get_mut(index).ok_or(invalid)?.value;
                let next = slider(next, bank.min, bank.max, &bank.resolution)?;
                set_number(context, name, &format!("_{index}"), value, next)
            }
            (Self::XyController(xy), Value::X(x)) => {
                let next = bounded(x, xy.x.min, xy.x.max)?;
                set_number(context, name, "X", &mut xy.x.value, next)
            }
            (Self::XyController(xy), Value::Y(y)) => {
                let next = bounded(y, xy.y.min, xy.y.max)?;
                set_number(context, name, "Y", &mut xy.y.value, next)
            }
            (Self::XyController(xy), Value::Xy(x, y)) => {
                let x = bounded(x, xy.x.min, xy.x.max)?;
                let y = bounded(y, xy.y.min, xy.y.max)?;
                let x_changed = set_number(context, name, "X", &mut xy.x.value, x)?;
                let y_changed = set_number(context, name, "Y", &mut xy.y.value, y)?;
                Ok(x_changed || y_changed)
            }
            (Self::Lines(lines), Value::Line(index, points)) => {
                let line = lines.lines.get_mut(index).ok_or(invalid)?;
                context
                    .bindings
                    .resolve(name, &format!("_{}", line.name), false)?;
                let changed = line.points != *points;
                if changed && lines.locked && !recalling {
                    return Err(invalid);
                }
                if changed || recalling {
                    validate_points(line, &points, lines.x_max, lines.relative, recalling)?;
                }
                if changed {
                    line.points = points.into_owned();
                }
                Ok(changed)
            }
            _ => Err(invalid),
        }
    }
}

pub(super) fn bounded(value: f64, min: f64, max: f64) -> Result<f64, EditError> {
    (min..=max)
        .contains(&value)
        .then_some(value)
        .ok_or(EditError::InvalidBsbValue)
}

pub(super) fn slider(
    value: f64,
    min: f64,
    max: f64,
    resolution: &Resolution,
) -> Result<f64, EditError> {
    let value = bounded(value, min, max)?;
    let value = slider_value(value, min, max, resolution).ok_or(EditError::InvalidBsbValue)?;
    let value = bounded(value, min, max)?;
    // A snapped value must survive canonical XML reload without drifting.
    if slider_value(value, min, max, resolution) != Some(value) {
        return Err(EditError::InvalidBsbValue);
    }
    Ok(value)
}

fn set_number(
    context: &mut EditContext<'_>,
    name: &str,
    suffix: &str,
    value: &mut f64,
    next: f64,
) -> Result<bool, EditError> {
    let changed = context.set_bound(name, suffix, *value != next, next)?;
    if changed {
        *value = next;
    }
    Ok(changed)
}

fn set_text(
    context: &EditContext<'_>,
    name: &str,
    value: &mut String,
    next: &str,
) -> Result<bool, EditError> {
    if !valid_text(next) {
        return Err(EditError::InvalidBsbValue);
    }
    context.bindings.resolve(name, "", false)?;
    if value.as_str() == next {
        return Ok(false);
    }
    next.clone_into(value);
    Ok(true)
}

pub(super) fn validate_points(
    line: &Line,
    points: &[(f64, f64)],
    x_max: f64,
    relative: bool,
    recalling: bool,
) -> Result<(), EditError> {
    if points.iter().any(|&(x, y)| {
        !(0.0..=1.0).contains(&x) || !(line.min..=line.max).contains(&y) || !(x * x_max).is_finite()
    }) || points.windows(2).any(|pair| {
        let (previous, next) = (pair[0].0, pair[1].0);
        previous > next || (relative && !(next * x_max - previous * x_max).is_finite())
    }) {
        return Err(EditError::InvalidBsbValue);
    }
    if !recalling {
        // The canvas pins the first abscissa, respects the right and linked
        // endpoints, and disables manual changes when the line object is locked.
        let first = points.first();
        let last = points.last();
        if first.is_none_or(|point| point.0 != 0.0)
            || (line.right_bound && !last.is_some_and(|point| point.0 == 1.0))
            || (line.linked
                && first
                    .zip(last)
                    .is_some_and(|(first, last)| first.1 != last.1))
        {
            return Err(EditError::InvalidBsbValue);
        }
    }
    Ok(())
}
