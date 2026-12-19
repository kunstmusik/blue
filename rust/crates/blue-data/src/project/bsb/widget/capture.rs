//! Encode named widget values in the formats consumed by preset recall.
use super::{
    Dial, Settings, Widget, number,
    performance::{Bindings, bounded, validate_points},
};
use crate::project::{EditError, mixer::Parameter, xml::valid_text};
use std::collections::HashSet;

pub(in crate::project::bsb) struct Capture<'a> {
    /// Synchronization retains existing settings for any name still present.
    pub names: HashSet<&'a str>,
    pub values: Vec<(String, String)>,
}

impl Widget {
    pub(in crate::project::bsb) fn capture_preset(
        &self,
        parameters: &[Parameter],
    ) -> Result<Capture<'_>, EditError> {
        let mut capture = Capture {
            names: HashSet::new(),
            values: Vec::new(),
        };
        let mut seen = HashSet::new();
        let bindings = Bindings::new(self, parameters);
        if let Settings::Group { children, .. } = &self.settings {
            for widget in children {
                widget.capture(&mut capture, &mut seen, &bindings)?;
            }
        }
        capture
            .values
            .sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
        Ok(capture)
    }

    fn capture<'a>(
        &'a self,
        capture: &mut Capture<'a>,
        seen: &mut HashSet<&'a str>,
        bindings: &Bindings,
    ) -> Result<(), EditError> {
        let key = self.meta.name.as_str();
        if !key.is_empty() {
            capture.names.insert(key);
        }
        if let Settings::Group { children, .. } = &self.settings {
            for widget in children {
                widget.capture(capture, seen, bindings)?;
            }
            return Ok(());
        }
        if key.is_empty() || matches!(self.settings, Settings::Label(..)) {
            return Ok(());
        }
        if !seen.insert(key) {
            return Err(EditError::AmbiguousBsbBinding);
        }
        if let Some(value) = self.settings.preset_value(key, bindings)? {
            if !valid_text(key) || !valid_text(&value) {
                return Err(EditError::InvalidBsbPreset);
            }
            capture.values.push((key.to_owned(), value));
        }
        Ok(())
    }
}

impl Settings {
    fn preset_value(&self, key: &str, bindings: &Bindings) -> Result<Option<String>, EditError> {
        let value = match self {
            Self::Number { min, max, value }
            | Self::Dial {
                min, max, value, ..
            } => {
                bindings.resolve(key, "", true)?;
                bounded(*value, *min, *max).map_err(|_| EditError::InvalidBsbPreset)?;
                // Preserve the exact in-memory value even past Electron's ten
                // digits of fractional precision for knobs and number fields.
                let value = number(*value);
                if matches!(
                    self,
                    Self::Dial {
                        style: Dial::Knob { .. },
                        ..
                    }
                ) {
                    format!("ver2:{value}")
                } else {
                    value
                }
            }
            Self::Check { selected, .. } => {
                bindings.resolve(key, "", true)?;
                selected.to_string()
            }
            Self::Dropdown(dropdown) => {
                bindings.resolve(key, "", true)?;
                match dropdown.items.get(dropdown.selected) {
                    Some(item) => format!("id:{}", item.id),
                    None if dropdown.items.is_empty() && dropdown.selected == 0 => {
                        String::from("0")
                    }
                    None => return Err(EditError::InvalidBsbPreset),
                }
            }
            Self::File { path, .. } | Self::Text(path, _) => {
                bindings.resolve(key, "", false)?;
                path.clone()
            }
            Self::SliderBank(bank) => {
                let mut values = Vec::with_capacity(bank.sliders.len());
                for (index, slider) in bank.sliders.iter().enumerate() {
                    bindings.resolve(key, &format!("_{index}"), true)?;
                    values.push(number(slider.value));
                }
                values.join(":")
            }
            Self::XyController(xy) => {
                bindings.resolve(key, "X", true)?;
                bindings.resolve(key, "Y", true)?;
                for axis in [&xy.x, &xy.y] {
                    bounded(axis.value, axis.min, axis.max)
                        .map_err(|_| EditError::InvalidBsbPreset)?;
                }
                format!("ver2:{}:{}", number(xy.x.value), number(xy.y.value))
            }
            Self::Lines(lines) => {
                let mut encoded = vec![String::from("version=2")];
                for line in &lines.lines {
                    if line.name.is_empty() || line.name.contains(':') || line.name.contains("@_@")
                    {
                        return Err(EditError::InvalidBsbPreset);
                    }
                    bindings.resolve(key, &format!("_{}", line.name), false)?;
                    validate_points(line, &line.points, lines.x_max, lines.relative, true)
                        .map_err(|_| EditError::InvalidBsbPreset)?;
                    let mut fields = vec![line.name.clone()];
                    for &(x, y) in &line.points {
                        fields.push(number(x));
                        fields.push(number(y));
                    }
                    encoded.push(fields.join(":"));
                }
                encoded.join("@_@")
            }
            Self::Channel(_) | Self::Group { .. } | Self::Label(..) => return Ok(None),
        };
        Ok(Some(value))
    }
}
