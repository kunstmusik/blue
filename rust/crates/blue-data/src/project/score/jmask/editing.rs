//! Typed editor data for the two portable JMask generator families.
use super::{Generator, JMask, MAX_SAFE_INTEGER, Parameter};
use crate::project::{
    EditError,
    operation::{named, named_list, string_enum},
    valid_text,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JMaskGenerationMode {
    Legacy,
    Current,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum JMaskGenerator {
    Constant { value: f64 },
    Random { min: f64, max: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JMaskParameter {
    pub name: String,
    pub visible: bool,
    #[serde(deserialize_with = "named")]
    pub generator: JMaskGenerator,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JMaskContent {
    pub seed_used: bool,
    /// Decimal integer text. The supported model range is ±(2^53 - 1).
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
            parameters: self
                .fields
                .iter()
                .map(|field| {
                    let generator = match field.generator {
                        Generator::Constant(value) => JMaskGenerator::Constant { value },
                        Generator::Random(min, max) => JMaskGenerator::Random { min, max },
                    };
                    JMaskParameter {
                        name: field.name.clone(),
                        visible: field.visible,
                        generator,
                    }
                })
                .collect(),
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
            .filter(|seed| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(seed))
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
                let generator = match field.generator {
                    JMaskGenerator::Constant { value }
                        if value.is_finite() && (index != 1 || value > 0. || untouched) =>
                    {
                        Generator::Constant(value)
                    }
                    JMaskGenerator::Random { min, max }
                        if min.is_finite()
                            && max.is_finite()
                            && (untouched
                                || (min <= max
                                    && (max - min).is_finite()
                                    && (index != 1 || min > 0.))) =>
                    {
                        Generator::Random(min, max)
                    }
                    _ => return Err(EditError::InvalidJMaskGenerator),
                };
                Ok(Parameter {
                    name: field.name.clone(),
                    visible: field.visible,
                    generator,
                })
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
