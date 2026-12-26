//! Revision-bound controls for authored score layers and their linked mixer channels.
use super::{
    Score,
    nodes::{ScoreNodeKind, ScoreNodeMut},
};
use crate::project::{
    BlueData, ChangeKind, EditError, LayerKey, Mixer, ProjectDocument,
    editing::{
        identity::{IdentityIndex, Kind, NodeId, allocate_id},
        target_key,
    },
    instrument::{GenericInstrument, new_track_instrument, track_instrument_copy},
    mixer::Channel,
    opcode::{OpcodeList, guard_removed_track_opcodes},
    operation::{named, named_list, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ops::ControlFlow, sync::Arc};

mod heights;

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerHeightUpdate {
    pub target: String,
    pub height: i64,
}

const MIN_HEIGHT: i64 = 22;
const MAX_HEIGHT: i64 = 660;
const RGB_MASK: i64 = 0x00ff_ffff;

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum LayerEdit {
    Rename {
        name: String,
    },
    SetMuted {
        muted: bool,
    },
    SetSolo {
        solo: bool,
    },
    SetHeight {
        height: i64,
    },
    #[serde(deserialize_with = "empty_edit")]
    ResetHeight,
    /// The patch target must belong to the same selection.
    SetHeights {
        #[serde(deserialize_with = "named_list")]
        updates: Vec<LayerHeightUpdate>,
    },
    ResetHeights {
        layers: Vec<String>,
    },
    /// Target a root group or a nested PolyObject placement.
    SetDefaultHeight {
        index: i64,
    },
    /// Both Pattern commands target the owning Pattern Layer Group.
    SetPatternCells {
        #[serde(deserialize_with = "named_list")]
        updates: Vec<super::patterns::PatternCellUpdate>,
    },
    SetPatternBeatsLength {
        length: i64,
    },
    SetColor {
        color: i64,
    },
    #[serde(deserialize_with = "empty_edit")]
    ApplyColorToAllClips,
    /// Put a detached copy of a library instrument on a Track, replacing
    /// any instrument it has. `xml` is standalone instrument XML.
    SetInstrument {
        xml: String,
    },
    /// Give a Track a new instrument, replacing any it has.
    NewInstrument {
        instrument: TrackInstrumentKind,
    },
    #[serde(deserialize_with = "empty_edit")]
    ClearInstrument,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackInstrumentKind {
    #[serde(rename = "generic")]
    Generic,
    #[serde(rename = "python")]
    Python,
    #[serde(rename = "javascript")]
    JavaScript,
    #[serde(rename = "blueX7")]
    BlueX7,
    #[serde(rename = "blueSynthBuilder")]
    BlueSynthBuilder,
}

fn empty_edit<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {}
    let Fields {} = named(d)?;
    Ok(())
}

impl LayerEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Rename { .. } => "Rename Layer",
            Self::SetMuted { muted: true } => "Mute Layer",
            Self::SetMuted { muted: false } => "Unmute Layer",
            Self::SetSolo { solo: true } => "Solo Layer",
            Self::SetSolo { solo: false } => "Unsolo Layer",
            Self::SetHeight { .. } => "Set Layer Height",
            Self::ResetHeight => "Reset Layer Height",
            Self::SetHeights { .. } => "Set Layer Heights",
            Self::ResetHeights { .. } => "Reset Layer Heights",
            Self::SetDefaultHeight { .. } => "Change Default Layer Height",
            Self::SetPatternCells { .. } => "Edit Pattern Cells",
            Self::SetPatternBeatsLength { .. } => "Set Pattern Step Length",
            Self::SetColor { .. } => "Set Layer Color",
            Self::ApplyColorToAllClips => "Apply Layer Color to All Clips",
            Self::SetInstrument { .. } => "Assign Track Instrument",
            Self::NewInstrument { .. } => "New Track Instrument",
            Self::ClearInstrument => "Remove Track Instrument",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LayerPatch {
    pub document: String,
    pub revision: u32,
    pub target: String,
    pub op: LayerEdit,
}

named_patch! { LayerPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: LayerEdit,
} }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerMuteSoloAuthority {
    Event,
    Audio,
    UnlinkedAudio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreLayerTarget {
    pub id: String,
    pub name: String,
    /// Group and row slots, with a placement slot and row slot for each nested level.
    /// Only the ID survives structural edits.
    pub path: Vec<usize>,
    pub height: u64,
    /// Absent for fixed-height pattern rows.
    pub default_height: Option<u64>,
    pub background_color: i32,
    pub muted: bool,
    pub solo: bool,
    pub mute_solo_authority: LayerMuteSoloAuthority,
}

pub(super) struct LayerControls<'a> {
    pub name: &'a str,
    pub height: u64,
    pub default_height: Option<u64>,
    pub background_color: i32,
    pub authored_flags: (bool, bool),
    pub effective_flags: (bool, bool),
    pub authority: LayerMuteSoloAuthority,
}

