//! Edit the entries of a dropdown or Line Object. Presets and automation refer
//! to entries by identity, index or name, so each change proves that they still do.
use super::{
    EditError, Parameter, Preset, Settings, Widget, binding_name, find_mut, preset_names,
    reserved_names, valid_authored_key, validate_key_budget,
};
use crate::project::bsb::{
    BsbDropdownItemEdit, BsbLineEdit, Line,
    widget::{
        choices::{Dropdown, Item},
        lines::Lines,
        performance::Bindings,
    },
};
use crate::project::{mixer::Resolution, xml::valid_text};
use std::collections::HashSet;

/// The palette of Blue's Electron line editor.
const LINE_COLORS: [u32; 30] = [
    0x20dd00, 0x0000ff, 0xffa500, 0x008b00, 0xff00ff, 0xcd3700, 0x68228b, 0x00688b, 0x2f4f4f,
    0xcd1076, 0x8b6914, 0x458b74, 0x8b4513, 0x4169e1, 0x8b7d6b, 0x000080, 0x7cfc00, 0x483d8b,
    0xffd700, 0x838b8b, 0x8b1a1a, 0x7fff00, 0x8b2323, 0x8b7355, 0x458b74, 0xfa8072, 0x8b3e2f,
    0x008b8b, 0x458b00, 0xa020f0,
];

/// Every stored preset value for one widget name.
fn settings<'a>(presets: Option<&'a Preset>, name: &str) -> Vec<&'a str> {
    fn collect<'a>(preset: &'a Preset, name: &str, values: &mut Vec<&'a str>) {
        match preset {
            Preset::Group { children, .. } => {
                for child in children {
                    collect(child, name, values);
                }
            }
            Preset::Value { settings, .. } => values.extend(
                settings
                    .iter()
                    .filter(|(key, _)| key == name)
                    .map(|(_, value)| value.as_str()),
            ),
        }
    }
    let mut values = Vec::new();
    if let Some(presets) = presets.filter(|_| preset_names(presets).contains(name)) {
        collect(presets, name, &mut values);
    }
    values
}

/// The item a stored value recalls, following `apply_setting`.
fn recalled<'a>(items: &'a [Item], raw: &str) -> Option<&'a str> {
    let item = if let Some(id) = raw.strip_prefix("id:") {
        items.iter().find(|item| item.id == id)
    } else if let Ok(index) = binding_name(raw.strip_prefix("ver2:").unwrap_or(raw)).parse() {
        items.get::<usize>(index)
    } else {
        let mut matches = items.iter().filter(|item| item.value == raw);
        matches.next().filter(|_| matches.next().is_none())
    };
    item.map(|item| item.id.as_str())
}

pub(super) fn dropdown(
    root: &mut Widget,
    parameters: &mut [Parameter],
    presets: Option<&Preset>,
    id: &str,
    edit: &BsbDropdownItemEdit,
) -> Result<bool, EditError> {
    let bindings = Bindings::new(root, parameters);
    let widget = find_mut(root, id).ok_or(EditError::MissingBsbWidget)?;
    let name = widget.meta.name.clone();
    let Settings::Dropdown(dropdown) = &mut widget.settings else {
        return Err(EditError::InvalidBsbDesign);
    };
    let before = dropdown.clone();
    let position = |id: &str| {
        before
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or(EditError::StaleBsbEntry)
    };
    let selected = before.items.get(before.selected).map(|item| &item.id);
    match edit {
        BsbDropdownItemEdit::Add { item } => {
            if !valid_authored_key(item) {
                return Err(EditError::InvalidBsbDesign);
            }
            let mut used: HashSet<_> = before.items.iter().map(|item| item.id.clone()).collect();
            // A stale `id:` reference must not start to select the new item.
            if let Some(presets) = presets {
                presets.reserve_dropdown_settings(&mut used);
            }
            if used.contains(item) {
                return Err(EditError::BsbDesignConflict);
            }
            dropdown.items.push(Item {
                id: item.clone(),
                name: "New Item".into(),
                value: before.items.len().to_string(),
            });
        }
        BsbDropdownItemEdit::SetName { item, name: text }
        | BsbDropdownItemEdit::SetValue { item, value: text } => {
            let index = position(item)?;
            if !valid_text(text) {
                return Err(EditError::InvalidBsbDesign);
            }
            let item = &mut dropdown.items[index];
            let field = if matches!(edit, BsbDropdownItemEdit::SetName { .. }) {
                &mut item.name
            } else {
                &mut item.value
            };
            if field == text {
                return Ok(false);
            }
            field.clone_from(text);
        }
        BsbDropdownItemEdit::Move { item, to } => {
            let index = position(item)?;
            if *to >= before.items.len() {
                return Err(EditError::InvalidBsbDesign);
            }
            if *to == index {
                return Ok(false);
            }
            let item = dropdown.items.remove(index);
            dropdown.items.insert(*to, item);
        }
        BsbDropdownItemEdit::Remove { item } => {
            dropdown.items.remove(position(item)?);
        }
    }
    // The selected item keeps its identity. Its replacement takes its place.
    dropdown.selected = selected
        .and_then(|id| dropdown.items.iter().position(|item| item.id == *id))
        .unwrap_or_else(|| before.selected.min(dropdown.items.len().saturating_sub(1)));

    for raw in settings(presets, &name) {
        let previous = recalled(&before.items, raw);
        if previous.is_some() && previous != recalled(&dropdown.items, raw) {
            return Err(EditError::BsbEntryInUse);
        }
    }
    let same_order = dropdown
        .items
        .iter()
        .map(|item| &item.id)
        .eq(before.items.iter().map(|item| &item.id));
    if !same_order || dropdown.selected != before.selected {
        update_parameter(&bindings, &name, parameters, &before, dropdown)?;
    }
    Ok(true)
}

