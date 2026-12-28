//! The application clipboard carries a detached, canonical widget forest.

use super::{collect_widget_ids, origin, position};
use crate::project::bsb::widget::design::structure::{
    MAX_EXPANDED_KEY_BYTES, authored_key, available, children_mut, reserve_id, reserved_names,
    slots, valid_authored_key, valid_coord, walk,
};
use crate::project::bsb::widget::{Dial, ReadState, Settings, Widget};
use crate::project::mixer::{Parameter, Resolution};
use crate::project::xml::{Element, Writer};
use crate::project::{EditError, bsb::Preset};
use std::collections::{HashMap, HashSet};

const ROOT: &str = "bsbClipboard";

#[derive(Clone, Copy, PartialEq, Eq)]
enum DropdownIds {
    Preserve,
    Rekey,
}

impl Widget {
    pub(in crate::project) fn reserve_widget_ids(&self, ids: &mut HashSet<String>) {
        collect_widget_ids(self, ids);
        collect_dropdown_ids(self, ids);
    }

    pub(in crate::project) fn rekey_detached_copy(
        &mut self,
        seed: &str,
        ids: &mut HashSet<String>,
    ) -> Result<(), EditError> {
        self.rekey_resource_copy(seed, ids, DropdownIds::Rekey)
    }

    pub(in crate::project) fn rekey_instrument_copy(
        &mut self,
        seed: &str,
        ids: &mut HashSet<String>,
    ) -> Result<(), EditError> {
        // Dropdown item IDs are local to each control and are referenced by
        // ID in the instrument's presets. Keep those links in the copy.
        self.rekey_resource_copy(seed, ids, DropdownIds::Preserve)
    }

    pub(in crate::project) fn rekey_machine_copy(
        &mut self,
        seed: &str,
        ids: &mut HashSet<String>,
        presets: Option<&mut Preset>,
    ) -> Result<(), EditError> {
        let Some(presets) = presets else {
            return self.rekey_detached_copy(seed, ids);
        };
        presets.reserve_dropdown_settings(ids);
        let mut previous = Vec::new();
        walk(self, &mut |widget| {
            if let Settings::Dropdown(menu) = &widget.settings {
                previous.extend(menu.items.iter().map(|item| item.id.clone()));
            }
        });
        self.rekey_detached_copy(seed, ids)?;
        let mut previous = previous.into_iter();
        let mut replacements: HashMap<String, HashMap<String, String>> = HashMap::new();
        walk(self, &mut |widget| {
            if let Settings::Dropdown(menu) = &widget.settings {
                // Rekeying preserves the traversal and order of each menu.
                let ids = previous.by_ref().take(menu.items.len());
                if !widget.meta.name.is_empty() {
                    replacements
                        .entry(widget.meta.name.clone())
                        .or_default()
                        .extend(ids.zip(menu.items.iter().map(|item| item.id.clone())));
                } else {
                    ids.for_each(drop);
                }
            }
        });
        presets.rekey_dropdown_settings(&replacements);
        presets.rekey_copy(seed)
    }

    fn rekey_resource_copy(
        &mut self,
        seed: &str,
        ids: &mut HashSet<String>,
        dropdown_ids: DropdownIds,
    ) -> Result<(), EditError> {
        self.reserve_widget_ids(ids);
        let mut count = 0;
        walk(self, &mut |widget| {
            count += 1 + match &widget.settings {
                Settings::SliderBank(bank) => bank.sliders.len(),
                Settings::Dropdown(menu) if dropdown_ids == DropdownIds::Rekey => menu.items.len(),
                _ => 0,
            };
        });
        if count.saturating_mul(seed.len()) > MAX_EXPANDED_KEY_BYTES {
            return Err(EditError::InvalidBsbDesign);
        }
        let mut next = 0;
        if self.meta.id.is_some() {
            rekey(self, seed, &mut next, ids, dropdown_ids);
        } else if let Settings::Group { children, .. } = &mut self.settings {
            for child in children {
                rekey(child, seed, &mut next, ids, dropdown_ids);
            }
        }
        Ok(())
    }
}

pub(super) fn copy(widgets: &[&Widget]) -> Result<String, EditError> {
    let xml = write(widgets.iter().copied());
    read(&xml)?;
    Ok(xml)
}

