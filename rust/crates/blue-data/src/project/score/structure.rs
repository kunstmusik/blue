//! Reversible score structure edits.
use super::{
    Content, DEFAULT_GENERIC_SCORE, Group, Object, PatternGrid, PolyObject, Score, SoundLayer,
    nodes::{ScoreNode, ScoreNodeKind},
    piano::Piano,
    placement::{
        Coordinate, SoundObjectFields, TimeBehavior,
        edit::{checked_end, coordinate_at},
    },
    selection::{layer_path, parse_layer},
};
use crate::project::{
    ChangeKind, EditError, LayerKey, PlacementKey, ProjectDocument,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
    operation::{named, named_patch},
    xml::MAX_ELEMENT_DEPTH,
};
use serde::{Deserialize, Serialize};
use std::{ops::ControlFlow, sync::Arc};

mod layout;
pub use layout::ScoreGroupType;
use layout::{DetachedLayout, contains_automation};

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum StructureEdit {
    Create {
        layer: String,
        start: f64,
    },
    CreatePianoRoll {
        layer: String,
        start: f64,
    },
    CreatePatternObject {
        layer: String,
        start: f64,
    },
    CreatePolyObject {
        layer: String,
        start: f64,
    },
    CreateComment {
        layer: String,
        start: f64,
    },
    CreateAudioFile {
        layer: String,
        start: f64,
    },
    CreateExternal {
        layer: String,
        start: f64,
    },
    CreateLineObject {
        layer: String,
        start: f64,
    },
    CreateZakLineObject {
        layer: String,
        start: f64,
    },
    CreateJMask {
        layer: String,
        start: f64,
    },
    CreateMachine {
        layer: String,
        start: f64,
    },
    CreateTrackerObject {
        layer: String,
        start: f64,
    },
    CreatePythonObject {
        layer: String,
        start: f64,
    },
    CreateJavaScriptObject {
        layer: String,
        start: f64,
    },
    Duplicate {
        target: String,
    },
    Delete {
        target: String,
    },
    AddGroup {
        #[serde(rename = "groupType")]
        group_type: ScoreGroupType,
        index: usize,
    },
    MoveGroup {
        group: String,
        index: usize,
    },
    RemoveGroup {
        group: String,
    },
    RenameGroup {
        group: String,
        name: String,
    },
    AddLayer {
        group: String,
        index: usize,
    },
    MoveLayer {
        layer: String,
        index: usize,
    },
    RemoveLayer {
        layer: String,
    },
    RemoveLayers {
        layers: Vec<String>,
        #[serde(rename = "removeEmptyGroups")]
        remove_empty_groups: bool,
    },
}

impl StructureEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Create { .. } => "Add GenericScore",
            Self::CreatePianoRoll { .. } => "Add PianoRoll",
            Self::CreatePatternObject { .. } => "Add PatternObject",
            Self::CreatePolyObject { .. } => "Add PolyObject",
            Self::CreateComment { .. } => "Add Comment",
            Self::CreateAudioFile { .. } => "Add AudioFile",
            Self::CreateExternal { .. } => "Add External",
            Self::CreateLineObject { .. } => "Add LineObject",
            Self::CreateZakLineObject { .. } => "Add ZakLineObject",
            Self::CreateJMask { .. } => "Add JMask",
            Self::CreateTrackerObject { .. } => "Add TrackerObject",
            Self::CreateMachine { .. } => "Add Machine",
            Self::CreatePythonObject { .. } => "Add PythonObject",
            Self::CreateJavaScriptObject { .. } => "Add JavaScriptObject",
            Self::Duplicate { .. } => "Duplicate GenericScore",
            Self::Delete { target } if target.starts_with("placement:") => "Remove SoundObject",
            Self::Delete { .. } => "Delete GenericScore",
            Self::AddGroup { .. } => "Add Layer Group",
            Self::MoveGroup { .. } => "Move Layer Group",
            Self::RemoveGroup { .. } => "Remove Layer Group",
            Self::RenameGroup { .. } => "Rename Layer Group",
            Self::AddLayer { .. } => "Add Layer",
            Self::MoveLayer { .. } => "Move Layer",
            Self::RemoveLayer { .. } => "Remove Layer",
            Self::RemoveLayers { layers, .. } if layers.len() == 1 => "Remove Layer",
            Self::RemoveLayers { .. } => "Remove Layers",
        }
    }
}

