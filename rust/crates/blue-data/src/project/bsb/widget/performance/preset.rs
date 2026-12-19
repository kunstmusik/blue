use super::{Choice, EditContext, EditError, Preset, Settings, Value, Widget, binding_name};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub(super) fn recall(
    root: &mut Widget,
    presets: &mut Option<Preset>,
    id: &str,
    context: &mut EditContext<'_>,
) -> Result<bool, EditError> {
    let Some(Preset::Group {
        children,
        selected,
        modified,
        ..
    }) = presets
    else {
        return Err(EditError::MissingBsbPreset);
    };
    let settings = children
        .iter()
        .find_map(|preset| find_settings(preset, id))
        .ok_or(EditError::MissingBsbPreset)?;
    let values = settings
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let changed = apply_tree(root, &values, &mut HashSet::new(), context)?;
    let changed = changed || selected != id || *modified;
    if changed {
        id.clone_into(selected);
        *modified = false;
    }
    Ok(changed)
}

fn find_settings<'a>(preset: &'a Preset, target: &str) -> Option<&'a [(String, String)]> {
    match preset {
        Preset::Value { id, settings, .. } if id == target => Some(settings),
        Preset::Value { .. } => None,
        Preset::Group { children, .. } => children
            .iter()
            .find_map(|child| find_settings(child, target)),
    }
}

fn apply_tree<'a>(
    widget: &mut Widget,
    values: &HashMap<&'a str, &str>,
    matched: &mut HashSet<&'a str>,
    context: &mut EditContext<'_>,
) -> Result<bool, EditError> {
    if let Settings::Group { children, .. } = &mut widget.settings {
        let mut changed = false;
        for child in children {
            changed |= apply_tree(child, values, matched, context)?;
        }
        return Ok(changed);
    }
    if matches!(widget.settings, Settings::Label(..)) {
        return Ok(false);
    }
    let Some((&key, &raw)) = values.get_key_value(widget.meta.name.as_str()) else {
        // Existing projects retain settings for removed widgets.
        return Ok(false);
    };
    if !matched.insert(key) {
        return Err(EditError::AmbiguousBsbBinding);
    }
    apply_setting(&mut widget.settings, key, raw, context).map_err(|error| match error {
        EditError::InvalidBsbValue => EditError::InvalidBsbPreset,
        other => other,
    })
}

fn apply_setting(
    settings: &mut Settings,
    name: &str,
    raw: &str,
    context: &mut EditContext<'_>,
) -> Result<bool, EditError> {
    let invalid = EditError::InvalidBsbPreset;
    let value = match settings {
        Settings::Number { .. }
        | Settings::Dial {
            style: super::Dial::Slider { .. },
            ..
        } => Value::Number(finite(absolute(raw))?),
        Settings::Dial { min, max, .. } => {
            Value::Number(if let Some(raw) = raw.strip_prefix("ver2:") {
                finite(raw)?
            } else {
                normalize(raw, *min, *max)?
            })
        }
        Settings::Check { .. } => Value::Checked(if let Some(raw) = raw.strip_prefix("ver2:") {
            finite(raw)? > 0.0
        } else if raw.eq_ignore_ascii_case("true") {
            true
        } else if raw.eq_ignore_ascii_case("false") {
            false
        } else {
            return Err(invalid);
        }),
        Settings::Dropdown(dropdown) => Value::Choice(if let Some(id) = raw.strip_prefix("id:") {
            Choice::Id(id)
        } else if let Ok(index) = binding_name(absolute(raw)).parse::<i64>() {
            Choice::Index(usize::try_from(index).map_err(|_| invalid)?)
        } else if raw.starts_with("ver2:") {
            return Err(invalid);
        } else {
            let mut matches = dropdown
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.value == raw);
            let (index, _) = matches.next().ok_or(invalid)?;
            if matches.next().is_some() {
                return Err(EditError::AmbiguousBsbBinding);
            }
            Choice::Index(index)
        }),
        Settings::Text(..) | Settings::File { .. } => Value::Text(raw),
        Settings::Channel(_) => {
            // Only the main model publishes edits. Its subchannel widget
            // deliberately leaves the routing selection out of presets.
            return Ok(false);
        }
        Settings::SliderBank(bank) => {
            let count = bank.sliders.len();
            let mut changed = false;
            for (index, raw) in raw.split(':').enumerate() {
                if index == count {
                    return Err(invalid);
                }
                changed |=
                    settings.apply(name, Value::Slider(index, finite(raw)?), context, true)?;
            }
            return Ok(changed);
        }
        Settings::XyController(xy) => {
            let absolute = raw.strip_prefix("ver2:");
            let (x, y) = absolute.unwrap_or(raw).split_once(':').ok_or(invalid)?;
            if absolute.is_some() {
                Value::Xy(finite(x)?, finite(y)?)
            } else {
                Value::Xy(
                    normalize(x, xy.x.min, xy.x.max)?,
                    normalize(y, xy.y.min, xy.y.max)?,
                )
            }
        }
        Settings::Lines(_) => return apply_lines(settings, name, raw, context),
        Settings::Group { .. } | Settings::Label(..) => return Ok(false),
    };
    settings.apply(name, value, context, true)
}

fn apply_lines(
    settings: &mut Settings,
    name: &str,
    raw: &str,
    context: &mut EditContext<'_>,
) -> Result<bool, EditError> {
    let invalid = EditError::InvalidBsbPreset;
    let mut lines = raw.split("@_@").peekable();
    let version = match lines.peek().and_then(|raw| raw.strip_prefix("version=")) {
        Some("2") => {
            lines.next();
            2
        }
        Some("1") => {
            lines.next();
            1
        }
        Some(_) => return Err(invalid),
        None => 1,
    };
    let mut changed = false;
    let mut seen = HashSet::new();
    for raw in lines {
        let Settings::Lines(settings_lines) = settings else {
            unreachable!("line preset applied to line settings");
        };
        let mut fields = raw.split(':');
        let line_name = fields
            .next()
            .filter(|line| !line.is_empty())
            .ok_or(invalid)?;
        let mut candidates = settings_lines
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.name == line_name);
        let Some((index, line)) = candidates.next() else {
            // A deleted line can leave the same stale preset entries as a
            // deleted widget.
            continue;
        };
        if candidates.next().is_some() || !seen.insert(index) {
            return Err(EditError::AmbiguousBsbBinding);
        }
        let mut points = Vec::new();
        while let Some(x) = fields.next() {
            let y = fields.next().ok_or(invalid)?;
            points.push((
                finite(x)?,
                if version == 1 {
                    normalize(y, line.min, line.max)?
                } else {
                    finite(y)?
                },
            ));
        }
        changed |= settings.apply(name, Value::Line(index, Cow::Owned(points)), context, true)?;
    }
    Ok(changed)
}

fn finite(raw: &str) -> Result<f64, EditError> {
    binding_name(raw)
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or(EditError::InvalidBsbPreset)
}

fn normalize(raw: &str, min: f64, max: f64) -> Result<f64, EditError> {
    let relative = finite(raw)?;
    if !(0.0..=1.0).contains(&relative) {
        return Err(EditError::InvalidBsbPreset);
    }
    // Preserve exact authored endpoints and avoid a cancellation error at 1.
    if relative == 0.0 {
        Ok(min)
    } else if relative == 1.0 {
        Ok(max)
    } else {
        Ok(relative * (max - min) + min)
    }
}

fn absolute(raw: &str) -> &str {
    raw.strip_prefix("ver2:").unwrap_or(raw)
}
