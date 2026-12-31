use super::{EditError, Preset};
use std::collections::HashSet;

type Settings = Vec<(String, String)>;

pub(super) fn children(entry: &Preset) -> Result<&[Preset], EditError> {
    match entry {
        Preset::Group { children, .. } => Ok(children),
        Preset::Value { .. } => Err(EditError::InvalidBsbPreset),
    }
}

pub(super) fn children_mut(entry: &mut Preset) -> Result<&mut Vec<Preset>, EditError> {
    match entry {
        Preset::Group { children, .. } => Ok(children),
        Preset::Value { .. } => Err(EditError::InvalidBsbPreset),
    }
}

pub(super) fn at<'a>(mut entry: &'a Preset, path: &[usize]) -> Result<&'a Preset, EditError> {
    for &index in path {
        entry = children(entry)?
            .get(index)
            .ok_or(EditError::MissingBsbPreset)?;
    }
    Ok(entry)
}

pub(super) fn at_mut<'a>(
    mut entry: &'a mut Preset,
    path: &[usize],
) -> Result<&'a mut Preset, EditError> {
    for &index in path {
        entry = children_mut(entry)?
            .get_mut(index)
            .ok_or(EditError::MissingBsbPreset)?;
    }
    Ok(entry)
}

pub(super) fn find<'a>(entry: &'a Preset, id: &str) -> Option<&'a Settings> {
    match entry {
        Preset::Value {
            id: key, settings, ..
        } if key == id => Some(settings),
        Preset::Value { .. } => None,
        Preset::Group { children, .. } => children.iter().find_map(|child| find(child, id)),
    }
}

pub(super) fn find_mut<'a>(entry: &'a mut Preset, id: &str) -> Option<&'a mut Settings> {
    match entry {
        Preset::Value {
            id: key, settings, ..
        } if key == id => Some(settings),
        Preset::Value { .. } => None,
        Preset::Group { children, .. } => children.iter_mut().find_map(|child| find_mut(child, id)),
    }
}

pub(super) fn ids(entry: &Preset) -> HashSet<&str> {
    fn collect<'a>(entry: &'a Preset, ids: &mut HashSet<&'a str>) {
        match entry {
            Preset::Value { id, .. } => {
                ids.insert(id);
            }
            Preset::Group { children, .. } => {
                for child in children {
                    collect(child, ids);
                }
            }
        }
    }
    let mut ids = HashSet::new();
    collect(entry, &mut ids);
    ids
}

pub(super) fn select(root: &mut Preset, id: &str) {
    if let Preset::Group {
        selected, modified, ..
    } = root
    {
        id.clone_into(selected);
        *modified = false;
    }
}

pub(super) fn clear_selections(entry: &mut Preset, clear: &impl Fn(&str) -> bool) {
    if let Preset::Group {
        selected,
        modified,
        children,
        ..
    } = entry
    {
        if !selected.is_empty() && clear(selected) {
            selected.clear();
            *modified = false;
        }
        for child in children {
            clear_selections(child, clear);
        }
    }
}

pub(super) fn visit_settings(
    entry: &mut Preset,
    visit: &mut impl FnMut(&mut Settings) -> Result<(), EditError>,
) -> Result<(), EditError> {
    match entry {
        Preset::Value { settings, .. } => visit(settings),
        Preset::Group { children, .. } => {
            for child in children {
                visit_settings(child, visit)?;
            }
            Ok(())
        }
    }
}

pub(super) fn insert_named(siblings: &mut Vec<Preset>, entry: Preset) {
    let (Preset::Value { name, .. } | Preset::Group { name, .. }) = &entry;
    let lower = name.to_lowercase();
    let index = siblings.iter().position(|sibling| match (sibling, &entry) {
        (Preset::Group { name, .. }, Preset::Group { .. })
        | (Preset::Value { name, .. }, Preset::Value { .. }) => name.to_lowercase() > lower,
        _ => false,
    });
    siblings.insert(index.unwrap_or(siblings.len()), entry);
}

pub(super) fn move_entry(
    root: &mut Preset,
    path: &[usize],
    destination: &[usize],
    index: usize,
) -> Result<bool, EditError> {
    let (&source_index, source_parent) = path.split_last().ok_or(EditError::InvalidBsbPreset)?;
    if destination.starts_with(path) {
        return Err(EditError::InvalidBsbPreset);
    }
    at(root, path)?;
    let len = children(at(root, destination)?)?.len();
    if index > len {
        return Err(EditError::InvalidBsbPreset);
    }
    let index = if destination == source_parent && index > source_index {
        index - 1
    } else {
        index
    };
    if destination == source_parent && index == source_index {
        return Ok(false);
    }

    // Removing an earlier sibling can shift the destination or one of its ancestors.
    let mut destination = destination.to_vec();
    if let Some((&branch, _)) = destination
        .strip_prefix(source_parent)
        .and_then(<[_]>::split_first)
        && branch > source_index
    {
        destination[source_parent.len()] -= 1;
    }
    let entry = children_mut(at_mut(root, source_parent)?)?.remove(source_index);
    children_mut(at_mut(root, &destination)?)?.insert(index, entry);
    Ok(true)
}
