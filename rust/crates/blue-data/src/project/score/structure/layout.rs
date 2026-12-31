//! Score Manager operations on root groups and root or nested layer rows.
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
        nodes::{ScoreNode, ScoreNodeKind, ScoreNodeMut},
        patterns::{Patterns, Row},
        placement::{Coordinate, SoundObjectFields, TimeBehavior},
    },
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

const DEFAULT_LAYER_COLOR: i32 = -12566464;

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScoreGroupType {
    PolyObject,
    Track,
    Patterns,
}

#[derive(Retained, Debug)]
pub(in crate::project) struct DetachedLayout(Detached);

#[derive(Retained, Clone, Debug)]
struct DetachedTrackMixer {
    group_index: usize,
    source_index: usize,
    created_group: Option<(String, Option<String>)>,
    channel: Box<Channel>,
    keys: MixerChannelKeys,
}

#[derive(Retained, Clone, Copy, Debug)]
struct DetachMixerRef {
    group_index: usize,
    source_index: usize,
    channel_key: NodeId,
    remove_group: bool,
}

#[derive(Retained, Debug)]
enum Detached {
    Layers {
        rows: Vec<Arc<DetachedLayout>>,
        channels: Vec<ChannelChange>,
        redo: StructureEdit,
    },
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

#[derive(Retained, Clone, Debug)]
enum AuthoredLayer {
    Sound(SoundLayer),
    Pattern(Row),
}

type Transition = (StructureAction, StructureChange);

fn detached((action, _): Transition) -> Arc<DetachedLayout> {
    let StructureAction::RestoreLayout(row) = action else {
        unreachable!("a removal always retains the detached structure")
    };
    row
}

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
            StructureEdit::RemoveLayers {
                layers,
                remove_empty_groups,
            } => self.remove_layers(layers, *remove_empty_groups)?,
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
        if let Some(id) = group.strip_prefix("placement:") {
            let parent = target_key(self.document, id).ok_or(EditError::InvalidGroupTarget)?;
            let path = self.nested_path(parent)?;
            let Some(Object {
                content: Content::Poly(poly),
                ..
            }) = self.project.score.placed_object(&path)
            else {
                return Err(EditError::InvalidGroupTarget);
            };
            insertion_slot(slot, poly.layers.len())?;
            let height = preset(poly.default_height_index, 8);
            let layer = AuthoredLayer::Sound(SoundLayer::authored(None, height));
            let (keys, _) = self
                .index
                .allocate_score_branch_with_mixer_channel(layer.node(), false)?;
            return self.attach_layer(parent, slot, layer, keys, None);
        }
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
        self.attach_layer(parent, slot, layer, keys, mixer)
    }

    fn remove_group(&mut self, target: &str) -> Result<Transition, EditError> {
        let (key, slot) = self.group(target)?;
        let removal = self.plan_removal(&[key])?;
        if removal.is_empty() {
            self.detach_group(key, slot, removal)
        } else {
            self.atomic(|candidate| candidate.detach_group(key, slot, removal))
        }
    }

    fn detach_group(
        &mut self,
        key: NodeId,
        slot: usize,
        removal: Vec<ChannelChange>,
    ) -> Result<Transition, EditError> {
        let target = GroupKey::new(&Arc::from(self.document), key).to_opaque_id();
        let cells = match (&mut self.project.clips, &self.project.score.groups[slot]) {
            (Some(clips), Group::Tracks { id, .. }) => clips.detach_track_cells(id, None),
            _ => DetachedCells::default(),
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
            StructureChange::GroupRemoved { target },
        ))
    }

    fn atomic<T>(
        &mut self,
        edit: impl FnOnce(&mut Layout<'_>) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        linked::atomic(self.project, self.index, |project, index| {
            edit(&mut Layout {
                document: self.document,
                project,
                index,
            })
        })
    }

    fn remove_layers(
        &mut self,
        layers: &[String],
        remove_empty_groups: bool,
    ) -> Result<Transition, EditError> {
        let mut targets = Vec::with_capacity(layers.len());
        let mut seen = HashSet::new();
        let mut scope = None;
        for layer in layers {
            let (key, parent, slot) = self.layer(layer)?;
            let path = self.parent_path(parent)?;
            let nested = (path.len() > 1).then_some(parent);
            if !seen.insert(key)
                || (nested.is_some() && remove_empty_groups)
                || *scope.get_or_insert(nested) != nested
            {
                return Err(EditError::InvalidLayerTarget);
            }
            targets.push((path[0], parent, slot, key));
        }
        if targets.is_empty() {
            return Err(EditError::InvalidLayerTarget);
        }
        targets.sort_unstable_by_key(|&(group, _, row, _)| std::cmp::Reverse((group, row)));
        let mut selected = Vec::new();
        for group in targets.chunk_by(|a, b| a.1 == b.1) {
            let parent = group[0].1;
            if remove_empty_groups && group.len() == self.index.children(parent).len() {
                selected.push(parent);
            } else {
                selected.extend(group.iter().map(|target| target.3));
            }
        }
        let removal = self.plan_removal(&selected)?;
        self.atomic(|candidate| {
            let mut rows = Vec::new();
            for key in selected {
                let transition = if let Some((parent, slot)) = candidate.index.layer_slot(key) {
                    candidate.detach_layer(key, parent, slot, vec![])?
                } else {
                    candidate.detach_group(key, candidate.group_slot(key)?, vec![])?
                };
                rows.push(detached(transition));
            }
            let channels = linked::swap(removal, candidate.project, candidate.index)?;
            let redo = StructureEdit::RemoveLayers {
                layers: layers.to_vec(),
                remove_empty_groups,
            };
            Ok((
                StructureAction::RestoreLayout(Arc::new(DetachedLayout(Detached::Layers {
                    rows,
                    channels,
                    redo,
                }))),
                StructureChange::LayersRemoved,
            ))
        })
    }

    fn remove_layer(&mut self, target: &str) -> Result<Transition, EditError> {
        let (key, parent, slot) = self.layer(target)?;
        let removal = self.plan_removal(&[key])?;
        if removal.is_empty() {
            self.detach_layer(key, parent, slot, removal)
        } else {
            self.atomic(|candidate| candidate.detach_layer(key, parent, slot, removal))
        }
    }

    fn detach_layer(
        &mut self,
        key: NodeId,
        parent: NodeId,
        slot: usize,
        removal: Vec<ChannelChange>,
    ) -> Result<Transition, EditError> {
        let target = LayerKey::new(&Arc::from(self.document), key).to_opaque_id();
        let path = self.parent_path(parent)?;
        let cells = match (&mut self.project.clips, self.project.score.node(&path)) {
            (
                Some(clips),
                Some(ScoreNode(ScoreNodeKind::Group(Group::Tracks { id, layers, .. }))),
            ) => {
                let track = layers[slot]
                    .id
                    .as_deref()
                    .ok_or(EditError::InvalidLayerTarget)?;
                clips.detach_track_cells(id, Some(track))
            }
            _ => DetachedCells::default(),
        };
        let layer = match Rows::at(&mut self.project.score, &path)? {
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
            StructureChange::LayerRemoved { target },
        ))
    }

    // Check every departing owner against the original score. A UDO or
    // parameter shared by two departing Tracks has no surviving caller on
    // either of them, regardless of their position or the empty-group choice.
    fn plan_removal(&self, selected: &[NodeId]) -> Result<Vec<ChannelChange>, EditError> {
        let mut groups = Vec::new();
        let mut layers = Vec::new();
        for &key in selected {
            let path = self
                .index
                .score_path(key, Kind::Group)
                .or_else(|| self.index.score_path(key, Kind::Layer))
                .ok_or(EditError::MissingLayerTarget)?;
            if path.len() > 2 && self.project.score.in_pattern_group(&path) {
                return Err(EditError::PatternPlacement);
            }
            let node = self
                .project
                .score
                .node(&path)
                .ok_or(EditError::MissingLayerTarget)?;
            match node.0 {
                ScoreNodeKind::Group(Group::Tracks {
                    id, layers: tracks, ..
                }) => {
                    groups.push(id.as_str());
                    layers.extend(tracks);
                }
                ScoreNodeKind::Layer(track) if track.id.is_some() => layers.push(track),
                _ => check_removal(node)?,
            }
        }
        if groups.is_empty() && layers.is_empty() {
            return Ok(vec![]);
        }
        self.plan_track_removal(&groups, &layers)
    }

    fn plan_track_removal(
        &self,
        groups: &[&str],
        layers: &[&SoundLayer],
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
        let mut lists = Vec::new();
        for &group in groups {
            if mixer.links_beyond_sources(group) {
                return Err(NEEDED);
            }
            match mixer.channel_lists(group).as_slice() {
                [] => {}
                [(index, members)] => {
                    lists.push(*index);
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
        // A group may own extra strips, and an Orchestra instrument can
        // reach a Track strip by name even when their IDs differ.
        if self.project.assignment.iter().any(|assignment| {
            mixer
                .source_slot(assignment.track.as_deref().unwrap_or(&assignment.id))
                .or_else(|| mixer.source_name_slot(&assignment.id))
                .is_some_and(|slot| sources.contains(&slot))
        }) {
            return Err(NEEDED);
        }
        self.check_surviving_track_routes(&tracks, &sources)?;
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
        guard_removed_track_opcodes(self.project, &tracks, &OpcodeList::default(), &sources)?;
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
        lists.sort_unstable_by(|a, b| b.cmp(a));
        changes.extend(
            lists
                .into_iter()
                .map(|index| ChannelChange::RemoveGroup { index }),
        );
        if !ids.is_empty() {
            changes.push(ChannelChange::StripLines(ids));
        }
        Ok(changes)
    }

    // Match prepare_track_instruments and rewrite_bus. A surviving voice can
    // lose a named strip or acquire a different one when its number changes.
    // Compare original source slots, ignoring shifts caused by the removal.
    fn check_surviving_track_routes(
        &self,
        tracks: &HashSet<&str>,
        sources: &HashSet<usize>,
    ) -> Result<(), EditError> {
        let mixer = &self.project.mixer;
        if mixer.sources.is_empty() {
            return Ok(());
        }
        let mut before = self
            .project
            .assignment
            .iter()
            .filter_map(|a| a.number())
            .max()
            .unwrap_or(0);
        let mut after = before;
        for (track, voice) in self.project.score.track_instruments() {
            if !voice.enabled() {
                continue;
            }
            before = before
                .checked_add(1)
                .filter(|&id| id < u32::MAX)
                .ok_or(EditError::LinkedScoreStructure)?;
            if tracks.contains(track) {
                continue;
            }
            after += 1;
            if let Some(slot) = mixer.source_slot(track) {
                if sources.contains(&slot) {
                    return Err(EditError::LinkedScoreStructure);
                }
                continue;
            }
            let original = mixer.source_name_slot(&before.to_string());
            let name = after.to_string();
            let surviving = mixer
                .sources
                .iter()
                .enumerate()
                .find_map(|(slot, channel)| {
                    (channel.name == name && !sources.contains(&slot)).then_some(slot)
                });
            if original != surviving {
                return Err(EditError::LinkedScoreStructure);
            }
        }
        Ok(())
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
        let (key, parent, from) = self.layer(target)?;
        let path = self.parent_path(parent)?;
        let changed = match Rows::at(&mut self.project.score, &path)? {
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
        // A multi-row restore already stages the entire batch. A single
        // linked row also needs to keep its channels private until the
        // parent, keys and Clip cells have all been restored.
        match &detached.0 {
            Detached::Group { channels, .. } | Detached::Layer { channels, .. }
                if !channels.is_empty() =>
            {
                self.atomic(|candidate| candidate.restore_layout(detached))
            }
            _ => self.restore_layout(detached),
        }
    }

    fn restore_layout(
        &mut self,
        detached: &DetachedLayout,
    ) -> Result<Option<Transition>, EditError> {
        match &detached.0 {
            Detached::Layers {
                rows,
                channels,
                redo,
            } => self.atomic(|candidate| {
                linked::swap(channels.clone(), candidate.project, candidate.index)?;
                for row in rows.iter().rev() {
                    candidate.restore_layout(row)?;
                }
                Ok(Some((
                    StructureAction::Edit(redo.clone()),
                    StructureChange::LayersRestored,
                )))
            }),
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
                self.check_detached(keys)?;
                linked::swap(channels.clone(), self.project, self.index)?;
                self.check_detached_mixer(mixer.as_ref())?;
                let restored = self.attach_layer(
                    *parent,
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
                let layer = match Rows::at(&mut self.project.score, &[group_slot])? {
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
        slot: usize,
        layer: AuthoredLayer,
        keys: DetachedKeys,
        mixer: Option<DetachedTrackMixer>,
    ) -> Result<Transition, EditError> {
        let path = self.parent_path(parent)?;
        insertion_slot(slot, self.index.children(parent).len())?;
        match (Rows::at(&mut self.project.score, &path)?, layer) {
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

    fn layer(&self, target: &str) -> Result<(NodeId, NodeId, usize), EditError> {
        let key = super::parse_layer(self.document, target)?;
        let (parent, slot) = self
            .index
            .layer_slot(key)
            .ok_or(EditError::MissingLayerTarget)?;
        Ok((key, parent, slot))
    }

    fn parent_path(&self, parent: NodeId) -> Result<Vec<usize>, EditError> {
        if let Some(path) = self.index.score_path(parent, Kind::Group) {
            return Ok(path);
        }
        self.nested_path(parent)
    }

    fn nested_path(&self, parent: NodeId) -> Result<Vec<usize>, EditError> {
        let path = self
            .index
            .score_path(parent, Kind::Placement)
            .ok_or(EditError::MissingGroupTarget)?;
        if self.project.score.in_pattern_group(&path) {
            return Err(EditError::PatternPlacement);
        }
        Ok(path)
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
        available_track_id_in(self.project, prefix)
    }
}

fn available_track_id_in(project: &BlueData, prefix: &str) -> Result<String, EditError> {
    let mut occupied: HashSet<_> = project.mixer.score_associations().collect();
    occupied.extend(
        project
            .assignment
            .iter()
            .map(|assignment| assignment.id.as_str()),
    );
    for group in &project.score.groups {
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

impl ProjectDocument {
    /// Validate and apply score, layer group, layer height, ruler, snap, and SMPTE defaults
    /// to the active document atomically without adding a history entry.
    /// Resets document edit authority and history after rebuilding identities.
    pub fn apply_new_project_defaults(
        &mut self,
        defaults: &crate::project::NewProjectDefaults,
    ) -> Result<(), EditError> {
        use crate::project::DefaultLayerGroup;
        if self.routing_projection {
            return Err(EditError::HistoryStateMismatch);
        }
        if self.load_failed {
            return Err(EditError::NoProject);
        }
        if defaults.layer_height_index > 8 {
            return Err(EditError::InvalidLayerHeightIndex);
        }
        let mut candidate = self.current.as_ref().ok_or(EditError::NoProject)?.clone();
        candidate
            .score
            .timing
            .state
            .apply_new_project_defaults(defaults)?;
        let height = i64::from(defaults.layer_height_index);
        match defaults.layer_group {
            DefaultLayerGroup::Track => {
                if let Some(Group::Tracks {
                    height: h, layers, ..
                }) = candidate.score.groups.first_mut()
                {
                    *h = height;
                    for layer in layers {
                        layer.height_index = height;
                        layer.custom_height = None;
                    }
                } else {
                    let id = available_track_id_in(&candidate, "blue-track-group")?;
                    let row = available_track_id_in(&candidate, "blue-track")?;
                    let name = "Track Layer Group".to_owned();
                    if matches!(candidate.score.mute_solo_mode, MuteSoloMode::Audio) {
                        let start = usize::from(!candidate.score.groups.is_empty());
                        let following_groups = candidate.score.groups[start..].iter().filter_map(
                            |group| match group {
                                Group::Tracks { id, .. } => Some(id.as_str()),
                                _ => None,
                            },
                        );
                        let (group_index, source_index) = candidate
                            .mixer
                            .plan_track_group_channel(following_groups, &id, &row)?;
                        let channel = authored_track_channel(&candidate, &row);
                        candidate.mixer.insert_provisioned_track_channel(
                            group_index,
                            source_index,
                            Some((name.clone(), Some(id.clone()))),
                            channel,
                        );
                    }
                    let group = Group::Tracks {
                        name,
                        id,
                        height,
                        layers: vec![SoundLayer::authored(Some(row), height)],
                    };
                    if candidate.score.groups.is_empty() {
                        candidate.score.groups.push(group);
                    } else {
                        candidate.score.groups[0] = group;
                    }
                }
            }
            DefaultLayerGroup::SoundObject => {
                if let Some(Group::Tracks { id, .. }) = candidate.score.groups.first() {
                    let old_id = id.clone();
                    candidate.mixer.remove_track_group_channel_list(&old_id);
                }
                let mut group = Score::authored_poly_group();
                if let Group::Poly(object) = &mut group
                    && let Content::Poly(poly) = &mut object.content
                {
                    poly.default_height_index = height;
                    for layer in &mut poly.layers {
                        layer.height_index = height;
                        layer.custom_height = None;
                    }
                }
                if candidate.score.groups.is_empty() {
                    candidate.score.groups.push(group);
                } else {
                    candidate.score.groups[0] = group;
                }
            }
        }
        let identities = IdentityIndex::build(&mut candidate)?;
        let document = crate::project::editing::document_id("new-project-defaults")?;
        identities.debug_validate(&candidate);
        self.current = Some(candidate);
        self.identities = identities;
        self.document = document;
        self.history_state = Default::default();
        self.next_redo = None;
        self.set_revision(0);
        Ok(())
    }
}

impl StructureAction {
    /// Whether this edit adds or removes a Track or a Track group.
    pub(in crate::project) fn changes_tracks(&self, document: &ProjectDocument) -> bool {
        let Self::Edit(edit) = self else {
            return false;
        };
        let in_track_group = |prefix: &str, kind, target: &str| {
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
        };
        match edit {
            StructureEdit::AddGroup { group_type, .. } => {
                matches!(group_type, ScoreGroupType::Track)
            }
            StructureEdit::AddLayer { group, .. } | StructureEdit::RemoveGroup { group } => {
                in_track_group("group:", Kind::Group, group)
            }
            StructureEdit::RemoveLayer { layer } => in_track_group("layer:", Kind::Layer, layer),
            StructureEdit::RemoveLayers { layers, .. } => layers
                .iter()
                .any(|layer| in_track_group("layer:", Kind::Layer, layer)),
            _ => false,
        }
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
    fn at(score: &'a mut Score, path: &[usize]) -> Result<Self, EditError> {
        let group = match score.node_mut(path) {
            Some(ScoreNodeMut::Group(group)) => group,
            Some(ScoreNodeMut::Placement(Object {
                content: Content::Poly(poly),
                ..
            })) => return Ok(Self::Sound(&mut poly.layers)),
            _ => return Err(EditError::MissingGroupTarget),
        };
        Ok(match group {
            Group::Poly(object) => {
                let Content::Poly(poly) = &mut object.content else {
                    unreachable!("root PolyObject group");
                };
                Self::Sound(&mut poly.layers)
            }
            Group::Tracks { layers, .. } => Self::Sound(layers),
            Group::Patterns(patterns) => Self::Pattern(&mut patterns.rows),
        })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{DefaultLayerGroup, NewProjectDefaults};

    const NEW_PROJECT_SEED: &str = r#"<blueData version="2.10.1">
  <projectProperties>
    <title>Untitled</title>
    <sampleRate>44100</sampleRate>
    <ksmps>64</ksmps>
    <channels>2</channels>
    <useZeroDbFS>true</useZeroDbFS>
    <zeroDbFS>1</zeroDbFS>
    <diskSampleRate>44100</diskSampleRate>
    <diskKsmps>64</diskKsmps>
    <diskChannels>2</diskChannels>
    <diskUseZeroDbFS>true</diskUseZeroDbFS>
    <diskZeroDbFS>1</diskZeroDbFS>
    <useAudioOut>true</useAudioOut>
  </projectProperties>
  <arrangement/>
  <mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">
    <enabled>false</enabled>
    <enableMeters>true</enableMeters>
    <meterProfile>peak-rms-mixing-plus-6</meterProfile>
    <channelListGroups>
      <channelList association="blue-track-group-0" listName="Track Layer Group">
        <channel association="blue-track-0">
          <name></name>
          <outChannel>Master</outChannel>
        </channel>
      </channelList>
    </channelListGroups>
  </mixer>
  <score trackLayerMuteSoloMode="audio">
    <trackLayerGroup name="Track Layer Group" uniqueId="blue-track-group-0">
      <tracks>
        <track name="" uniqueId="blue-track-0"/>
      </tracks>
    </trackLayerGroup>
  </score>
</blueData>"#;

    fn seed_doc() -> ProjectDocument {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(NEW_PROJECT_SEED, "seed.blue", "seed");
        assert!(report.ok, "{:?}", report.diagnostics);
        doc
    }

    #[test]
    fn apply_new_project_defaults_track_round_trips_cleanly() {
        let mut doc = seed_doc();
        let defaults = NewProjectDefaults {
            layer_group: DefaultLayerGroup::Track,
            layer_height_index: 5,
            primary_time_base: "BBT".into(),
            secondary_ruler_enabled: true,
            secondary_time_base: "SMPTE".into(),
            snap_enabled: true,
            snap_value: "SIXTEENTH".into(),
            smpte_frame_rate: 29.97,
            smpte_drop_frame: true,
        };
        doc.apply_new_project_defaults(&defaults).unwrap();
        let xml = doc.project().unwrap().save_xml();

        let mut reloaded = ProjectDocument::default();
        let report = reloaded.load_xml(&xml, "reloaded.blue", "reloaded");
        assert!(report.ok, "{:?}", report.diagnostics);
        assert!(
            report.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            report.diagnostics
        );

        let transport = reloaded.transport().unwrap();
        assert_eq!(transport.ruler_formats(), ["BBT", "SMPTE"]);
        assert!(transport.secondary_ruler_enabled());
        assert_eq!(transport.smpte_frame_rate(), 29.97);
        assert_eq!(transport.smpte_at(60.06).as_deref(), Some("00:01:00;02"));

        let markers = reloaded.marker_state().unwrap();
        assert!(markers.snap_enabled);
        assert_eq!(markers.snap_value, "SIXTEENTH");

        let project = reloaded.project().unwrap();
        match &project.score.groups[0] {
            Group::Tracks { height, layers, .. } => {
                assert_eq!(*height, 5);
                assert_eq!(layers[0].height_index, 5);
                assert_eq!(layers[0].custom_height, None);
            }
            other => panic!("expected track group, got {other:?}"),
        }
    }

    #[test]
    fn apply_new_project_defaults_sound_object_cleans_mixer_and_round_trips() {
        let mut doc = seed_doc();
        let defaults = NewProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_index: 3,
            primary_time_base: "TIME".into(),
            secondary_ruler_enabled: false,
            secondary_time_base: "BEATS".into(),
            snap_enabled: false,
            snap_value: "EIGHTH".into(),
            smpte_frame_rate: 23.976,
            smpte_drop_frame: false,
        };
        doc.apply_new_project_defaults(&defaults).unwrap();
        let xml = doc.project().unwrap().save_xml();
        assert!(!xml.contains("blue-track-group-0"));
        assert!(!xml.contains("blue-track-0"));

        let mut reloaded = ProjectDocument::default();
        let report = reloaded.load_xml(&xml, "reloaded.blue", "reloaded");
        assert!(report.ok, "{:?}", report.diagnostics);
        assert!(
            report.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            report.diagnostics
        );

        let project = reloaded.project().unwrap();
        match &project.score.groups[0] {
            Group::Poly(object) => {
                assert_eq!(object.basic.name, "SoundObject Layer Group");
                match &object.content {
                    Content::Poly(poly) => {
                        assert_eq!(poly.default_height_index, 3);
                        assert_eq!(poly.layers[0].height_index, 3);
                    }
                    other => panic!("expected poly content, got {other:?}"),
                }
            }
            other => panic!("expected poly group, got {other:?}"),
        }
        assert!(project.mixer.channel_lists("blue-track-group-0").is_empty());
        assert!(project.mixer.sources.is_empty());
        assert!(reloaded.transport().unwrap().smpte_frame_rate() == 23.976);
    }

    #[test]
    fn apply_new_project_defaults_rejects_invalid_values_atomically() {
        let mut doc = seed_doc();
        let before = doc.project().unwrap().save_xml();
        let base = NewProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_index: 4,
            ..NewProjectDefaults::default()
        };
        let cases = [
            (
                NewProjectDefaults {
                    layer_height_index: 9,
                    ..base.clone()
                },
                EditError::InvalidLayerHeightIndex,
            ),
            (
                NewProjectDefaults {
                    primary_time_base: "BOGUS".into(),
                    ..base.clone()
                },
                EditError::InvalidTimeDisplay,
            ),
            (
                NewProjectDefaults {
                    secondary_time_base: "BOGUS".into(),
                    ..base.clone()
                },
                EditError::InvalidTimeDisplay,
            ),
            (
                NewProjectDefaults {
                    snap_value: "BOGUS".into(),
                    ..base.clone()
                },
                EditError::UnknownSnapValue,
            ),
            (
                NewProjectDefaults {
                    smpte_frame_rate: 15.0,
                    ..base.clone()
                },
                EditError::InvalidSmpteFormat,
            ),
            (
                NewProjectDefaults {
                    smpte_frame_rate: 24.0,
                    smpte_drop_frame: true,
                    ..base.clone()
                },
                EditError::InvalidSmpteFormat,
            ),
            (
                NewProjectDefaults {
                    smpte_frame_rate: 30.0,
                    smpte_drop_frame: true,
                    ..base.clone()
                },
                EditError::InvalidSmpteFormat,
            ),
        ];
        for (invalid, expected) in cases {
            assert_eq!(doc.apply_new_project_defaults(&invalid), Err(expected));
            assert_eq!(doc.project().unwrap().save_xml(), before);
        }
        assert!(
            EditError::InvalidLayerHeightIndex
                .to_string()
                .contains("0 and 8")
        );
    }

    #[test]
    fn apply_new_project_defaults_height_eight_and_59_94_drop_frame() {
        let mut doc = seed_doc();
        doc.apply_new_project_defaults(&NewProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_index: 8,
            smpte_frame_rate: 59.94,
            smpte_drop_frame: true,
            ..NewProjectDefaults::default()
        })
        .unwrap();
        let xml = doc.project().unwrap().save_xml();
        let mut reloaded = ProjectDocument::default();
        let report = reloaded.load_xml(&xml, "df5994.blue", "df5994");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        let transport = reloaded.transport().unwrap();
        assert_eq!(transport.smpte_frame_rate(), 59.94);
        assert_eq!(transport.smpte_at(60.06).as_deref(), Some("00:01:00;04"));
        match &reloaded.project().unwrap().score.groups[0] {
            Group::Poly(object) => match &object.content {
                Content::Poly(poly) => {
                    assert_eq!(poly.default_height_index, 8);
                    assert_eq!(poly.layers[0].height_index, 8);
                }
                other => panic!("expected poly content, got {other:?}"),
            },
            other => panic!("expected poly group, got {other:?}"),
        }
    }

    #[test]
    fn apply_new_project_defaults_shifts_remaining_mixer_groups_and_handles_empty_score() {
        use crate::project::{ProjectOperation, StructureEdit};
        let mut doc = seed_doc();
        let add = doc.structure_patch(StructureEdit::AddGroup {
            group_type: ScoreGroupType::Track,
            index: 1,
        });
        doc.submit(ProjectOperation::Structure(add)).unwrap();
        let second_group_id = match &doc.project().unwrap().score.groups[1] {
            Group::Tracks { id, .. } => id.clone(),
            other => panic!("expected second track group, got {other:?}"),
        };
        let prev_doc = doc.document_id().to_owned();
        assert_eq!(doc.revision(), 1);

        doc.apply_new_project_defaults(&NewProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_index: 2,
            ..NewProjectDefaults::default()
        })
        .unwrap();
        // Edit authority and history reset after rebuilding identities.
        assert_ne!(doc.document_id(), prev_doc);
        assert_eq!(doc.revision(), 0);

        let xml = doc.project().unwrap().save_xml();
        let mut reloaded = ProjectDocument::default();
        let report = reloaded.load_xml(&xml, "shifted.blue", "shifted");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        let project = reloaded.project().unwrap();
        assert!(project.mixer.channel_lists("blue-track-group-0").is_empty());
        assert_eq!(
            project.mixer.channel_lists(&second_group_id),
            vec![(0, 0..1)]
        );

        // Empty score.groups transitioning to Track inserts cleanly.
        let mut empty_doc = seed_doc();
        empty_doc
            .apply_new_project_defaults(&NewProjectDefaults {
                layer_group: DefaultLayerGroup::SoundObject,
                ..NewProjectDefaults::default()
            })
            .unwrap();
        empty_doc.current.as_mut().unwrap().score.groups.clear();
        empty_doc
            .apply_new_project_defaults(&NewProjectDefaults {
                layer_group: DefaultLayerGroup::Track,
                layer_height_index: 4,
                ..NewProjectDefaults::default()
            })
            .unwrap();
        let empty_xml = empty_doc.project().unwrap().save_xml();
        let mut final_doc = ProjectDocument::default();
        let report = final_doc.load_xml(&empty_xml, "empty.blue", "empty");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        assert!(matches!(
            final_doc.project().unwrap().score.groups.first(),
            Some(Group::Tracks { height: 4, .. })
        ));
    }

    #[test]
    fn apply_new_project_defaults_rejects_load_failed_document() {
        let mut doc = seed_doc();
        let report = doc.load_xml("<broken", "broken.blue", "broken");
        assert!(!report.ok);
        assert_eq!(
            doc.apply_new_project_defaults(&NewProjectDefaults::default()),
            Err(EditError::NoProject)
        );
    }

    #[test]
    fn apply_new_project_defaults_switches_sound_object_back_to_track() {
        let mut doc = seed_doc();
        doc.apply_new_project_defaults(&NewProjectDefaults {
            layer_group: DefaultLayerGroup::SoundObject,
            layer_height_index: 2,
            ..NewProjectDefaults::default()
        })
        .unwrap();
        doc.apply_new_project_defaults(&NewProjectDefaults {
            layer_group: DefaultLayerGroup::Track,
            layer_height_index: 6,
            ..NewProjectDefaults::default()
        })
        .unwrap();
        let xml = doc.project().unwrap().save_xml();
        let mut reloaded = ProjectDocument::default();
        let report = reloaded.load_xml(&xml, "roundtrip.blue", "roundtrip");
        assert!(
            report.ok && report.diagnostics.is_empty(),
            "{:?}",
            report.diagnostics
        );
        let project = reloaded.project().unwrap();
        match &project.score.groups[0] {
            Group::Tracks {
                id, height, layers, ..
            } => {
                assert_eq!(*height, 6);
                assert_eq!(layers[0].height_index, 6);
                assert_eq!(project.mixer.channel_lists(id).len(), 1);
            }
            other => panic!("expected track group, got {other:?}"),
        }
    }
}
