//! Convert and paste Machines with Score placement history.
use super::{
    Content, Detached, IdentityIndex, Inverse, Kind, Object, Score, ScoreNode, ScoreNodeKind,
    SelectionChange, attach, current_layer, detach, layer_path, library, parse_layer,
    placement_target_id, target_key,
};
use crate::project::score::{machine::Machine, structure::NewPlacement};
use crate::project::{BlueData, EditError, InstrumentClipboard, editing::identity::DetachedKeys};
use std::sync::Arc;

pub(super) fn convert(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    target: &str,
) -> Result<(Inverse, SelectionChange), EditError> {
    let key = target
        .strip_prefix("placement:")
        .and_then(|id| target_key(document, id))
        .ok_or(EditError::InvalidScoreTarget)?;
    let (layer, _) = index
        .placement_slot(key)
        .ok_or(EditError::MissingScoreTarget)?;
    let path = index
        .score_path(key, Kind::Placement)
        .ok_or(EditError::MissingScoreTarget)?;
    let source = score
        .placed_object(&path)
        .ok_or(EditError::MissingScoreTarget)?;
    let object = Object {
        basic: source.basic.clone(),
        content: Content::Machine(Box::new(Machine::from_score_object(&source.content)?)),
    };
    library::validate_placement(score, &layer_path(index, layer)?, &object)?;

    // Match Electron's insertion order for equal-time objects while keeping
    // the selected placement identity. These sources have no keyed children.
    let old = detach(score, index, key);
    let position = current_layer(score, index, layer).append_position();
    let target = placement_target_id(document, key, &object);
    attach(
        score,
        index,
        Detached {
            keys: old.keys.clone(),
            object,
            layer,
            position,
        },
    );
    Ok((
        Inverse::Replace {
            remove: Arc::from([key]),
            restore: Arc::from([old]),
        },
        SelectionChange::Added {
            targets: vec![target],
        },
    ))
}

pub(super) fn paste_bsb(
    project: &mut BlueData,
    index: &mut IdentityIndex,
    document: &str,
    layer: &str,
    start: f64,
    clipboard: &InstrumentClipboard,
) -> Result<(Inverse, SelectionChange), EditError> {
    if !start.is_finite() || start < 0. {
        return Err(EditError::InvalidPlacementBounds);
    }
    let layer = parse_layer(document, layer)?;
    let path = layer_path(index, layer)?;
    // Derive copy IDs from the reserved placement. Failed validation leaves
    // both the score and the identity allocator untouched.
    let (object, keys) = index.allocate(|next| {
        let seed = format!("machine-copy-{next}");
        let template = clipboard.read_machine_template(project, &seed)?;
        let mut object = NewPlacement::Machine.object(start, 0x404040);
        object.content = Content::Machine(Box::new(Machine::from_bsb(template)));
        library::validate_placement(&project.score, &path, &object)?;
        let keys = DetachedKeys::score_node(ScoreNode(ScoreNodeKind::Placement(&object)), next)?;
        Ok((object, keys))
    })?;

    let id = keys.id();
    let target = placement_target_id(document, id, &object);
    let position = current_layer(&mut project.score, index, layer).append_position();
    attach(
        &mut project.score,
        index,
        Detached {
            keys,
            object,
            layer,
            position,
        },
    );
    Ok((
        Inverse::Remove(Arc::from([id])),
        SelectionChange::Added {
            targets: vec![target],
        },
    ))
}