impl Score {
    pub(super) fn layer_controls<'a>(
        &self,
        node: ScoreNodeKind<'a>,
        path: &[usize],
        mixer: &Mixer,
    ) -> Option<LayerControls<'a>> {
        let (name, color, authored_flags, track, height, default_height) = match node {
            ScoreNodeKind::Layer(layer) => {
                let track = layer.id.as_deref();
                let is_track = track.is_some();
                let default_height = self
                    .layer_default_height_index(path)
                    .map(|index| preset_height(default_index(index, is_track)) as u64);
                (
                    layer.name.as_str(),
                    layer.background_color,
                    (layer.muted, layer.solo),
                    track,
                    effective_height(layer.height_index, layer.custom_height, is_track) as u64,
                    default_height,
                )
            }
            ScoreNodeKind::Pattern(row) => (
                row.name.as_str(),
                row.color,
                (row.muted, row.solo),
                None,
                MIN_HEIGHT as u64,
                None,
            ),
            _ => return None,
        };
        use LayerMuteSoloAuthority::{Audio, Event, UnlinkedAudio};
        let (authority, effective_flags) = match track {
            Some(id) if self.track_flags_use_mixer(mixer.enabled) => {
                match mixer.track_header_channel(id) {
                    Some(channel) => (Audio, (channel.muted, channel.solo)),
                    None => (UnlinkedAudio, (false, false)),
                }
            }
            _ => (Event, authored_flags),
        };
        Some(LayerControls {
            name,
            height,
            default_height,
            background_color: opaque_color(color),
            authored_flags,
            effective_flags,
            authority,
        })
    }
}

impl ProjectDocument {
    pub fn layer_patch(&self, target: String, op: LayerEdit) -> LayerPatch {
        LayerPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    /// Reconcile a focused Track against the current document and ownership.
    pub fn midi_track_details(&self, key: &LayerKey) -> Option<(&str, bool)> {
        let node = target_key(&self.document, key.to_opaque_id().strip_prefix("layer:")?)?;
        let path = self.identities.score_path(node, Kind::Layer)?;
        let [group, row] = path.as_slice() else {
            return None;
        };
        let super::Group::Tracks { layers, .. } = self.project()?.score.groups.get(*group)? else {
            return None;
        };
        let track = layers.get(*row)?;
        Some((
            &track.name,
            track
                .instrument
                .as_ref()
                .is_some_and(|voice| voice.enabled()),
        ))
    }

    /// Resolve a focused Track to its durable ID when it has an enabled playable instrument.
    pub fn track_input_id(&self, key: &LayerKey) -> Option<&str> {
        let node = target_key(&self.document, key.to_opaque_id().strip_prefix("layer:")?)?;
        let path = self.identities.score_path(node, Kind::Layer)?;
        let [group, row] = path.as_slice() else {
            return None;
        };
        let super::Group::Tracks { layers, .. } = self.project()?.score.groups.get(*group)? else {
            return None;
        };
        let track = layers.get(*row)?;
        let playable = track.instrument.as_ref().is_some_and(|voice| {
            voice.enabled() && (voice.blue_x7.is_some() || !voice.text.is_empty())
        });
        playable
            .then(|| track.id.as_deref().filter(|id| !id.is_empty()))
            .flatten()
    }

    pub fn score_layer_targets(&self) -> Vec<ScoreLayerTarget> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let mut targets = vec![];
        let document = Arc::from(self.document.as_str());
        let _: ControlFlow<()> = project.score.visit_keyed_nodes(&self.identities, |node| {
            if let Some(path) = self.identities.score_path(node.key, Kind::Layer)
                && let Some(controls) =
                    project
                        .score
                        .layer_controls(node.node.0, &path, &project.mixer)
            {
                let (muted, solo) = controls.effective_flags;
                targets.push(ScoreLayerTarget {
                    id: LayerKey::new(&document, node.key).to_opaque_id(),
                    name: controls.name.into(),
                    path,
                    height: controls.height,
                    default_height: controls.default_height,
                    background_color: controls.background_color,
                    muted,
                    solo,
                    mute_solo_authority: controls.authority,
                });
            }
            ControlFlow::Continue(())
        });
        targets
    }

