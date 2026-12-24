//! Score Manager operations on root layer groups and their layer rows.
use super::{StructureAction, StructureChange, StructureEdit};
use crate::project::{
    BlueData, ChangeKind, EditError, GroupKey, LayerKey, ProjectDocument,
    bsb::editing::project_binding_ids,
    clips::DetachedCells,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, MixerChannelKeys, NodeId},
        target_key,
    },
    format::is_ecmascript_whitespace,
    mixer::{
        Channel, Mixer, MixerChannelSlot, UNLINKED_ASSOCIATION,
        linked::{self, ChannelChange},
    },
    opcode::{OpcodeList, guard_removed_track_opcodes},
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

#[derive(Clone, Debug)]
struct DetachedTrackMixer {
    group_index: usize,
    source_index: usize,
    created_group: Option<(String, Option<String>)>,
    channel: Box<Channel>,
    keys: MixerChannelKeys,
}

#[derive(Clone, Copy, Debug)]
struct DetachMixerRef {
    group_index: usize,
    source_index: usize,
    channel_key: NodeId,
    remove_group: bool,
}

#[derive(Debug)]
enum Detached {
    Group {
        slot: usize,
        group: Group,
        keys: DetachedKeys,
        cells: DetachedCells,
        mixer: Option<DetachedTrackMixer>,
        /// Channels and lines that left with a removed group.
        channels: Vec<ChannelChange>,
    },
    DetachGroup {
        key: NodeId,
        mixer: Option<DetachMixerRef>,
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
        mixer: Option<DetachedTrackMixer>,
        channels: Vec<ChannelChange>,
    },
    DetachLayer {
        key: NodeId,
        mixer: Option<DetachMixerRef>,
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
        let (group, planned_mixer) = match kind {
            ScoreGroupType::PolyObject => (Score::authored_poly_group(), None),
            ScoreGroupType::Patterns => (
                Group::Patterns(Patterns {
                    name: "Patterns Layer Group".into(),
                    length: 4,
                    rows: vec![Row::authored()],
                    chain: Default::default(),
                }),
                None,
            ),
            ScoreGroupType::Track => {
                self.check_track_addition()?;
                let id = self.available_track_id("blue-track-group")?;
                let row = self.available_track_id("blue-track")?;
                let name = "Track Layer Group".to_owned();
                let planned_mixer =
                    if matches!(self.project.score.mute_solo_mode, MuteSoloMode::Audio) {
                        let following_groups = self.project.score.groups[slot..].iter().filter_map(
                            |group| match group {
                                Group::Tracks { id, .. } => Some(id.as_str()),
                                _ => None,
                            },
                        );
                        let (group_index, source_index) = self
                            .project
                            .mixer
                            .plan_track_group_channel(following_groups, &id, &row)?;
                        let channel = authored_track_channel(self.project, &row);
                        Some((
                            group_index,
                            source_index,
                            Some((name.clone(), Some(id.clone()))),
                            Box::new(channel),
                        ))
                    } else {
                        None
                    };
                (
                    Group::Tracks {
                        name,
                        id,
                        height: 0,
                        layers: vec![SoundLayer::authored(Some(row), 0)],
                    },
                    planned_mixer,
                )
            }
        };
        let (keys, mixer_keys) = self.index.allocate_score_branch_with_mixer_channel(
            ScoreNode(ScoreNodeKind::Group(&group)),
            planned_mixer.is_some(),
        )?;
        let mixer = planned_mixer.map(|(group_index, source_index, created_group, channel)| {
            DetachedTrackMixer {
                group_index,
                source_index,
                created_group,
                channel,
                keys: mixer_keys.expect("allocated mixer channel key"),
            }
        });
        Ok(self.attach_group(slot, group, keys, mixer))
    }

