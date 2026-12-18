//! Reversible structural edits of individual GenericScore placements.
use super::{
    Content, DEFAULT_GENERIC_SCORE, Object, Score, SoundLayer,
    nodes::{ScoreNode, ScoreNodeKind},
    placement::{
        Coordinate, SoundObjectFields, TimeBehavior,
        edit::{checked_end, coordinate_at},
    },
};
use crate::project::{
    ChangeKind, EditError, LayerKey, ProjectDocument,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
    operation::{named, named_patch},
    xml::MAX_ELEMENT_DEPTH,
};
use serde::{Deserialize, Serialize};
use std::{ops::ControlFlow, sync::Arc};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum StructureEdit {
    Create { layer: String, start: f64 },
    Duplicate { target: String },
    Delete { target: String },
}

impl StructureEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Create { .. } => "Add GenericScore",
            Self::Duplicate { .. } => "Duplicate GenericScore",
            Self::Delete { .. } => "Delete GenericScore",
        }
    }
}

/// Trusted history retains a detached placement with its exact coordinates,
/// authored order, and identity. Cloning a history request shares this payload.
#[derive(Clone, Debug)]
pub(in crate::project) enum StructureAction {
    Edit(StructureEdit),
    Restore(Arc<DetachedPlacement>),
}

#[derive(Clone, Debug, Serialize)]
pub struct StructurePatch {
    pub document: String,
    pub revision: u32,
    pub op: StructureEdit,
}

named_patch! { StructurePatch {
    #[serde(deserialize_with = "named")]
    op: StructureEdit,
} }

/// The exact text target to reveal or retire after publication or history travel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StructureChange {
    Added { target: String },
    Removed { target: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EditableScoreLayer {
    pub id: String,
    pub name: String,
    /// Path into the current legacy timeline: group, layer, then zero or
    /// more (placement, layer) pairs. Only the ID survives structural edits.
    pub path: Vec<usize>,
}

impl Score {
    pub(super) fn accepts_new_phrase(&self, path: &[usize]) -> bool {
        self.accepts_phrase_depth(path, 2)
    }

    // The path counts groups, layers and placements. The score adds one
    // level and a track group also writes a <tracks> wrapper. Then allow
    // for the soundObject itself and its deepest descendant.
    pub(super) fn accepts_phrase_depth(&self, path: &[usize], depth: usize) -> bool {
        let overhead = match path.first().and_then(|&i| self.groups.get(i)) {
            Some(super::Group::Poly(_)) => 1,
            Some(super::Group::Tracks { .. }) => 2,
            _ => return false,
        };
        path.len() + overhead + 1 + depth <= MAX_ELEMENT_DEPTH as usize
    }
}

impl ProjectDocument {
    pub fn structure_patch(&self, op: StructureEdit) -> StructurePatch {
        StructurePatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    pub fn editable_score_layers(&self) -> Vec<EditableScoreLayer> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let mut layers = vec![];
        let document = Arc::from(self.document.as_str());
        let _: ControlFlow<()> = project.score.visit_keyed_nodes(&self.identities, |node| {
            if let ScoreNodeKind::Layer(layer) = node.node.0 {
                let path = self.identities.score_path(node.key, Kind::Layer).unwrap();
                if project.score.accepts_new_phrase(&path) {
                    layers.push(EditableScoreLayer {
                        id: LayerKey::new(&document, node.key).to_opaque_id(),
                        name: layer.name.clone(),
                        path,
                    });
                }
            }
            ControlFlow::Continue(())
        });
        layers
    }

    pub(in crate::project) fn swap_structure(
        &mut self,
        action: &mut StructureAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let document = &self.document;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let score = &mut project.score;
        let index = &mut self.identities;
        let context = score.context.clone();
        let (inverse, change) = match action {
            StructureAction::Edit(edit) => match edit {
                StructureEdit::Create { layer, start } => {
                    let layer_key = layer
                        .strip_prefix("layer:")
                        .and_then(|id| target_key(document, id))
                        .ok_or(EditError::InvalidLayerTarget)?;
                    let path = index
                        .score_path(layer_key, Kind::Layer)
                        .ok_or(EditError::MissingLayerTarget)?;
                    if !score.accepts_new_phrase(&path) {
                        return Err(EditError::LayerXmlLimit);
                    }
                    let layer = score.sound_layer_mut(&path)?;
                    checked_end(*start, 4., &context)?;
                    let object = Object {
                        basic: SoundObjectFields {
                            name: "GenericScore".into(),
                            start: Coordinate::beats(*start),
                            duration: Coordinate::beats(4.),
                            background_color: layer.background_color as i32,
                            behavior: TimeBehavior::Scale,
                            repeat: None,
                            chain: Default::default(),
                        },
                        content: Content::Generic(DEFAULT_GENERIC_SCORE.into()),
                    };
                    added(document, append(layer, index, layer_key, object)?)
                }
                StructureEdit::Duplicate { target } => {
                    let (_, layer_key, slot) = locate(index, document, target)?;
                    let layer = edit_layer(score, index, layer_key)?;
                    let source = generic_at(layer, slot)?;
                    let end = checked_end(source.start(), source.duration(), &context)?;
                    let start = coordinate_at(source.basic.start, end, false, &context)?;
                    checked_end(start.beats, source.duration(), &context)?;
                    let mut copy = source.clone();
                    copy.basic.start = start;
                    added(document, append(layer, index, layer_key, copy)?)
                }
                StructureEdit::Delete { target } => {
                    let (key, layer_key, slot) = locate(index, document, target)?;
                    let layer = edit_layer(score, index, layer_key)?;
                    generic_at(layer, slot)?;
                    let (position, object) = layer.remove_placement(slot);
                    let keys = index.remove(key).expect("validated placement key");
                    let restore = Arc::new(DetachedPlacement {
                        layer: layer_key,
                        position,
                        object,
                        keys,
                    });
                    (
                        StructureAction::Restore(restore),
                        StructureChange::Removed {
                            target: target.clone(),
                        },
                    )
                }
            },
            StructureAction::Restore(detached) => {
                let layer = edit_layer(score, index, detached.layer)?;
                detached.position.validate(layer)?;
                let key = detached.keys.id();
                if index.contains(key) {
                    return Err(EditError::PlacementAlreadyAttached);
                }
                layer.insert_placement(detached.position, detached.object.clone());
                index.insert(
                    Some(detached.layer),
                    detached.position.slot,
                    detached.keys.clone(),
                );
                added(document, key)
            }
        };
        index.debug_validate(project);
        *action = inverse;
        Ok(Some(ChangeKind::Structure(change)))
    }
}

fn added(document: &str, key: NodeId) -> (StructureAction, StructureChange) {
    let target = key.score_target_id(document);
    (
        StructureAction::Edit(StructureEdit::Delete {
            target: target.clone(),
        }),
        StructureChange::Added { target },
    )
}

fn locate(
    index: &IdentityIndex,
    document: &str,
    target: &str,
) -> Result<(NodeId, NodeId, usize), EditError> {
    let key = target_key(document, target).ok_or(EditError::InvalidScoreTarget)?;
    let (layer, slot) = index
        .placement_slot(key)
        .ok_or(EditError::MissingScoreTarget)?;
    Ok((key, layer, slot))
}

pub(super) fn edit_layer<'a>(
    score: &'a mut Score,
    index: &IdentityIndex,
    layer: NodeId,
) -> Result<&'a mut SoundLayer, EditError> {
    let path = index
        .score_path(layer, Kind::Layer)
        .ok_or(EditError::MissingLayerTarget)?;
    score.sound_layer_mut(&path)
}

