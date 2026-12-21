//! Score Manager operations on root layer groups and their layer rows.
use super::{StructureAction, StructureChange, StructureEdit};
use crate::project::{
    BlueData, ChangeKind, EditError, GroupKey, LayerKey, ProjectDocument,
    clips::DetachedCells,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
    format::is_ecmascript_whitespace,
    mixer::UNLINKED_ASSOCIATION,
    score::{
        Content, DEFAULT_GENERIC_SCORE, Group, MuteSoloMode, Object, PolyObject, Score, SoundLayer,
        nodes::{ScoreNode, ScoreNodeKind},
        patterns::{Patterns, Row},
        placement::{Coordinate, SoundObjectFields, TimeBehavior},
    },
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

const DEFAULT_LAYER_COLOR: i32 = -12566464;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScoreGroupType {
    PolyObject,
    Track,
    Patterns,
}

#[derive(Debug)]
pub(in crate::project) struct DetachedLayout(Detached);

#[derive(Debug)]
enum Detached {
    Group {
        slot: usize,
        group: Group,
        keys: DetachedKeys,
        cells: DetachedCells,
    },
    GroupName {
        key: NodeId,
        score_name: String,
        mixer_name: Option<String>,
    },
    Layer {
        parent: NodeId,
        slot: usize,
        layer: Box<AuthoredLayer>,
        keys: DetachedKeys,
        cells: DetachedCells,
    },
}

#[derive(Clone, Debug)]
enum AuthoredLayer {
    Sound(SoundLayer),
    Pattern(Row),
}

type Transition = (StructureAction, StructureChange);

impl ProjectDocument {
    pub(super) fn swap_layout_structure(
        &mut self,
        action: &mut StructureAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let mut layout = Layout {
            document: &self.document,
            index: &mut self.identities,
            project,
        };
        let Some((inverse, change)) = (match action {
            StructureAction::Edit(edit) => layout.apply(edit)?,
            StructureAction::RestoreLayout(detached) => layout.restore(detached)?,
            _ => unreachable!("placement history uses its own splice"),
        }) else {
            return Ok(None);
        };
        layout.index.debug_validate(layout.project);
        *action = inverse;
        Ok(Some(ChangeKind::Structure(change)))
    }
}

struct Layout<'a> {
    document: &'a str,
    index: &'a mut IdentityIndex,
    project: &'a mut BlueData,
}

