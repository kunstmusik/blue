//! Numeric performance gestures in unzoomed canvas coordinates.
use super::layout::{Placed, Rect};
use blue_data::project::{BsbEdit, BsbInterface, BsbKind, BsbOrientation, BsbResolution};

#[cfg(test)]
mod tests;

pub(super) const SLIDER_THUMB_RADIUS: f32 = 7.;
pub(super) const X_AXIS: usize = 0;
const Y_AXIS: usize = 1;

pub(super) fn preview_targets(
    interface: &BsbInterface,
    owner: &str,
    edit: &BsbEdit,
) -> Option<Vec<(String, String, f64)>> {
    let (values, count) = match *edit {
        BsbEdit::SetValue { value, .. }
        | BsbEdit::SetSlider { value, .. }
        | BsbEdit::SetX { value, .. }
        | BsbEdit::SetY { value, .. } => ([value, 0.], 1),
        BsbEdit::SetXy { x, y, .. } => ([x, y], 2),
        _ => return None,
    };
    let parameters = interface.numeric_parameter_ids(edit)?;
    if parameters.len() != count {
        return None;
    }
    Some(
        parameters
            .into_iter()
            .zip(values)
            .map(|(parameter, value)| (owner.to_owned(), parameter.to_owned(), value))
            .collect(),
    )
}

pub(super) fn regions(item: &Placed) -> Vec<(usize, Rect)> {
    let count = match &item.widget.kind {
        BsbKind::SliderBank { sliders, .. } => sliders.len(),
        BsbKind::XyController { .. } => 2,
        _ => 1,
    };
    (0..count)
        .filter_map(|part| region(item, part).map(|(_, hit)| (part, hit)))
        .collect()
}

pub(super) fn focus_label(item: &Placed, part: usize) -> String {
    let name = &item.widget.name;
    if !matches!(item.widget.kind, BsbKind::XyController { .. }) {
        return name.clone();
    }
    let axis = if part == X_AXIS { "X" } else { "Y" };
    if name.is_empty() {
        axis.into()
    } else {
        format!("{name} {axis}")
    }
}

fn region(item: &Placed, part: usize) -> Option<(Rect, Rect)> {
    let (body, hit) = match &item.widget.kind {
        BsbKind::Knob { binding, .. } | BsbKind::Slider { binding, .. }
            if part == 0 && binding.lock.is_none() =>
        {
            (item.body, item.body)
        }
        BsbKind::XyController { x_axis, y_axis, .. } => {
            let axis = match part {
                X_AXIS => x_axis,
                Y_AXIS => y_axis,
                _ => return None,
            };
            if axis.binding.lock.is_some() {
                return None;
            }
            (item.body, item.body)
        }
        BsbKind::SliderBank { sliders, .. } if sliders.get(part)?.binding.lock.is_none() => {
            let body = item.sliders.get(part)?.body;
            // Match the bank's paint clip. Value mapping still uses the full rail.
            (body, body.clipped_to(item.body))
        }
        _ => return None,
    };
    (hit.w > 0. && hit.h > 0.).then_some((body, hit))
}

/// The caller resolves the initial hit. Subsequent positions can be outside
/// the body, and still map to the originally captured control.
pub(super) fn pointer(item: &mut Placed, part: usize, pos: (f32, f32)) -> Option<BsbEdit> {
    let (rect, _) = region(item, part)?;
    if !pos.0.is_finite() || !pos.1.is_finite() {
        return None;
    }

    let widget = &item.widget.id;
    match &mut item.widget.kind {
        BsbKind::Knob {
            min, max, value, ..
        } => {
            *value = interpolate(*min, *max, dial(rect, pos)?);
            Some(BsbEdit::SetValue {
                widget: widget.clone(),
                value: *value,
            })
        }
        BsbKind::Slider {
            min,
            max,
            value,
            orientation,
            resolution,
            ..
        } => {
            let raw = interpolate(*min, *max, slider_fraction(rect, *orientation, pos));
            *value = slider_value(raw, *min, *max, resolution)?;
            Some(BsbEdit::SetValue {
                widget: widget.clone(),
                value: *value,
            })
        }
        BsbKind::SliderBank {
            min,
            max,
            orientation,
            resolution,
            sliders,
            ..
        } => {
            let raw = interpolate(*min, *max, slider_fraction(rect, *orientation, pos));
            let value = slider_value(raw, *min, *max, resolution)?;
            sliders[part].value = value;
            Some(BsbEdit::SetSlider {
                widget: widget.clone(),
                index: part,
                value,
            })
        }
        BsbKind::XyController { x_axis, y_axis, .. }
            if x_axis.binding.lock.is_none() && y_axis.binding.lock.is_none() =>
        {
            x_axis.value = interpolate(x_axis.min, x_axis.max, fraction(pos.0 - rect.x, rect.w));
            y_axis.value = interpolate(y_axis.min, y_axis.max, fraction(pos.1 - rect.y, rect.h));
            Some(BsbEdit::SetXy {
                widget: widget.clone(),
                x: x_axis.value,
                y: y_axis.value,
            })
        }
        _ => None,
    }
}

/// The knob travels clockwise from lower left to lower right. A pointer in
/// the gap leaves the previous preview alone.
fn dial(rect: Rect, (x, y): (f32, f32)) -> Option<f64> {
    let angle = f64::from(rect.y + rect.h * 0.5 - y)
        .atan2(f64::from(x - rect.x - rect.w * 0.5))
        .to_degrees();
    let arc = (225. - angle).rem_euclid(360.);
    (arc <= 270.).then_some(arc / 270.)
}

