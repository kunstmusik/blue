use super::super::super::{
    binding_name,
    multi_value::{Axis, Control},
    performance::{Bindings, slider},
};
use super::{
    BsbProperty, Dial, EditError, INVALID, Parameter, Preset, Settings, Widget, find_mut, replace,
};
use crate::project::mixer::Resolution;
use std::collections::HashSet;

pub(super) fn apply(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    id: &str,
    property: &BsbProperty,
) -> Result<bool, EditError> {
    let bindings = Bindings::new(root, parameters);
    let widget = find_mut(root, id).ok_or(EditError::MissingBsbWidget)?;
    let Widget { meta, settings, .. } = widget;
    let mut edit = NumericEdit {
        name: &meta.name,
        bindings: &bindings,
        parameters,
        presets,
        changed_value: false,
    };
    let changed = match property {
        BsbProperty::Range { minimum, maximum } => {
            validate_range(*minimum, *maximum)?;
            edit.set_range(settings, *minimum, *maximum)?
        }
        BsbProperty::XRange { minimum, maximum } | BsbProperty::YRange { minimum, maximum } => {
            validate_range(*minimum, *maximum)?;
            let Settings::XyController(xy) = settings else {
                return Err(INVALID);
            };
            let is_x = matches!(property, BsbProperty::XRange { .. });
            let axis = if is_x { &mut xy.x } else { &mut xy.y };
            edit.set_axis(axis, is_x, *minimum, *maximum)?
        }
        BsbProperty::Resolution { value } => {
            let resolution = Resolution::decimal(value).ok_or(INVALID)?;
            edit.set_resolution(settings, resolution)?
        }
        BsbProperty::AutomationAllowed { value } => {
            edit.set_automation(settings, &mut meta.automate, *value)?
        }
        _ => return Err(INVALID),
    };
    if edit.changed_value
        && let Some(Preset::Group {
            selected, modified, ..
        }) = edit.presets
        && !selected.is_empty()
    {
        *modified = true;
    }
    Ok(changed)
}

struct NumericEdit<'a> {
    name: &'a str,
    bindings: &'a Bindings,
    parameters: &'a mut Vec<Parameter>,
    presets: &'a mut Option<Preset>,
    changed_value: bool,
}

