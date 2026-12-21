//! Atomic edits of placed phrases and shared SoundObject definitions.
mod clipboard;
mod transform;
pub use transform::SelectionTransform;

use super::{
    Content, Object, Score,
    library::edit as library,
    nodes::{ScoreNode, ScoreNodeKind},
    placement::{
        Coordinate,
        edit::{checked_end, coordinate_at},
    },
    structure::{LayerPosition, edit_layer},
};
use crate::project::{
    ChangeKind, EditError, PlacementKey, ProjectDocument,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
    operation::{named, named_patch},
};
pub use clipboard::{ScoreClipboard, ScoreClipboardEntry};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

macro_rules! clipboard_fields {
    ($name:ident { $($field:ident : $type:ty),+ $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(pub $field: $type),+
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                struct Fields {
                    $($field: $type),+
                }
                let Fields { $($field),+ } = named(deserializer)?;
                Ok(Self { $($field),+ })
            }
        }
    };
}
pub(super) use clipboard_fields;

clipboard_fields!(SelectionMove {
    target: String,
    layer: String
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SelectionEdit {
    Transform {
        targets: Vec<String>,
        #[serde(deserialize_with = "named")]
        transform: SelectionTransform,
    },
    ConvertToPolyObject {
        targets: Vec<String>,
        layer: String,
    },
    Move {
        moves: Vec<SelectionMove>,
        delta: f64,
    },
    Remove {
        targets: Vec<String>,
    },
    Paste {
        clipboard: ScoreClipboard,
        layer: String,
        start: f64,
    },
    AddShared {
        xml: String,
    },
    ReplaceShared {
        id: String,
        xml: String,
    },
    RemoveShared {
        id: String,
    },
    InsertShared {
        id: String,
        layer: String,
        start: f64,
        linked: bool,
    },
    InsertSoundObject {
        xml: String,
        layer: String,
        start: f64,
    },
}

impl SelectionEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Transform { transform, .. } => transform.label(),
            Self::ConvertToPolyObject { .. } => "Convert to PolyObject",
            Self::Move { .. } => "Move Score Objects",
            Self::Remove { .. } => "Remove Score Objects",
            Self::Paste { .. } => "Paste Score Objects",
            Self::AddShared { .. } => "Add Project SoundObject",
            Self::ReplaceShared { .. } => "Edit Project SoundObject",
            Self::RemoveShared { .. } => "Remove Project SoundObject",
            Self::InsertShared { linked: true, .. } => "Insert Shared SoundObject",
            Self::InsertShared { linked: false, .. } | Self::InsertSoundObject { .. } => {
                "Insert Library SoundObject"
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SelectionPatch {
    pub document: String,
    pub revision: u32,
    pub op: SelectionEdit,
}

named_patch! { SelectionPatch {
    #[serde(deserialize_with = "named")]
    op: SelectionEdit,
} }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SelectionChange {
    Moved { targets: Vec<String> },
    Added { targets: Vec<String> },
    Removed { targets: Vec<String> },
    SharedDefinition { id: String },
}

#[derive(Clone, Debug)]
pub(in crate::project) enum SelectionAction {
    Edit(SelectionEdit),
    History(SelectionHistory),
}

/// Only the originating document's linear history can replay these values.
#[derive(Clone, Debug)]
pub(in crate::project) struct SelectionHistory(Inverse);

#[derive(Clone, Debug)]
enum Inverse {
    Replace {
        remove: Arc<[NodeId]>,
        restore: Arc<[Detached]>,
    },
    Move(Arc<[Relocation]>),
    Remove(Arc<[NodeId]>),
    Restore(Arc<[Detached]>),
    Definition(library::DefinitionHistory),
}

#[derive(Clone, Copy, Debug)]
struct Relocation {
    key: NodeId,
    layer: NodeId,
    start: Coordinate,
    // A new command retains its current slot on the same layer and appends
    // across layers. History carries the exact slot and clip boundary.
    position: Option<LayerPosition>,
}

#[derive(Clone, Debug)]
struct Detached {
    keys: DetachedKeys,
    object: Object,
    layer: NodeId,
    position: LayerPosition,
}

struct Source {
    key: NodeId,
    layer: NodeId,
    path: Vec<usize>,
    input: usize,
}

pub(super) struct Surface {
    layers: Vec<NodeId>,
    rows: HashMap<NodeId, usize>,
}

impl Surface {
    pub(super) fn for_layer(index: &IdentityIndex, layer: NodeId) -> Result<Self, EditError> {
        let path = layer_path(index, layer)?;
        let layers: Vec<_> = if path.len() == 2 {
            index
                .groups()
                .iter()
                .flat_map(|key| index.children(*key))
                .copied()
                .collect()
        } else {
            let mut parent = index.groups()[path[0]];
            for &slot in &path[1..path.len() - 1] {
                parent = index.children(parent)[slot];
            }
            index.children(parent).to_vec()
        };
        let rows = layers
            .iter()
            .enumerate()
            .map(|(row, &key)| (key, row))
            .collect();
        Ok(Self { layers, rows })
    }

    pub(super) fn row(&self, layer: NodeId) -> Result<usize, EditError> {
        self.rows
            .get(&layer)
            .copied()
            .ok_or(EditError::MixedScoreSurfaces)
    }
}

impl ProjectDocument {
    pub fn selection_patch(&self, op: SelectionEdit) -> SelectionPatch {
        SelectionPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    pub(in crate::project) fn swap_selection(
        &mut self,
        action: &mut SelectionAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let score = &mut project.score;
        let index = &mut self.identities;
        let document = &self.document;
        let (inverse, change) = match action {
            SelectionAction::Edit(SelectionEdit::Transform { targets, transform }) => {
                let (sources, _) =
                    resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
                let plan = transform.plan(score, &sources)?;
                if plan.is_empty() {
                    return Ok(None);
                }
                let inverse = relocate(score, index, &plan);
                let targets = target_ids(document, sources.iter().map(|s| s.key));
                (
                    Inverse::Move(inverse.into()),
                    SelectionChange::Moved { targets },
                )
            }
            SelectionAction::Edit(SelectionEdit::ConvertToPolyObject { targets, layer }) => {
                transform::group(score, index, document, targets, layer)?
            }
            SelectionAction::Edit(SelectionEdit::Move { moves, delta }) => {
                let (source, surface) = resolve_selection(
                    score,
                    index,
                    document,
                    moves.iter().map(|movement| movement.target.as_str()),
                )?;
                let plan = prepare_move(score, index, document, &source, &surface, moves, *delta)?;
                if plan.is_empty() {
                    return Ok(None);
                }
                let inverse = relocate(score, index, &plan);
                let targets = target_ids(document, source.iter().map(|item| item.key));
                (
                    Inverse::Move(inverse.into()),
                    SelectionChange::Moved { targets },
                )
            }
            SelectionAction::Edit(SelectionEdit::Remove { targets }) => {
                let (source, _) =
                    resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
                let keys = source.iter().map(|item| item.key).collect::<Vec<_>>();
                remove(score, index, document, &keys)
            }
            SelectionAction::Edit(SelectionEdit::Paste {
                clipboard,
                layer,
                start,
            }) => {
                let layer = parse_layer(document, layer)?;
                let copies = clipboard.prepare_paste(score, index, layer, *start)?;
                let keys = index.allocate_placements(copies.len())?;
                let mut added = Vec::with_capacity(copies.len());
                for ((layer, object), keys) in copies.into_iter().zip(keys) {
                    added.push(keys.id());
                    let position = current_layer(score, index, layer).append_position();
                    attach(
                        score,
                        index,
                        Detached {
                            keys,
                            object,
                            layer,
                            position,
                        },
                    );
                }
                let targets = target_ids(document, added.iter().copied());
                (
                    Inverse::Remove(added.into()),
                    SelectionChange::Added { targets },
                )
            }
            SelectionAction::Edit(SelectionEdit::AddShared { xml }) => {
                let (inverse, id) = library::add_definition(score, index, xml)?;
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::ReplaceShared { id, xml }) => {
                let Some((inverse, id)) = library::replace_definition(project, id, xml)? else {
                    return Ok(None);
                };
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::RemoveShared { id }) => {
                let (inverse, id) = library::remove_definition(project, id)?;
                (
                    Inverse::Definition(inverse),
                    SelectionChange::SharedDefinition { id },
                )
            }
            SelectionAction::Edit(SelectionEdit::InsertShared {
                id,
                layer,
                start,
                linked,
            }) => {
                let layer = parse_layer(document, layer)?;
                let path = layer_path(index, layer)?;
                let object = library::prepare_shared_placement(score, id, &path, *start, *linked)?;
                append_object(score, index, document, layer, object)?
            }
            SelectionAction::Edit(SelectionEdit::InsertSoundObject { xml, layer, start }) => {
                let layer = parse_layer(document, layer)?;
                let path = layer_path(index, layer)?;
                let object = library::prepare_standalone_placement(score, xml, &path, *start)?;
                append_object(score, index, document, layer, object)?
            }
            SelectionAction::History(SelectionHistory(inverse)) => match inverse {
                Inverse::Replace { remove, restore } => {
                    transform::replace(score, index, document, remove, restore)
                }
                Inverse::Move(plan) => {
                    let inverse = relocate(score, index, plan);
                    let targets = target_ids(document, plan.iter().map(|step| step.key));
                    (
                        Inverse::Move(inverse.into()),
                        SelectionChange::Moved { targets },
                    )
                }
                Inverse::Remove(keys) => remove(score, index, document, keys),
                Inverse::Restore(detached) => {
                    let keys = detached
                        .iter()
                        .map(|item| item.keys.id())
                        .collect::<Vec<_>>();
                    for item in detached.iter() {
                        attach(score, index, item.clone());
                    }
                    let targets = detached
                        .iter()
                        .map(|item| placement_target_id(document, item.keys.id(), &item.object))
                        .collect();
                    (
                        Inverse::Remove(keys.into()),
                        SelectionChange::Added { targets },
                    )
                }
                Inverse::Definition(history) => {
                    let (inverse, id) = history.replay(score);
                    (
                        Inverse::Definition(inverse),
                        SelectionChange::SharedDefinition { id },
                    )
                }
            },
        };
        index.debug_validate(project);
        *action = SelectionAction::History(SelectionHistory(inverse));
        Ok(Some(ChangeKind::Selection(change)))
    }
}

fn append_object(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    layer: NodeId,
    object: Object,
) -> Result<(Inverse, SelectionChange), EditError> {
    let keys = index.allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))?;
    let id = keys.id();
    let target = placement_target_id(document, id, &object);
    let position = current_layer(score, index, layer).append_position();
    attach(
        score,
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

fn placement_target_id(document: &str, key: NodeId, object: &Object) -> String {
    if matches!(object.content, Content::Generic(_)) {
        key.score_target_id(document)
    } else {
        PlacementKey::new(&Arc::from(document), key).to_opaque_id()
    }
}

fn target_ids(document: &str, keys: impl Iterator<Item = NodeId>) -> Vec<String> {
    keys.map(|key| key.score_target_id(document)).collect()
}

pub(super) fn parse_layer(document: &str, layer: &str) -> Result<NodeId, EditError> {
    layer
        .strip_prefix("layer:")
        .and_then(|id| target_key(document, id))
        .ok_or(EditError::InvalidLayerTarget)
}

pub(super) fn layer_path(index: &IdentityIndex, layer: NodeId) -> Result<Vec<usize>, EditError> {
    index
        .score_path(layer, Kind::Layer)
        .ok_or(EditError::MissingLayerTarget)
}

fn require_destination(score: &Score, path: &[usize]) -> Result<(), EditError> {
    if score.in_pattern_group(path) {
        return Err(EditError::PatternPlacement);
    }
    if !score.accepts_new_phrase(path) {
        return Err(EditError::LayerXmlLimit);
    }
    Ok(())
}

fn resolve_selection<'a>(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    targets: impl Iterator<Item = &'a str>,
) -> Result<(Vec<Source>, Surface), EditError> {
    let mut selection = Vec::new();
    let mut seen = HashSet::new();
    for (input, target) in targets.enumerate() {
        let key = target_key(document, target).ok_or(EditError::InvalidScoreTarget)?;
        if !seen.insert(key) {
            return Err(EditError::DuplicateScoreTarget);
        }
        let (layer, _) = index
            .placement_slot(key)
            .ok_or(EditError::MissingScoreTarget)?;
        let path = index
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingScoreTarget)?;
        score.generic_object(&path)?;
        selection.push(Source {
            key,
            layer,
            path,
            input,
        });
    }
    let first = selection.first().ok_or(EditError::EmptyScoreSelection)?;
    let surface = Surface::for_layer(index, first.layer)?;
    for item in &selection {
        surface.row(item.layer)?;
    }
    selection.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((selection, surface))
}

fn prepare_move(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    sources: &[Source],
    surface: &Surface,
    moves: &[SelectionMove],
    delta: f64,
) -> Result<Vec<Relocation>, EditError> {
    let mut row_offset = None;
    let mut plan = Vec::with_capacity(sources.len());
    let mut changed = false;
    let context = &score.context;
    for source in sources {
        let layer = parse_layer(document, &moves[source.input].layer)?;
        let path = layer_path(index, layer)?;
        let offset = surface.row(layer)? as i64 - surface.row(source.layer)? as i64;
        if row_offset
            .replace(offset)
            .is_some_and(|previous| previous != offset)
        {
            return Err(EditError::InconsistentSelectionMove);
        }
        if layer != source.layer {
            require_destination(score, &path)?;
        }
        let fields = score.generic_placement(&source.path)?;
        let start = coordinate_at(fields.start, fields.start.beats + delta, false, context)?;
        checked_end(start.beats, fields.duration.beats, context)?;
        changed |= layer != source.layer || start != fields.start;
        plan.push(Relocation {
            key: source.key,
            layer,
            start,
            position: None,
        });
    }
    Ok(if changed { plan } else { vec![] })
}

fn current_layer<'a>(
    score: &'a mut Score,
    index: &IdentityIndex,
    layer: NodeId,
) -> &'a mut super::SoundLayer {
    edit_layer(score, index, layer).expect("validated score layer")
}

