//! Construction, removal, and renaming of controls on the detached builder.
mod defaults;
mod entries;
mod selection;

use super::super::{
    MAX_EXPANDED_KEY_BYTES, Settings, Widget, WidgetMetadata, binding_name,
    multi_value::{BankSlider, slider_value},
    performance::Bindings,
};
use super::{
    BsbEdit, BsbProperty, BsbWidgetType, EditError, Parameter, Preset, children_mut, find_mut,
    valid_coord,
};
use crate::project::xml::valid_text;
use std::collections::{HashMap, HashSet};

pub(super) fn apply(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    edit: &BsbEdit,
) -> Result<bool, EditError> {
    match edit {
        BsbEdit::MakeGroup { .. } | BsbEdit::BreakGroup { .. } | BsbEdit::PasteWidgets { .. } => {
            selection::apply(root, parameters, presets, edit)
        }
        BsbEdit::AddWidget {
            parent,
            widget,
            kind,
            x,
            y,
        } => add(
            root,
            parameters,
            presets.as_ref(),
            parent.as_deref(),
            defaults::widget(*kind, widget, *x, *y),
        ),
        BsbEdit::RemoveWidgets { widgets } => remove(root, parameters, presets, widgets),
        BsbEdit::RenameWidget { widget, name } => rename(root, parameters, presets, widget, name),
        BsbEdit::SetProperty {
            widget,
            property: BsbProperty::SliderCount { value },
        } => slider_count(root, parameters, presets.as_ref(), widget, *value),
        BsbEdit::DropdownItem { widget, edit } => {
            entries::dropdown(root, parameters, presets.as_ref(), widget, edit)
        }
        BsbEdit::LineDefinition { widget, edit } => {
            entries::line(root, parameters, presets.as_ref(), widget, edit)
        }
        _ => Err(EditError::InvalidBsbDesign),
    }
}

// A count edit may create parameter names or remove authored automation. Preset
// values encode the entire bank, so retain them by rejecting count changes until
// their conversion can be done without losing values.
fn slider_count(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: Option<&Preset>,
    id: &str,
    value: i64,
) -> Result<bool, EditError> {
    let count = usize::try_from(value)
        .ok()
        .filter(|n| (1..=1024).contains(n))
        .ok_or(EditError::InvalidBsbDesign)?;
    let mut ids = HashSet::new();
    walk(root, &mut |widget| {
        ids.extend(widget.meta.id.iter().cloned());
        if let Settings::SliderBank(bank) = &widget.settings {
            ids.extend(
                bank.sliders
                    .iter()
                    .filter_map(|slider| slider.meta.id.clone()),
            );
        }
    });
    let bindings = Bindings::new(root, parameters);
    let widget = find_mut(root, id).ok_or(EditError::MissingBsbWidget)?;
    let name = widget.meta.name.clone();
    let Settings::SliderBank(bank) = &mut widget.settings else {
        return Err(EditError::InvalidBsbDesign);
    };
    let old = bank.sliders.len();
    if count == old {
        return Ok(false);
    }
    if preset_names(presets).contains(name.as_str()) {
        return Err(EditError::BsbDesignConflict);
    }
    let mut remove = HashSet::new();
    for index in count..old {
        if let Some(index) = bindings
            .resolve(&name, &format!("_{index}"), true)
            .map_err(|_| EditError::BsbDesignConflict)?
        {
            if parameters[index].automation.enabled
                || !parameters[index].automation.points.is_empty()
            {
                return Err(EditError::BsbDesignConflict);
            }
            remove.insert(index);
        }
    }
    if count > old {
        let initial = slider_value(0., bank.min, bank.max, &bank.resolution)
            .ok_or(EditError::InvalidBsbDesign)?;
        if slider_value(initial, bank.min, bank.max, &bank.resolution) != Some(initial) {
            return Err(EditError::InvalidBsbDesign);
        }
        // Limit total generated identity bytes and advance one cursor across
        // collisions rather than rescanning earlier candidates for each member.
        let base = format!("{id}-slider");
        if base.len().saturating_add(20).saturating_mul(count - old) > 65_536 {
            return Err(EditError::InvalidBsbDesign);
        }
        let mut cursor = 1usize;
        for _ in old..count {
            let member_id = loop {
                let candidate = format!("{base}-{cursor}");
                cursor += 1;
                if ids.insert(candidate.clone()) {
                    break candidate;
                }
            };
            bank.sliders.push(BankSlider {
                meta: WidgetMetadata {
                    automate: true,
                    id: Some(member_id),
                    ..WidgetMetadata::default()
                },
                value: initial,
                length: 150,
                random: true,
                display: true,
            });
        }
    } else {
        bank.sliders.truncate(count);
    }
    // The caller edits a detached candidate: failures do not publish it.
    let mut proposal = None;
    walk(root, &mut |item| {
        if item.meta.id.as_deref() == Some(id) {
            proposal = Some(item);
        }
    });
    validate_key_budget(
        root,
        Some(id),
        proposal.ok_or(EditError::MissingBsbWidget)?,
        &name,
    )?;
    let bindings = Bindings::new(root, parameters);
    for index in old..count {
        if bindings
            .resolve(&name, &format!("_{index}"), true)
            .map_err(|_| EditError::BsbDesignConflict)?
            .is_some()
        {
            return Err(EditError::BsbDesignConflict);
        }
    }
    let mut index = 0;
    parameters.retain(|_| {
        let keep = !remove.contains(&index);
        index += 1;
        keep
    });
    let widget = find_mut(root, id).ok_or(EditError::MissingBsbWidget)?;
    sync_new_parameters(widget, parameters);
    Ok(true)
}

