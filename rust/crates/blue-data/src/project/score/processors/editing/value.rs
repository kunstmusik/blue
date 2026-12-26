//! Typed editor values preserve the exact text of Equals and both
//! historical tuning representations.
use super::super::{Mapping, Op, Processor, Tuning};
use crate::project::{MidiInputScale, operation::named, valid_text};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum NoteProcessorTuning {
    Embedded {
        #[serde(deserialize_with = "named")]
        scale: MidiInputScale,
    },
    External {
        filename: String,
        base_frequency: Option<f64>,
    },
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum NoteProcessor {
    Add {
        field: u32,
        value: f64,
    },
    Multiply {
        field: u32,
        value: f64,
    },
    Equals {
        field: u32,
        value: String,
    },
    Inversion {
        field: u32,
        value: f64,
    },
    PitchAdd {
        field: u32,
        value: i32,
    },
    PitchInversion {
        field: u32,
        value: f64,
    },
    Switch {
        first: u32,
        second: u32,
    },
    Tuning {
        field: u32,
        #[serde(deserialize_with = "named")]
        tuning: NoteProcessorTuning,
    },
    #[serde(deserialize_with = "super::super::super::object_properties::empty_edit")]
    Retrograde,
    Rotate {
        index: i32,
    },
    SubList {
        /// Old projects can select from before the first note. New edits
        /// require a positive one-based index.
        start: i32,
        end: u32,
    },
    Python {
        code: String,
    },
    RandomAdd {
        field: u32,
        min: f64,
        max: f64,
        seed: String,
        seed_used: bool,
    },
    RandomMultiply {
        field: u32,
        min: f64,
        max: f64,
        seed: String,
        seed_used: bool,
    },
    LineAdd {
        field: u32,
        line: String,
    },
    LineMultiply {
        field: u32,
        line: String,
    },
    TimeWarp {
        line: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteProcessorKind {
    Add,
    Multiply,
    Equals,
    Inversion,
    PitchAdd,
    PitchInversion,
    Switch,
    Tuning,
    Retrograde,
    Rotate,
    SubList,
    Python,
    RandomAdd,
    RandomMultiply,
    LineAdd,
    LineMultiply,
    TimeWarp,
}

impl NoteProcessorKind {
    pub const ALL: [Self; 17] = [
        Self::Add,
        Self::PitchAdd,
        Self::Multiply,
        Self::RandomAdd,
        Self::RandomMultiply,
        Self::SubList,
        Self::Rotate,
        Self::Retrograde,
        Self::Inversion,
        Self::PitchInversion,
        Self::Equals,
        Self::Switch,
        Self::TimeWarp,
        Self::LineAdd,
        Self::LineMultiply,
        Self::Tuning,
        Self::Python,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "AddProcessor",
            Self::Multiply => "MultiplyProcessor",
            Self::Equals => "EqualsProcessor",
            Self::Inversion => "InversionProcessor",
            Self::PitchAdd => "PchAddProcessor",
            Self::PitchInversion => "PchInversionProcessor",
            Self::Switch => "SwitchProcessor",
            Self::Tuning => "TuningProcessor",
            Self::Retrograde => "RetrogradeProcessor",
            Self::Rotate => "RotateProcessor",
            Self::SubList => "SubListProcessor",
            Self::Python => "PythonProcessor",
            Self::RandomAdd => "RandomAddProcessor",
            Self::RandomMultiply => "RandomMultiplyProcessor",
            Self::LineAdd => "LineAddProcessor",
            Self::LineMultiply => "LineMultiplyProcessor",
            Self::TimeWarp => "TimeWarpProcessor",
        }
    }

    pub fn authored(self) -> NoteProcessor {
        use NoteProcessor as P;
        match self {
            Self::Add => P::Add {
                field: 4,
                value: 0.,
            },
            Self::Multiply => P::Multiply {
                field: 4,
                value: 1.,
            },
            Self::Equals => P::Equals {
                field: 4,
                value: "2.0".into(),
            },
            Self::Inversion => P::Inversion {
                field: 4,
                value: 10.,
            },
            Self::PitchAdd => P::PitchAdd { field: 4, value: 0 },
            Self::PitchInversion => P::PitchInversion {
                field: 4,
                value: 8.,
            },
            Self::Switch => P::Switch {
                first: 4,
                second: 5,
            },
            Self::Tuning => P::Tuning {
                field: 4,
                tuning: NoteProcessorTuning::Embedded {
                    scale: Tuning::default_scale().into(),
                },
            },
            Self::Retrograde => P::Retrograde,
            Self::Rotate => P::Rotate { index: 1 },
            Self::SubList => P::SubList { start: 1, end: 2 },
            Self::Python => P::Python {
                code: concat!(
                    "# Example: shorten each note to 95 percent of its duration.\n",
                    "# for note in noteList:\n",
                    "#     duration = float(note.getPField(3))\n",
                    "#     note.setPField(str(duration * 0.95), 3)\n",
                )
                .into(),
            },
            Self::RandomAdd => P::RandomAdd {
                field: 4,
                min: 0.,
                max: 1.,
                seed: "0".into(),
                seed_used: false,
            },
            Self::RandomMultiply => P::RandomMultiply {
                field: 4,
                min: 0.,
                max: 1.,
                seed: "0".into(),
                seed_used: false,
            },
            Self::LineAdd => P::LineAdd {
                field: 4,
                line: "0 0".into(),
            },
            Self::LineMultiply => P::LineMultiply {
                field: 4,
                line: "0 1".into(),
            },
            Self::TimeWarp => P::TimeWarp {
                line: "0 60".into(),
            },
        }
    }
}

impl NoteProcessor {
    /// Parse the signed decimal seed using the same whitespace rule as Electron.
    pub fn parse_seed(text: &str) -> Option<i64> {
        text.trim_matches(crate::project::format::is_ecmascript_whitespace)
            .parse()
            .ok()
    }

    pub fn kind(&self) -> NoteProcessorKind {
        use NoteProcessorKind as K;
        match self {
            Self::Add { .. } => K::Add,
            Self::Multiply { .. } => K::Multiply,
            Self::Equals { .. } => K::Equals,
            Self::Inversion { .. } => K::Inversion,
            Self::PitchAdd { .. } => K::PitchAdd,
            Self::PitchInversion { .. } => K::PitchInversion,
            Self::Switch { .. } => K::Switch,
            Self::Tuning { .. } => K::Tuning,
            Self::Retrograde => K::Retrograde,
            Self::Rotate { .. } => K::Rotate,
            Self::SubList { .. } => K::SubList,
            Self::Python { .. } => K::Python,
            Self::RandomAdd { .. } => K::RandomAdd,
            Self::RandomMultiply { .. } => K::RandomMultiply,
            Self::LineAdd { .. } => K::LineAdd,
            Self::LineMultiply { .. } => K::LineMultiply,
            Self::TimeWarp { .. } => K::TimeWarp,
        }
    }

    pub(super) fn snapshot(processor: &Processor) -> Self {
        match processor {
            Processor::Field { field, op } => {
                let field = *field as u32;
                match op {
                    Op::Add(value) => Self::Add {
                        field,
                        value: *value,
                    },
                    Op::Multiply(value) => Self::Multiply {
                        field,
                        value: *value,
                    },
                    Op::Equals(value) => Self::Equals {
                        field,
                        value: value.clone(),
                    },
                    Op::Invert(value) => Self::Inversion {
                        field,
                        value: *value,
                    },
                    Op::PitchAdd(value) => Self::PitchAdd {
                        field,
                        value: *value as i32,
                    },
                    Op::PitchInvert(value) => Self::PitchInversion {
                        field,
                        value: *value,
                    },
                    Op::Random {
                        min,
                        max,
                        seed,
                        seed_used,
                        multiply,
                    } => {
                        let seed = seed.to_string();
                        if *multiply {
                            Self::RandomMultiply {
                                field,
                                min: *min,
                                max: *max,
                                seed,
                                seed_used: *seed_used,
                            }
                        } else {
                            Self::RandomAdd {
                                field,
                                min: *min,
                                max: *max,
                                seed,
                                seed_used: *seed_used,
                            }
                        }
                    }
                    Op::Line { mapping, multiply } => {
                        let line = mapping.text().into();
                        if *multiply {
                            Self::LineMultiply { field, line }
                        } else {
                            Self::LineAdd { field, line }
                        }
                    }
                }
            }
            Processor::Python(code) => Self::Python { code: code.clone() },
            Processor::TimeWarp(mapping) => Self::TimeWarp {
                line: mapping.text().into(),
            },
            Processor::Switch(first, second) => Self::Switch {
                first: *first as u32,
                second: *second as u32,
            },
            Processor::Tune(field, tuning) => Self::Tuning {
                field: *field as u32,
                tuning: match tuning {
                    Tuning::Embedded(scale) => NoteProcessorTuning::Embedded {
                        scale: scale.clone().into(),
                    },
                    Tuning::External { filename, base } => NoteProcessorTuning::External {
                        filename: filename.clone(),
                        base_frequency: *base,
                    },
                },
            },
            Processor::Retrograde => Self::Retrograde,
            Processor::Rotate(index) => Self::Rotate {
                index: *index as i32,
            },
            Processor::SubList(start, end) => Self::SubList {
                start: *start,
                end: *end as u32,
            },
        }
    }

    pub(super) fn requires_retention(&self) -> bool {
        match self {
            Self::SubList { start, end } => *start < 1 || i64::from(*start) > i64::from(*end),
            Self::Equals { value, .. } => !value.trim().parse::<f64>().is_ok_and(f64::is_finite),
            _ => false,
        }
    }

    pub(super) fn prepare(&self, retained: bool) -> Option<Processor> {
        let index = |value: u32, min: u32| {
            (min..=i32::MAX as u32)
                .contains(&value)
                .then_some(value as usize)
        };
        let number = |value: f64| value.is_finite().then_some(value);
        let positive = |value: f64| value.is_finite() && value > 0.;
        let field_op = |field, op| {
            Some(Processor::Field {
                field: index(field, 1)?,
                op,
            })
        };
        match self {
            Self::Add { field, value } => field_op(*field, Op::Add(number(*value)?)),
            Self::Multiply { field, value } => field_op(*field, Op::Multiply(number(*value)?)),
            Self::Equals { field, value }
                if valid_text(value) && (retained || !self.requires_retention()) =>
            {
                field_op(*field, Op::Equals(value.clone()))
            }
            Self::Inversion { field, value } => field_op(*field, Op::Invert(number(*value)?)),
            Self::PitchAdd { field, value } => field_op(*field, Op::PitchAdd(i64::from(*value))),
            Self::PitchInversion { field, value } => {
                field_op(*field, Op::PitchInvert(number(*value)?))
            }
            Self::Switch { first, second } => {
                Some(Processor::Switch(index(*first, 1)?, index(*second, 1)?))
            }
            Self::Tuning { field, tuning } => {
                let tuning = match tuning {
                    NoteProcessorTuning::Embedded { scale }
                        if valid_text(&scale.name)
                            && positive(scale.base_frequency)
                            && positive(scale.octave)
                            && !scale.ratios.is_empty()
                            && scale.ratios.iter().copied().all(positive) =>
                    {
                        Tuning::Embedded(scale.clone().into())
                    }
                    NoteProcessorTuning::External {
                        filename,
                        base_frequency,
                    } if !filename.trim().is_empty()
                        && valid_text(filename)
                        && base_frequency.is_none_or(positive) =>
                    {
                        Tuning::External {
                            filename: filename.clone(),
                            base: *base_frequency,
                        }
                    }
                    _ => return None,
                };
                Some(Processor::Tune(index(*field, 4)?, tuning))
            }
            Self::Retrograde => Some(Processor::Retrograde),
            Self::Rotate { index } => Some(Processor::Rotate(i64::from(*index))),
            Self::SubList { start, end } if retained || !self.requires_retention() => {
                Some(Processor::SubList(*start, index(*end, 1)?))
            }
            Self::Python { code } if valid_text(code) => Some(Processor::Python(code.clone())),
            Self::RandomAdd {
                field,
                min,
                max,
                seed,
                seed_used,
            }
            | Self::RandomMultiply {
                field,
                min,
                max,
                seed,
                seed_used,
            } if min <= max => field_op(
                *field,
                Op::Random {
                    min: number(*min)?,
                    max: number(*max)?,
                    seed: Self::parse_seed(seed)?,
                    seed_used: *seed_used,
                    multiply: matches!(self, Self::RandomMultiply { .. }),
                },
            ),
            Self::LineAdd { field, line } | Self::LineMultiply { field, line }
                if valid_text(line) =>
            {
                field_op(
                    *field,
                    Op::Line {
                        mapping: Mapping::parse(line, false)?,
                        multiply: matches!(self, Self::LineMultiply { .. }),
                    },
                )
            }
            Self::TimeWarp { line } if valid_text(line) => {
                Some(Processor::TimeWarp(Mapping::parse(line, true)?))
            }
            _ => None,
        }
    }
}
