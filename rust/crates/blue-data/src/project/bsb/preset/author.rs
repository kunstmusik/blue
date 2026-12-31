//! User-authored operations on the ordered preset tree.
mod transfer;
mod tree;

use super::{Element, Preset, Writer};
use crate::project::EditError;
use crate::project::bsb::widget::Widget;
use crate::project::format::is_ecmascript_whitespace;
use crate::project::mixer::Parameter;
use crate::project::xml::{MAX_NODES, valid_text};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use tree::{at, at_mut, children, children_mut, visit_settings};

pub(in crate::project) use transfer::export;

// Bound expansion from repeating a submitted ID seed or capture payload.
// This matches the reader's aggregate diagnostic-path byte budget.
const MAX_EXPANDED_BYTES: usize = 24 * 1024 * 1024;

/// Preset paths index the ordered list of folders and values within the
/// revision captured by the enclosing project operation. The root is `[]`.
#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BsbPresetEdit {
    AddPreset {
        parent: Vec<usize>,
        name: String,
        id: String,
    },
    AddFolder {
        parent: Vec<usize>,
        name: String,
    },
    Update {
        id: String,
    },
    Synchronize {},
    Rename {
        path: Vec<usize>,
        name: String,
    },
    Move {
        path: Vec<usize>,
        parent: Vec<usize>,
        /// Insertion slot in the destination before removing the source.
        index: usize,
    },
    Remove {
        path: Vec<usize>,
    },
    Import {
        parent: Vec<usize>,
        xml: String,
        seed: String,
    },
}

impl BsbPresetEdit {
    pub(in crate::project) fn label(&self) -> &'static str {
        match self {
            Self::AddPreset { .. } => "Add BlueSynthBuilder preset",
            Self::AddFolder { .. } => "Add BlueSynthBuilder preset folder",
            Self::Update { .. } => "Update BlueSynthBuilder preset",
            Self::Synchronize {} => "Synchronize BlueSynthBuilder presets",
            Self::Rename { .. } => "Rename BlueSynthBuilder preset entry",
            Self::Move { .. } => "Move BlueSynthBuilder preset entry",
            Self::Remove { .. } => "Remove BlueSynthBuilder preset entry",
            Self::Import { .. } => "Import BlueSynthBuilder preset entry",
        }
    }
}

/// The arrangement prepares these changes on a detached builder before publishing.
pub(in crate::project) fn apply(
    root: &Widget,
    parameters: &[Parameter],
    presets: &mut Option<Preset>,
    edit: &BsbPresetEdit,
) -> Result<bool, EditError> {
    if let Some(presets) = presets {
        return edit_tree(root, parameters, presets, edit);
    }
    match edit {
        BsbPresetEdit::Synchronize {} => Ok(false),
        BsbPresetEdit::AddPreset { .. }
        | BsbPresetEdit::AddFolder { .. }
        | BsbPresetEdit::Import { .. } => {
            let mut tree = folder("Presets");
            edit_tree(root, parameters, &mut tree, edit)?;
            *presets = Some(tree);
            Ok(true)
        }
        _ => Err(EditError::MissingBsbPreset),
    }
}