/// Trusted history retains a detached placement with its exact coordinates,
/// authored order, and identity. Cloning a history request shares this payload.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum StructureAction {
    Edit(StructureEdit),
    Remove(NodeId),
    Restore(Arc<DetachedPlacement>),
    RestoreLayout(Arc<DetachedLayout>),
}

#[derive(Retained, Clone, Debug, Serialize)]
pub struct StructurePatch {
    pub document: String,
    pub revision: u32,
    pub op: StructureEdit,
}

named_patch! { StructurePatch {
    #[serde(deserialize_with = "named")]
    op: StructureEdit,
} }

/// The affected score target after publication or history travel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StructureChange {
    Added { target: String },
    Removed { target: String },
    GroupAdded { target: String },
    GroupMoved { target: String },
    GroupRemoved { target: String },
    GroupRenamed { target: String, mixer: bool },
    LayerAdded { target: String },
    LayerMoved { target: String },
    LayerRemoved { target: String },
    LayersRemoved,
    LayersRestored,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EditableScoreLayer {
    pub id: String,
    pub name: String,
    /// Path into the current legacy timeline: group, layer, then zero or
    /// more (placement, layer) pairs. Only the ID survives structural edits.
    pub path: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NewPlacement {
    Generic,
    PianoRoll,
    PatternObject,
    PolyObject,
    Comment,
    AudioFile,
    External,
    LineObject,
    ZakLineObject,
    JMask,
    TrackerObject,
    Machine,
    PythonObject,
    JavaScriptObject,
}

impl NewPlacement {
    fn xml_depth(self) -> usize {
        match self {
            Self::Generic | Self::PolyObject | Self::Comment | Self::AudioFile | Self::External => {
                2
            }
            Self::PianoRoll | Self::PatternObject => 3,
            Self::LineObject
            | Self::ZakLineObject
            | Self::TrackerObject
            | Self::PythonObject
            | Self::JavaScriptObject => 2,
            Self::JMask => 6,
            Self::Machine => 5,
        }
    }

    pub(super) fn object(self, start: f64, color: i32) -> Object {
        let (name, behavior, repeat, content) = match self {
            Self::Generic => (
                "GenericScore",
                TimeBehavior::Scale,
                None,
                Content::Generic(DEFAULT_GENERIC_SCORE.into()),
            ),
            Self::PianoRoll => (
                "PianoRoll",
                TimeBehavior::Repeat,
                Some(Coordinate::beats(4.)),
                Content::Piano(Box::new(Piano::authored())),
            ),
            Self::PatternObject => (
                "PatternObject",
                TimeBehavior::Repeat,
                None,
                Content::Pattern(PatternGrid {
                    beats: 4,
                    subdivisions: 4,
                    rows: vec![],
                }),
            ),
            Self::PolyObject => (
                "PolyObject",
                TimeBehavior::Scale,
                None,
                Content::Poly(PolyObject {
                    default_height_index: 0,
                    time_state: Default::default(),
                    layers: vec![SoundLayer::authored(None, 0)],
                    audition: Default::default(),
                }),
            ),
            Self::Comment => (
                "Comment",
                TimeBehavior::None,
                None,
                Content::Comment(String::new()),
            ),
            Self::AudioFile => (
                "AudioFile",
                TimeBehavior::None,
                None,
                Content::Audio {
                    file: String::new(),
                    post: super::DEFAULT_AUDIO_FILE_POST_CODE.into(),
                },
            ),
            Self::External => (
                "External",
                TimeBehavior::Scale,
                None,
                Content::External {
                    text: String::new(),
                    command: String::new(),
                    syntax: "Python".into(),
                },
            ),
            Self::LineObject => (
                "LineObject",
                TimeBehavior::Scale,
                None,
                Content::Lines(Vec::new()),
            ),
            Self::ZakLineObject => (
                "ZakLineObject",
                TimeBehavior::Scale,
                None,
                Content::Zak {
                    space: 0,
                    lines: Vec::new(),
                },
            ),
            Self::JMask => (
                "JMask",
                TimeBehavior::Scale,
                None,
                Content::JMask(super::jmask::JMask::authored()),
            ),
            Self::Machine => (
                "Machine",
                TimeBehavior::Scale,
                None,
                Content::Machine(Box::new(super::machine::Machine::authored())),
            ),
            Self::TrackerObject => (
                "TrackerObject",
                TimeBehavior::Repeat,
                Some(Coordinate::beats(16.)),
                Content::Tracker(Box::new(super::tracker::Tracker::authored())),
            ),
            Self::PythonObject => (
                "PythonObject",
                TimeBehavior::Scale,
                None,
                super::script_editing::ScoreScriptLanguage::Python.authored(),
            ),
            Self::JavaScriptObject => (
                "JavaScriptObject",
                TimeBehavior::Scale,
                None,
                super::script_editing::ScoreScriptLanguage::JavaScript.authored(),
            ),
        };
        Object {
            basic: SoundObjectFields {
                name: name.into(),
                start: Coordinate::beats(start),
                duration: Coordinate::beats(4.),
                background_color: color,
                behavior,
                repeat,
                chain: Default::default(),
            },
            content,
        }
    }
}

impl Object {
    pub(in crate::project) fn new_clip(kind: crate::project::ClipSoundType) -> Self {
        use crate::project::ClipSoundType;
        let placement = match kind {
            ClipSoundType::GenericScore => NewPlacement::Generic,
            ClipSoundType::PianoRoll => NewPlacement::PianoRoll,
            ClipSoundType::PatternObject => NewPlacement::PatternObject,
        };
        placement.object(0., -12566464)
    }

    pub(in crate::project) fn new_live(kind: crate::project::BlueLiveSoundType) -> Self {
        use crate::project::BlueLiveSoundType;
        let placement = match kind {
            BlueLiveSoundType::External => NewPlacement::External,
            BlueLiveSoundType::GenericScore => NewPlacement::Generic,
            BlueLiveSoundType::JMask => NewPlacement::JMask,
            BlueLiveSoundType::Machine => NewPlacement::Machine,
            BlueLiveSoundType::PatternObject => NewPlacement::PatternObject,
            BlueLiveSoundType::PianoRoll => NewPlacement::PianoRoll,
            BlueLiveSoundType::PythonObject => NewPlacement::PythonObject,
            BlueLiveSoundType::JavaScriptObject => NewPlacement::JavaScriptObject,
            BlueLiveSoundType::TrackerObject => NewPlacement::TrackerObject,
        };
        placement.object(0., -12566464)
    }

    fn is_structure_object(&self) -> bool {
        matches!(
            self.content,
            Content::Piano(_)
                | Content::Pattern(_)
                | Content::Poly(_)
                | Content::Instance(_)
                | Content::Comment(_)
                | Content::EmbeddedCsd(_)
                | Content::Audio { .. }
                | Content::External { .. }
                | Content::Machine(_)
                | Content::Lines(_)
                | Content::Zak { .. }
                | Content::JMask(_)
                | Content::Tracker(_)
                | Content::Script { .. }
        )
    }

    pub(super) fn can_remove_structure(&self) -> bool {
        self.is_structure_object()
            && !contains_automation(ScoreNode(ScoreNodeKind::Placement(self)))
    }

    fn structure_id(&self, document: &str, key: NodeId) -> String {
        if matches!(self.content, Content::Generic(_)) {
            key.score_target_id(document)
        } else {
            PlacementKey::new(&Arc::from(document), key).to_opaque_id()
        }
    }
}

impl Score {
    pub(super) fn accepts_new_phrase(&self, path: &[usize]) -> bool {
        self.check_new_placement(path, NewPlacement::Generic)
            .is_ok()
    }

    pub(super) fn check_new_placement(
        &self,
        path: &[usize],
        kind: NewPlacement,
    ) -> Result<(), EditError> {
        if let &[group, _] = path
            && matches!(self.groups.get(group), Some(Group::Tracks { .. }))
        {
            match kind {
                NewPlacement::PolyObject => return Err(EditError::TrackPolyObject),
                NewPlacement::AudioFile => return Err(EditError::TrackAudioFile),
                _ => {}
            }
        }
        if !self.accepts_phrase_depth(path, kind.xml_depth()) {
            return Err(EditError::LayerXmlLimit);
        }
        Ok(())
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

    /// Resolve the opaque placement ID from an added sound-object change.
    pub fn structure_placement_key(&self, target: &str) -> Option<PlacementKey> {
        let object_id = target.strip_prefix("placement:")?;
        let key = target_key(&self.document, object_id)?;
        let path = self.identities.score_path(key, Kind::Placement)?;
        let score = &self.project()?.score;
        let object = score.placed_object(&path)?;
        (!score.in_pattern_group(&path) && object.is_structure_object())
            .then(|| PlacementKey::new(&Arc::from(self.document.as_str()), key))
    }

    pub(in crate::project) fn swap_structure(
        &mut self,
        action: &mut StructureAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let document = &self.document;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let score = &mut project.score;
        let index = &mut self.identities;
        let (inverse, change) = match action {
            StructureAction::Edit(edit) => match edit {
                StructureEdit::Create { layer, start } => {
                    create(score, index, document, layer, *start, NewPlacement::Generic)?
                }
                StructureEdit::CreatePianoRoll { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::PianoRoll,
                )?,
                StructureEdit::CreatePatternObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::PatternObject,
                )?,
                StructureEdit::CreatePolyObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::PolyObject,
                )?,
                StructureEdit::CreateComment { layer, start } => {
                    create(score, index, document, layer, *start, NewPlacement::Comment)?
                }
                StructureEdit::CreateAudioFile { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::AudioFile,
                )?,
                StructureEdit::CreateExternal { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::External,
                )?,
                StructureEdit::CreateLineObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::LineObject,
                )?,
                StructureEdit::CreateZakLineObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::ZakLineObject,
                )?,
                StructureEdit::CreateJMask { layer, start } => {
                    create(score, index, document, layer, *start, NewPlacement::JMask)?
                }
                StructureEdit::CreateMachine { layer, start } => {
                    create(score, index, document, layer, *start, NewPlacement::Machine)?
                }
                StructureEdit::CreateTrackerObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::TrackerObject,
                )?,
                StructureEdit::CreatePythonObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::PythonObject,
                )?,
                StructureEdit::CreateJavaScriptObject { layer, start } => create(
                    score,
                    index,
                    document,
                    layer,
                    *start,
                    NewPlacement::JavaScriptObject,
                )?,
                StructureEdit::Duplicate { target } => {
                    let (_, layer_key, slot) = locate(index, document, target)?;
                    let context = score.context.clone();
                    let layer = edit_layer(score, index, layer_key)?;
                    let source = generic_at(layer, slot)?;
                    let end = checked_end(source.start(), source.duration(), &context)?;
                    let start = coordinate_at(source.basic.start, end, false, &context)?;
                    checked_end(start.beats, source.duration(), &context)?;
                    let mut copy = source.clone();
                    copy.basic.start = start;
                    append(layer, index, layer_key, copy, document)?
                }
                StructureEdit::Delete { target } => {
                    let placement_id = target.strip_prefix("placement:");
                    let (key, layer_key, slot) = if let Some(id) = placement_id {
                        let key =
                            target_key(document, id).ok_or(EditError::InvalidStructurePlacement)?;
                        let (layer, slot) = index
                            .placement_slot(key)
                            .ok_or(EditError::InvalidStructurePlacement)?;
                        (key, layer, slot)
                    } else {
                        locate(index, document, target)?
                    };
                    let layer = edit_layer(score, index, layer_key)?;
                    if placement_id.is_some() {
                        let object = layer
                            .objects
                            .get(slot)
                            .filter(|object| object.is_structure_object())
                            .ok_or(EditError::InvalidStructurePlacement)?;
                        if !object.can_remove_structure() {
                            return Err(EditError::LinkedScoreStructure);
                        }
                    } else {
                        generic_at(layer, slot)?;
                    }
                    remove(layer, index, layer_key, key, slot, document)
                }
                StructureEdit::AddGroup { .. }
                | StructureEdit::MoveGroup { .. }
                | StructureEdit::RemoveGroup { .. }
                | StructureEdit::RenameGroup { .. }
                | StructureEdit::AddLayer { .. }
                | StructureEdit::MoveLayer { .. }
                | StructureEdit::RemoveLayer { .. }
                | StructureEdit::RemoveLayers { .. } => return self.swap_layout_structure(action),
            },
            StructureAction::RestoreLayout(_) => return self.swap_layout_structure(action),
            StructureAction::Remove(key) => {
                let (layer, slot) = index
                    .placement_slot(*key)
                    .ok_or(EditError::InvalidStructurePlacement)?;
                let active = edit_layer(score, index, layer)?;
                remove(active, index, layer, *key, slot, document)
            }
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
                added(detached.object.structure_id(document, key), key)
            }
        };
        index.debug_validate(project);
        *action = inverse;
        Ok(Some(ChangeKind::Structure(change)))
    }
}