impl NumericEdit<'_> {
    fn set_range(
        &mut self,
        settings: &mut Settings,
        minimum: f64,
        maximum: f64,
    ) -> Result<bool, EditError> {
        match settings {
            Settings::Number { min, max, value } => {
                self.set_scalar_range(min, max, value, None, false, (minimum, maximum))
            }
            Settings::Dial {
                min,
                max,
                value,
                style,
                ..
            } => {
                let (resolution, relative_preset) = match style {
                    Dial::Knob { .. } => (None, true),
                    Dial::Slider { resolution, .. } => (Some(&*resolution), false),
                };
                self.set_scalar_range(
                    min,
                    max,
                    value,
                    resolution,
                    relative_preset,
                    (minimum, maximum),
                )
            }
            Settings::SliderBank(bank) => {
                let before = Shape::new(bank.min, bank.max, Some(&bank.resolution));
                let after = Shape::new(minimum, maximum, Some(&bank.resolution));
                if before.bounds() == after.bounds() {
                    return Ok(false);
                }
                self.check_presets(|raw| bank_preset(raw, bank.sliders.len(), before, after))?;
                for (index, member) in bank.sliders.iter_mut().enumerate() {
                    let next = after.rescale(member.value, before)?;
                    self.set_value(
                        &format!("_{index}"),
                        &mut member.value,
                        next,
                        ShapeChange::Range(after),
                    )?;
                }
                (bank.min, bank.max) = after.bounds();
                Ok(true)
            }
            _ => Err(INVALID),
        }
    }

    fn set_scalar_range(
        &mut self,
        min: &mut f64,
        max: &mut f64,
        value: &mut f64,
        resolution: Option<&Resolution>,
        relative_preset: bool,
        (minimum, maximum): (f64, f64),
    ) -> Result<bool, EditError> {
        let before = Shape::new(*min, *max, resolution);
        let after = Shape::new(minimum, maximum, resolution);
        if before.bounds() == after.bounds() {
            return Ok(false);
        }
        self.check_presets(|raw| match raw.strip_prefix("ver2:") {
            Some(raw) => absolute_preset(raw, before, after),
            None if relative_preset => relative_value(raw),
            None => absolute_preset(raw, before, after),
        })?;
        let next = after.rescale(*value, before)?;
        self.set_value("", value, next, ShapeChange::Range(after))?;
        (*min, *max) = after.bounds();
        Ok(true)
    }

    fn set_axis(
        &mut self,
        axis: &mut Axis,
        is_x: bool,
        minimum: f64,
        maximum: f64,
    ) -> Result<bool, EditError> {
        let before = Shape::new(axis.min, axis.max, None);
        let after = Shape::new(minimum, maximum, None);
        if before.bounds() == after.bounds() {
            return Ok(false);
        }
        self.check_presets(|raw| {
            if let Some(raw) = raw.strip_prefix("ver2:") {
                raw.split_once(':')
                    .is_some_and(|(x, y)| absolute_preset(if is_x { x } else { y }, before, after))
            } else {
                raw.split_once(':')
                    .is_some_and(|(x, y)| relative_value(x) && relative_value(y))
            }
        })?;
        // Electron retains absolute XY coordinates. Reject a bound that would
        // leave this axis outside its range rather than moving the control.
        let next = after.value(axis.value)?;
        self.set_value(
            if is_x { "X" } else { "Y" },
            &mut axis.value,
            next,
            ShapeChange::Range(after),
        )?;
        (axis.min, axis.max) = after.bounds();
        Ok(true)
    }

    fn set_resolution(
        &mut self,
        settings: &mut Settings,
        resolution: Resolution,
    ) -> Result<bool, EditError> {
        match settings {
            Settings::Dial {
                min,
                max,
                value,
                style:
                    Dial::Slider {
                        resolution: current,
                        ..
                    },
                ..
            } => {
                if current.text == resolution.text {
                    return Ok(false);
                }
                let before = Shape::new(*min, *max, Some(current));
                let after = Shape::new(*min, *max, Some(&resolution));
                self.check_presets(|raw| {
                    absolute_preset(raw.strip_prefix("ver2:").unwrap_or(raw), before, after)
                })?;
                let next = after.value(*value)?;
                self.set_value("", value, next, ShapeChange::Resolution(&resolution))?;
                *current = resolution;
            }
            Settings::SliderBank(bank) => {
                if bank.resolution.text == resolution.text {
                    return Ok(false);
                }
                let before = Shape::new(bank.min, bank.max, Some(&bank.resolution));
                let after = Shape::new(bank.min, bank.max, Some(&resolution));
                self.check_presets(|raw| bank_preset(raw, bank.sliders.len(), before, after))?;
                for (index, member) in bank.sliders.iter_mut().enumerate() {
                    let next = after.value(member.value)?;
                    self.set_value(
                        &format!("_{index}"),
                        &mut member.value,
                        next,
                        ShapeChange::Resolution(&resolution),
                    )?;
                }
                bank.resolution = resolution;
            }
            _ => return Err(INVALID),
        }
        Ok(true)
    }

    fn set_value(
        &mut self,
        suffix: &str,
        value: &mut f64,
        next: f64,
        change: ShapeChange<'_>,
    ) -> Result<(), EditError> {
        let changed_value = *value != next;
        if let Some(index) = self.bindings.resolve(self.name, suffix, true)? {
            let parameter = &mut self.parameters[index];
            if parameter.automation.enabled || !parameter.automation.points.is_empty() {
                return Err(EditError::BsbDesignConflict);
            }
            match change {
                ShapeChange::Range(shape) => {
                    parameter.set_control_bounds(shape.min, shape.max, next)
                }
                ShapeChange::Resolution(resolution) => parameter
                    .set_control_resolution(resolution.clone(), changed_value.then_some(next)),
            }
        }
        self.changed_value |= replace(value, next);
        Ok(())
    }

    fn check_presets(&self, accepts: impl Fn(&str) -> bool) -> Result<(), EditError> {
        if self
            .presets
            .as_ref()
            .is_none_or(|preset| presets_accept(preset, self.name, &accepts))
        {
            Ok(())
        } else {
            Err(EditError::BsbDesignConflict)
        }
    }

    fn set_automation(
        &mut self,
        settings: &Settings,
        current: &mut bool,
        enabled: bool,
    ) -> Result<bool, EditError> {
        let name = binding_name(self.name);
        let scalar = |min, max, value, resolution| Control {
            name: name.to_owned(),
            min,
            max,
            value,
            resolution,
        };
        use Settings::*;
        let unit = Resolution::unit();
        let controls: Vec<(String, Control<'_>)> = match settings {
            Number { min, max, value }
            | Dial {
                min,
                max,
                value,
                style: super::Dial::Knob { .. },
                ..
            } => {
                vec![(String::new(), scalar(*min, *max, *value, None))]
            }
            Dial {
                min,
                max,
                value,
                style: super::Dial::Slider { resolution, .. },
                ..
            } => {
                vec![(String::new(), scalar(*min, *max, *value, Some(resolution)))]
            }
            Check { selected, .. } => {
                vec![(
                    String::new(),
                    scalar(0.0, 1.0, f64::from(*selected), Some(&unit)),
                )]
            }
            Dropdown(dropdown) => vec![(
                String::new(),
                scalar(
                    0.0,
                    dropdown.items.len().saturating_sub(1) as f64,
                    dropdown.selected as f64,
                    Some(&unit),
                ),
            )],
            SliderBank(bank) => bank
                .controls(name)
                .enumerate()
                .map(|(index, control)| (format!("_{index}"), control))
                .collect(),
            XyController(xy) => {
                let [x, y] = xy.controls(name);
                vec![("X".into(), x), ("Y".into(), y)]
            }
            _ => return Err(INVALID),
        };
        if *current == enabled {
            return Ok(false);
        }
        let mut missing = Vec::new();
        for (suffix, control) in controls {
            if let Some(index) = self.bindings.resolve(self.name, &suffix, true)? {
                let parameter = &self.parameters[index];
                if !enabled && parameter.automation.enabled {
                    return Err(EditError::BsbAutomation);
                }
                // XML reload synchronizes by the trimmed name. It would
                // create a second binding beside an existing raw-name one.
                if enabled && !name.is_empty() && parameter.name != control.name {
                    return Err(EditError::AmbiguousBsbBinding);
                }
            } else if enabled && !name.is_empty() {
                missing.push(control);
            }
        }
        if !missing.is_empty() {
            // IDs are independent from widget names and reused bindings.
            let mut ids: HashSet<String> = self
                .parameters
                .iter()
                .map(|parameter| parameter.id.clone())
                .collect();
            let mut next = self.parameters.len();
            for Control {
                name,
                min,
                max,
                value,
                resolution,
            } in missing
            {
                let id = loop {
                    let candidate = format!("bsb-design-parameter-{next}");
                    next += 1;
                    if ids.insert(candidate.clone()) {
                        break candidate;
                    }
                };
                self.parameters.push(Parameter::from_control(
                    id,
                    name,
                    min,
                    max,
                    value,
                    resolution.cloned().unwrap_or_default(),
                ));
            }
        }
        *current = enabled;
        Ok(true)
    }
}