impl Widget {
    pub(in crate::project) fn subchannel_targets(&self) -> std::collections::BTreeSet<&str> {
        let mut targets = std::collections::BTreeSet::new();
        walk(self, &mut |widget| {
            if let Settings::Channel(name) = &widget.settings {
                targets.insert(name.as_str());
            }
        });
        targets
    }

    pub(in crate::project) fn validate_transfer_bindings(
        &self,
        parameters: &[Parameter],
    ) -> Result<(), EditError> {
        let bindings = Bindings::new(self, parameters);
        let mut result = Ok(());
        walk(self, &mut |widget| {
            if result.is_ok() {
                result = slots(widget).into_iter().try_for_each(|(suffix, numeric)| {
                    bindings
                        .resolve(&widget.meta.name, &suffix, numeric)
                        .map(|_| ())
                });
            }
        });
        result
    }

    /// A literal replacement may itself insert another widget placeholder.
    pub(in crate::project) fn design_replacement_values(&self) -> Vec<String> {
        let mut replacements = super::super::Replacements::default();
        self.collect_replacements(&mut replacements, &|_| None, None);
        replacements
            .entries
            .into_iter()
            .map(|(_, value)| value)
            .filter(|value| value.contains('<'))
            .collect()
    }

    pub(in crate::project) fn design_replacement_keys(&self) -> HashSet<String> {
        let mut keys = HashSet::new();
        walk(self, &mut |widget| {
            keys.extend(
                slots(widget)
                    .into_iter()
                    .filter_map(|(suffix, _)| authored_key(&widget.meta.name, &suffix)),
            );
        });
        keys
    }
}

fn add(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: Option<&Preset>,
    parent: Option<&str>,
    mut widget: Widget,
) -> Result<bool, EditError> {
    if !valid_coord(widget.meta.x) || !valid_coord(widget.meta.y) {
        return Err(EditError::InvalidBsbDesign);
    }
    let id = widget.meta.id.as_deref().expect("new widget has an ID");
    if id.trim().is_empty() || !valid_authored_key(id) {
        return Err(EditError::InvalidBsbDesign);
    }
    let mut ids = HashSet::new();
    walk(root, &mut |widget| {
        ids.extend(widget.meta.id.iter().cloned());
        if let Settings::SliderBank(bank) = &widget.settings {
            ids.extend(
                bank.sliders
                    .iter()
                    .filter_map(|slider| slider.meta.id.clone()),
            );
        }
    });
    if !ids.insert(id.to_owned()) {
        return Err(EditError::BsbDesignConflict);
    }
    if let Settings::SliderBank(bank) = &mut widget.settings {
        for slider in &mut bank.sliders {
            slider.meta.id = Some(reserve_id(&format!("{id}-slider"), &mut ids));
        }
    }
    let reserved = reserved_names(root, parameters, presets, None);
    widget.meta.name = (1..)
        .map(|index| format!("bsbObj{index}"))
        .find(|name| available(&widget, name, &reserved))
        .expect("finite set of names");
    validate_key_budget(root, None, &widget, &widget.meta.name)?;
    let children = children_mut(root, parent)?;
    sync_new_parameters(&mut widget, parameters);
    children.push(widget);
    Ok(true)
}