pub(super) fn paste(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: Option<&Preset>,
    parent: Option<&str>,
    xml: &str,
    seed: &str,
    (x, y): (i64, i64),
) -> Result<bool, EditError> {
    if !valid_coord(x) || !valid_coord(y) || !valid_authored_key(seed) || seed.trim().is_empty() {
        return Err(EditError::InvalidBsbDesign);
    }
    let mut widgets = read(xml)?;
    let (left, top) = origin(widgets.iter());
    for widget in &mut widgets {
        (widget.meta.x, widget.meta.y) = position(widget, (x - left, y - top))?;
    }

    let mut ids = HashSet::new();
    collect_widget_ids(root, &mut ids);
    collect_dropdown_ids(root, &mut ids);
    let mut copied_ids = 0usize;
    for widget in &widgets {
        collect_widget_ids(widget, &mut ids);
        collect_dropdown_ids(widget, &mut ids);
        walk(widget, &mut |widget| {
            copied_ids += 1;
            match &widget.settings {
                Settings::SliderBank(bank) => copied_ids += bank.sliders.len(),
                Settings::Dropdown(menu) => copied_ids += menu.items.len(),
                _ => {}
            }
        });
    }
    if copied_ids.saturating_mul(seed.len()) > MAX_EXPANDED_KEY_BYTES {
        return Err(EditError::InvalidBsbDesign);
    }
    let mut next = 0;
    let mut names = PasteNames::new(root, parameters, presets);
    for widget in &mut widgets {
        rekey(widget, seed, &mut next, &mut ids, DropdownIds::Rekey);
        names.rename_tree(widget)?;
    }
    for widget in &mut widgets {
        names.rewrite_tree(widget)?;
    }

    let children = children_mut(root, parent)?;
    let mut existing_names = parameters
        .iter()
        .map(|parameter| (parameter.name.clone(), parameter.automation.enabled))
        .collect();
    let mut existing_ids = parameters
        .iter()
        .map(|parameter| parameter.id.clone())
        .collect();
    for widget in &mut widgets {
        sync_parameters(widget, parameters, &mut existing_names, &mut existing_ids);
    }
    children.extend(widgets);
    Ok(true)
}

fn write<'a>(widgets: impl IntoIterator<Item = &'a Widget>) -> String {
    let mut writer = Writer::default();
    writer.open(ROOT, &[("version", "1")]);
    for widget in widgets {
        widget.write(&mut writer);
    }
    writer.close(ROOT);
    writer.finish()
}

fn read(xml: &str) -> Result<Vec<Widget>, EditError> {
    let root = Element::parse(xml).map_err(|_| EditError::InvalidBsbDesign)?;
    if root.name != ROOT || root.attr("version") != Some("1") || root.children.is_empty() {
        return Err(EditError::InvalidBsbDesign);
    }
    root.shape(&["version"], &["bsbObject"], &["bsbObject"])
        .map_err(|_| EditError::InvalidBsbDesign)?;
    let mut state = ReadState {
        warnings: &mut Vec::new(),
        ids: HashSet::new(),
        remaining_key_bytes: MAX_EXPANDED_KEY_BYTES,
    };
    let widgets = root
        .many("bsbObject")
        .map(|node| Widget::read(node, &mut state, false))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| EditError::InvalidBsbDesign)?;
    // Project XML also accepts historical shapes. The clipboard is produced
    // by this writer and must not silently drop or normalize external content.
    if !state.warnings.is_empty() || write(&widgets) != xml {
        return Err(EditError::InvalidBsbDesign);
    }
    Ok(widgets)
}

fn collect_dropdown_ids(widget: &Widget, ids: &mut HashSet<String>) {
    walk(widget, &mut |widget| {
        if let Settings::Dropdown(menu) = &widget.settings {
            ids.extend(menu.items.iter().map(|item| item.id.clone()));
        }
    });
}

fn rekey(
    widget: &mut Widget,
    seed: &str,
    next: &mut usize,
    ids: &mut HashSet<String>,
    dropdown_ids: DropdownIds,
) {
    let mut identity = || {
        let base = format!("{seed}-{}", *next);
        *next += 1;
        reserve_id(&base, ids)
    };
    widget.meta.id = Some(identity());
    match &mut widget.settings {
        Settings::Dial {
            style: Dial::Knob { incarnation, .. } | Dial::Slider { incarnation, .. },
            ..
        }
        | Settings::File { incarnation, .. } => {
            *incarnation = Default::default();
        }
        Settings::Group { children, .. } => {
            for child in children {
                rekey(child, seed, next, ids, dropdown_ids);
            }
        }
        Settings::SliderBank(bank) => {
            for slider in &mut bank.sliders {
                slider.meta.id = Some(identity());
            }
        }
        Settings::Dropdown(menu) if dropdown_ids == DropdownIds::Rekey => {
            for item in &mut menu.items {
                item.id = identity();
            }
        }
        _ => {}
    }
}

fn sync_parameters(
    widget: &mut Widget,
    parameters: &mut Vec<Parameter>,
    names: &mut HashMap<String, bool>,
    ids: &mut HashSet<String>,
) {
    if let Settings::Group { children, .. } = &mut widget.settings {
        for child in children {
            sync_parameters(child, parameters, names, ids);
        }
        return;
    }
    if !widget.meta.automate {
        return;
    }
    let id = widget
        .meta
        .id
        .as_deref()
        .expect("pasted widget has a new ID");
    let previous = parameters.len();
    widget.sync_tree(parameters, &format!("bsb-design-{id}"), names);
    for parameter in &mut parameters[previous..] {
        if matches!(widget.settings, Settings::Check { .. }) {
            parameter.set_control_resolution(Resolution::unit(), None);
        }
        parameter.id = reserve_id(&parameter.id, ids);
    }
}