    fn add_layer(&mut self, group: &str, slot: usize) -> Result<Transition, EditError> {
        let (parent, group_slot) = self.group(group)?;
        let group = &self.project.score.groups[group_slot];
        insertion_slot(slot, ScoreNode(ScoreNodeKind::Group(group)).child_count())?;
        let (layer, planned_mixer) = match group {
            Group::Poly(object) => {
                let Content::Poly(poly) = &object.content else {
                    unreachable!("root PolyObject group");
                };
                (
                    AuthoredLayer::Sound(SoundLayer::authored(
                        None,
                        preset(poly.default_height_index, 8),
                    )),
                    None,
                )
            }
            Group::Tracks {
                name,
                id,
                height,
                layers,
            } => {
                self.check_track_addition()?;
                let row = self.available_track_id("blue-track")?;
                let planned_mixer =
                    if matches!(self.project.score.mute_solo_mode, MuteSoloMode::Audio) {
                        let following_groups = self.project.score.groups[group_slot + 1..]
                            .iter()
                            .filter_map(|group| match group {
                                Group::Tracks { id, .. } => Some(id.as_str()),
                                _ => None,
                            });
                        let following_tracks = layers[slot..]
                            .iter()
                            .filter_map(|layer| layer.id.as_deref());
                        let (group_index, source_index, create_group) =
                            self.project.mixer.plan_track_layer_channel(
                                following_groups,
                                id,
                                following_tracks,
                                &row,
                            )?;
                        if create_group && name == UNLINKED_ASSOCIATION {
                            return Err(EditError::InvalidScoreGroupName);
                        }
                        let channel = authored_track_channel(self.project, &row);
                        Some((
                            group_index,
                            source_index,
                            create_group.then(|| (name.clone(), Some(id.clone()))),
                            Box::new(channel),
                        ))
                    } else {
                        None
                    };
                (
                    AuthoredLayer::Sound(SoundLayer::authored(Some(row), preset(*height, 9))),
                    planned_mixer,
                )
            }
            Group::Patterns(_) => (AuthoredLayer::Pattern(Row::authored()), None),
        };
        let (keys, mixer_keys) = self
            .index
            .allocate_score_branch_with_mixer_channel(layer.node(), planned_mixer.is_some())?;
        let mixer = planned_mixer.map(|(group_index, source_index, created_group, channel)| {
            DetachedTrackMixer {
                group_index,
                source_index,
                created_group,
                channel,
                keys: mixer_keys.expect("allocated mixer channel key"),
            }
        });
        self.attach_layer(parent, group_slot, slot, layer, keys, mixer)
    }

    fn remove_group(&mut self, target: &str) -> Result<Transition, EditError> {
        let (key, slot) = self.group(target)?;
        let group = &self.project.score.groups[slot];
        let (removal, cells) = if let Group::Tracks { id, layers, .. } = group {
            let removal = self.plan_track_removal(Some(id), layers)?;
            let cells = self
                .project
                .clips
                .as_mut()
                .map_or_else(DetachedCells::default, |clips| {
                    clips.detach_track_cells(id, None)
                });
            (removal, cells)
        } else {
            check_removal(ScoreNode(ScoreNodeKind::Group(group)))?;
            (vec![], DetachedCells::default())
        };
        let group = self.project.score.groups.remove(slot);
        let keys = self.index.remove(key).expect("resolved group");
        let channels = linked::swap(removal, self.project, self.index)?;
        Ok((
            StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Group {
                slot,
                group,
                keys,
                cells,
                mixer: None,
                channels,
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
        let (removal, cells) = if let Group::Tracks { id, layers, .. } = group {
            let removal = self.plan_track_removal(None, &layers[slot..=slot])?;
            let track = layers[slot]
                .id
                .as_deref()
                .expect("Track has an XML identity");
            let cells = self
                .project
                .clips
                .as_mut()
                .map_or_else(DetachedCells::default, |clips| {
                    clips.detach_track_cells(id, Some(track))
                });
            (removal, cells)
        } else {
            check_removal(layer)?;
            (vec![], DetachedCells::default())
        };
        let layer = match Rows::of(&mut self.project.score.groups[group_slot]) {
            Rows::Sound(layers) => AuthoredLayer::Sound(layers.remove(slot)),
            Rows::Pattern(rows) => AuthoredLayer::Pattern(rows.remove(slot)),
        };
        let keys = self.index.remove(key).expect("resolved layer");
        let channels = linked::swap(removal, self.project, self.index)?;
        Ok((
            StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Layer {
                parent,
                slot,
                layer: Box::new(layer),
                keys,
                cells,
                mixer: None,
                channels,
            }))),
            StructureChange::LayerRemoved {
                target: target.into(),
            },
        ))
    }

