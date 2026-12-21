use super::*;
use blue_data::project::NoteProcessorTuning;
use gpui_kit::component::input::{Textarea, TextareaState};

#[derive(Clone, Copy)]
enum Field {
    Pfield,
    First,
    Second,
    Value,
    Index,
    Start,
    End,
    ScaleName,
    Filename,
    BaseFrequency,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Pfield => "P-field",
            Self::First => "P-field 1",
            Self::Second => "P-field 2",
            Self::Value => "Value",
            Self::Index => "Note index",
            Self::Start => "Start",
            Self::End => "End",
            Self::ScaleName => "Scale name",
            Self::Filename => "Scala filename",
            Self::BaseFrequency => "Base frequency",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Pfield => "processor-pfield",
            Self::First => "processor-first",
            Self::Second => "processor-second",
            Self::Value => "processor-value",
            Self::Index => "processor-index",
            Self::Start => "processor-start",
            Self::End => "processor-end",
            Self::ScaleName => "processor-scale-name",
            Self::Filename => "processor-filename",
            Self::BaseFrequency => "processor-base-frequency",
        }
    }

    fn write(self, note: &mut NoteProcessor, text: &str) -> Result<(), String> {
        use NoteProcessor::*;
        let invalid = || format!("Enter a valid number for {}.", self.name());
        let unsigned = || text.trim().parse::<u32>().map_err(|_| invalid());
        let signed = || text.trim().parse::<i32>().map_err(|_| invalid());
        let decimal = || {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(invalid)
        };
        match (self, note) {
            (
                Self::Pfield,
                Add { field, .. }
                | Multiply { field, .. }
                | Equals { field, .. }
                | Inversion { field, .. }
                | PitchAdd { field, .. }
                | PitchInversion { field, .. }
                | Tuning { field, .. },
            ) => *field = unsigned()?,
            (
                Self::Value,
                Add { value, .. }
                | Multiply { value, .. }
                | Inversion { value, .. }
                | PitchInversion { value, .. },
            ) => *value = decimal()?,
            (Self::Value, Equals { value, .. }) => *value = text.into(),
            (Self::Value, PitchAdd { value, .. }) => *value = signed()?,
            (Self::First, Switch { first, .. }) => *first = unsigned()?,
            (Self::Second, Switch { second, .. }) => *second = unsigned()?,
            (Self::Index, Rotate { index }) => *index = signed()?,
            (Self::Start, SubList { start, .. }) => *start = unsigned()?,
            (Self::End, SubList { end, .. }) => *end = unsigned()?,
            (
                Self::Filename,
                Tuning {
                    tuning: NoteProcessorTuning::External { filename, .. },
                    ..
                },
            ) => *filename = text.into(),
            (
                Self::BaseFrequency,
                Tuning {
                    tuning: NoteProcessorTuning::External { base_frequency, .. },
                    ..
                },
            ) => {
                *base_frequency = if text.trim().is_empty() {
                    None
                } else {
                    Some(decimal()?)
                };
            }
            (
                Self::BaseFrequency,
                Tuning {
                    tuning: NoteProcessorTuning::Embedded { scale },
                    ..
                },
            ) => scale.base_frequency = decimal()?,
            (
                Self::ScaleName,
                Tuning {
                    tuning: NoteProcessorTuning::Embedded { scale },
                    ..
                },
            ) => scale.name = text.into(),
            _ => return Err("The selected processor field changed.".into()),
        }
        Ok(())
    }
}

struct BufferedField {
    key: Field,
    clean: String,
    input: Entity<TextareaState>,
}

struct Code {
    clean: String,
    input: Entity<TextareaState>,
}

pub(super) struct Row {
    pub(super) id: usize,
    pub(super) original: NoteProcessor,
    fields: Vec<BufferedField>,
    code: Option<Code>,
}

