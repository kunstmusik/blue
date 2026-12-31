//! Stage structural changes on the builder detached by the arrangement command.
mod properties;
mod structure;

use super::{Settings, Widget};
use crate::project::{
    BsbEdit, BsbLineSeparator, BsbProperty, BsbWidgetType, EditError, bsb::Preset, mixer::Parameter,
};
use std::collections::HashMap;

impl Widget {
    pub(in crate::project::bsb) fn edit_design(
        &mut self,
        parameters: &mut Vec<Parameter>,
        presets: &mut Option<Preset>,
        edit: &BsbEdit,
    ) -> Result<bool, EditError> {
        match edit {
            BsbEdit::MakeGroup { .. }
            | BsbEdit::BreakGroup { .. }
            | BsbEdit::PasteWidgets { .. }
            | BsbEdit::AddWidget { .. }
            | BsbEdit::RemoveWidgets { .. }
            | BsbEdit::RenameWidget { .. }
            | BsbEdit::DropdownItem { .. }
            | BsbEdit::LineDefinition { .. } => structure::apply(self, parameters, presets, edit),
            BsbEdit::SetProperty {
                property: BsbProperty::SliderCount { .. },
                ..
            } => structure::apply(self, parameters, presets, edit),
            BsbEdit::Resize { .. } | BsbEdit::ResizeFrom { .. } | BsbEdit::SetProperty { .. } => {
                properties::apply(self, parameters, presets, edit)
            }
            BsbEdit::MoveWidgets { positions } => {
                if positions.is_empty() {
                    return Err(EditError::InvalidBsbDesign);
                }
                let mut seen = HashMap::new();
                for item in positions {
                    if !valid_coord(item.x)
                        || !valid_coord(item.y)
                        || seen.insert(item.widget.as_str(), item).is_some()
                    {
                        return Err(EditError::InvalidBsbDesign);
                    }
                }
                let siblings =
                    siblings_mut(self, &positions[0].widget).ok_or(EditError::MissingBsbWidget)?;
                let mut changed = false;
                for widget in siblings {
                    if let Some(id) = &widget.meta.id
                        && let Some(item) = seen.remove(id.as_str())
                    {
                        changed |= (widget.meta.x, widget.meta.y) != (item.x, item.y);
                        widget.meta.x = item.x;
                        widget.meta.y = item.y;
                    }
                }
                if !seen.is_empty() {
                    return Err(EditError::MissingBsbWidget);
                }
                Ok(changed)
            }
            _ => Err(EditError::InvalidBsbDesign),
        }
    }
}

fn valid_coord(n: i64) -> bool {
    (0..=i64::from(i32::MAX)).contains(&n)
}

fn children_mut<'a>(
    root: &'a mut Widget,
    parent: Option<&str>,
) -> Result<&'a mut Vec<Widget>, EditError> {
    let owner = match parent {
        Some(id) => find_mut(root, id).ok_or(EditError::MissingBsbWidget)?,
        None => root,
    };
    let Settings::Group { children, .. } = &mut owner.settings else {
        return Err(EditError::InvalidBsbDesign);
    };
    Ok(children)
}

fn siblings_mut<'a>(root: &'a mut Widget, id: &str) -> Option<&'a mut Vec<Widget>> {
    let Settings::Group { children, .. } = &mut root.settings else {
        return None;
    };
    if children.iter().any(|w| w.meta.id.as_deref() == Some(id)) {
        return Some(children);
    }
    children
        .iter_mut()
        .find_map(|child| siblings_mut(child, id))
}

fn find_mut<'a>(root: &'a mut Widget, id: &str) -> Option<&'a mut Widget> {
    siblings_mut(root, id)?
        .iter_mut()
        .find(|w| w.meta.id.as_deref() == Some(id))
}