    pub(in crate::project) fn layer_uses_audio_gates(&self, target: &str) -> bool {
        let Some(project) = self.project() else {
            return false;
        };
        let Some(path) = target
            .strip_prefix("layer:")
            .and_then(|id| target_key(&self.document, id))
            .and_then(|key| self.identities.score_path(key, Kind::Layer))
        else {
            return false;
        };
        project
            .score
            .node(&path)
            .and_then(|node| project.score.layer_controls(node.0, &path, &project.mixer))
            .is_some_and(|controls| controls.authority == LayerMuteSoloAuthority::Audio)
    }

    pub(in crate::project) fn swap_layer(
        &mut self,
        target: &str,
        action: &mut LayerAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        match action {
            LayerAction::Edit(
                LayerEdit::SetPatternCells { .. } | LayerEdit::SetPatternBeatsLength { .. },
            )
            | LayerAction::Restore(LayerValue::PatternCells(_)) => {
                return super::patterns::swap_pattern(
                    &mut project.score,
                    &self.identities,
                    &self.document,
                    target,
                    action,
                );
            }
            LayerAction::Edit(LayerEdit::SetDefaultHeight { .. })
            | LayerAction::Restore(LayerValue::DefaultHeight(_)) => {
                return heights::swap_default(
                    &mut project.score,
                    &self.identities,
                    &self.document,
                    target,
                    action,
                );
            }
            LayerAction::Edit(LayerEdit::SetHeights { .. } | LayerEdit::ResetHeights { .. })
            | LayerAction::Restore(LayerValue::Heights(_)) => {
                return heights::swap_batch(
                    &mut project.score,
                    &self.identities,
                    &self.document,
                    target,
                    action,
                );
            }
            _ => {}
        }
        let key = target
            .strip_prefix("layer:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidLayerTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Layer)
            .ok_or(EditError::MissingLayerTarget)?;
        if matches!(
            action,
            LayerAction::Edit(
                LayerEdit::SetInstrument { .. }
                    | LayerEdit::NewInstrument { .. }
                    | LayerEdit::ClearInstrument
            ) | LayerAction::Restore(LayerValue::Instrument(_))
        ) {
            return swap_instrument(project, &mut self.identities, key, &path, action);
        }
        if matches!(
            action,
            LayerAction::Edit(LayerEdit::ApplyColorToAllClips)
                | LayerAction::Restore(LayerValue::ItemColors(_))
        ) {
            return swap_item_colors(&mut project.score, &path, action);
        }
        let use_mixer = project.score.track_flags_use_mixer(project.mixer.enabled);
        let default = project.score.layer_default_height_index(&path);
        let mut layer = LayerFields::from_node(project.score.node_mut(&path))?;
        let track = layer.track;
        let source_slot = track.and_then(|id| project.mixer.source_slot(id));
        let value = match action {
            LayerAction::Edit(edit) => {
                let value = layer.prepare(edit, default, source_slot.is_some())?;
                if let (
                    Some(slot),
                    Some(LayerValue::Name {
                        channel: Some(name),
                        ..
                    }),
                ) = (source_slot, &value)
                    && project.assignment.iter().any(|assignment| {
                        project.mixer.source_rename_changes_assignment_route(
                            slot,
                            name,
                            &assignment.id,
                        )
                    })
                {
                    return Err(EditError::LayerNameChangesMixerRoute);
                }
                value
            }
            LayerAction::Restore(value) => Some(value.clone()),
        };
        let Some(value) = value else {
            return Ok(None);
        };
        let channel = match &value {
            LayerValue::Name { .. } => source_slot.map(|slot| &mut project.mixer.sources[slot]),
            LayerValue::Muted(_) | LayerValue::Solo(_) if use_mixer => {
                track.and_then(|id| project.mixer.track_header_channel_mut(id))
            }
            _ => None,
        };
        let Some(inverse) = layer.swap(value, use_mixer, channel)? else {
            return Ok(None);
        };
        *action = LayerAction::Restore(inverse);
        Ok(Some(ChangeKind::Layer))
    }
}

// Use the identity walk's immediate slots (placements then audio). The
// owning layer key and linear history guard the slots during replay.
fn swap_item_colors(
    score: &mut Score,
    path: &[usize],
    action: &mut LayerAction,
) -> Result<Option<ChangeKind>, EditError> {
    let (color, objects, audio) = match score.node_mut(path) {
        Some(ScoreNodeMut::Layer(layer)) => (
            layer.background_color,
            layer.objects.as_mut_slice(),
            layer.audio.as_mut_slice(),
        ),
        Some(ScoreNodeMut::Pattern(row)) => (
            row.color,
            std::slice::from_mut(&mut row.object),
            &mut [][..],
        ),
        _ => return Err(EditError::MissingLayerTarget),
    };
    let mut changes = match action {
        LayerAction::Edit(_) => {
            let color = opaque_color(color);
            let mut changes = Vec::new();
            for (slot, object) in objects.iter().enumerate() {
                if opaque_color(i64::from(object.basic.background_color)) != color {
                    // Only the wrapper's own color is editable here. Its
                    // saved original is private until Unfreeze.
                    if !matches!(object.content, super::Content::Frozen { .. }) {
                        super::object_properties::properties_kind(object)?;
                    }
                    changes.push((slot, color));
                }
            }
            for (slot, (_, clip)) in audio.iter().enumerate() {
                if opaque_color(i64::from(clip.color())) != color {
                    changes.push((objects.len() + slot, color));
                }
            }
            changes
        }
        LayerAction::Restore(LayerValue::ItemColors(changes)) => {
            if changes
                .iter()
                .any(|(slot, _)| *slot >= objects.len() + audio.len())
            {
                return Err(EditError::HistoryStateMismatch);
            }
            std::mem::take(changes)
        }
        _ => unreachable!("only color changes reach this swap"),
    };
    if changes.is_empty() {
        return Ok(None);
    }
    for (slot, color) in &mut changes {
        *color = if let Some(object) = objects.get_mut(*slot) {
            object.swap_clip_color(*color)
        } else {
            audio[*slot - objects.len()].1.swap_clip_color(*color)
        };
    }
    *action = LayerAction::Restore(LayerValue::ItemColors(changes));
    Ok(Some(ChangeKind::Layer))
}

fn swap_instrument(
    project: &mut BlueData,
    index: &mut IdentityIndex,
    key: NodeId,
    path: &[usize],
    action: &mut LayerAction,
) -> Result<Option<ChangeKind>, EditError> {
    let Some(ScoreNodeMut::Layer(row)) = project.score.node_mut(path) else {
        return Err(EditError::InvalidLayerTarget);
    };
    // Only Track rows have an identity, and only they hold an instrument.
    let track = row.id.clone().ok_or(EditError::InvalidLayerTarget)?;
    let present = row.instrument.is_some();
    let checked = matches!(action, LayerAction::Edit(_));
    let replacement = match action {
        LayerAction::Restore(LayerValue::Instrument(value)) => (**value).clone(),
        LayerAction::Edit(edit) => {
            let instrument = match edit {
                LayerEdit::SetInstrument { xml } => {
                    Some(track_instrument_copy(project, xml, &track)?)
                }
                LayerEdit::NewInstrument { instrument } => {
                    Some(new_track_instrument(project, *instrument, &track)?)
                }
                LayerEdit::ClearInstrument if !present => return Ok(None),
                LayerEdit::ClearInstrument => None,
                _ => unreachable!("only instrument edits reach this swap"),
            };
            // Code elsewhere may call a UDO that leaves with the old instrument.
            if present {
                let none = OpcodeList::default();
                let incoming = instrument
                    .as_ref()
                    .filter(|i| i.enabled())
                    .map_or(&none, |i| &i.opcodes);
                guard_removed_track_opcodes(
                    project,
                    &HashSet::from([track.as_str()]),
                    incoming,
                    &HashSet::new(),
                )?;
            }
            let count = instrument.as_ref().map_or(0, |i| i.opcodes.len());
            TrackSlot {
                instrument: instrument.map(Box::new),
                opcode_keys: index
                    .allocate(|next| (0..count).map(|_| allocate_id(next)).collect())?,
                mark: Some(index.allocate(allocate_id)?),
            }
        }
        LayerAction::Restore(_) => unreachable!("only instrument values reach this swap"),
    };
    let previous = replace_instrument(project, index, key, path, replacement)?;
    if checked && project.checked_save_xml().is_err() {
        replace_instrument(project, index, key, path, previous)?;
        return Err(EditError::TrackInstrumentXmlLimit);
    }
    *action = LayerAction::Restore(LayerValue::Instrument(Box::new(previous)));
    index.debug_validate(project);
    Ok(Some(ChangeKind::Layer))
}

fn replace_instrument(
    project: &mut BlueData,
    index: &mut IdentityIndex,
    key: NodeId,
    path: &[usize],
    next: TrackSlot,
) -> Result<TrackSlot, EditError> {
    let Some(ScoreNodeMut::Layer(row)) = project.score.node_mut(path) else {
        return Err(EditError::MissingLayerTarget);
    };
    Ok(TrackSlot {
        instrument: std::mem::replace(&mut row.instrument, next.instrument),
        opcode_keys: std::mem::replace(index.assignment_opcodes_mut(key), next.opcode_keys),
        mark: index.set_track_instrument_mark(key, next.mark),
    })
}

/// A Track's instrument with the keys that leave and return with it. The mark
/// tells a running pass one instrument of a Track from the next.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct TrackSlot {
    instrument: Option<Box<GenericInstrument>>,
    opcode_keys: Vec<NodeId>,
    mark: Option<NodeId>,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum LayerAction {
    Edit(LayerEdit),
    Restore(LayerValue),
}

/// Authored values can differ from the control values shown to the user.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum LayerValue {
    Name {
        layer: String,
        channel: Option<String>,
    },
    Muted(bool),
    Solo(bool),
    Height(i64, Option<i64>),
    Heights(Vec<heights::StoredHeight>),
    DefaultHeight(i64),
    Color(i64),
    PatternCells(Vec<super::patterns::CellSwap>),
    ItemColors(Vec<(usize, i32)>),
    Instrument(Box<TrackSlot>),
}