fn remove(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    widgets: &[String],
) -> Result<bool, EditError> {
    let selected: HashSet<_> = widgets.iter().map(String::as_str).collect();
    if selected.is_empty() || selected.len() != widgets.len() || selected.contains("") {
        return Err(EditError::InvalidBsbDesign);
    }
    let mut targets = Vec::new();
    collect_targets(root, &selected, &mut targets);
    if targets.len() != selected.len() {
        return Err(EditError::MissingBsbWidget);
    }
    let settings = preset_names(presets.as_ref());
    let bindings = Bindings::new(root, parameters);
    let names = preset_name_counts(root);
    let mut delete_settings = HashSet::new();
    let mut delete_parameters = HashSet::new();
    for target in targets {
        let mut removed = Vec::new();
        walk(target, &mut |widget| removed.push(widget));
        for widget in removed {
            let name = widget.meta.name.as_str();
            if has_preset_value(widget) && settings.contains(name) {
                if names.get(name) != Some(&1) {
                    return Err(EditError::BsbDesignConflict);
                }
                delete_settings.insert(name.to_owned());
            }
            for (suffix, numeric) in slots(widget) {
                let parameter = bindings
                    .resolve(name, &suffix, numeric)
                    .map_err(|_| EditError::BsbDesignConflict)?;
                if let Some(index) = parameter {
                    if parameters[index].automation.enabled
                        || !parameters[index].automation.points.is_empty()
                    {
                        return Err(EditError::BsbDesignConflict);
                    }
                    delete_parameters.insert(index);
                }
            }
        }
    }
    let mut index = 0;
    parameters.retain(|_| {
        let keep = !delete_parameters.contains(&index);
        index += 1;
        keep
    });
    if let Some(preset) = presets {
        visit_preset_settings_mut(preset, &mut |settings| {
            settings.retain(|(key, _)| !delete_settings.contains(key));
        });
    }
    detach(root, &selected);
    Ok(true)
}

fn rename(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    id: &str,
    name: &str,
) -> Result<bool, EditError> {
    let widget = find(root, id).ok_or(EditError::MissingBsbWidget)?;
    let old = widget.meta.name.as_str();
    if name == old {
        return Ok(false);
    }
    if !valid_authored_key(name) {
        return Err(EditError::InvalidBsbDesign);
    }
    let reserved = reserved_names(root, parameters, presets.as_ref(), Some(id));
    validate_key_budget(root, Some(id), widget, name)?;
    if !available(widget, name, &reserved) {
        return Err(EditError::BsbDesignConflict);
    }
    let change_preset_keys =
        has_preset_value(widget) && preset_names(presets.as_ref()).contains(old);
    if change_preset_keys && preset_name_counts(root).get(old) != Some(&1) {
        return Err(EditError::BsbDesignConflict);
    }
    let bindings = Bindings::new(root, parameters);
    let mut rename_parameters = Vec::new();
    for (suffix, numeric) in slots(widget) {
        if let Some(index) = bindings
            .resolve(old, &suffix, numeric)
            .map_err(|_| EditError::BsbDesignConflict)?
        {
            // Trimming a legacy alias must not turn a literal replacement into
            // an automation read. Only move an existing authored binding.
            if authored_key(old, &suffix).as_deref() != Some(parameters[index].name.as_str()) {
                return Err(EditError::BsbDesignConflict);
            }
            rename_parameters.push((index, format!("{name}{suffix}")));
        }
    }
    for (index, next) in rename_parameters {
        parameters[index].name = next;
    }
    if change_preset_keys && let Some(preset) = presets {
        visit_preset_settings_mut(preset, &mut |settings| {
            if let Some((key, _)) = settings.iter_mut().find(|(key, _)| key == old) {
                name.clone_into(key);
                settings
                    .sort_by(|(left, _), (right, _)| left.encode_utf16().cmp(right.encode_utf16()));
            }
        });
    }
    let widget = find_mut(root, id).expect("validated widget still exists");
    name.clone_into(&mut widget.meta.name);
    sync_new_parameters(widget, parameters);
    Ok(true)
}