    /// The channels and channel list that leave with these Tracks, or the
    /// reason that something else still needs them.
    fn plan_track_removal(
        &self,
        group: Option<&str>,
        layers: &[SoundLayer],
    ) -> Result<Vec<ChannelChange>, EditError> {
        const NEEDED: EditError = EditError::LinkedScoreStructure;
        let mixer = &self.project.mixer;
        let mut tracks = HashSet::new();
        for layer in layers {
            self.check_track_removal(layer)?;
            tracks.insert(layer.id.as_deref().expect("Track has an XML identity"));
        }
        let mut sources: HashSet<usize> = (0..mixer.sources.len())
            .filter(|&slot| tracks.contains(mixer.sources[slot].association.as_str()))
            .collect();
        let mut list = None;
        if let Some(group) = group {
            if mixer.links_beyond_sources(group) {
                return Err(NEEDED);
            }
            match mixer.channel_lists(group).as_slice() {
                [] => {}
                [(index, members)] => {
                    list = Some(*index);
                    let surviving: HashSet<_> = self
                        .project
                        .score
                        .track_addresses()
                        .map(|(_, track)| track)
                        .filter(|track| !tracks.contains(track))
                        .collect();
                    for slot in members.clone() {
                        if surviving.contains(mixer.sources[slot].association.as_str()) {
                            return Err(NEEDED);
                        }
                        sources.insert(slot);
                    }
                }
                _ => return Err(EditError::InvalidMixerGroupAssociation),
            }
        }
        // Lines on the removed layers stay on them for Undo. Each of their
        // parameters has to leave as well.
        let mut ids = mixer.source_control_ids(sources.iter().copied());
        // A Track's own instrument goes with it.
        ids.extend(
            layers
                .iter()
                .filter_map(|layer| layer.instrument.as_deref())
                .flat_map(|instrument| instrument.automation_parameters())
                .map(|parameter| parameter.id.clone()),
        );
        guard_removed_track_opcodes(self.project, &tracks, &OpcodeList::default())?;
        let surviving = self.project.surviving_control_ids(None, &tracks, &sources);
        if layers
            .iter()
            .flat_map(|layer| &layer.automation_ids)
            .any(|id| surviving.contains(id))
        {
            return Err(NEEDED);
        }
        ids.retain(|id| !surviving.contains(id));
        let mut sources: Vec<_> = sources.into_iter().collect();
        sources.sort_unstable_by(|a, b| b.cmp(a));
        let mut changes: Vec<_> = sources
            .into_iter()
            .map(|slot| ChannelChange::Remove { slot })
            .collect();
        changes.extend(list.map(|index| ChannelChange::RemoveGroup { index }));
        if !ids.is_empty() {
            changes.push(ChannelChange::StripLines(ids));
        }
        Ok(changes)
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
                mixer,
                channels,
            } => {
                insertion_slot(*slot, self.project.score.groups.len())?;
                self.check_detached(keys)?;
                linked::swap(channels.clone(), self.project, self.index)?;
                self.check_detached_mixer(mixer.as_ref())?;
                let restored = self.attach_group(*slot, group.clone(), keys.clone(), mixer.clone());
                self.restore_clip_cells(cells);
                Ok(Some(restored))
            }
            Detached::DetachGroup { key, mixer } => {
                let slot = self
                    .group_slot(*key)
                    .map_err(|_| EditError::HistoryStateMismatch)?;
                let detached_mixer = self.detach_mixer(mixer.as_ref())?;
                let cells = if let Group::Tracks { id, .. } = &self.project.score.groups[slot] {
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
                let keys = self.index.remove(*key).expect("resolved group");
                let target = GroupKey::new(&Arc::from(self.document), *key).to_opaque_id();
                Ok(Some((
                    StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Group {
                        slot,
                        group,
                        keys,
                        cells,
                        mixer: detached_mixer,
                        channels: vec![],
                    }))),
                    StructureChange::GroupRemoved { target },
                )))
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
                mixer,
                channels,
            } => {
                let group_slot = self.group_slot(*parent)?;
                self.check_detached(keys)?;
                linked::swap(channels.clone(), self.project, self.index)?;
                self.check_detached_mixer(mixer.as_ref())?;
                let restored = self.attach_layer(
                    *parent,
                    group_slot,
                    *slot,
                    layer.as_ref().clone(),
                    keys.clone(),
                    mixer.clone(),
                )?;
                self.restore_clip_cells(cells);
                Ok(Some(restored))
            }
            Detached::DetachLayer { key, mixer } => {
                let (group_slot, slot) = match self.index.score_path(*key, Kind::Layer).as_deref() {
                    Some(&[group, slot]) => (group, slot),
                    _ => return Err(EditError::HistoryStateMismatch),
                };
                let parent = self.index.groups()[group_slot];
                let detached_mixer = self.detach_mixer(mixer.as_ref())?;
                let cells = if let Group::Tracks { id, layers, .. } =
                    &self.project.score.groups[group_slot]
                {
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
                let keys = self.index.remove(*key).expect("resolved layer");
                let target = LayerKey::new(&Arc::from(self.document), *key).to_opaque_id();
                Ok(Some((
                    StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Layer {
                        parent,
                        slot,
                        layer: Box::new(layer),
                        keys,
                        cells,
                        mixer: detached_mixer,
                        channels: vec![],
                    }))),
                    StructureChange::LayerRemoved { target },
                )))
            }
        }
    }

    fn attach_group(
        &mut self,
        slot: usize,
        group: Group,
        keys: DetachedKeys,
        mixer: Option<DetachedTrackMixer>,
    ) -> Transition {
        let key = keys.id();
        let target = GroupKey::new(&Arc::from(self.document), key).to_opaque_id();
        self.project.score.groups.insert(slot, group);
        self.index.insert(None, slot, keys);
        let inverse = match mixer {
            Some(mixer) => {
                let detach = self.attach_mixer(mixer);
                StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::DetachGroup {
                    key,
                    mixer: Some(detach),
                })))
            }
            None => StructureAction::Edit(StructureEdit::RemoveGroup {
                group: target.clone(),
            }),
        };
        (inverse, StructureChange::GroupAdded { target })
    }

    fn attach_layer(
        &mut self,
        parent: NodeId,
        group_slot: usize,
        slot: usize,
        layer: AuthoredLayer,
        keys: DetachedKeys,
        mixer: Option<DetachedTrackMixer>,
    ) -> Result<Transition, EditError> {
        let group = &mut self.project.score.groups[group_slot];
        insertion_slot(slot, ScoreNode(ScoreNodeKind::Group(group)).child_count())?;
        match (Rows::of(group), layer) {
            (Rows::Sound(layers), AuthoredLayer::Sound(layer)) => layers.insert(slot, layer),
            (Rows::Pattern(rows), AuthoredLayer::Pattern(row)) => rows.insert(slot, row),
            _ => return Err(EditError::MissingLayerTarget),
        }
        let key = keys.id();
        let target = LayerKey::new(&Arc::from(self.document), key).to_opaque_id();
        self.index.insert(Some(parent), slot, keys);
        let inverse = match mixer {
            Some(mixer) => {
                let detach = self.attach_mixer(mixer);
                StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::DetachLayer {
                    key,
                    mixer: Some(detach),
                })))
            }
            None => StructureAction::Edit(StructureEdit::RemoveLayer {
                layer: target.clone(),
            }),
        };
        Ok((inverse, StructureChange::LayerAdded { target }))
    }

    fn attach_mixer(&mut self, mixer: DetachedTrackMixer) -> DetachMixerRef {
        let remove_group = mixer.created_group.is_some();
        let channel_key = mixer.keys.key;
        self.project.mixer.insert_provisioned_track_channel(
            mixer.group_index,
            mixer.source_index,
            mixer.created_group,
            *mixer.channel,
        );
        self.index
            .insert_mixer_source_channel(mixer.source_index, mixer.keys);
        DetachMixerRef {
            group_index: mixer.group_index,
            source_index: mixer.source_index,
            channel_key,
            remove_group,
        }
    }

    fn detach_mixer(
        &mut self,
        mixer: Option<&DetachMixerRef>,
    ) -> Result<Option<DetachedTrackMixer>, EditError> {
        let Some(mixer) = mixer else {
            return Ok(None);
        };
        if self.index.mixer_channel_slot(mixer.channel_key)
            != Some(MixerChannelSlot::Source(mixer.source_index))
        {
            return Err(EditError::HistoryStateMismatch);
        }
        let (channel, created_group) = self.project.mixer.remove_provisioned_track_channel(
            mixer.group_index,
            mixer.source_index,
            mixer.remove_group,
        )?;
        let keys = self.index.remove_mixer_source_channel(mixer.source_index);
        debug_assert_eq!(keys.key, mixer.channel_key);
        Ok(Some(DetachedTrackMixer {
            group_index: mixer.group_index,
            source_index: mixer.source_index,
            created_group,
            channel: Box::new(channel),
            keys,
        }))
    }

    fn check_detached_mixer(&self, mixer: Option<&DetachedTrackMixer>) -> Result<(), EditError> {
        let Some(mixer) = mixer else {
            return Ok(());
        };
        if self.index.mixer_channel_slot(mixer.keys.key).is_some()
            || !self.project.mixer.can_insert_provisioned_track_channel(
                mixer.group_index,
                mixer.source_index,
                mixer.created_group.is_some(),
            )
        {
            return Err(EditError::HistoryStateMismatch);
        }
        Ok(())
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
        if assignment_references
            || self.project.mixer.links_beyond_sources(track)
            || !self.project.mixer.channel_lists(track).is_empty()
        {
            return Err(EditError::LinkedScoreStructure);
        }
        // Lines inside a phrase on the Track are not the Track's own.
        if ScoreNode(ScoreNodeKind::Layer(layer))
            .children()
            .any(contains_automation)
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

impl StructureAction {
    /// Whether this edit adds or removes a Track or a Track group.
    pub(in crate::project) fn changes_tracks(&self, document: &ProjectDocument) -> bool {
        let Self::Edit(edit) = self else {
            return false;
        };
        let (prefix, kind, target) = match edit {
            StructureEdit::AddGroup { group_type, .. } => {
                return matches!(group_type, ScoreGroupType::Track);
            }
            StructureEdit::AddLayer { group, .. } | StructureEdit::RemoveGroup { group } => {
                ("group:", Kind::Group, group)
            }
            StructureEdit::RemoveLayer { layer } => ("layer:", Kind::Layer, layer),
            _ => return false,
        };
        let path = target
            .strip_prefix(prefix)
            .and_then(|id| target_key(&document.document, id))
            .and_then(|key| document.identities.score_path(key, kind));
        let group = path.and_then(|path| path.first().copied());
        document
            .project()
            .zip(group)
            .is_some_and(|(project, group)| {
                matches!(project.score.groups.get(group), Some(Group::Tracks { .. }))
            })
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

fn authored_track_channel(project: &BlueData, track_id: &str) -> Channel {
    Mixer::authored_source_channel(
        &mut project_binding_ids(project),
        format!("mixer-track-{track_id}"),
        "",
        track_id,
    )
}
