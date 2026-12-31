//! Sibling selection edits. Geometry stays local to each parent.
mod clipboard;

use super::{
    BsbEdit, BsbWidgetType, EditError, HashSet, Parameter, Preset, Settings, Widget, defaults,
    valid_authored_key, valid_coord, walk,
};
use crate::project::bsb::widget::design::siblings_mut;

pub(super) fn apply(
    root: &mut Widget,
    parameters: &mut Vec<Parameter>,
    presets: &mut Option<Preset>,
    edit: &BsbEdit,
) -> Result<bool, EditError> {
    match edit {
        BsbEdit::MakeGroup { widgets, group } => make_group(root, widgets, group),
        BsbEdit::BreakGroup { group } => break_group(root, group),
        BsbEdit::PasteWidgets {
            parent,
            xml,
            seed,
            x,
            y,
        } => clipboard::paste(
            root,
            parameters,
            presets.as_ref(),
            parent.as_deref(),
            xml,
            seed,
            (*x, *y),
        ),
        _ => Err(EditError::InvalidBsbDesign),
    }
}

impl Widget {
    pub(in crate::project) fn copy_widgets(&self, widgets: &[String]) -> Result<String, EditError> {
        let selected = select(self, widgets)?;
        clipboard::copy(&selected)
    }
}

/// Csound substitutes placeholders in traversal order, keeping the final
/// value of a duplicate key at its first position. A purely visual regroup
/// must not switch either the winner or a literal's downstream dependencies.
impl Widget {
    pub(in crate::project) fn validate_paste<'a>(
        &self,
        next: &Widget,
        channels: &[String],
        buffers: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), EditError> {
        let mut ids = HashSet::new();
        collect_widget_ids(self, &mut ids);
        let mut missing = false;
        walk(next, &mut |item| {
            if let Settings::Channel(channel) = &item.settings
                && item.meta.id.as_ref().is_some_and(|id| !ids.contains(id))
                && !channels.contains(channel)
            {
                missing = true;
            }
        });
        if missing {
            return Err(EditError::InvalidBsbChannel);
        }
        // A freshly renamed copy cannot acquire a previously external token.
        let old = self.design_replacement_keys();
        let added = next.design_replacement_keys();
        let values = self.design_replacement_values();
        let captures_external_token = |text: &str| {
            text.split('<')
                .skip(1)
                .filter_map(|part| part.split_once('>'))
                .any(|(token, _)| !old.contains(token) && added.contains(token))
        };
        if buffers.into_iter().any(captures_external_token)
            || values
                .iter()
                .map(String::as_str)
                .any(captures_external_token)
        {
            return Err(EditError::BsbDesignConflict);
        }
        Ok(())
    }

    pub(in crate::project) fn preserves_substitution_order(&self, next: &Widget) -> bool {
        use super::super::super::Replacements;
        let collect = |owner: &Widget| {
            let mut values = Replacements::default();
            owner.collect_replacements(&mut values, &|_| None, None);
            values
        };
        let old = collect(self);
        let new = collect(next);
        old.entries.len() == new.entries.len()
            && old.entries.iter().enumerate().all(|(i, (key, value))| {
                let Some(&j) = new.positions.get(key) else {
                    return false;
                };
                if value != &new.entries[j].1 {
                    return false;
                }
                value
                    .split('<')
                    .skip(1)
                    .filter_map(|part| part.split_once('>'))
                    .all(|(token, _)| {
                        old.positions.get(token).is_none_or(|&before| {
                            new.positions
                                .get(token)
                                .is_some_and(|&after| (i < before) == (j < after))
                        })
                    })
            })
    }
}