fn added(target: String, key: NodeId) -> (StructureAction, StructureChange) {
    (
        StructureAction::Remove(key),
        StructureChange::Added { target },
    )
}

fn create(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    layer: &str,
    start: f64,
    kind: NewPlacement,
) -> Result<(StructureAction, StructureChange), EditError> {
    let layer_key = parse_layer(document, layer)?;
    let path = layer_path(index, layer_key)?;
    score.check_new_placement(&path, kind)?;
    checked_end(start, 4., &score.context)?;
    let layer = score.sound_layer_mut(&path)?;
    let object = kind.object(start, layer.background_color as i32);
    append(layer, index, layer_key, object, document)
}

fn remove(
    layer: &mut SoundLayer,
    index: &mut IdentityIndex,
    layer_key: NodeId,
    key: NodeId,
    slot: usize,
    document: &str,
) -> (StructureAction, StructureChange) {
    let (position, object) = layer.remove_placement(slot);
    let target = object.structure_id(document, key);
    let keys = index.remove(key).expect("validated placement key");
    let restore = Arc::new(DetachedPlacement {
        layer: layer_key,
        position,
        object,
        keys,
    });
    (
        StructureAction::Restore(restore),
        StructureChange::Removed { target },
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
    document: &str,
) -> Result<(StructureAction, StructureChange), EditError> {
    let keys = index.allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))?;
    let id = keys.id();
    let target = object.structure_id(document, id);
    let position = layer.append_position();
    layer.insert_placement(position, object);
    index.insert(Some(key), position.slot, keys);
    Ok(added(target, id))
}

#[derive(Retained, Debug)]
pub(in crate::project) struct DetachedPlacement {
    layer: NodeId,
    position: LayerPosition,
    object: Object,
    keys: DetachedKeys,
}

/// The backing track model counts the sound objects before each audio clip.
/// Removing a sound object merges the two adjacent clip gaps. Save their split
/// so that undo separates the merged gap at the exact original boundary.
#[derive(Retained, Clone, Copy, Debug)]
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
