use super::*;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::NoteProcessorTuning;
use gpui_kit::component::{
    ActiveTheme,
    checkbox::Checkbox,
    input::{Textarea, TextareaState},
};

#[derive(Clone, Copy)]
enum Field {
    Pfield,
    First,
    Second,
    Value,
    Min,
    Max,
    Seed,
    Line,
    Warp,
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
            Self::Pfield => "P Field",
            Self::First => "P Field 1",
            Self::Second => "P Field 2",
            Self::Value => "Value",
            Self::Min => "Min",
            Self::Max => "Max",
            Self::Seed => "Seed",
            Self::Line => "Line",
            Self::Warp => "Time Warp",
            Self::Index => "Note Index",
            Self::Start => "Start",
            Self::End => "End",
            Self::ScaleName => "Scale name",
            Self::Filename => "Scala filename",
            Self::BaseFrequency => "Base Frequency",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Pfield => "processor-pfield",
            Self::First => "processor-first",
            Self::Second => "processor-second",
            Self::Value => "processor-value",
            Self::Min => "processor-min",
            Self::Max => "processor-max",
            Self::Seed => "processor-seed",
            Self::Line => "processor-line",
            Self::Warp => "processor-time-warp",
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
        let index = |min| {
            text.trim()
                .parse::<u32>()
                .ok()
                .filter(|value| (min..=i32::MAX as u32).contains(value))
                .ok_or_else(|| {
                    format!(
                        "{} must be a whole number from {min} to {}.",
                        self.name(),
                        i32::MAX
                    )
                })
        };
        let signed = || text.trim().parse::<i32>().map_err(|_| invalid());
        let decimal = || {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(invalid)
        };
        let positive = || {
            let value = decimal()?;
            if value > 0. {
                Ok(value)
            } else {
                Err(format!("{} must be greater than zero.", self.name()))
            }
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
                | RandomAdd { field, .. }
                | RandomMultiply { field, .. }
                | LineAdd { field, .. }
                | LineMultiply { field, .. },
            ) => *field = index(1)?,
            (Self::Pfield, Tuning { field, .. }) => *field = index(4)?,
            (
                Self::Value,
                Add { value, .. }
                | Multiply { value, .. }
                | Inversion { value, .. }
                | PitchInversion { value, .. },
            ) => *value = decimal()?,
            (Self::Value, Equals { value, .. }) => {
                decimal()?;
                *value = text.into();
            }
            (Self::Min, RandomAdd { min, .. } | RandomMultiply { min, .. }) => *min = decimal()?,
            (Self::Max, RandomAdd { max, .. } | RandomMultiply { max, .. }) => *max = decimal()?,
            (Self::Seed, RandomAdd { seed, .. } | RandomMultiply { seed, .. }) => {
                NoteProcessor::parse_seed(text)
                    .ok_or_else(|| "Seed must be a signed 64-bit whole number.".to_owned())?;
                // The model owns canonical decimal spelling.
                *seed = text.into();
            }
            (Self::Line, LineAdd { line, .. } | LineMultiply { line, .. })
            | (Self::Warp, TimeWarp { line }) => *line = text.into(),
            (Self::Value, PitchAdd { value, .. }) => *value = signed()?,
            (Self::First, Switch { first, .. }) => *first = index(1)?,
            (Self::Second, Switch { second, .. }) => *second = index(1)?,
            (Self::Index, Rotate { index }) => *index = signed()?,
            (Self::Start, SubList { start, .. }) => *start = index(1)? as i32,
            (Self::End, SubList { end, .. }) => *end = index(1)?,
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
                    Some(positive()?)
                };
            }
            (
                Self::BaseFrequency,
                Tuning {
                    tuning: NoteProcessorTuning::Embedded { scale },
                    ..
                },
            ) => scale.base_frequency = positive()?,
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