fn make_group(root: &mut Widget, widgets: &[String], group: &str) -> Result<bool, EditError> {
    if !valid_authored_key(group) || group.trim().is_empty() {
        return Err(EditError::InvalidBsbDesign);
    }
    let mut identities = HashSet::new();
    collect_widget_ids(root, &mut identities);
    if identities.contains(group) {
        return Err(EditError::BsbDesignConflict);
    }
    let selected = select(root, widgets)?;
    let origin = origin(selected.iter().copied());
    if !valid_coord(origin.0) || !valid_coord(origin.1) {
        return Err(EditError::InvalidBsbDesign);
    }
    let positions = selected
        .iter()
        .map(|widget| position(widget, (10 - origin.0, 10 - origin.1)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut group = defaults::widget(BsbWidgetType::Group, group, origin.0, origin.1);
    let Settings::Group { children, .. } = &mut group.settings else {
        unreachable!("group default has children");
    };
    let ids: HashSet<_> = widgets.iter().map(String::as_str).collect();
    let siblings = siblings_mut(root, &widgets[0]).ok_or(EditError::MissingBsbWidget)?;
    let mut coordinates = positions.into_iter();
    for mut widget in std::mem::take(siblings) {
        if widget.meta.id.as_deref().is_some_and(|id| ids.contains(id)) {
            let (x, y) = coordinates.next().expect("validated sibling selection");
            widget.meta.x = x;
            widget.meta.y = y;
            children.push(widget);
        } else {
            siblings.push(widget);
        }
    }
    siblings.push(group);
    Ok(true)
}

fn break_group(root: &mut Widget, group: &str) -> Result<bool, EditError> {
    let siblings = siblings_mut(root, group).ok_or(EditError::MissingBsbWidget)?;
    let index = siblings
        .iter()
        .position(|widget| widget.meta.id.as_deref() == Some(group))
        .ok_or(EditError::MissingBsbWidget)?;
    let widget = &siblings[index];
    let Settings::Group { children, .. } = &widget.settings else {
        return Err(EditError::InvalidBsbDesign);
    };
    let offset = (widget.meta.x, widget.meta.y);
    let positions = children
        .iter()
        .map(|child| position(child, offset))
        .collect::<Result<Vec<_>, _>>()?;
    let Settings::Group { children, .. } = siblings.remove(index).settings else {
        unreachable!("validated group");
    };
    for (mut child, (x, y)) in children.into_iter().zip(positions) {
        child.meta.x = x;
        child.meta.y = y;
        siblings.push(child);
    }
    Ok(true)
}

fn select<'a>(root: &'a Widget, widgets: &[String]) -> Result<Vec<&'a Widget>, EditError> {
    let selected: HashSet<_> = widgets.iter().map(String::as_str).collect();
    if selected.is_empty() || selected.len() != widgets.len() || selected.contains("") {
        return Err(EditError::InvalidBsbDesign);
    }
    let siblings = find_siblings(root, &widgets[0]).ok_or(EditError::MissingBsbWidget)?;
    let children = siblings
        .iter()
        .filter(|widget| {
            widget
                .meta
                .id
                .as_deref()
                .is_some_and(|id| selected.contains(id))
        })
        .collect::<Vec<_>>();
    if children.len() != selected.len() {
        return Err(EditError::MissingBsbWidget);
    }
    Ok(children)
}

fn find_siblings<'a>(root: &'a Widget, id: &str) -> Option<&'a [Widget]> {
    let Settings::Group { children, .. } = &root.settings else {
        return None;
    };
    if children
        .iter()
        .any(|widget| widget.meta.id.as_deref() == Some(id))
    {
        return Some(children);
    }
    children.iter().find_map(|child| find_siblings(child, id))
}

fn collect_widget_ids(root: &Widget, ids: &mut HashSet<String>) {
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
}

fn origin<'a>(widgets: impl Iterator<Item = &'a Widget>) -> (i64, i64) {
    widgets.fold((i64::MAX, i64::MAX), |(x, y), widget| {
        (x.min(widget.meta.x), y.min(widget.meta.y))
    })
}

fn position(widget: &Widget, (dx, dy): (i64, i64)) -> Result<(i64, i64), EditError> {
    // The reader and all authored positions are bounded by i32. Keep the
    // calculation wide until the final coordinates have been validated.
    let x = widget.meta.x + dx;
    let y = widget.meta.y + dy;
    if !valid_coord(x) || !valid_coord(y) {
        return Err(EditError::InvalidBsbDesign);
    }
    Ok((x, y))
}