struct LayerFields<'a> {
    name: &'a mut String,
    muted: &'a mut bool,
    solo: &'a mut bool,
    color: &'a mut i64,
    height: Option<(&'a mut i64, &'a mut Option<i64>)>,
    track: Option<&'a str>,
}

impl<'a> LayerFields<'a> {
    fn from_node(node: Option<ScoreNodeMut<'a>>) -> Result<Self, EditError> {
        match node {
            Some(ScoreNodeMut::Layer(row)) => Ok(Self {
                name: &mut row.name,
                muted: &mut row.muted,
                solo: &mut row.solo,
                color: &mut row.background_color,
                height: Some((&mut row.height_index, &mut row.custom_height)),
                track: row.id.as_deref(),
            }),
            Some(ScoreNodeMut::Pattern(row)) => Ok(Self {
                name: &mut row.name,
                muted: &mut row.muted,
                solo: &mut row.solo,
                color: &mut row.color,
                height: None,
                track: None,
            }),
            _ => Err(EditError::MissingLayerTarget),
        }
    }

    fn prepare(
        &self,
        edit: &LayerEdit,
        default: Option<i64>,
        linked: bool,
    ) -> Result<Option<LayerValue>, EditError> {
        let is_track = self.track.is_some();
        let value = match edit {
            LayerEdit::Rename { name } => {
                if !valid_text(name) || name.trim().is_empty() {
                    return Err(EditError::InvalidLayerName);
                }
                let name = name.trim();
                if name == self.name {
                    return Ok(None);
                }
                LayerValue::Name {
                    layer: name.into(),
                    channel: linked.then(|| Channel::canonical_name(name).into()),
                }
            }
            LayerEdit::SetMuted { muted } => LayerValue::Muted(*muted),
            LayerEdit::SetSolo { solo } => LayerValue::Solo(*solo),
            LayerEdit::SetHeight { .. } | LayerEdit::ResetHeight => {
                let (index, custom) = self.height.as_ref().ok_or(EditError::FixedLayerHeight)?;
                let height = match edit {
                    LayerEdit::SetHeight { height }
                        if (MIN_HEIGHT..=MAX_HEIGHT).contains(height) =>
                    {
                        *height
                    }
                    LayerEdit::SetHeight { .. } => return Err(EditError::InvalidLayerHeight),
                    _ => preset_height(default_index(default.unwrap_or(0), is_track)),
                };
                if effective_height(**index, **custom, is_track) == height {
                    return Ok(None);
                }
                let index = ((height + MIN_HEIGHT / 2) / MIN_HEIGHT - 1)
                    .clamp(0, max_height_index(is_track));
                LayerValue::Height(index, (preset_height(index) != height).then_some(height))
            }
            LayerEdit::SetColor { color } => {
                if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(color) {
                    return Err(EditError::InvalidLayerColor);
                }
                let color = i64::from(opaque_color(*color));
                if *self.color == color {
                    return Ok(None);
                }
                LayerValue::Color(color)
            }
            LayerEdit::SetHeights { .. }
            | LayerEdit::ResetHeights { .. }
            | LayerEdit::SetDefaultHeight { .. }
            | LayerEdit::SetPatternCells { .. }
            | LayerEdit::SetPatternBeatsLength { .. }
            | LayerEdit::ApplyColorToAllClips
            | LayerEdit::SetInstrument { .. }
            | LayerEdit::NewInstrument { .. }
            | LayerEdit::ClearInstrument => return Err(EditError::InvalidLayerTarget),
        };
        Ok(Some(value))
    }