/// Keep the parameter range on the item count. A playing curve keeps its
/// meaning. A disabled one never blocks the edit and only has to fit.
fn update_parameter(
    bindings: &Bindings,
    name: &str,
    parameters: &mut [Parameter],
    before: &Dropdown,
    next: &Dropdown,
) -> Result<(), EditError> {
    let Some(index) = bindings.resolve(name, "", true)? else {
        return Ok(());
    };
    let parameter = &mut parameters[index];
    let maximum = next.items.len().saturating_sub(1) as f64;
    let automation = &parameter.automation;
    if automation.enabled && automation.points.iter().any(|point| point.1 > maximum) {
        return Err(EditError::BsbEntryInUse);
    }
    if automation.enabled {
        // A playing curve sweeps every index between its extremes.
        let values = automation.points.iter().map(|point| point.1);
        let low = values.clone().fold(f64::INFINITY, f64::min).floor();
        let high = values.fold(f64::NEG_INFINITY, f64::max).ceil();
        let id = |items: &[Item], i: usize| items.get(i).map(|item| item.id.clone());
        if (0..before.items.len())
            .filter(|&i| (low..=high).contains(&(i as f64)))
            .any(|i| id(&before.items, i) != id(&next.items, i))
        {
            return Err(EditError::BsbEntryInUse);
        }
    }
    for point in &mut parameter.automation.points {
        point.1 = point.1.min(maximum);
    }
    parameter.set_control_bounds(0., maximum, next.selected as f64);
    Ok(())
}