impl Layout<'_> {
    fn apply(&mut self, edit: &StructureEdit) -> Result<Option<Transition>, EditError> {
        let change = match edit {
            StructureEdit::AddGroup { group_type, index } => self.add_group(*group_type, *index)?,
            StructureEdit::MoveGroup { group, index } => return self.move_group(group, *index),
            StructureEdit::RemoveGroup { group } => self.remove_group(group)?,
            StructureEdit::RenameGroup { group, name } => return self.rename_group(group, name),
            StructureEdit::AddLayer { group, index } => self.add_layer(group, *index)?,
            StructureEdit::MoveLayer { layer, index } => return self.move_layer(layer, *index),
            StructureEdit::RemoveLayer { layer } => self.remove_layer(layer)?,
            _ => unreachable!("placement edits use their own splice"),
        };
        Ok(Some(change))
    }

    fn add_group(&mut self, kind: ScoreGroupType, slot: usize) -> Result<Transition, EditError> {
        insertion_slot(slot, self.project.score.groups.len())?;
        let group = match kind {
            ScoreGroupType::PolyObject => Score::authored_poly_group(),
            ScoreGroupType::Patterns => Group::Patterns(Patterns {
                name: "Patterns Layer Group".into(),
                length: 4,
                rows: vec![Row::authored()],
                chain: Default::default(),
            }),
            ScoreGroupType::Track => {
                self.check_track_addition()?;
                let id = self.available_track_id("blue-track-group")?;
                let row = self.available_track_id("blue-track")?;
                Group::Tracks {
                    name: "Track Layer Group".into(),
                    id,
                    height: 0,
                    layers: vec![SoundLayer::authored(Some(row), 0)],
                }
            }
        };
        let keys = self
            .index
            .allocate_score_branch(ScoreNode(ScoreNodeKind::Group(&group)))?;
        Ok(self.attach_group(slot, group, keys))
    }

    fn add_layer(&mut self, group: &str, slot: usize) -> Result<Transition, EditError> {
        let (parent, group_slot) = self.group(group)?;
        let group = &self.project.score.groups[group_slot];
        insertion_slot(slot, ScoreNode(ScoreNodeKind::Group(group)).child_count())?;
        let layer = match group {
            Group::Poly(object) => {
                let Content::Poly(poly) = &object.content else {
                    unreachable!("root PolyObject group");
                };
                AuthoredLayer::Sound(SoundLayer::authored(
                    None,
                    preset(poly.default_height_index, 8),
                ))
            }
            Group::Tracks { height, .. } => {
                self.check_track_addition()?;
                AuthoredLayer::Sound(SoundLayer::authored(
                    Some(self.available_track_id("blue-track")?),
                    preset(*height, 9),
                ))
            }
            Group::Patterns(_) => AuthoredLayer::Pattern(Row::authored()),
        };
        let keys = self.index.allocate_score_branch(layer.node())?;
        self.attach_layer(parent, group_slot, slot, layer, keys)
    }

    fn remove_group(&mut self, target: &str) -> Result<Transition, EditError> {
        let (key, slot) = self.group(target)?;
        let group = &self.project.score.groups[slot];
        check_removal(ScoreNode(ScoreNodeKind::Group(group)))?;
        let cells = if let Group::Tracks { id, layers, .. } = group {
            if self.project.mixer.references_score_association(id) {
                return Err(EditError::LinkedScoreStructure);
            }
            for layer in layers {
                self.check_track_removal(layer)?;
            }
            self.project
                .clips
                .as_mut()
                .map_or_else(DetachedCells::default, |clips| {
                    clips.detach_track_cells(id, None)
                })
        } else {
            DetachedCells::default()
        };
        let group = self.project.score.groups.remove(slot);
        let keys = self.index.remove(key).expect("resolved group");
        Ok((
            StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Group {
                slot,
                group,
                keys,
                cells,
            }))),
            StructureChange::GroupRemoved {
                target: target.into(),
            },
        ))
    }

    fn remove_layer(&mut self, target: &str) -> Result<Transition, EditError> {
        let (key, group_slot, slot) = self.layer(target)?;
        let parent = self.index.groups()[group_slot];
        let group = &self.project.score.groups[group_slot];
        let layer = ScoreNode(ScoreNodeKind::Group(group))
            .children()
            .nth(slot)
            .ok_or(EditError::MissingLayerTarget)?;
        check_removal(layer)?;
        let cells = if let Group::Tracks { id, layers, .. } = group {
            self.check_track_removal(&layers[slot])?;
            let track = layers[slot]
                .id
                .as_deref()
                .expect("Track has an XML identity");
            self.project
                .clips
                .as_mut()
                .map_or_else(DetachedCells::default, |clips| {
                    clips.detach_track_cells(id, Some(track))
                })
        } else {
            DetachedCells::default()
        };
        let layer = match Rows::of(&mut self.project.score.groups[group_slot]) {
            Rows::Sound(layers) => AuthoredLayer::Sound(layers.remove(slot)),
            Rows::Pattern(rows) => AuthoredLayer::Pattern(rows.remove(slot)),
        };
        let keys = self.index.remove(key).expect("resolved layer");
        Ok((
            StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Layer {
                parent,
                slot,
                layer: Box::new(layer),
                keys,
                cells,
            }))),
            StructureChange::LayerRemoved {
                target: target.into(),
            },
        ))
    }

    fn rename_group(&mut self, target: &str, name: &str) -> Result<Option<Transition>, EditError> {
        if !valid_text(name) {
            return Err(EditError::InvalidScoreGroupName);
        }
        let name = name.trim_matches(is_ecmascript_whitespace);
        if name.is_empty() {
            return Err(EditError::InvalidScoreGroupName);
        }
        let (key, slot) = self.group(target)?;
        let (score, mixer) = self.group_names(slot)?;
        if mixer.is_some() && name == UNLINKED_ASSOCIATION {
            return Err(EditError::InvalidScoreGroupName);
        }
        if score.as_str() == name && mixer.as_ref().is_none_or(|old| old.as_str() == name) {
            return Ok(None);
        }
        let previous_score = std::mem::replace(score, name.into());
        let previous_mixer = mixer.map(|old| std::mem::replace(old, name.into()));
        Ok(Some(self.renamed(key, previous_score, previous_mixer)))
    }

    fn group_names(
        &mut self,
        slot: usize,
    ) -> Result<(&mut String, Option<&mut String>), EditError> {
        Ok(match &mut self.project.score.groups[slot] {
            Group::Poly(object) => (&mut object.basic.name, None),
            Group::Patterns(patterns) => (&mut patterns.name, None),
            Group::Tracks { name, id, .. } => (name, self.project.mixer.score_group_name(id)?),
        })
    }

    fn renamed(&self, key: NodeId, score_name: String, mixer_name: Option<String>) -> Transition {
        let target = GroupKey::new(&Arc::from(self.document), key).to_opaque_id();
        let mixer = mixer_name.is_some();
        (
            StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::GroupName {
                key,
                score_name,
                mixer_name,
            }))),
            StructureChange::GroupRenamed { target, mixer },
        )
    }

    fn move_group(&mut self, target: &str, to: usize) -> Result<Option<Transition>, EditError> {
        let (key, from) = self.group(target)?;
        let groups = &mut self.project.score.groups;
        if !move_row(groups, from, to)? {
            return Ok(None);
        }
        self.index.move_score_node(key, to);
        self.order_clip_cells();
        Ok(Some((
            StructureAction::Edit(StructureEdit::MoveGroup {
                group: target.into(),
                index: from,
            }),
            StructureChange::GroupMoved {
                target: target.into(),
            },
        )))
    }

    fn move_layer(&mut self, target: &str, to: usize) -> Result<Option<Transition>, EditError> {
        let (key, group_slot, from) = self.layer(target)?;
        let group = &mut self.project.score.groups[group_slot];
        let changed = match Rows::of(group) {
            Rows::Sound(layers) => move_row(layers, from, to)?,
            Rows::Pattern(rows) => move_row(rows, from, to)?,
        };
        if !changed {
            return Ok(None);
        }
        self.index.move_score_node(key, to);
        self.order_clip_cells();
        Ok(Some((
            StructureAction::Edit(StructureEdit::MoveLayer {
                layer: target.into(),
                index: from,
            }),
            StructureChange::LayerMoved {
                target: target.into(),
            },
        )))
    }

    fn order_clip_cells(&mut self) {
        if let Some(clips) = &mut self.project.clips {
            clips.order_by_score(&self.project.score);
        }
    }

    fn restore(&mut self, detached: &DetachedLayout) -> Result<Option<Transition>, EditError> {
        match &detached.0 {
            Detached::Group {
                slot,
                group,
                keys,
                cells,
            } => {
                insertion_slot(*slot, self.project.score.groups.len())?;
                self.check_detached(keys)?;
                let restored = self.attach_group(*slot, group.clone(), keys.clone());
                self.restore_clip_cells(cells);
                Ok(Some(restored))
            }
            Detached::GroupName {
                key,
                score_name,
                mixer_name,
            } => {
                let slot = self.group_slot(*key)?;
                let (score, mixer) = self.group_names(slot)?;
                let previous_mixer = match (mixer, mixer_name) {
                    (Some(current), Some(saved)) => Some(std::mem::replace(current, saved.clone())),
                    (None, None) => None,
                    _ => return Err(EditError::InvalidMixerGroupAssociation),
                };
                let previous_score = std::mem::replace(score, score_name.clone());
                Ok(Some(self.renamed(*key, previous_score, previous_mixer)))
            }
            Detached::Layer {
                parent,
                slot,
                layer,
                keys,
                cells,
            } => {
                let group_slot = self.group_slot(*parent)?;
                self.check_detached(keys)?;
                let restored = self.attach_layer(
                    *parent,
                    group_slot,
                    *slot,
                    layer.as_ref().clone(),
                    keys.clone(),
                )?;
                self.restore_clip_cells(cells);
                Ok(Some(restored))
            }
        }
    }

    fn attach_group(&mut self, slot: usize, group: Group, keys: DetachedKeys) -> Transition {
        let target = GroupKey::new(&Arc::from(self.document), keys.id()).to_opaque_id();
        self.project.score.groups.insert(slot, group);
        self.index.insert(None, slot, keys);
        (
            StructureAction::Edit(StructureEdit::RemoveGroup {
                group: target.clone(),
            }),
            StructureChange::GroupAdded { target },
        )
    }

    fn attach_layer(
        &mut self,
        parent: NodeId,
        group_slot: usize,
        slot: usize,
        layer: AuthoredLayer,
        keys: DetachedKeys,
    ) -> Result<Transition, EditError> {
        let group = &mut self.project.score.groups[group_slot];
        insertion_slot(slot, ScoreNode(ScoreNodeKind::Group(group)).child_count())?;
        match (Rows::of(group), layer) {
            (Rows::Sound(layers), AuthoredLayer::Sound(layer)) => layers.insert(slot, layer),
            (Rows::Pattern(rows), AuthoredLayer::Pattern(row)) => rows.insert(slot, row),
            _ => return Err(EditError::MissingLayerTarget),
        }
        let target = LayerKey::new(&Arc::from(self.document), keys.id()).to_opaque_id();
        self.index.insert(Some(parent), slot, keys);
        Ok((
            StructureAction::Edit(StructureEdit::RemoveLayer {
                layer: target.clone(),
            }),
            StructureChange::LayerAdded { target },
        ))
    }

    fn group(&self, target: &str) -> Result<(NodeId, usize), EditError> {
        let key = target
            .strip_prefix("group:")
            .and_then(|id| target_key(self.document, id))
            .ok_or(EditError::InvalidGroupTarget)?;
        Ok((key, self.group_slot(key)?))
    }

    fn group_slot(&self, group: NodeId) -> Result<usize, EditError> {
        self.index
            .groups()
            .iter()
            .position(|&key| key == group)
            .ok_or(EditError::MissingGroupTarget)
    }

    fn layer(&self, target: &str) -> Result<(NodeId, usize, usize), EditError> {
        let key = target
            .strip_prefix("layer:")
            .and_then(|id| target_key(self.document, id))
            .ok_or(EditError::InvalidLayerTarget)?;
        match self.index.score_path(key, Kind::Layer).as_deref() {
            Some(&[group, slot]) => Ok((key, group, slot)),
            _ => Err(EditError::MissingLayerTarget),
        }
    }

    fn check_detached(&self, keys: &DetachedKeys) -> Result<(), EditError> {
        if self.index.contains(keys.id()) {
            return Err(EditError::ScoreStructureAlreadyAttached);
        }
        Ok(())
    }

    fn check_track_removal(&self, layer: &SoundLayer) -> Result<(), EditError> {
        let track = layer.id.as_deref().expect("Track has an XML identity");
        let assignment_references =
            self.project.assignment.iter().any(|assignment| {
                assignment.id == track || assignment.track.as_deref() == Some(track)
            });
        if layer.instrument.is_some()
            || assignment_references
            || self.project.mixer.references_score_association(track)
        {
            return Err(EditError::LinkedScoreStructure);
        }
        Ok(())
    }

    fn check_track_addition(&self) -> Result<(), EditError> {
        if let Some(clips) = &self.project.clips {
            clips.check_track_addition(self.project.score.track_addresses().count() + 1)?;
        }
        Ok(())
    }

    fn restore_clip_cells(&mut self, cells: &DetachedCells) {
        if let Some(clips) = &mut self.project.clips {
            clips.restore_track_cells(cells, &self.project.score);
        }
    }

    fn available_track_id(&self, prefix: &str) -> Result<String, EditError> {
        // A later mixer enable would make an unlinked Track lose its gate controls.
        if matches!(self.project.score.mute_solo_mode, MuteSoloMode::Audio) {
            return Err(EditError::TrackCreationNeedsMixer);
        }
        let mut occupied: HashSet<_> = self.project.mixer.score_associations().collect();
        occupied.extend(
            self.project
                .assignment
                .iter()
                .map(|assignment| assignment.id.as_str()),
        );
        for group in &self.project.score.groups {
            if let Group::Tracks { id, layers, .. } = group {
                occupied.insert(id.as_str());
                occupied.extend(layers.iter().filter_map(|layer| layer.id.as_deref()));
            }
        }
        for ordinal in 0..=occupied.len() {
            let id = format!("{prefix}-{ordinal}");
            if !occupied.contains(id.as_str()) {
                return Ok(id);
            }
        }
        Err(EditError::NodeIdentityExhausted)
    }
}