pub(super) struct Row {
    pub(super) id: usize,
    pub(super) original: NoteProcessor,
    fields: Vec<BufferedField>,
    use_seed: Option<bool>,
    ratios: Option<Entity<TextareaState>>,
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
            RandomAdd {
                field,
                min,
                max,
                seed,
                ..
            }
            | RandomMultiply {
                field,
                min,
                max,
                seed,
                ..
            } => vec![
                (Field::Pfield, field.to_string()),
                (Field::Min, min.to_string()),
                (Field::Max, max.to_string()),
                (Field::Seed, seed.clone()),
            ],
            LineAdd { field, line } | LineMultiply { field, line } => vec![
                (Field::Pfield, field.to_string()),
                (Field::Line, line.clone()),
            ],
            TimeWarp { line } => vec![(Field::Warp, line.clone())],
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
        let use_seed = match &original {
            RandomAdd { seed_used, .. } | RandomMultiply { seed_used, .. } => Some(*seed_used),
            _ => None,
        };
        let ratios = if let Tuning {
            tuning: NoteProcessorTuning::Embedded { scale },
            ..
        } = &original
        {
            let text = scale
                .ratios
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            Some(cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(3)
                    .soft_wrap(false)
                    .default_value(text)
            }))
        } else {
            None
        };
        Self {
            id,
            original,
            fields: inputs,
            use_seed,
            ratios,
        }
    }

    pub(super) fn listen(&self, window: &Window, cx: &mut Context<Draft>) {
        use gpui_kit::component::input::InputEvent;
        let id = self.id;
        for field in &self.fields {
            crate::workbench::listeners::listen(
                cx,
                &field.input,
                window,
                move |draft, source, event: &InputEvent, window, cx| {
                    if draft.preset.is_some()
                        || !draft
                            .selected
                            .and_then(|i| draft.rows.get(i))
                            .is_some_and(|row| {
                                row.id == id && row.fields.iter().any(|f| &f.input == source)
                            })
                    {
                        return;
                    }
                    match event {
                        InputEvent::Change => {
                            draft.pending(
                                draft
                                    .rows
                                    .iter()
                                    .flat_map(|r| r.fields.iter())
                                    .any(|f| f.input.read(cx).text() != f.clean.as_str())
                                    || draft.composing(cx),
                            );
                            draft.error = None;
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } | InputEvent::Blur
                            if draft.inline_pending()
                                && (!matches!(event, InputEvent::Blur)
                                    || !source.focus_handle(cx).is_focused(window)) =>
                        {
                            draft.accept_fields(window, cx)
                        }
                        _ => (),
                    }
                },
            )
            .detach();
        }
    }

    // Retain the inputs themselves. A blur may already be moving focus to
    // another parameter, so replacing them here would lose the next edit.
    pub(super) fn accepted(&mut self, value: NoteProcessor, cx: &App) {
        self.original = value;
        for field in &mut self.fields {
            field.clean = field.input.read(cx).text().to_string();
        }
    }

    pub(super) fn focused(&self, window: &Window, cx: &App) -> bool {
        self.fields
            .iter()
            .any(|field| field.input.focus_handle(cx).is_focused(window))
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.fields
            .iter()
            .any(|field| field.input.read(cx).is_composing())
    }

    pub(super) fn changed(&self, original: &NoteProcessor, cx: &App) -> bool {
        &self.original != original
            || self
                .fields
                .iter()
                .any(|field| field.input.read(cx).text() != field.clean.as_str())
            || self.value(cx).as_ref() != Ok(original)
    }

    pub(super) fn value(&self, cx: &App) -> Result<NoteProcessor, String> {
        let mut note = self.original.clone();
        for field in &self.fields {
            let text = field.input.read(cx).text();
            if text != field.clean.as_str() {
                field.key.write(&mut note, &text.to_string())?;
            }
        }
        if let NoteProcessor::RandomAdd {
            min,
            max,
            seed_used,
            ..
        }
        | NoteProcessor::RandomMultiply {
            min,
            max,
            seed_used,
            ..
        } = &mut note
        {
            if min > max {
                return Err("Min must be less than or equal to Max.".into());
            }
            *seed_used = self.use_seed.unwrap_or(*seed_used);
        }
        if let (NoteProcessor::SubList { start, end }, original) = (&note, &self.original)
            && &note != original
        {
            if *start < 1 {
                return Err("Start must be at least 1 to change this range.".into());
            }
            if i64::from(*start) > i64::from(*end) {
                return Err("Start must be less than or equal to End.".into());
            }
        }
        Ok(note)
    }

    pub(super) fn render(&self, disabled: bool, cx: &Context<Draft>) -> Div {
        let id = self.id;
        let mut properties = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(unit(5.))
            .p(unit(7.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette::MUTED))
                    .child(format!("{} Properties", self.original.kind().label())),
            );
        for field in &self.fields {
            let key = field.key;
            if let (Field::Seed, Some(checked)) = (key, self.use_seed) {
                properties = properties.child(parameter(
                    "Use Seed",
                    Checkbox::new(("processor-use-seed", id))
                        .checked(checked)
                        .disabled(disabled)
                        .debug_selector(|| "processor-use-seed".into())
                        .accessibility_label("Use Seed")
                        .on_click(cx.listener(move |draft, checked: &bool, window, cx| {
                            if draft.current(window, cx)
                                && !draft.busy(cx)
                                && !draft.inline_pending()
                                && let Some(row) = draft.selected_row_mut(id)
                            {
                                let previous = row.use_seed;
                                row.use_seed = Some(*checked);
                                draft.error = None;
                                draft.accept_fields(window, cx);
                                if draft.error.is_some()
                                    && let Some(row) = draft.selected_row_mut(id)
                                {
                                    row.use_seed = previous;
                                }
                                cx.notify();
                            }
                        })),
                ));
            }
            properties = properties.child(parameter(
                key.name(),
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(move || key.selector().into())
                    .child(crate::style::compact_textarea(
                        Textarea::new(&field.input)
                            .disabled(disabled)
                            .aria_label(key.name()),
                        23.,
                    )),
            ));
        }
        if let Some(ratios) = &self.ratios {
            properties = properties.child(parameter(
                "Scale Ratios",
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "processor-scale-ratios".into())
                    .child(
                        Textarea::new(ratios)
                            .h(unit(64.))
                            .readonly(true)
                            .aria_label("Scale Ratios")
                            .blue_text(TextRole::Body),
                    ),
            ));
        }
        if let NoteProcessor::Python { code } = &self.original {
            let code = code.trim();
            let summary = if code.is_empty() {
                "(empty code)".into()
            } else {
                format!("{} line(s) of Python code", code.lines().count())
            };
            properties = properties.child(parameter(
                "Code",
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(unit(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .px(unit(5.))
                            .py(unit(2.))
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .font_family(cx.theme().mono_font_family.clone())
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::MUTED))
                            .child(summary),
                    )
                    .child(
                        view::button("processor-edit-code", "Edit Code…")
                            .disabled(disabled)
                            .debug_selector(|| "processor-edit-code".into())
                            .on_click(cx.listener(move |draft, _, window, cx| {
                                draft.open_code(id, window, cx);
                            })),
                    ),
            ));
        }
        properties
    }
}

fn parameter(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(unit(7.))
        .child(
            div()
                .w(unit(96.))
                .flex_none()
                .text_right()
                .text_color(rgb(palette::MUTED))
                .child(label),
        )
        .child(control)
}
