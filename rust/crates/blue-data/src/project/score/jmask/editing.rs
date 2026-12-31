//! Typed editor data for authored JMask parameters.
use super::JMask;
pub use super::{
    generators::JMaskGenerator,
    modifiers::{JMaskAccumulator, JMaskMask, JMaskQuantizer},
    probability::{JMaskDistribution, JMaskProbability},
    tables::{JMaskTable, JMaskTablePoint},
};
use crate::project::{
    EditError,
    operation::{named, named_list, string_enum},
    valid_text,
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JMaskGenerationMode {
    Legacy,
    Current,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JMaskParameter {
    pub name: String,
    pub visible: bool,
    #[serde(deserialize_with = "named")]
    pub generator: JMaskGenerator,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "named_modifier"
    )]
    pub mask: Option<Box<JMaskMask>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "named_modifier"
    )]
    pub quantizer: Option<Box<JMaskQuantizer>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "named_modifier"
    )]
    pub accumulator: Option<Box<JMaskAccumulator>>,
}

// A missing modifier uses defaults. Explicit nulls and positional values are invalid.
fn named_modifier<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    named(d).map(Some)
}

impl Default for JMaskParameter {
    fn default() -> Self {
        Self {
            name: String::new(),
            visible: true,
            generator: JMaskGenerator::Constant { value: 1. },
            mask: None,
            quantizer: None,
            accumulator: None,
        }
    }
}

impl JMaskParameter {
    pub fn change_generator(&mut self, generator: JMaskGenerator) {
        if !generator.supports_mask() {
            self.mask = None;
        }
        if !generator.supports_quantizer() {
            self.quantizer = None;
        }
        self.generator = generator;
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskContent {
    pub seed_used: bool,
    /// Exact signed 64-bit decimal text, including values above JS safe integers.
    pub seed: String,
    #[serde(deserialize_with = "string_enum")]
    pub generation_mode: JMaskGenerationMode,
    #[serde(deserialize_with = "named_list")]
    pub parameters: Vec<JMaskParameter>,
}

impl JMask {
    pub(in crate::project::score) fn authored() -> Self {
        Self {
            seed: 0,
            seed_used: false,
            mode: 2,
            fields: Self::default_parameters(),
        }
    }

    pub(in crate::project::score) fn editor_content(&self) -> JMaskContent {
        JMaskContent {
            seed_used: self.seed_used,
            seed: self.seed.to_string(),
            generation_mode: if self.mode == 1 {
                JMaskGenerationMode::Legacy
            } else {
                JMaskGenerationMode::Current
            },
            parameters: self.fields.clone(),
        }
    }

    pub(in crate::project::score) fn prepare_editor_content(
        content: &JMaskContent,
        previous: &JMaskContent,
    ) -> Result<Self, EditError> {
        let seed = content
            .seed
            .trim()
            .parse::<i64>()
            .ok()
            .ok_or(EditError::InvalidJMaskSeed)?;
        if content.parameters.len() < 3 {
            return Err(EditError::InvalidJMaskParameters);
        }
        // A hidden optional generator can shift when an earlier parameter is
        // removed. Match it once without relaxing the reserved p1-p3 rules.
        let mut ranges = std::collections::HashMap::new();
        for field in previous.parameters.iter().skip(3) {
            if let JMaskGenerator::Random { min, max } = field.generator {
                *ranges
                    .entry((min.to_bits(), max.to_bits()))
                    .or_insert(0usize) += 1;
            }
        }
        let fields = content
            .parameters
            .iter()
            .enumerate()
            .map(|(index, field)| {
                if !valid_text(&field.name) {
                    return Err(EditError::InvalidProjectText);
                }
                let untouched = match field.generator {
                    JMaskGenerator::Random { min, max } if index >= 3 => ranges
                        .get_mut(&(min.to_bits(), max.to_bits()))
                        .is_some_and(|count| {
                            if *count == 0 {
                                return false;
                            }
                            *count -= 1;
                            true
                        }),
                    _ => previous
                        .parameters
                        .get(index)
                        .is_some_and(|old| old.generator == field.generator),
                };
                let compatible = match field.generator {
                    JMaskGenerator::Constant { value } => index != 1 || value > 0. || untouched,
                    JMaskGenerator::Random { min, max } => {
                        untouched
                            || (min <= max && (max - min).is_finite() && (index != 1 || min > 0.))
                    }
                    _ => true,
                };
                if !compatible
                    || !field.generator.validate()
                    || field
                        .mask
                        .as_ref()
                        .is_some_and(|v| !field.generator.supports_mask() || v.validate().is_err())
                    || field.quantizer.as_ref().is_some_and(|v| {
                        !field.generator.supports_quantizer() || v.validate().is_err()
                    })
                    || field
                        .accumulator
                        .as_ref()
                        .is_some_and(|v| v.validate().is_err())
                {
                    return Err(EditError::InvalidJMaskGenerator);
                }
                let mut result = field.clone();
                if result
                    .mask
                    .as_deref()
                    .is_some_and(|v| v == &JMaskMask::default())
                {
                    result.mask = None;
                }
                if result
                    .quantizer
                    .as_deref()
                    .is_some_and(|v| v == &JMaskQuantizer::default())
                {
                    result.quantizer = None;
                }
                if result
                    .accumulator
                    .as_deref()
                    .is_some_and(|v| v == &JMaskAccumulator::default())
                {
                    result.accumulator = None;
                }
                Ok(result)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            seed_used: content.seed_used,
            seed,
            mode: match content.generation_mode {
                JMaskGenerationMode::Legacy => 1,
                JMaskGenerationMode::Current => 2,
            },
            fields,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_hidden_legacy_range_can_move_but_not_multiply() {
        let mut before = JMask::authored().editor_content();
        before.parameters.truncate(3);
        let legacy = JMaskParameter {
            name: "legacy".into(),
            visible: false,
            generator: JMaskGenerator::Random { min: 10., max: 0. },
            ..JMaskParameter::default()
        };
        before.parameters.push(before.parameters[0].clone());
        before.parameters.push(legacy.clone());
        let mut edited = before.clone();
        edited.parameters.remove(3);
        assert!(JMask::prepare_editor_content(&edited, &before).is_ok());
        edited.parameters.push(legacy);
        assert!(JMask::prepare_editor_content(&edited, &before).is_err());
    }
}