fn insertion_slot(slot: usize, len: usize) -> Result<(), EditError> {
    if slot > len {
        return Err(EditError::InvalidScoreStructureIndex);
    }
    Ok(())
}

fn move_row<T>(rows: &mut [T], from: usize, to: usize) -> Result<bool, EditError> {
    if to >= rows.len() {
        return Err(EditError::InvalidScoreStructureIndex);
    }
    match from.cmp(&to) {
        std::cmp::Ordering::Less => rows[from..=to].rotate_left(1),
        std::cmp::Ordering::Greater => rows[to..=from].rotate_right(1),
        std::cmp::Ordering::Equal => return Ok(false),
    }
    Ok(true)
}

fn check_removal(node: ScoreNode<'_>) -> Result<(), EditError> {
    if contains_automation(node) {
        return Err(EditError::LinkedScoreStructure);
    }
    Ok(())
}

pub(super) fn contains_automation(node: ScoreNode<'_>) -> bool {
    matches!(node.0, ScoreNodeKind::Layer(layer) if !layer.automation_ids.is_empty())
        || node.stored_children().any(contains_automation)
}

fn preset(index: i64, maximum: i64) -> i64 {
    if index <= maximum { index } else { 0 }
}

enum Rows<'a> {
    Sound(&'a mut Vec<SoundLayer>),
    Pattern(&'a mut Vec<Row>),
}

impl<'a> Rows<'a> {
    fn of(group: &'a mut Group) -> Self {
        match group {
            Group::Poly(object) => {
                let Content::Poly(poly) = &mut object.content else {
                    unreachable!("root PolyObject group");
                };
                Self::Sound(&mut poly.layers)
            }
            Group::Tracks { layers, .. } => Self::Sound(layers),
            Group::Patterns(patterns) => Self::Pattern(&mut patterns.rows),
        }
    }
}

impl AuthoredLayer {
    fn node(&self) -> ScoreNode<'_> {
        ScoreNode(match self {
            Self::Sound(layer) => ScoreNodeKind::Layer(layer),
            Self::Pattern(row) => ScoreNodeKind::Pattern(row),
        })
    }
}

