//! A selection shares one visible scope. Validate every key and proposed
//! height before swapping any authored fields.
use super::*;
use crate::project::score::{
    Content, Group, Object,
    selection::{layer_path, parse_layer},
};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct StoredHeight {
    key: NodeId,
    index: i64,
    custom: Option<i64>,
}

// Root layers can span groups. Inside a PolyObject all rows must
// belong to the same owning placement.
fn scope(path: &[usize]) -> &[usize] {
    match path {
        [_, _] => &[],
        [parent @ .., _] => parent,
        [] => unreachable!("resolved layer paths contain a group and row"),
    }
}

pub(super) fn swap_batch(
    score: &mut Score,
    index: &IdentityIndex,
    document: &str,
    target: &str,
    action: &mut LayerAction,
) -> Result<Option<ChangeKind>, EditError> {
    let mut changes = Vec::new();
    match action {
        LayerAction::Edit(edit) => {
            let anchor = parse_layer(document, target)?;
            let anchor_path = layer_path(index, anchor)?;
            let mut seen = HashSet::new();
            let mut prepare = |target: &str, edit| -> Result<(), EditError> {
                let key = parse_layer(document, target)?;
                let path = layer_path(index, key)?;
                if !seen.insert(key) || scope(&path) != scope(&anchor_path) {
                    return Err(EditError::InvalidLayerTarget);
                }
                if score.in_pattern_group(&path) {
                    return Err(EditError::FixedLayerHeight);
                }
                let default = score.layer_default_height_index(&path);
                let row = LayerFields::from_node(score.node_mut(&path))?;
                if let Some(LayerValue::Height(index, custom)) =
                    row.prepare(&edit, default, false)?
                {
                    changes.push((path, StoredHeight { key, index, custom }));
                }
                Ok(())
            };
            match edit {
                LayerEdit::SetHeights { updates } => {
                    for update in updates {
                        prepare(
                            &update.target,
                            LayerEdit::SetHeight {
                                height: update.height,
                            },
                        )?;
                    }
                }
                LayerEdit::ResetHeights { layers } => {
                    for layer in layers {
                        prepare(layer, LayerEdit::ResetHeight)?;
                    }
                }
                _ => unreachable!("only height batches reach this swap"),
            }
            if !seen.contains(&anchor) {
                return Err(EditError::InvalidLayerTarget);
            }
        }
        LayerAction::Restore(LayerValue::Heights(saved)) => {
            for value in saved {
                let path = layer_path(index, value.key)?;
                if !matches!(score.node_mut(&path), Some(ScoreNodeMut::Layer(_))) {
                    return Err(EditError::HistoryStateMismatch);
                }
                changes.push((path, value.clone()));
            }
        }
        _ => unreachable!("only height batches reach this swap"),
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let mut inverse = Vec::with_capacity(changes.len());
    for (path, mut value) in changes {
        let Some(ScoreNodeMut::Layer(layer)) = score.node_mut(&path) else {
            unreachable!("height edits preserve validated row paths")
        };
        std::mem::swap(&mut layer.height_index, &mut value.index);
        std::mem::swap(&mut layer.custom_height, &mut value.custom);
        inverse.push(value);
    }
    *action = LayerAction::Restore(LayerValue::Heights(inverse));
    Ok(Some(ChangeKind::Layer))
}

pub(super) fn swap_default(
    score: &mut Score,
    index: &IdentityIndex,
    document: &str,
    target: &str,
    action: &mut LayerAction,
) -> Result<Option<ChangeKind>, EditError> {
    let (kind, id) = match target.split_once(':') {
        Some(("group", id)) => (Kind::Group, id),
        Some(("placement", id)) => (Kind::Placement, id),
        _ => return Err(EditError::InvalidGroupTarget),
    };
    let key = target_key(document, id).ok_or(EditError::InvalidGroupTarget)?;
    let path = index
        .score_path(key, kind)
        .ok_or(EditError::MissingGroupTarget)?;
    if score.in_pattern_group(&path) {
        return Err(EditError::FixedLayerHeight);
    }
    let (field, track) = match score.node_mut(&path) {
        Some(ScoreNodeMut::Group(Group::Tracks { height, .. })) => (height, true),
        Some(ScoreNodeMut::Group(Group::Poly(object))) => {
            let Content::Poly(poly) = &mut object.content else {
                return Err(EditError::InvalidGroupTarget);
            };
            (&mut poly.default_height_index, false)
        }
        Some(ScoreNodeMut::Placement(Object {
            content: Content::Poly(poly),
            ..
        })) => (&mut poly.default_height_index, false),
        _ => return Err(EditError::InvalidGroupTarget),
    };
    let next = match action {
        LayerAction::Edit(LayerEdit::SetDefaultHeight { index }) => {
            if !(0..=max_height_index(track)).contains(index) {
                return Err(if track {
                    EditError::InvalidTrackHeightIndex
                } else {
                    EditError::InvalidLayerHeightIndex
                });
            }
            *index
        }
        // A legacy project can have an out-of-preset default. Restore it exactly.
        LayerAction::Restore(LayerValue::DefaultHeight(index)) => *index,
        _ => unreachable!("only group defaults reach this swap"),
    };
    let Some(previous) = replace_if_changed(field, next) else {
        return Ok(None);
    };
    *action = LayerAction::Restore(LayerValue::DefaultHeight(previous));
    Ok(Some(ChangeKind::Layer))
}