fn slider_fraction(rect: Rect, orientation: BsbOrientation, (x, y): (f32, f32)) -> f64 {
    let radius = SLIDER_THUMB_RADIUS;
    match orientation {
        BsbOrientation::Horizontal => fraction(x - rect.x - radius, rect.w - 2. * radius),
        BsbOrientation::Vertical => 1. - fraction(y - rect.y - radius, rect.h - 2. * radius),
    }
}

fn fraction(offset: f32, length: f32) -> f64 {
    (f64::from(offset) / f64::from(length)).clamp(0., 1.)
}

fn interpolate(min: f64, max: f64, fraction: f64) -> f64 {
    match fraction {
        0. => min,
        1. => max,
        _ if (max - min).is_finite() => (min + (max - min) * fraction).clamp(min, max),
        _ => min * (1. - fraction) + max * fraction,
    }
}

/// Match Electron's slider input before applying the portable model's exact
/// grid. The preview and the submitted edit both use the final model value.
pub(super) fn slider_value(
    raw: f64,
    min: f64,
    max: f64,
    resolution: &BsbResolution,
) -> Option<f64> {
    let step = resolution.value;
    if !(min < raw && raw < max) || !step.is_finite() || step <= 0. {
        return resolution.snap_slider(raw, min, max);
    }

    let steps = (raw - min) / step;
    if !steps.is_finite() {
        return resolution.snap_slider(raw, min, max);
    }
    let nearest = (min + steps.round() * step).clamp(min, max);
    // Electron uses the authored decimal precision, capped at ten places.
    let places: usize = match resolution.text.split_once(['e', 'E']) {
        Some((_, exponent)) if exponent.starts_with('-') => exponent[1..].parse().unwrap_or(0),
        _ => resolution
            .text
            .split_once('.')
            .map_or(0, |(_, digits)| digits.len()),
    };
    resolution.snap_slider(round_fixed(nearest, places.min(10)), min, max)
}

fn round_fixed(value: f64, places: usize) -> f64 {
    let magnitude = value.abs();
    if magnitude >= 1e21 {
        return value;
    }
    // Like JavaScript toFixed, round exact ties away from zero. At this decimal
    // precision the binary-representable ties are odd multiples of 2^-(places+1).
    let tie = (magnitude * 2_f64.powi(places as i32)).fract() == 0.5;
    let next = magnitude.next_up();
    let value = if tie && next - magnitude < 10_f64.powi(-(places as i32)) {
        next.copysign(value)
    } else {
        value
    };
    format!("{value:.places$}").parse().unwrap_or(value)
}

pub(super) fn key(item: &Placed, part: usize, key: &str, shift: bool) -> Option<BsbEdit> {
    region(item, part)?;
    let widget = &item.widget.id;
    match &item.widget.kind {
        BsbKind::Knob {
            min, max, value, ..
        } => Some(BsbEdit::SetValue {
            widget: widget.clone(),
            value: step(*value, *min, *max, None, key, shift)?,
        }),
        BsbKind::Slider {
            min,
            max,
            value,
            resolution,
            ..
        } => Some(BsbEdit::SetValue {
            widget: widget.clone(),
            value: step(*value, *min, *max, Some(resolution), key, shift)?,
        }),
        BsbKind::SliderBank {
            min,
            max,
            resolution,
            sliders,
            ..
        } => Some(BsbEdit::SetSlider {
            widget: widget.clone(),
            index: part,
            value: step(
                sliders[part].value,
                *min,
                *max,
                Some(resolution),
                key,
                shift,
            )?,
        }),
        BsbKind::XyController { x_axis, .. } if part == X_AXIS && !matches!(key, "up" | "down") => {
            Some(BsbEdit::SetX {
                widget: widget.clone(),
                value: step(x_axis.value, x_axis.min, x_axis.max, None, key, shift)?,
            })
        }
        BsbKind::XyController { y_axis, .. }
            if part == Y_AXIS && !matches!(key, "left" | "right") =>
        {
            Some(BsbEdit::SetY {
                widget: widget.clone(),
                value: step(y_axis.value, y_axis.min, y_axis.max, None, key, shift)?,
            })
        }
        _ => None,
    }
}

fn step(
    current: f64,
    min: f64,
    max: f64,
    resolution: Option<&BsbResolution>,
    key: &str,
    shift: bool,
) -> Option<f64> {
    let sign = match key {
        "home" => return Some(min),
        "end" => return Some(max),
        "up" | "right" | "pageup" => 1.,
        "down" | "left" | "pagedown" => -1.,
        _ => return None,
    };
    let multiplier = if shift || matches!(key, "pageup" | "pagedown") {
        10.
    } else {
        1.
    };
    if let Some(resolution) = resolution.filter(|resolution| resolution.value > 0.) {
        let next = (current + sign * resolution.value * multiplier).clamp(min, max);
        return slider_value(next, min, max, resolution);
    }

    let range = max - min;
    let delta = if range.is_finite() {
        range * 0.01
    } else {
        max * 0.01 - min * 0.01
    };
    let next = current + sign * delta * multiplier;
    let next = match resolution {
        Some(resolution) => resolution.snap_slider(round_fixed(next, 4), min, max)?,
        None => round_fixed(next, 4).clamp(min, max),
    };
    Some(next)
}
