use super::*;
use blue_data::project::{JMaskDistribution, JMaskTable, JMaskTablePoint};
use std::{collections::HashMap, ops::Range};

const PAGE_SIZE: usize = 16;
pub(super) type Pages = HashMap<Key, usize>;

const OSCILLATORS: &[&str] = &[
    "Sine",
    "Cosine",
    "Saw (Increasing)",
    "Saw (Decreasing)",
    "Square",
    "Triangle",
    "Power (Increasing)",
    "Power (Decreasing)",
];
const DISTRIBUTIONS: &[&str] = &[
    "Uniform",
    "Linear",
    "Triangle",
    "Exponential",
    "Gaussian",
    "Cauchy",
    "Beta",
    "Weibull",
];
const TABLE_MODES: &[&str] = &["Constant", "Table"];
const INTERPOLATIONS: &[&str] = &["Off", "On", "Cosine"];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(in super::super) struct Key {
    index: usize,
    group: Group,
    name: &'static str,
    part: Part,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Group {
    Generator,
    Mask,
    Quantizer,
    Accumulator,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Part {
    Value,
    SourceMode,
    Minimum,
    Maximum,
    Interpolation,
    Curve,
    Time(usize),
    Point(usize),
    Item(usize),
    Add,
    Remove(usize),
    MoveUp(usize),
    MoveDown(usize),
    Page(usize),
}

#[derive(Clone, Copy)]
pub(super) enum Edit<'a> {
    Text(&'a str),
    Select(usize),
    Click,
}

pub(super) struct Control {
    pub key: Key,
    pub label: &'static str,
    pub kind: Kind,
}

pub(super) enum Kind {
    Text(String),
    Select(usize, &'static [&'static str]),
    Toggle(bool),
    Click,
    Label(String),
    Row(Vec<Control>),
    Section(Vec<Control>),
    Graph(JMaskTable),
}

impl Key {
    fn part(self, part: Part) -> Self {
        Self { part, ..self }
    }

    fn control(self, label: &'static str, kind: Kind) -> Control {
        Control {
            key: self,
            label,
            kind,
        }
    }

    pub(super) fn belongs_to(self, index: usize) -> bool {
        self.index == index
    }

    pub(super) fn click(
        self,
        settings: &mut JMaskContent,
        pages: &mut Pages,
    ) -> Result<(), String> {
        if let Part::Page(page) = self.part {
            pages.insert(self.part(Part::Value), page);
            return Ok(());
        }
        apply(settings, self, Edit::Click)?;
        if self.part == Part::Add {
            pages.insert(self.part(Part::Value), usize::MAX);
        }
        Ok(())
    }

    pub(super) fn is_add(self) -> bool {
        self.part == Part::Add
    }

    pub fn selector(self) -> String {
        let group = match self.group {
            Group::Generator => "generator",
            Group::Mask => "mask",
            Group::Quantizer => "quantizer",
            Group::Accumulator => "accumulator",
        };
        if self.group == Group::Generator && self.part == Part::Value {
            match self.name {
                "Value" => return format!("jmask-value-{}", self.index),
                "Min" => return format!("jmask-min-{}", self.index),
                "Max" => return format!("jmask-max-{}", self.index),
                _ => {}
            }
        }
        let mut name = self.name.to_ascii_lowercase().replace(' ', "-");
        match self.part {
            Part::Value => {}
            Part::SourceMode => name.push_str("-source"),
            Part::Minimum => name.push_str("-minimum"),
            Part::Maximum => name.push_str("-maximum"),
            Part::Interpolation => name.push_str("-interpolation"),
            Part::Curve => name.push_str("-curve"),
            Part::Time(i) => name.push_str(&format!("-time-{i}")),
            Part::Point(i) => name.push_str(&format!("-point-{i}")),
            Part::Item(i) => name.push_str(&format!("-item-{i}")),
            Part::Add => name.push_str("-add"),
            Part::Remove(i) => name.push_str(&format!("-remove-{i}")),
            Part::MoveUp(i) => name.push_str(&format!("-up-{i}")),
            Part::MoveDown(i) => name.push_str(&format!("-down-{i}")),
            Part::Page(i) => name.push_str(&format!("-page-{i}")),
        }
        format!("jmask-{group}-{name}-{}", self.index)
    }
}

enum Member<'a> {
    Number(&'a mut f64),
    Choice(&'a mut u8, &'static [&'static str]),
    Distribution(&'a mut usize),
    Enabled(Option<&'a mut bool>),
    Source(&'a mut f64, &'a mut bool, &'a mut JMaskTable),
    Table(&'a mut JMaskTable),
    Items(&'a mut Vec<f64>, &'a mut usize),
}

fn members(parameter: &mut JMaskParameter, group: Group) -> Vec<(&'static str, Member<'_>)> {
    use Member::*;
    match group {
        Group::Generator => match &mut parameter.generator {
            JMaskGenerator::Constant { value } => vec![("Value", Number(value))],
            JMaskGenerator::Random { min, max } => vec![("Min", Number(min)), ("Max", Number(max))],
            JMaskGenerator::Oscillator {
                oscillator_type,
                phase_init,
                frequency,
                freq_table_enabled,
                freq_table,
                exponent,
            } => vec![
                ("Oscillator", Choice(oscillator_type, OSCILLATORS)),
                ("Initial Phase", Number(phase_init)),
                ("Exponent", Number(exponent)),
                (
                    "Frequency",
                    Source(frequency, freq_table_enabled, freq_table),
                ),
            ],
            JMaskGenerator::Segment { table } => vec![("Table", Table(table))],
            JMaskGenerator::ItemList {
                list_type,
                index,
                list_items,
                ..
            } => vec![
                (
                    "Mode",
                    Choice(list_type, &["Cycle", "Swing", "Random", "Heap"]),
                ),
                ("Items", Items(list_items, index)),
            ],
            JMaskGenerator::Probability { settings } => {
                let selected = settings.selected_index;
                let mut values = vec![("Distribution", Distribution(&mut settings.selected_index))];
                match settings.generators.get_mut(selected) {
                    Some(JMaskDistribution::Linear { direction }) => {
                        values.push((
                            "Direction",
                            Choice(direction, &["Decreasing", "Increasing"]),
                        ));
                    }
                    Some(JMaskDistribution::Exponential {
                        direction,
                        lambda,
                        lambda_table_enabled,
                        lambda_table,
                    }) => values.extend([
                        (
                            "Direction",
                            Choice(direction, &["Decreasing", "Increasing", "Bilateral"]),
                        ),
                        ("Lambda", Source(lambda, lambda_table_enabled, lambda_table)),
                    ]),
                    Some(JMaskDistribution::Gaussian {
                        sigma,
                        mu,
                        sigma_table_enabled,
                        mu_table_enabled,
                        sigma_table,
                        mu_table,
                    }) => values.extend([
                        ("Sigma", Source(sigma, sigma_table_enabled, sigma_table)),
                        ("Mu", Source(mu, mu_table_enabled, mu_table)),
                    ]),
                    Some(JMaskDistribution::Cauchy {
                        alpha,
                        mu,
                        alpha_table_enabled,
                        mu_table_enabled,
                        alpha_table,
                        mu_table,
                    }) => values.extend([
                        ("Alpha", Source(alpha, alpha_table_enabled, alpha_table)),
                        ("Mu", Source(mu, mu_table_enabled, mu_table)),
                    ]),
                    Some(JMaskDistribution::Beta {
                        a,
                        b,
                        a_table_enabled,
                        b_table_enabled,
                        a_table,
                        b_table,
                    }) => values.extend([
                        ("A", Source(a, a_table_enabled, a_table)),
                        ("B", Source(b, b_table_enabled, b_table)),
                    ]),
                    Some(JMaskDistribution::Weibull {
                        s,
                        t,
                        s_table_enabled,
                        t_table_enabled,
                        s_table,
                        t_table,
                    }) => values.extend([
                        ("S", Source(s, s_table_enabled, s_table)),
                        ("T", Source(t, t_table_enabled, t_table)),
                    ]),
                    _ => {}
                }
                values
            }
        },
        Group::Mask if parameter.generator.supports_mask() => {
            let Some(mask) = &mut parameter.mask else {
                return vec![("Mask", Enabled(None))];
            };
            vec![
                ("Mask", Enabled(Some(&mut mask.enabled))),
                ("Map Value", Number(&mut mask.map_value)),
                (
                    "High Value",
                    Source(
                        &mut mask.high,
                        &mut mask.high_table_enabled,
                        &mut mask.high_table,
                    ),
                ),
                (
                    "Low Value",
                    Source(
                        &mut mask.low,
                        &mut mask.low_table_enabled,
                        &mut mask.low_table,
                    ),
                ),
            ]
        }
        Group::Quantizer if parameter.generator.supports_quantizer() => {
            let Some(quantizer) = &mut parameter.quantizer else {
                return vec![("Quantizer", Enabled(None))];
            };
            vec![
                ("Quantizer", Enabled(Some(&mut quantizer.enabled))),
                (
                    "Grid Size",
                    Source(
                        &mut quantizer.grid_size,
                        &mut quantizer.grid_size_table_enabled,
                        &mut quantizer.grid_size_table,
                    ),
                ),
                (
                    "Strength",
                    Source(
                        &mut quantizer.strength,
                        &mut quantizer.strength_table_enabled,
                        &mut quantizer.strength_table,
                    ),
                ),
                (
                    "Offset",
                    Source(
                        &mut quantizer.offset,
                        &mut quantizer.offset_table_enabled,
                        &mut quantizer.offset_table,
                    ),
                ),
            ]
        }
        Group::Accumulator => {
            let Some(accumulator) = &mut parameter.accumulator else {
                return vec![("Accumulator", Enabled(None))];
            };
            vec![
                ("Accumulator", Enabled(Some(&mut accumulator.enabled))),
                (
                    "Mode",
                    Choice(&mut accumulator.mode, &["On", "Limit", "Mirror", "Wrap"]),
                ),
                ("Initial Value", Number(&mut accumulator.initial_value)),
                (
                    "High Value",
                    Source(
                        &mut accumulator.high,
                        &mut accumulator.high_table_enabled,
                        &mut accumulator.high_table,
                    ),
                ),
                (
                    "Low Value",
                    Source(
                        &mut accumulator.low,
                        &mut accumulator.low_table_enabled,
                        &mut accumulator.low_table,
                    ),
                ),
            ]
        }
        _ => Vec::new(),
    }
}

pub(super) fn controls(
    index: usize,
    parameter: &mut JMaskParameter,
    pages: &Pages,
) -> Vec<Control> {
    let mut sections = Vec::new();
    let mut toggles = Vec::new();
    for group in [
        Group::Generator,
        Group::Mask,
        Group::Quantizer,
        Group::Accumulator,
    ] {
        let mut controls = Vec::new();
        let mut inline = Vec::new();
        for (name, member) in members(parameter, group) {
            let key = Key {
                index,
                group,
                name,
                part: Part::Value,
            };
            let control = member.control(key, pages);
            match control.kind {
                Kind::Toggle(_) => toggles.push(control),
                Kind::Text(_) => inline.push(control),
                _ => {
                    push_inline(&mut controls, &mut inline);
                    controls.push(control);
                }
            }
        }
        push_inline(&mut controls, &mut inline);
        if let Some(first) = controls.first() {
            let label = match group {
                Group::Generator => "",
                Group::Mask => "Mask",
                Group::Quantizer => "Quantizer",
                Group::Accumulator => "Accumulator",
            };
            sections.push(first.key.control(label, Kind::Section(controls)));
        }
    }
    if let Some(first) = toggles.first() {
        sections.insert(0, first.key.control("", Kind::Row(toggles)));
    }
    sections
}

fn push_inline(controls: &mut Vec<Control>, inline: &mut Vec<Control>) {
    if let Some(first) = inline.first() {
        controls.push(first.key.control("", Kind::Row(std::mem::take(inline))));
    }
}

impl Member<'_> {
    fn control(self, key: Key, pages: &Pages) -> Control {
        use Kind::*;
        let name = key.name;
        match self {
            Self::Number(value) => key.control(name, Text(value.to_string())),
            Self::Choice(value, choices) => key.control(name, Select(*value as usize, choices)),
            Self::Distribution(value) => key.control(name, Select(*value, DISTRIBUTIONS)),
            Self::Enabled(enabled) => {
                key.control(name, Toggle(enabled.is_some_and(|value| *value)))
            }
            Self::Source(constant, enabled, table) => {
                let mode = key
                    .part(Part::SourceMode)
                    .control(name, Select(usize::from(*enabled), TABLE_MODES));
                let constant = key.control("Value", Text(constant.to_string()));
                if *enabled {
                    key.control(
                        "",
                        Section(vec![
                            key.control("", Row(vec![mode, constant])),
                            table_control(key, table, pages),
                        ]),
                    )
                } else {
                    key.control("", Row(vec![mode, constant]))
                }
            }
            Self::Table(table) => table_control(key, table, pages),
            Self::Items(values, _) => {
                let mut items = Vec::new();
                let page = Page::new(key, values.len(), pages);
                for i in page.indices() {
                    let value = values[i];
                    let mut row = vec![
                        key.part(Part::Item(i))
                            .control("Item", Text(value.to_string())),
                    ];
                    if i > 0 {
                        row.push(key.part(Part::MoveUp(i)).control("Move up", Click));
                    }
                    if i + 1 < values.len() {
                        row.push(key.part(Part::MoveDown(i)).control("Move down", Click));
                    }
                    row.push(key.part(Part::Remove(i)).control("Remove", Click));
                    items.push(key.control("", Row(row)));
                }
                items.push(page.footer(key, "Item"));
                key.control("", Section(items))
            }
        }
    }
}

fn table_control(key: Key, table: &JMaskTable, pages: &Pages) -> Control {
    use Kind::*;
    let mut config = vec![
        key.part(Part::Minimum)
            .control("Min", Text(table.min.to_string())),
        key.part(Part::Maximum)
            .control("Max", Text(table.max.to_string())),
        key.part(Part::Interpolation).control(
            "Interpolation",
            Select(table.interpolation_type as usize, INTERPOLATIONS),
        ),
    ];
    if table.interpolation_type == 1 {
        config.push(
            key.part(Part::Curve)
                .control("Curve", Text(table.interpolation.to_string())),
        );
    }
    let mut rows = vec![
        key.control("", Row(config)),
        key.control("", Graph(table.clone())),
    ];
    let page = Page::new(key, table.points.len(), pages);
    for i in page.indices() {
        let point = table.points[i];
        rows.push(key.control(
            "",
            Row(vec![
            key.part(Part::Time(i)).control("Time", Text(point.time.to_string())),
            key.part(Part::Point(i)).control("Value", Text(point.value.to_string())),
            key.part(Part::Remove(i)).control("Remove", Click),
        ]),
        ));
    }
    rows.push(page.footer(key, "Point"));
    key.control("Table", Section(rows))
}

struct Page {
    current: usize,
    last: usize,
    len: usize,
}

impl Page {
    fn new(key: Key, len: usize, pages: &Pages) -> Self {
        let last = len.saturating_sub(1) / PAGE_SIZE;
        let current = pages.get(&key).copied().unwrap_or(0).min(last);
        Self { current, last, len }
    }

    fn indices(&self) -> Range<usize> {
        let start = self.current * PAGE_SIZE;
        start..(start + PAGE_SIZE).min(self.len)
    }

    fn footer(&self, key: Key, add: &'static str) -> Control {
        let mut row = vec![key.part(Part::Add).control(add, Kind::Click)];
        if self.last > 0 {
            if self.current > 0 {
                row.push(
                    key.part(Part::Page(self.current - 1))
                        .control("Previous", Kind::Click),
                );
            }
            let indices = self.indices();
            row.push(key.control(
                "",
                Kind::Label(format!(
                    "{}–{} of {}",
                    indices.start + 1,
                    indices.end,
                    self.len
                )),
            ));
            if self.current < self.last {
                row.push(
                    key.part(Part::Page(self.current + 1))
                        .control("Next", Kind::Click),
                );
            }
        }
        key.control("", Kind::Row(row))
    }
}

pub(super) fn apply(settings: &mut JMaskContent, key: Key, edit: Edit<'_>) -> Result<(), String> {
    let parameter = settings.parameters.get_mut(key.index).ok_or(STALE)?;
    if let (Edit::Click, Part::Value) = (edit, key.part) {
        match key.group {
            Group::Mask if key.name == "Mask" && parameter.generator.supports_mask() => {
                let mask = parameter.mask.get_or_insert_with(Default::default);
                mask.enabled = !mask.enabled;
                if **mask == Default::default() {
                    parameter.mask = None;
                }
                return Ok(());
            }
            Group::Quantizer
                if key.name == "Quantizer" && parameter.generator.supports_quantizer() =>
            {
                let quantizer = parameter.quantizer.get_or_insert_with(Default::default);
                quantizer.enabled = !quantizer.enabled;
                if **quantizer == Default::default() {
                    parameter.quantizer = None;
                }
                return Ok(());
            }
            Group::Accumulator if key.name == "Accumulator" => {
                let accumulator = parameter.accumulator.get_or_insert_with(Default::default);
                accumulator.enabled = !accumulator.enabled;
                if **accumulator == Default::default() {
                    parameter.accumulator = None;
                }
                return Ok(());
            }
            _ => {}
        }
    }
    let (_, member) = members(parameter, key.group)
        .into_iter()
        .find(|(name, _)| *name == key.name)
        .ok_or(STALE)?;
    match (member, key.part, edit) {
        (Member::Number(value) | Member::Source(value, _, _), Part::Value, Edit::Text(text)) => {
            *value = number(text)?;
        }
        (Member::Choice(value, choices), Part::Value, Edit::Select(next))
            if next < choices.len() =>
        {
            *value = next as u8;
        }
        (Member::Distribution(value), Part::Value, Edit::Select(next))
            if next < DISTRIBUTIONS.len() =>
        {
            *value = next;
        }
        (Member::Source(_, enabled, _), Part::SourceMode, Edit::Select(next))
            if next < TABLE_MODES.len() =>
        {
            *enabled = next == 1;
        }
        (Member::Source(_, _, table) | Member::Table(table), part, edit) => {
            write_table(table, part, edit)?
        }
        (Member::Items(items, _), Part::Item(i), Edit::Text(text)) => {
            *items.get_mut(i).ok_or(STALE)? = number(text)?
        }
        (Member::Items(items, _), Part::Add, Edit::Click) => items.push(0.),
        (Member::Items(items, index), Part::Remove(i), Edit::Click) if i < items.len() => {
            items.remove(i);
            *index = (*index).min(items.len().saturating_sub(1));
        }
        (Member::Items(items, _), Part::MoveUp(i), Edit::Click) if i > 0 && i < items.len() => {
            items.swap(i - 1, i)
        }
        (Member::Items(items, _), Part::MoveDown(i), Edit::Click) if i + 1 < items.len() => {
            items.swap(i, i + 1)
        }
        _ => return Err(STALE.into()),
    }
    Ok(())
}

pub(super) fn table_mut(settings: &mut JMaskContent, key: Key) -> Result<&mut JMaskTable, String> {
    let parameter = settings.parameters.get_mut(key.index).ok_or(STALE)?;
    let (_, member) = members(parameter, key.group)
        .into_iter()
        .find(|(name, _)| *name == key.name)
        .ok_or(STALE)?;
    match member {
        Member::Source(_, _, table) | Member::Table(table) => Ok(table),
        _ => Err(STALE.into()),
    }
}

fn write_table(table: &mut JMaskTable, part: Part, edit: Edit<'_>) -> Result<(), String> {
    match (part, edit) {
        (Part::Minimum, Edit::Text(text)) => table.min = number(text)?,
        (Part::Maximum, Edit::Text(text)) => table.max = number(text)?,
        (Part::Interpolation, Edit::Select(value)) if value < INTERPOLATIONS.len() => {
            table.interpolation_type = value as u8
        }
        (Part::Curve, Edit::Text(text)) => table.interpolation = number(text)?,
        (Part::Time(i), Edit::Text(text)) => {
            table.points.get_mut(i).ok_or(STALE)?.time = number(text)?
        }
        (Part::Point(i), Edit::Text(text)) => {
            table.points.get_mut(i).ok_or(STALE)?.value = number(text)?
        }
        (Part::Add, Edit::Click) => {
            // Append without moving existing points, including duplicate-time steps.
            let point = table.points.last().copied().unwrap_or(JMaskTablePoint {
                time: 0.,
                value: table.min,
            });
            table.points.push(point);
        }
        (Part::Remove(i), Edit::Click) if i < table.points.len() => {
            table.points.remove(i);
        }
        _ => return Err(STALE.into()),
    }
    Ok(())
}

fn number(text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| "Enter a finite number for the JMask setting.".into())
}

const STALE: &str = "The JMask setting changed.";