struct PasteNames {
    reserved: HashSet<String>,
    next_suffix: HashMap<String, usize>,
    // None marks an original key with multiple owners in the detached forest.
    remapped: HashMap<String, Option<String>>,
    key_bytes: usize,
}

impl PasteNames {
    fn new(root: &Widget, parameters: &[Parameter], presets: Option<&Preset>) -> Self {
        let mut key_bytes = 0usize;
        walk(root, &mut |widget| {
            key_bytes = key_bytes.saturating_add(expanded_key_bytes(widget, &widget.meta.name));
        });
        Self {
            reserved: reserved_names(root, parameters, presets, None),
            next_suffix: HashMap::new(),
            remapped: HashMap::new(),
            key_bytes,
        }
    }

    fn rename_tree(&mut self, widget: &mut Widget) -> Result<(), EditError> {
        self.rename(widget)?;
        if let Settings::Group { children, .. } = &mut widget.settings {
            for child in children {
                self.rename_tree(child)?;
            }
        }
        Ok(())
    }

    fn rename(&mut self, widget: &mut Widget) -> Result<(), EditError> {
        let old = &widget.meta.name;
        let suffixes = slots(widget);
        let mut seen = HashSet::new();
        if !suffixes.iter().all(|(suffix, _)| seen.insert(suffix)) {
            return Err(EditError::BsbDesignConflict);
        }
        let name = if (old.is_empty() || valid_authored_key(old))
            && available(widget, old, &self.reserved)
        {
            old.clone()
        } else {
            let prefix = old.trim_end_matches(|c: char| c.is_ascii_digit());
            let prefix = if valid_authored_key(prefix) {
                prefix
            } else {
                "bsbObj"
            };
            let index = self.next_suffix.entry(prefix.to_owned()).or_insert(1);
            loop {
                let candidate = format!("{prefix}{index}");
                *index += 1;
                if available(widget, &candidate, &self.reserved) {
                    break candidate;
                }
            }
        };
        self.key_bytes = self
            .key_bytes
            .saturating_add(expanded_key_bytes(widget, &name));
        if self.key_bytes > MAX_EXPANDED_KEY_BYTES {
            return Err(EditError::InvalidBsbDesign);
        }
        for (suffix, _) in suffixes {
            if let Some(next) = authored_key(&name, &suffix) {
                if let Some(previous) = authored_key(old, &suffix) {
                    self.remapped
                        .entry(previous)
                        .and_modify(|entry| *entry = None)
                        .or_insert_with(|| Some(next.clone()));
                }
                self.reserved.insert(next);
            }
        }
        if !name.is_empty() {
            self.reserved.insert(name.clone());
        }
        widget.meta.name = name;
        Ok(())
    }

    fn rewrite_tree(&self, widget: &mut Widget) -> Result<(), EditError> {
        match &mut widget.settings {
            Settings::Group { children, .. } => {
                for child in children {
                    self.rewrite_tree(child)?;
                }
            }
            Settings::Text(value, _) => {
                if let Some(next) = self.rewrite(value)? {
                    *value = next;
                }
            }
            Settings::Dropdown(menu) => {
                for item in &mut menu.items {
                    if let Some(next) = self.rewrite(&item.value)? {
                        item.value = next;
                    }
                }
            }
            // These values also identify external resources. Rewriting them
            // as code tokens could retarget the file or mixer destination.
            Settings::File { path, .. } | Settings::Channel(path) => {
                if self.rewrite(path)?.is_some() {
                    return Err(EditError::BsbDesignConflict);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn rewrite(&self, value: &str) -> Result<Option<String>, EditError> {
        let mut start = None;
        let mut end = 0;
        let mut output = String::new();
        for (at, character) in value.match_indices(['<', '>']) {
            if character == "<" {
                start = Some(at);
            } else if let Some(open) = start.take() {
                let key = &value[open + 1..at];
                if let Some(next) = self.remapped.get(key) {
                    let next = next.as_deref().ok_or(EditError::BsbDesignConflict)?;
                    if next != key {
                        output.push_str(&value[end..open + 1]);
                        output.push_str(next);
                        end = at;
                    }
                } else if self
                    .remapped
                    .values()
                    .any(|target| target.as_deref() == Some(key))
                {
                    return Err(EditError::BsbDesignConflict);
                }
            }
        }
        if end == 0 {
            return Ok(None);
        }
        output.push_str(&value[end..]);
        Ok(Some(output))
    }
}

fn expanded_key_bytes(widget: &Widget, name: &str) -> usize {
    match &widget.settings {
        Settings::SliderBank(bank) => bank.expanded_key_bytes(name.len()),
        Settings::XyController(_) => name.len().saturating_add(1).saturating_mul(2),
        Settings::Lines(lines) => lines.expanded_key_bytes(name.len()),
        _ => 0,
    }
}