fn generic_at(layer: &SoundLayer, slot: usize) -> Result<&Object, EditError> {
    layer
        .objects
        .get(slot)
        .filter(|object| matches!(object.content, Content::Generic(_)))
        .ok_or(EditError::MissingScoreTarget)
}

fn append(
    layer: &mut SoundLayer,
    index: &mut IdentityIndex,
    key: NodeId,
    object: Object,
) -> Result<NodeId, EditError> {
    let keys = index.allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))?;
    let id = keys.id();
    let position = layer.append_position();
    layer.insert_placement(position, object);
    index.insert(Some(key), position.slot, keys);
    Ok(id)
}

#[derive(Debug)]
pub(in crate::project) struct DetachedPlacement {
    layer: NodeId,
    position: LayerPosition,
    object: Object,
    keys: DetachedKeys,
}

/// The backing track model counts the sound objects before each audio clip.
/// Removing a sound object merges the two adjacent clip gaps. Save their split
/// so that undo separates the merged gap at the exact original boundary.
#[derive(Clone, Copy, Debug)]
pub(super) struct LayerPosition {
    pub(super) slot: usize,
    clip_split: usize,
}

impl LayerPosition {
    fn validate(self, layer: &SoundLayer) -> Result<(), EditError> {
        let no_overlap = self
            .clip_split
            .checked_sub(1)
            .and_then(|index| layer.audio.get(index))
            .is_none_or(|(gap, _)| *gap <= self.slot)
            && layer
                .audio
                .get(self.clip_split)
                .is_none_or(|(gap, _)| *gap >= self.slot);
        if self.slot > layer.objects.len() || self.clip_split > layer.audio.len() || !no_overlap {
            return Err(EditError::InvalidSavedPlacementSlot);
        }
        Ok(())
    }
}

impl SoundLayer {
    pub(super) fn append_position(&self) -> LayerPosition {
        LayerPosition {
            slot: self.objects.len(),
            clip_split: self.audio.len(),
        }
    }

    pub(super) fn insert_placement(&mut self, position: LayerPosition, object: Object) {
        for (gap, _) in &mut self.audio[position.clip_split..] {
            *gap += 1;
        }
        self.objects.insert(position.slot, object);
    }

    pub(super) fn remove_placement(&mut self, slot: usize) -> (LayerPosition, Object) {
        let clip_split = self.audio.partition_point(|(gap, _)| *gap <= slot);
        for (gap, _) in &mut self.audio[clip_split..] {
            *gap -= 1;
        }
        (
            LayerPosition { slot, clip_split },
            self.objects.remove(slot),
        )
    }
}