#[derive(Clone, Copy)]
struct Shape<'a> {
    min: f64,
    max: f64,
    resolution: Option<&'a Resolution>,
}

impl<'a> Shape<'a> {
    fn new(min: f64, max: f64, resolution: Option<&'a Resolution>) -> Self {
        Self {
            min,
            max,
            resolution,
        }
    }

    fn bounds(self) -> (f64, f64) {
        (self.min, self.max)
    }

    fn value(self, value: f64) -> Result<f64, EditError> {
        if !(self.min..=self.max).contains(&value) {
            return Err(INVALID);
        }
        match self.resolution {
            Some(resolution) => slider(value, self.min, self.max, resolution).map_err(|_| INVALID),
            None => Ok(value),
        }
    }

    fn rescale(self, value: f64, before: Shape<'_>) -> Result<f64, EditError> {
        let value = if before.min == before.max || value == before.min {
            self.min
        } else if value == before.max {
            self.max
        } else {
            let old_span = before.max - before.min;
            if !old_span.is_finite() {
                return Err(INVALID);
            }
            let proportion = (value - before.min) / old_span;
            self.min + proportion * (self.max - self.min)
        };
        self.value(value)
    }
}

enum ShapeChange<'a> {
    Range(Shape<'a>),
    Resolution(&'a Resolution),
}

fn validate_range(min: f64, max: f64) -> Result<(), EditError> {
    if min < max && (max - min).is_finite() {
        Ok(())
    } else {
        Err(INVALID)
    }
}

fn presets_accept(preset: &Preset, name: &str, accepts: &impl Fn(&str) -> bool) -> bool {
    match preset {
        Preset::Value { settings, .. } => settings
            .iter()
            .all(|(key, raw)| key != name || accepts(raw)),
        Preset::Group { children, .. } => children
            .iter()
            .all(|preset| presets_accept(preset, name, accepts)),
    }
}

fn bank_preset(raw: &str, count: usize, before: Shape<'_>, after: Shape<'_>) -> bool {
    raw.split(':')
        .enumerate()
        .all(|(index, value)| index < count && absolute_preset(value, before, after))
}

fn absolute_preset(raw: &str, before: Shape<'_>, after: Shape<'_>) -> bool {
    binding_name(raw)
        .parse::<f64>()
        .ok()
        .and_then(|value| Some((before.value(value).ok()?, after.value(value).ok()?)))
        .is_some_and(|(before, after)| before == after)
}

fn relative_value(raw: &str) -> bool {
    binding_name(raw)
        .parse::<f64>()
        .is_ok_and(|value| (0.0..=1.0).contains(&value))
}
