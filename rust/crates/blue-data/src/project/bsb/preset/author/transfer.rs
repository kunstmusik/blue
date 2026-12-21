use super::{EditError, Element, MAX_EXPANDED_BYTES, Preset, Writer, tree, valid_identity};
use std::collections::{HashMap, HashSet};

pub(in crate::project) fn export(
    presets: Option<&Preset>,
    path: &[usize],
) -> Result<String, EditError> {
    let source = tree::at(presets.ok_or(EditError::MissingBsbPreset)?, path)?;
    let mut entry = source.clone();
    let ids = tree::ids(source);
    tree::clear_selections(&mut entry, &|id| !ids.contains(id));
    let mut writer = Writer::default();
    entry.write(&mut writer);
    let xml = writer.finish();
    read(&xml)?;
    Ok(xml)
}

pub(super) fn import(presets: &Preset, xml: &str, seed: &str) -> Result<Preset, EditError> {
    if !valid_identity(seed) {
        return Err(EditError::InvalidBsbPreset);
    }
    let mut copy = read(xml)?;
    rekey_copy(&mut copy, seed, &tree::ids(presets))?;
    Ok(copy)
}

impl Preset {
    /// Duplicate a whole tree into another builder, including group selections.
    pub(in crate::project) fn rekey_copy(&mut self, seed: &str) -> Result<(), EditError> {
        if !valid_identity(seed) {
            return Err(EditError::InvalidBsbPreset);
        }
        rekey_copy(self, seed, &HashSet::new())
    }
}

fn rekey_copy(copy: &mut Preset, seed: &str, existing: &HashSet<&str>) -> Result<(), EditError> {
    let ids = tree::ids(copy);
    if ids.len().saturating_mul(seed.len()) > MAX_EXPANDED_BYTES {
        return Err(EditError::InvalidBsbPreset);
    }
    let mut next = 0;
    let mut replacements = HashMap::new();
    reserve(copy, seed, &mut next, &mut |old, new| {
        if ids.contains(new.as_str()) || existing.contains(new.as_str()) {
            return Err(EditError::InvalidBsbPreset);
        }
        replacements.insert(old.to_owned(), new);
        Ok(())
    })?;
    rekey(copy, &replacements);
    Ok(())
}

fn read(xml: &str) -> Result<Preset, EditError> {
    let node = Element::parse(xml).map_err(|_| EditError::InvalidBsbPreset)?;
    if !matches!(node.name.as_str(), "preset" | "presetGroup") {
        return Err(EditError::InvalidBsbPreset);
    }
    Preset::read(&node).map_err(|_| EditError::InvalidBsbPreset)
}

fn reserve(
    entry: &Preset,
    seed: &str,
    next: &mut usize,
    record: &mut impl FnMut(&str, String) -> Result<(), EditError>,
) -> Result<(), EditError> {
    match entry {
        Preset::Value { id, .. } => {
            let fresh = format!("preset:{seed}:{next}");
            *next = next.checked_add(1).ok_or(EditError::InvalidBsbPreset)?;
            record(id, fresh)
        }
        Preset::Group { children, .. } => {
            for child in children {
                reserve(child, seed, next, record)?;
            }
            Ok(())
        }
    }
}

fn rekey(entry: &mut Preset, replacements: &HashMap<String, String>) {
    match entry {
        Preset::Value { id, .. } => {
            if let Some(new) = replacements.get(id) {
                new.clone_into(id);
            }
        }
        Preset::Group {
            selected, children, ..
        } => {
            if let Some(new) = replacements.get(selected) {
                new.clone_into(selected);
            }
            for child in children {
                rekey(child, replacements);
            }
        }
    }
}