fn detach(score: &mut Score, index: &mut IdentityIndex, key: NodeId) -> Detached {
    let (layer, slot) = index.placement_slot(key).expect("validated score target");
    let (position, object) = current_layer(score, index, layer).remove_placement(slot);
    let keys = index.remove(key).expect("validated score placement key");
    Detached {
        keys,
        object,
        layer,
        position,
    }
}

fn attach(score: &mut Score, index: &mut IdentityIndex, item: Detached) {
    let layer = current_layer(score, index, item.layer);
    layer.insert_placement(item.position, item.object);
    index.insert(Some(item.layer), item.position.slot, item.keys);
}

fn remove(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    keys: &[NodeId],
) -> (Inverse, SelectionChange) {
    let mut detached = keys
        .iter()
        .rev()
        .map(|&key| detach(score, index, key))
        .collect::<Vec<_>>();
    detached.reverse();
    let targets = detached
        .iter()
        .map(|item| placement_target_id(document, item.keys.id(), &item.object))
        .collect();
    (
        Inverse::Restore(detached.into()),
        SelectionChange::Removed { targets },
    )
}

fn relocate(score: &mut Score, index: &mut IdentityIndex, plan: &[Relocation]) -> Vec<Relocation> {
    // A uniform row offset preserves order both before and after the move.
    // Detaching in reverse authored order preserves the saved slots and the
    // corresponding clip gaps, even after contiguous removals.
    let mut detached = plan
        .iter()
        .rev()
        .map(|step| detach(score, index, step.key))
        .collect::<Vec<_>>();
    detached.reverse();
    let mut inverse = Vec::with_capacity(plan.len());
    for (step, mut item) in plan.iter().zip(detached) {
        let original_start = std::mem::replace(&mut item.object.basic.start, step.start);
        inverse.push(Relocation {
            key: step.key,
            layer: item.layer,
            start: original_start,
            position: Some(item.position),
        });
        if let Some(position) = step.position {
            item.position = position;
        } else if item.layer != step.layer {
            item.position = current_layer(score, index, step.layer).append_position();
        }
        item.layer = step.layer;
        attach(score, index, item);
    }
    inverse
}