fn edit_tree(
    root: &Widget,
    parameters: &[Parameter],
    presets: &mut Preset,
    edit: &BsbPresetEdit,
) -> Result<bool, EditError> {
    match edit {
        BsbPresetEdit::AddPreset { parent, name, id } => {
            if !valid_identity(id) || tree::find(presets, id).is_some() {
                return Err(EditError::InvalidBsbPreset);
            }
            let name = authored_name(name)?.to_owned();
            let siblings = children_mut(at_mut(presets, parent)?)?;
            let settings = root.capture_preset(parameters)?.values;
            tree::insert_named(
                siblings,
                Preset::Value {
                    name,
                    id: id.clone(),
                    settings,
                },
            );
            tree::select(presets, id);
            Ok(true)
        }
        BsbPresetEdit::AddFolder { parent, name } => {
            let entry = folder(authored_name(name)?);
            tree::insert_named(children_mut(at_mut(presets, parent)?)?, entry);
            Ok(true)
        }
        BsbPresetEdit::Update { id } => {
            let settings = tree::find_mut(presets, id).ok_or(EditError::MissingBsbPreset)?;
            let values = root.capture_preset(parameters)?.values;
            let changed = *settings != values;
            if changed {
                *settings = values;
            }
            let Preset::Group {
                selected, modified, ..
            } = presets
            else {
                return Err(EditError::InvalidBsbPreset);
            };
            if selected == id && *modified {
                *modified = false;
                return Ok(true);
            }
            Ok(changed)
        }
        BsbPresetEdit::Synchronize {} => synchronize(root, parameters, presets),
        BsbPresetEdit::Rename { path, name } => {
            let name = authored_name(name)?;
            let entry = at_mut(presets, path)?;
            let (Preset::Value { name: old, .. } | Preset::Group { name: old, .. }) = entry;
            if old == name {
                return Ok(false);
            }
            name.clone_into(old);
            Ok(true)
        }
        BsbPresetEdit::Move {
            path,
            parent,
            index,
        } => tree::move_entry(presets, path, parent, *index),
        BsbPresetEdit::Remove { path } => {
            let (&index, parent) = path.split_last().ok_or(EditError::InvalidBsbPreset)?;
            let siblings = children_mut(at_mut(presets, parent)?)?;
            if index >= siblings.len() {
                return Err(EditError::MissingBsbPreset);
            }
            let removed = siblings.remove(index);
            let removed_ids = tree::ids(&removed);
            tree::clear_selections(presets, &|id| removed_ids.contains(id));
            Ok(true)
        }
        BsbPresetEdit::Import { parent, xml, seed } => {
            children(at(presets, parent)?)?;
            let entry = transfer::import(presets, xml, seed)?;
            children_mut(at_mut(presets, parent)?)?.push(entry);
            Ok(true)
        }
    }
}

fn folder(name: &str) -> Preset {
    Preset::Group {
        name: name.to_owned(),
        selected: String::new(),
        modified: false,
        children: Vec::new(),
    }
}

fn authored_name(name: &str) -> Result<&str, EditError> {
    if !valid_text(name) {
        return Err(EditError::InvalidBsbPreset);
    }
    let name = name.trim_matches(is_ecmascript_whitespace);
    if !name.is_empty() {
        Ok(name)
    } else {
        Err(EditError::InvalidBsbPreset)
    }
}

fn valid_identity(id: &str) -> bool {
    !id.trim().is_empty() && valid_text(id)
}

fn synchronize(
    root: &Widget,
    parameters: &[Parameter],
    presets: &mut Preset,
) -> Result<bool, EditError> {
    if tree::ids(presets).is_empty() {
        return Ok(false);
    }
    let capture = root.capture_preset(parameters)?;
    let [mut remaining_nodes, mut remaining_bytes] = [MAX_NODES as usize, MAX_EXPANDED_BYTES];
    let mut changed = false;
    visit_settings(presets, &mut |values| {
        let old_len = values.len();
        values.retain(|(key, _)| capture.names.contains(key.as_str()));
        let removed = values.len() != old_len;
        let existing: HashSet<_> = values.iter().map(|(key, _)| key.as_str()).collect();
        let mut missing = Vec::new();
        for (key, value) in &capture.values {
            if existing.contains(key.as_str()) {
                continue;
            }
            remaining_nodes = remaining_nodes
                .checked_sub(1)
                .ok_or(EditError::InvalidBsbPreset)?;
            remaining_bytes = remaining_bytes
                .checked_sub(key.len().saturating_add(value.len()))
                .ok_or(EditError::InvalidBsbPreset)?;
            missing.push((key.clone(), value.clone()));
        }
        if removed || !missing.is_empty() {
            changed = true;
            values.extend(missing);
            values.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
        }
        Ok(())
    })?;
    Ok(changed)
}