    fn swap(
        &mut self,
        value: LayerValue,
        use_mixer: bool,
        channel: Option<&mut Channel>,
    ) -> Result<Option<LayerValue>, EditError> {
        let use_mixer = use_mixer && self.track.is_some();
        Ok(match value {
            LayerValue::Name {
                layer,
                channel: name,
            } => {
                let channel = match name {
                    Some(name) => {
                        let channel = channel.ok_or(EditError::UnlinkedTrackChannel)?;
                        Some(std::mem::replace(&mut channel.name, name))
                    }
                    None => None,
                };
                let layer = std::mem::replace(self.name, layer);
                Some(LayerValue::Name { layer, channel })
            }
            LayerValue::Muted(value) => {
                let field = if use_mixer {
                    &mut channel.ok_or(EditError::UnlinkedTrackChannel)?.muted
                } else {
                    &mut *self.muted
                };
                replace_if_changed(field, value).map(LayerValue::Muted)
            }
            LayerValue::Solo(value) => {
                let field = if use_mixer {
                    &mut channel.ok_or(EditError::UnlinkedTrackChannel)?.solo
                } else {
                    &mut *self.solo
                };
                replace_if_changed(field, value).map(LayerValue::Solo)
            }
            LayerValue::Height(index, custom) => {
                let (current_index, current_custom) =
                    self.height.as_mut().ok_or(EditError::FixedLayerHeight)?;
                Some(LayerValue::Height(
                    std::mem::replace(*current_index, index),
                    std::mem::replace(*current_custom, custom),
                ))
            }
            LayerValue::Color(value) => {
                Some(LayerValue::Color(std::mem::replace(self.color, value)))
            }
            LayerValue::Heights(_)
            | LayerValue::DefaultHeight(_)
            | LayerValue::PatternCells(_)
            | LayerValue::ItemColors(_)
            | LayerValue::Instrument(_) => {
                return Err(EditError::InvalidLayerTarget);
            }
        })
    }
}

fn replace_if_changed<T: PartialEq>(field: &mut T, value: T) -> Option<T> {
    (*field != value).then(|| std::mem::replace(field, value))
}

fn max_height_index(track: bool) -> i64 {
    if track { 9 } else { 8 }
}

fn default_index(index: i64, track: bool) -> i64 {
    if index <= max_height_index(track) {
        index
    } else {
        0
    }
}

fn preset_height(index: i64) -> i64 {
    (index + 1) * MIN_HEIGHT
}

fn effective_height(index: i64, custom: Option<i64>, track: bool) -> i64 {
    let index = if track {
        index.min(max_height_index(true))
    } else {
        index
    };
    custom.unwrap_or_else(|| preset_height(index))
}

pub(super) fn opaque_color(value: i64) -> i32 {
    (value | !RGB_MASK) as i32
}