pub(super) fn line(
    root: &mut Widget,
    parameters: &[Parameter],
    presets: Option<&Preset>,
    id: &str,
    edit: &BsbLineEdit,
) -> Result<bool, EditError> {
    let reserved = reserved_names(root, parameters, presets, Some(id));
    let widget = find_mut(root, id).ok_or(EditError::MissingBsbWidget)?;
    let name = widget.meta.name.clone();
    let Settings::Lines(lines) = &widget.settings else {
        return Err(EditError::InvalidBsbDesign);
    };
    let mut lines = lines.clone();
    let stored = settings(presets, &name);
    // Presets store `line:x:y...` records separated by `@_@`.
    let in_preset = |line: &str| {
        stored.iter().any(|raw| {
            raw.split("@_@")
                .any(|record| record.split(':').next() == Some(line))
        })
    };
    let key_taken = |line: &str| reserved.contains(&format!("{name}_{line}"));
    match edit {
        BsbLineEdit::Add {} => {
            let count = lines.lines.len();
            // Electron's choice, also skipping names that stale preset records still use.
            let line_name = (0..)
                .map(|i| format!("line{i}"))
                .find(|name| lines.lines.iter().all(|line| line.name != *name) && !in_preset(name))
                .expect("finite set of names");
            if key_taken(&line_name) {
                return Err(EditError::BsbDesignConflict);
            }
            lines.lines.push(Line {
                name: line_name,
                min: 0.,
                max: 1.,
                resolution: Resolution::default(),
                color: (0xff00_0000 | LINE_COLORS[count % LINE_COLORS.len()]) as i32,
                right_bound: true,
                linked: false,
                points: vec![(0., 0.5), (1., 0.5)],
            });
        }
        BsbLineEdit::SetName {
            index,
            expected,
            name: next,
        } => {
            let index = find(&lines, *index, expected)?;
            if next == expected {
                return Ok(false);
            }
            if binding_name(next).is_empty()
                || !valid_text(next)
                || next.contains([':', '<', '>'])
                || next.contains("@_@")
                || next.chars().any(char::is_control)
            {
                return Err(EditError::InvalidBsbLineName);
            }
            if lines.lines.iter().any(|line| line.name == *next) {
                return Err(EditError::DuplicateBsbLineName);
            }
            // The line must not leave its record behind, nor adopt a stale one.
            if in_preset(expected) || in_preset(next) {
                return Err(EditError::BsbEntryInUse);
            }
            if key_taken(next) {
                return Err(EditError::BsbDesignConflict);
            }
            lines.lines[index].name.clone_from(next);
        }
        BsbLineEdit::SetRange {
            index,
            expected,
            minimum,
            maximum,
        } => {
            let index = find(&lines, *index, expected)?;
            // A non-finite bound also makes the span non-finite.
            if !(minimum < maximum && (maximum - minimum).is_finite()) {
                return Err(EditError::InvalidBsbLineRange);
            }
            let line = &mut lines.lines[index];
            if (line.min, line.max) == (*minimum, *maximum) {
                return Ok(false);
            }
            // A version 2 preset outside the range could no longer be recalled.
            let outside = stored.iter().any(|raw| {
                raw.strip_prefix("version=2@_@")
                    .is_some_and(|records| preset_outside(records, expected, *minimum, *maximum))
            });
            if outside {
                return Err(EditError::BsbEntryInUse);
            }
            (line.min, line.max) = (*minimum, *maximum);
            // A point outside its range would block every later line edit.
            for point in &mut line.points {
                point.1 = point.1.clamp(*minimum, *maximum);
            }
        }
        BsbLineEdit::SetColor {
            index,
            expected,
            color,
        } => {
            let index = find(&lines, *index, expected)?;
            let line = &mut lines.lines[index];
            if line.color == *color {
                return Ok(false);
            }
            line.color = *color;
        }
        BsbLineEdit::SetLinked {
            index,
            expected,
            linked,
        } => {
            let index = find(&lines, *index, expected)?;
            let line = &mut lines.lines[index];
            if line.linked == *linked {
                return Ok(false);
            }
            line.linked = *linked;
            if *linked && line.points.len() >= 2 {
                let first = line.points[0].1;
                line.points.last_mut().expect("two points").1 = first;
            }
        }
        BsbLineEdit::Move {
            index,
            expected,
            to,
        } => {
            let index = find(&lines, *index, expected)?;
            if *to >= lines.lines.len() {
                return Err(EditError::InvalidBsbDesign);
            }
            if *to == index {
                return Ok(false);
            }
            let line = lines.lines.remove(index);
            lines.lines.insert(*to, line);
        }
        BsbLineEdit::Remove { index, expected } => {
            let index = find(&lines, *index, expected)?;
            if in_preset(expected) {
                return Err(EditError::BsbEntryInUse);
            }
            lines.lines.remove(index);
        }
    }
    let mut proposal = widget.clone();
    proposal.settings = Settings::Lines(lines);
    validate_key_budget(root, Some(id), &proposal, &name)?;
    *find_mut(root, id).expect("widget found above") = proposal;
    Ok(true)
}

fn find(lines: &Lines, index: usize, expected: &str) -> Result<usize, EditError> {
    lines
        .lines
        .get(index)
        .filter(|line| line.name == expected)
        .map(|_| index)
        .ok_or(EditError::StaleBsbEntry)
}

fn preset_outside(records: &str, name: &str, minimum: f64, maximum: f64) -> bool {
    records.split("@_@").any(|record| {
        let mut fields = record.split(':');
        // Fields after the name alternate between x and y.
        fields.next() == Some(name)
            && fields.skip(1).step_by(2).any(|y| {
                binding_name(y)
                    .parse::<f64>()
                    .is_ok_and(|y| !(minimum..=maximum).contains(&y))
            })
    })
}