impl Score {
    pub(in crate::project::score) fn authored_poly_group() -> Group {
        Group::Poly(Box::new(Object {
            basic: authored_fields("SoundObject Layer Group", 0x666699),
            content: Content::Poly(PolyObject {
                default_height_index: 0,
                time_state: Default::default(),
                layers: vec![SoundLayer::authored(None, 0)],
                audition: Default::default(),
            }),
        }))
    }
}

impl SoundLayer {
    pub(in crate::project::score) fn authored(id: Option<String>, height_index: i64) -> Self {
        Self {
            id,
            name: String::new(),
            muted: false,
            solo: false,
            height_index,
            custom_height: None,
            background_color: i64::from(DEFAULT_LAYER_COLOR),
            chain: Default::default(),
            objects: vec![],
            automation_ids: vec![],
            automation_selection: -1,
            instrument: None,
            audio: vec![],
        }
    }
}

impl Row {
    fn authored() -> Self {
        Self {
            name: String::new(),
            muted: false,
            solo: false,
            color: i64::from(DEFAULT_LAYER_COLOR),
            object: Object {
                basic: authored_fields("GenericScore", DEFAULT_LAYER_COLOR),
                content: Content::Generic(DEFAULT_GENERIC_SCORE.into()),
            },
            steps: "0".repeat(16),
        }
    }
}

fn authored_fields(name: &str, color: i32) -> SoundObjectFields {
    SoundObjectFields {
        name: name.into(),
        start: Coordinate::beats(0.),
        duration: Coordinate::beats(4.),
        background_color: color,
        behavior: TimeBehavior::None,
        repeat: None,
        chain: Default::default(),
    }
}