impl Row {
    pub(super) fn new(
        id: usize,
        original: NoteProcessor,
        window: &mut Window,
        cx: &mut Context<Draft>,
    ) -> Self {
        use NoteProcessor::*;
        let number_fields = |field: u32, value: f64| {
            vec![
                (Field::Pfield, field.to_string()),
                (Field::Value, value.to_string()),
            ]
        };
        let fields = match &original {
            Add { field, value }
            | Multiply { field, value }
            | Inversion { field, value }
            | PitchInversion { field, value } => number_fields(*field, *value),
            Equals { field, value } => vec![
                (Field::Pfield, field.to_string()),
                (Field::Value, value.clone()),
            ],
            PitchAdd { field, value } => vec![
                (Field::Pfield, field.to_string()),
                (Field::Value, value.to_string()),
            ],
            Switch { first, second } => vec![
                (Field::First, first.to_string()),
                (Field::Second, second.to_string()),
            ],
            Rotate { index } => vec![(Field::Index, index.to_string())],
            SubList { start, end } => vec![
                (Field::Start, start.to_string()),
                (Field::End, end.to_string()),
            ],
            Tuning { field, tuning } => {
                let mut fields = vec![(Field::Pfield, field.to_string())];
                match tuning {
                    NoteProcessorTuning::Embedded { scale } => fields.extend([
                        (Field::ScaleName, scale.name.clone()),
                        (Field::BaseFrequency, scale.base_frequency.to_string()),
                    ]),
                    NoteProcessorTuning::External {
                        filename,
                        base_frequency,
                    } => fields.extend([
                        (Field::Filename, filename.clone()),
                        (
                            Field::BaseFrequency,
                            base_frequency.map_or_else(String::new, |value| value.to_string()),
                        ),
                    ]),
                }
                fields
            }
            Retrograde | Python { .. } => vec![],
        };
        let inputs = fields
            .into_iter()
            .map(|(key, text)| {
                let input = cx.new(|cx| {
                    // Preserve whitespace on load and paste so validation sees the authored value.
                    TextareaState::new(window, cx)
                        .rows(1)
                        .soft_wrap(false)
                        .submit_on_enter(true)
                        .default_value(text.clone())
                });
                let clean = text;
                BufferedField { key, clean, input }
            })
            .collect();
        let code = if let Python { code } = &original {
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(5)
                    .soft_wrap(false)
                    .default_value(code.clone())
            });
            let clean = input.read(cx).text().to_string();
            Some(Code { clean, input })
        } else {
            None
        };
        Self {
            id,
            original,
            fields: inputs,
            code,
        }
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.fields
            .iter()
            .any(|field| field.input.read(cx).is_composing())
            || self
                .code
                .as_ref()
                .is_some_and(|field| field.input.read(cx).is_composing())
    }

    pub(super) fn value(&self, cx: &App) -> Result<NoteProcessor, String> {
        let mut note = self.original.clone();
        for field in &self.fields {
            let text = field.input.read(cx).text();
            if text != field.clean.as_str() {
                field.key.write(&mut note, &text.to_string())?;
            }
        }
        if let (NoteProcessor::Python { code }, Some(field)) = (&mut note, &self.code) {
            let text = field.input.read(cx).text();
            if text != field.clean.as_str() {
                *code = text.to_string();
            }
        }
        Ok(note)
    }

    pub(super) fn render(&self) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(unit(4.))
            .children(self.fields.iter().map(|field| {
                let key = field.key;
                div()
                    .flex()
                    .items_center()
                    .gap(unit(6.))
                    .child(
                        div()
                            .w(unit(108.))
                            .text_color(rgb(palette::MUTED))
                            .child(key.name()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(move || key.selector().into())
                            .child(
                                Textarea::new(&field.input)
                                    .h(unit(23.))
                                    .aria_label(key.name()),
                            ),
                    )
            }))
            .children(self.code.as_ref().map(|field| {
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .child(div().text_color(rgb(palette::MUTED)).child("Python code"))
                    .child(Textarea::new(&field.input).aria_label("Processor Python code"))
            }))
    }
}