fn find<'a>(root: &'a Widget, id: &str) -> Option<&'a Widget> {
    let Settings::Group { children, .. } = &root.settings else {
        return None;
    };
    children.iter().find_map(|child| {
        if child.meta.id.as_deref() == Some(id) {
            Some(child)
        } else {
            find(child, id)
        }
    })
}

fn walk<'a>(widget: &'a Widget, visit: &mut impl FnMut(&'a Widget)) {
    visit(widget);
    if let Settings::Group { children, .. } = &widget.settings {
        for child in children {
            walk(child, visit);
        }
    }
}

fn collect_targets<'a>(widget: &'a Widget, ids: &HashSet<&str>, targets: &mut Vec<&'a Widget>) {
    if let Settings::Group { children, .. } = &widget.settings {
        for child in children {
            if child.meta.id.as_deref().is_some_and(|id| ids.contains(id)) {
                targets.push(child);
            } else {
                collect_targets(child, ids, targets);
            }
        }
    }
}

fn detach(widget: &mut Widget, ids: &HashSet<&str>) {
    if let Settings::Group { children, .. } = &mut widget.settings {
        children.retain(|child| !child.meta.id.as_deref().is_some_and(|id| ids.contains(id)));
        for child in children {
            detach(child, ids);
        }
    }
}

fn valid_authored_key(value: &str) -> bool {
    !value.is_empty()
        && binding_name(value) == value
        && valid_text(value)
        && !value.contains(['<', '>', '\t', '\n', '\r'])
}

fn reserve_id(base: &str, reserved: &mut HashSet<String>) -> String {
    if reserved.insert(base.to_owned()) {
        return base.to_owned();
    }
    (1..)
        .map(|index| format!("{base}-{index}"))
        .find(|candidate| reserved.insert(candidate.clone()))
        .expect("finite set of identities")
}

fn sync_new_parameters(widget: &mut Widget, parameters: &mut Vec<Parameter>) {
    if !widget.meta.automate || matches!(widget.settings, Settings::Group { .. }) {
        return;
    }
    let id = widget
        .meta
        .id
        .as_deref()
        .expect("editable widget has an ID");
    let prefix = format!("bsb-design-{id}");
    let previous = parameters.len();
    widget.sync(parameters, &prefix);
    if parameters.len() > previous {
        let (existing, added) = parameters.split_at_mut(previous);
        let mut ids = existing
            .iter()
            .map(|parameter| parameter.id.clone())
            .collect();
        for parameter in added {
            if matches!(widget.settings, Settings::Check { .. }) {
                parameter.set_control_resolution(crate::project::mixer::Resolution::unit(), None);
            }
            parameter.id = reserve_id(&parameter.id, &mut ids);
        }
    }
}

/// Every slot uses the authored base name in compilation. Numeric controls also
/// support the trimmed base name for legacy parameter lookup.
fn slots(widget: &Widget) -> Vec<(String, bool)> {
    match &widget.settings {
        Settings::Group { .. } | Settings::Label(..) => vec![],
        Settings::SliderBank(bank) => (0..bank.sliders.len())
            .map(|index| (format!("_{index}"), true))
            .collect(),
        Settings::XyController(_) => vec![("X".into(), true), ("Y".into(), true)],
        Settings::Lines(lines) => lines
            .lines
            .iter()
            .map(|line| (format!("_{}", line.name), false))
            .collect(),
        Settings::Text(..) | Settings::Channel(..) | Settings::File { .. } => {
            vec![(String::new(), false)]
        }
        Settings::Number { .. }
        | Settings::Dial { .. }
        | Settings::Check { .. }
        | Settings::Dropdown(_) => vec![(String::new(), true)],
    }
}

fn authored_key(name: &str, suffix: &str) -> Option<String> {
    (!name.is_empty() || !suffix.is_empty()).then(|| format!("{name}{suffix}"))
}

fn reserved_names(
    root: &Widget,
    parameters: &[Parameter],
    presets: Option<&Preset>,
    excluded: Option<&str>,
) -> HashSet<String> {
    let mut keys: HashSet<_> = parameters
        .iter()
        .map(|parameter| parameter.name.clone())
        .collect();
    // Assignment expansion runs after BSB placeholders.
    keys.extend(["INSTR_ID".to_owned(), "INSTR_NAME".to_owned()]);
    keys.extend(preset_names(presets).into_iter().map(str::to_owned));
    walk(root, &mut |widget| {
        if excluded.is_some() && widget.meta.id.as_deref() == excluded {
            return;
        }
        let authored = &widget.meta.name;
        let trimmed = binding_name(authored);
        if !trimmed.is_empty() {
            keys.insert(trimmed.to_owned());
        }
        for (suffix, numeric) in slots(widget) {
            keys.extend(authored_key(authored, &suffix));
            if numeric && !trimmed.is_empty() && trimmed != authored {
                keys.extend(authored_key(trimmed, &suffix));
            }
        }
    });
    keys
}

fn available(widget: &Widget, name: &str, reserved: &HashSet<String>) -> bool {
    if reserved.contains(name) {
        return false;
    }
    let mut seen = HashSet::new();
    slots(widget).into_iter().all(|(suffix, _)| {
        let key = format!("{name}{suffix}");
        !reserved.contains(&key) && seen.insert(key)
    })
}

fn validate_key_budget(
    root: &Widget,
    excluded: Option<&str>,
    proposed: &Widget,
    name: &str,
) -> Result<(), EditError> {
    let expanded = |widget: &Widget, name: &str| match &widget.settings {
        Settings::SliderBank(bank) => bank.expanded_key_bytes(name.len()),
        Settings::XyController(_) => name.len().saturating_add(1).saturating_mul(2),
        Settings::Lines(lines) => lines.expanded_key_bytes(name.len()),
        _ => 0,
    };
    let mut used = expanded(proposed, name);
    walk(root, &mut |widget| {
        if excluded.is_none() || widget.meta.id.as_deref() != excluded {
            used = used.saturating_add(expanded(widget, &widget.meta.name));
        }
    });
    if used > MAX_EXPANDED_KEY_BYTES {
        return Err(EditError::InvalidBsbDesign);
    }
    Ok(())
}

fn has_preset_value(widget: &Widget) -> bool {
    !matches!(
        widget.settings,
        Settings::Group { .. } | Settings::Label(..) | Settings::Channel(_)
    )
}

fn preset_name_counts(root: &Widget) -> HashMap<&str, usize> {
    let mut names = HashMap::new();
    walk(root, &mut |widget| {
        if has_preset_value(widget) || matches!(widget.settings, Settings::Channel(_)) {
            *names.entry(widget.meta.name.as_str()).or_default() += 1;
        }
    });
    names
}

fn preset_names(presets: Option<&Preset>) -> HashSet<&str> {
    fn collect<'a>(preset: &'a Preset, names: &mut HashSet<&'a str>) {
        match preset {
            Preset::Group { children, .. } => {
                for child in children {
                    collect(child, names);
                }
            }
            Preset::Value { settings, .. } => {
                names.extend(settings.iter().map(|(key, _)| key.as_str()));
            }
        }
    }
    let mut names = HashSet::new();
    if let Some(presets) = presets {
        collect(presets, &mut names);
    }
    names
}

fn visit_preset_settings_mut(
    preset: &mut Preset,
    visit: &mut impl FnMut(&mut Vec<(String, String)>),
) {
    match preset {
        Preset::Group { children, .. } => {
            for child in children {
                visit_preset_settings_mut(child, visit);
            }
        }
        Preset::Value { settings, .. } => visit(settings),
    }
}
