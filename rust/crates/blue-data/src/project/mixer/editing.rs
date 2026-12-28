//! Read projections and reversible edits for the authored mixer.
mod paste;

use super::{
    DEFAULT_PAN_LAW_DB, Effect, EffectEdit, EffectSnapshot, EffectTransfer, Entry,
    LEGACY_METER_PROFILE, LISTS, MASTER, METER_PROFILES, MixerChannelSlot, MixerSend, PAN_LAWS_DB,
    SendTransfer, UNLINKED_ASSOCIATION, automation::PARAMETERS, gates, valid_text,
};
use super::{
    routing::{MixerOutputChoice, MixerRoutingIssue, RouteKey, RoutingGraph},
    routing_editing::RoutingAction,
    send_editing::SendAction,
};
use crate::project::{
    BsbReplacementKey, ChangeKind, EditError, ProjectDocument, ProjectOpcodeState,
    ProjectOperation,
    editing::{
        document_id,
        identity::{MixerEntryLocation, NodeId, allocate_id},
        target_key,
    },
    opcode::{EFFECT_OPCODE_PREFIX, OpcodeOwner},
    operation::{named, named_list, named_patch},
    properties::channel_count,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::HashSet, mem};

enum EffectPosition<'a> {
    Before(&'a str),
    After(&'a str),
}

pub(in crate::project) const CHANNEL_PREFIX: &str = "mixer-channel:";
pub(in crate::project) const ENTRY_PREFIX: &str = "mixer-entry:";
pub(in crate::project) const LEVEL_INDEX: usize = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MixerChannelKind {
    Source,
    Submix,
    Master,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MixerEntryKind {
    Effect,
    Send,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum MixerTap {
    Pre,
    Post,
}

// A tap is a wire string, never an externally tagged enum object.
impl TryFrom<String> for MixerTap {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "pre" => Ok(Self::Pre),
            "post" => Ok(Self::Post),
            _ => Err("Expected a pre or post fader tap"),
        }
    }
}

impl MixerTap {
    pub(in crate::project) const ALL: [Self; 2] = [Self::Pre, Self::Post];

    pub(in crate::project) fn slot(self) -> usize {
        match self {
            Self::Pre => 0,
            Self::Post => 1,
        }
    }
}

/// The authored stereo mode. A mono source can use position regardless of this setting.
#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum MixerPanMode {
    Balance,
    StereoPan,
    DualPan,
}

impl MixerPanMode {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "balance" => Some(Self::Balance),
            "stereoPan" => Some(Self::StereoPan),
            "dualPan" => Some(Self::DualPan),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Balance => "balance",
            Self::StereoPan => "stereoPan",
            Self::DualPan => "dualPan",
        }
    }
}

impl TryFrom<String> for MixerPanMode {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::from_name(&value).ok_or("Expected a balance, stereoPan or dualPan mode")
    }
}

/// One of the four stored mixer pan parameters.
#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum MixerPanControl {
    Position,
    Width,
    Left,
    Right,
}

impl MixerPanControl {
    const ALL: [Self; 4] = [Self::Position, Self::Width, Self::Left, Self::Right];

    pub(super) fn parameter_index(self) -> usize {
        match self {
            Self::Position => 1,
            Self::Width => 2,
            Self::Left => 3,
            Self::Right => 4,
        }
    }
}

impl TryFrom<String> for MixerPanControl {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "position" => Ok(Self::Position),
            "width" => Ok(Self::Width),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            _ => Err("Expected a position, width, left or right pan control"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerSnapshot {
    pub enabled: bool,
    pub meters_enabled: bool,
    pub meter_profile: String,
    /// Realtime output lanes, including when metering or the mixer is disabled.
    pub output_channels: Option<u32>,
    pub extra_render_time: f64,
    pub panning_enabled: bool,
    pub pan_law_db: f64,
    pub pan_off_center_boost: bool,
    pub channels: Vec<MixerChannel>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerChannel {
    /// Opaque identity valid in the originating loaded document.
    pub id: String,
    pub kind: MixerChannelKind,
    pub group: String,
    /// First source row of this track list. Equal display names do not merge lists.
    pub track_group_start: Option<usize>,
    /// Uniquely resolved linked group association for rename, when available.
    pub group_association: Option<String>,
    pub name: String,
    pub association: String,
    /// The authored destination, even when its bus no longer exists.
    pub output: String,
    /// The current destination's stable key, when it resolves.
    pub output_target: Option<String>,
    /// The current route's diagnostic, if any.
    pub output_issue: Option<MixerRoutingIssue>,
    /// Display-ordered Subchannels followed by Master. Master has no choices.
    pub output_choices: Vec<MixerOutputChoice>,
    pub muted: bool,
    pub solo: bool,
    pub solo_available: bool,
    pub solo_effective: bool,
    pub output_included: bool,
    pub output_excluded_by_solo: bool,
    pub has_included_send: bool,
    pub has_audible_route: bool,
    pub reaches_audible_output: bool,
    pub level: f64,
    /// Whether the Volume parameter is owned by automation.
    pub level_automated: bool,
    pub pan_mode: MixerPanMode,
    pub pan: f64,
    pub pan_width: f64,
    pub dual_pan_left: f64,
    pub dual_pan_right: f64,
    /// Automation ownership in position, width, left, right order.
    pub pan_automated: [bool; 4],
    pub pre: Vec<MixerEntry>,
    pub post: Vec<MixerEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MixerEntry {
    /// Opaque identity valid in the originating loaded document.
    pub id: String,
    /// The effect's name or the send's authored destination.
    pub name: String,
    pub kind: MixerEntryKind,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send: Option<MixerSend>,
}

/// One detached, document-scoped member of an ordered Mixer paste.
#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum MixerEntryTransfer {
    Effect { effect: EffectTransfer },
    Send { send: SendTransfer },
}

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum MixerEdit {
    AddSubchannel {},
    RenameSubchannel {
        target: String,
        name: String,
    },
    RemoveSubchannel {
        target: String,
    },
    /// Route a source or Subchannel to a Subchannel or Master, addressed by strip ID.
    SetOutput {
        target: String,
        destination: String,
    },
    SetEnabled {
        enabled: bool,
    },
    SetMetersEnabled {
        enabled: bool,
    },
    SetMeterProfile {
        profile: String,
    },
    SetExtraRenderTime {
        beats: f64,
    },
    RenameGroup {
        association: String,
        name: String,
    },
    SetChannelGates {
        target: String,
        #[serde(
            default,
            deserialize_with = "optional_gate",
            skip_serializing_if = "Option::is_none"
        )]
        muted: Option<bool>,
        #[serde(
            default,
            deserialize_with = "optional_gate",
            skip_serializing_if = "Option::is_none"
        )]
        solo: Option<bool>,
    },
    SetChannelLevel {
        target: String,
        level: f64,
    },
    SetPanningEnabled {
        enabled: bool,
    },
    SetPanLaw {
        db: f64,
    },
    SetPanBoost {
        enabled: bool,
    },
    SetPanMode {
        target: String,
        mode: MixerPanMode,
    },
    SetPanValue {
        target: String,
        control: MixerPanControl,
        value: f64,
    },
    SetEntryEnabled {
        target: String,
        enabled: bool,
    },
    MoveEntry {
        target: String,
        tap: MixerTap,
        /// Insertion slot in the destination chain before removal.
        index: usize,
    },
    MoveEntryTo {
        target: String,
        channel: String,
        tap: MixerTap,
        /// Insertion slot in the destination chain before removal.
        index: usize,
    },
    RemoveEntry {
        target: String,
    },
    EditEffect {
        target: String,
        edits: Vec<EffectEdit>,
    },
    AddEffect {
        channel: String,
        tap: MixerTap,
        edits: Vec<EffectEdit>,
    },
    DuplicateEffect {
        target: String,
    },
    PasteEffect {
        channel: String,
        tap: MixerTap,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        effect: EffectTransfer,
    },
    PasteEffectBefore {
        channel: String,
        tap: MixerTap,
        before: String,
        effect: EffectTransfer,
    },
    /// Paste in payload order after an existing row, or append without an anchor.
    PasteChainEntries {
        channel: String,
        tap: MixerTap,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        #[serde(deserialize_with = "named_list")]
        entries: Vec<MixerEntryTransfer>,
    },
    AddSend {
        channel: String,
        tap: MixerTap,
        destination: String,
    },
    MoveSend {
        target: String,
        channel: String,
        tap: MixerTap,
    },
    SetSendDestination {
        target: String,
        destination: String,
    },
    SetSendAmount {
        target: String,
        amount: f64,
    },
    DuplicateSend {
        target: String,
    },
    PasteSend {
        channel: String,
        tap: MixerTap,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        send: SendTransfer,
    },
}

// An omitted field leaves the gate unchanged. A supplied field must be a boolean.
fn optional_gate<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(d).map(Some)
}

impl MixerEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AddSubchannel {} => "Add Subchannel",
            Self::RenameSubchannel { .. } => "Rename Subchannel",
            Self::RemoveSubchannel { .. } => "Remove Subchannel",
            Self::SetOutput { .. } => "Set Channel Output",
            Self::SetEnabled { enabled: true } => "Enable Mixer",
            Self::SetEnabled { enabled: false } => "Disable Mixer",
            Self::SetMetersEnabled { enabled: true } => "Enable Mixer Meters",
            Self::SetMetersEnabled { enabled: false } => "Disable Mixer Meters",
            Self::SetMeterProfile { .. } => "Set Mixer Meter Profile",
            Self::SetExtraRenderTime { .. } => "Set Extra Render Time",
            Self::RenameGroup { .. } => "Rename Channel List Group",
            Self::SetChannelGates {
                muted: Some(true),
                solo: None,
                ..
            } => "Mute Channel",
            Self::SetChannelGates {
                muted: Some(false),
                solo: None,
                ..
            } => "Unmute Channel",
            Self::SetChannelGates {
                muted: None,
                solo: Some(true),
                ..
            } => "Solo Channel",
            Self::SetChannelGates {
                muted: None,
                solo: Some(false),
                ..
            } => "Unsolo Channel",
            Self::SetChannelGates { .. } => "Update Mixer Channel",
            Self::SetChannelLevel { .. } => "Set Channel Level",
            Self::SetPanningEnabled { enabled: true } => "Enable Mixer Panning",
            Self::SetPanningEnabled { enabled: false } => "Disable Mixer Panning",
            Self::SetPanLaw { .. } => "Set Mixer Pan Law",
            Self::SetPanBoost { enabled: true } => "Enable Off-center Pan Boost",
            Self::SetPanBoost { enabled: false } => "Disable Off-center Pan Boost",
            Self::SetPanMode { .. } => "Set Channel Pan Mode",
            Self::SetPanValue { control, .. } => match control {
                MixerPanControl::Position => "Set Channel Pan Position",
                MixerPanControl::Width => "Set Channel Pan Width",
                MixerPanControl::Left => "Set Channel Left Pan",
                MixerPanControl::Right => "Set Channel Right Pan",
            },
            Self::SetEntryEnabled { enabled: true, .. } => "Enable Mixer Entry",
            Self::SetEntryEnabled { enabled: false, .. } => "Bypass Mixer Entry",
            Self::MoveEntry { .. } | Self::MoveEntryTo { .. } => "Move Mixer Chain Entry",
            Self::RemoveEntry { .. } => "Remove Mixer Chain Entry",
            Self::EditEffect { .. } => "Edit Project Effect",
            Self::AddEffect { .. } => "Add Project Effect",
            Self::DuplicateEffect { .. } => "Duplicate Project Effect",
            Self::PasteEffect { .. } | Self::PasteEffectBefore { .. } => "Paste Project Effect",
            Self::PasteChainEntries { .. } => "Paste Mixer Entries",
            Self::AddSend { .. } => "Add Send",
            Self::MoveSend { .. } => "Move Send",
            Self::SetSendDestination { .. } => "Set Send Destination",
            Self::SetSendAmount { .. } => "Set Send Amount",
            Self::DuplicateSend { .. } => "Duplicate Send",
            Self::PasteSend { .. } => "Paste Send",
        }
    }
}

#[derive(Retained, Clone, Debug, Serialize)]
pub struct MixerPatch {
    pub document: String,
    pub revision: u32,
    pub op: MixerEdit,
}

named_patch! { MixerPatch {
    #[serde(deserialize_with = "named")]
    op: MixerEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum MixerAction {
    Edit(MixerEdit),
    Paste(paste::PasteHistory),
    Routing(RoutingAction),
    Send(SendAction),
    RestoreEnabled(bool),
    RestoreMetersEnabled(bool),
    RestoreMeterProfile(String),
    RestoreExtraRenderTime(f64),
    RestoreGroupNames {
        association: String,
        mixer_name: String,
        score_name: String,
    },
    RestoreChannelGates {
        key: NodeId,
        muted: Option<bool>,
        solo: Option<bool>,
    },
    RestoreChannelLevel {
        key: NodeId,
        level: f64,
        fixed: f64,
    },
    RestorePanningEnabled(bool),
    RestorePanLaw(f64),
    RestorePanBoost(bool),
    RestorePanMode {
        key: NodeId,
        mode: MixerPanMode,
    },
    RestorePanValue {
        key: NodeId,
        control: MixerPanControl,
        value: f64,
        fixed: f64,
    },
    SwapEffect {
        key: NodeId,
        effect: Box<Effect>,
        opcode_keys: Option<Vec<NodeId>>,
    },
    RestoreEntryEnabled {
        target: String,
        enabled: bool,
    },
    Move {
        key: NodeId,
        /// Destination slot after removal from the source.
        location: MixerEntryLocation,
    },
    Restore {
        key: NodeId,
        location: MixerEntryLocation,
        entry: Box<Entry>,
        opcode_keys: Vec<NodeId>,
    },
    Detach {
        key: NodeId,
    },
}

impl super::Channel {
    fn pan_mode(&self) -> MixerPanMode {
        MixerPanMode::from_name(&self.mode).expect("channel mode was validated")
    }
}

impl super::Mixer {
    // Match Processing::plan's render order. Check either the send being
    // activated or every enabled send when the mixer itself is switched on.
    fn validate_sends(&self, activating: Option<&Entry>) -> Result<(), EditError> {
        let buses: Vec<_> = self
            .render_subs()
            .into_iter()
            .chain([&self.master])
            .collect();
        for (i, channel) in self.sources.iter().chain(buses.iter().copied()).enumerate() {
            for entry in channel.chains.iter().flatten() {
                let Entry::Send(send) = entry else { continue };
                if !activating.map_or(send.enabled, |candidate| std::ptr::eq(candidate, entry)) {
                    continue;
                }
                let name = if send.target.is_empty() {
                    MASTER
                } else {
                    &send.target
                };
                if buses
                    .iter()
                    .position(|bus| bus.name == name)
                    .is_none_or(|dest| self.sources.len() + dest <= i)
                {
                    return Err(EditError::InvalidMixerSend);
                }
            }
        }
        Ok(())
    }
}

impl ProjectDocument {
    /// Stored realtime meter request dimensions. Absent legacy preferences
    /// are off. Generation options remain independent of this preference.
    pub fn realtime_meter_dimensions(&self) -> Option<(usize, u32)> {
        let project = self.project().filter(|_| !self.load_failed)?;
        let mixer = &project.mixer;
        if !mixer.enabled || !mixer.meters {
            return None;
        }
        Some((
            mixer.sources.len() + mixer.subs.len() + 1,
            channel_count(&project.properties.channels)?,
        ))
    }

    /// Resolve an original authored channel position to its document-local ID.
    pub fn mixer_channel_id_at(
        &self,
        kind: MixerChannelKind,
        index: Option<usize>,
    ) -> Option<String> {
        let mixer = &self.project().filter(|_| !self.load_failed)?.mixer;
        let slot = match (kind, index) {
            (MixerChannelKind::Source, Some(index)) if index < mixer.sources.len() => {
                MixerChannelSlot::Source(index)
            }
            (MixerChannelKind::Submix, Some(index)) if index < mixer.subs.len() => {
                MixerChannelSlot::Submix(index)
            }
            (MixerChannelKind::Master, None) => MixerChannelSlot::Master,
            _ => return None,
        };
        Some(self.mixer_channel_id(self.identities.mixer_channel_key(slot)))
    }

    pub fn mixer_snapshot(&self) -> MixerSnapshot {
        let Some(project) = self.project() else {
            return MixerSnapshot {
                enabled: false,
                meters_enabled: false,
                meter_profile: LEGACY_METER_PROFILE.into(),
                output_channels: None,
                extra_render_time: 0.,
                panning_enabled: false,
                pan_law_db: DEFAULT_PAN_LAW_DB,
                pan_off_center_boost: false,
                channels: vec![],
            };
        };
        let mixer = &project.mixer;
        let indicators = gates::indicators_for_mixer(mixer);
        let graph = RoutingGraph::new(mixer, &self.identities);
        let routes = graph.resolve();
        let mut groups = mixer.groups.iter().peekable();
        let mut group_start = 0;
        let channels = mixer
            .channels()
            .map(|(slot, channel)| {
                let (kind, group, track_group_start, group_association) = match slot {
                    MixerChannelSlot::Source(i) => {
                        while groups.peek().is_some_and(|group| group.end <= i) {
                            group_start = groups.next().unwrap().end;
                        }
                        if let Some(active) = groups.peek() {
                            let association = active
                                .association
                                .as_deref()
                                .filter(|a| !a.is_empty() && *a != UNLINKED_ASSOCIATION)
                                .filter(|a| {
                                    mixer.unique_group_slot(a).is_some()
                                        && project.score.unique_track_group_slot(a).is_some()
                                })
                                .map(str::to_owned);
                            (
                                MixerChannelKind::Source,
                                active.name.as_str(),
                                Some(group_start),
                                association,
                            )
                        } else {
                            (MixerChannelKind::Source, LISTS[0].1, None, None)
                        }
                    }
                    MixerChannelSlot::Submix(_) => {
                        (MixerChannelKind::Submix, LISTS[1].1, None, None)
                    }
                    MixerChannelSlot::Master => (MixerChannelKind::Master, MASTER, None, None),
                };
                let channel_key = self.identities.mixer_channel_key(slot);
                let upstream = routes.upstream_of(channel_key);
                let channel_id = |key| self.mixer_channel_id(key);
                let output_choices = routes.destination_choices(channel_key, &upstream, channel_id);
                let [pre, post] = MixerTap::ALL.map(|tap| {
                    channel.chains[tap.slot()]
                        .iter()
                        .zip(self.identities.mixer_entry_keys(slot, tap))
                        .map(|(entry, &key)| {
                            let (name, kind, enabled, send) = match entry {
                                Entry::Effect(effect) => {
                                    (&effect.name, MixerEntryKind::Effect, effect.enabled, None)
                                }
                                Entry::Send(send) => {
                                    let (destination, issue) = routes.project_route(
                                        RouteKey::Send(key),
                                        &upstream,
                                        channel_id,
                                    );
                                    (
                                        &send.target,
                                        MixerEntryKind::Send,
                                        send.enabled,
                                        Some(MixerSend {
                                            destination,
                                            issue,
                                            amount: send.level,
                                            amount_automated: send.automation.enabled,
                                            parameter_id: send.id.clone(),
                                        }),
                                    )
                                }
                            };
                            MixerEntry {
                                id: self.mixer_entry_id(key),
                                name: name.clone(),
                                kind,
                                enabled,
                                send,
                            }
                        })
                        .collect()
                });
                let indicator = indicators.get(&slot).copied().unwrap_or_default();
                let (output_target, output_issue) =
                    routes.project_route(RouteKey::Output(channel_key), &upstream, channel_id);
                MixerChannel {
                    id: self.mixer_channel_id(channel_key),
                    kind,
                    group: group.to_owned(),
                    track_group_start,
                    group_association,
                    name: channel.name.clone(),
                    association: channel.association.clone(),
                    output: channel.output.clone(),
                    output_target,
                    output_issue,
                    output_choices,
                    muted: channel.muted,
                    solo: channel.solo,
                    solo_available: indicator.solo_available,
                    solo_effective: indicator.solo_effective,
                    output_included: indicator.output_included,
                    output_excluded_by_solo: indicator.output_excluded_by_solo,
                    has_included_send: indicator.has_included_send,
                    has_audible_route: indicator.has_audible_route,
                    reaches_audible_output: indicator.reaches_audible_output,
                    level: channel.values[LEVEL_INDEX],
                    level_automated: channel.automation[LEVEL_INDEX].enabled,
                    pan_mode: channel.pan_mode(),
                    pan: channel.values[MixerPanControl::Position.parameter_index()],
                    pan_width: channel.values[MixerPanControl::Width.parameter_index()],
                    dual_pan_left: channel.values[MixerPanControl::Left.parameter_index()],
                    dual_pan_right: channel.values[MixerPanControl::Right.parameter_index()],
                    pan_automated: MixerPanControl::ALL
                        .map(|control| channel.automation[control.parameter_index()].enabled),
                    pre,
                    post,
                }
            })
            .collect();
        MixerSnapshot {
            enabled: mixer.enabled,
            meters_enabled: mixer.meters,
            meter_profile: mixer.profile.clone(),
            output_channels: channel_count(&project.properties.channels),
            extra_render_time: mixer.extra,
            panning_enabled: mixer.panning,
            pan_law_db: mixer.law,
            pan_off_center_boost: mixer.boost,
            channels,
        }
    }

    /// Replacement keys for one effect's graphic interface, in code-generation order.
    pub fn effect_replacement_keys(
        &self,
        target: &str,
    ) -> Result<Vec<BsbReplacementKey>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, location) = self.resolve_mixer_entry(target)?;
        Ok(effect_at(&project.mixer, location)?
            .interface
            .replacement_keys())
    }

    pub fn effect_snapshot(&self, target: &str) -> Result<EffectSnapshot, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, location) = self.resolve_mixer_entry(target)?;
        effect_at(&project.mixer, location)?.snapshot(project)
    }

    /// Project UDO fields keyed to one mixer effect instance.
    pub fn effect_opcode_state(&self, target: &str) -> Result<ProjectOpcodeState, EditError> {
        let (key, owner) = self.effect_opcode_owner(target)?;
        Ok(self.opcode_state(
            owner.opcodes(),
            self.identities.effect_opcodes(key),
            EFFECT_OPCODE_PREFIX,
        ))
    }

    pub(in crate::project) fn effect_opcode_owner(
        &self,
        target: &str,
    ) -> Result<(NodeId, OpcodeOwner<'_>), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (key, location) = self.resolve_mixer_entry(target)?;
        let effect = effect_at(&project.mixer, location)?;
        Ok((
            key,
            OpcodeOwner::Effect {
                project,
                effect,
                initial: effect,
                location,
            },
        ))
    }

    /// Copy one effect without changing the current revision or history.
    pub fn copy_effect(&self, target: &str) -> Result<EffectTransfer, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, location) = self.resolve_mixer_entry(target)?;
        EffectTransfer::capture(self, project, effect_at(&project.mixer, location)?)
    }

    /// Open the new effect editor in a separate namespace with its own allocation frontier.
    /// The caller submits the completed edits to the originating project only on acceptance.
    pub fn new_effect_draft(
        &self,
        channel: &str,
        tap: MixerTap,
    ) -> Result<(Self, String), EditError> {
        self.new_effect_draft_with_style(channel, tap, true)
    }

    /// Open the new effect editor initialized to the requested UDO declaration style.
    pub fn new_effect_draft_with_style(
        &self,
        channel: &str,
        tap: MixerTap,
        modern: bool,
    ) -> Result<(Self, String), EditError> {
        self.project().ok_or(EditError::NoProject)?;
        let (key, slot) = self.resolve_mixer_channel(channel)?;
        let mut draft = self.clone();
        draft.document = document_id("effect-draft")?;
        draft.identities.detach_allocator();
        draft.history_state = Default::default();
        draft.next_redo = None;
        draft.set_revision(0);
        let edits = if modern {
            vec![]
        } else {
            vec![EffectEdit::Definition {
                name: "New Effect".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: String::new(),
                comments: String::new(),
            }]
        };
        draft.submit(ProjectOperation::Mixer(draft.mixer_patch(
            MixerEdit::AddEffect {
                channel: draft.mixer_channel_id(key),
                tap,
                edits,
            },
        )))?;
        let entry = draft
            .identities
            .mixer_entry_keys(slot, tap)
            .last()
            .expect("adding an effect always appends a new keyed entry");
        let target = draft.mixer_entry_id(*entry);
        Ok((draft, target))
    }

    pub fn copy_effect_widgets(
        &self,
        target: &str,
        widgets: &[String],
    ) -> Result<String, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, location) = self.resolve_mixer_entry(target)?;
        effect_at(&project.mixer, location)?
            .interface
            .root
            .copy_widgets(widgets)
    }

    pub fn mixer_patch(&self, op: MixerEdit) -> MixerPatch {
        MixerPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }

    pub(in crate::project) fn mixer_channel_id(&self, key: NodeId) -> String {
        format!("{CHANNEL_PREFIX}{}", key.score_target_id(&self.document))
    }

    pub(in crate::project) fn mixer_entry_id(&self, key: NodeId) -> String {
        format!("{ENTRY_PREFIX}{}", key.score_target_id(&self.document))
    }

    pub(in crate::project) fn resolve_mixer_channel(
        &self,
        target: &str,
    ) -> Result<(NodeId, MixerChannelSlot), EditError> {
        let key = target
            .strip_prefix(CHANNEL_PREFIX)
            .and_then(|target| target_key(&self.document, target))
            .ok_or(EditError::InvalidMixerChannelTarget)?;
        let slot = self
            .identities
            .mixer_channel_slot(key)
            .ok_or(EditError::MissingMixerChannelTarget)?;
        Ok((key, slot))
    }

    /// Day-to-day callers track an opaque entry ID. Only command handlers
    /// resolve it to a channel and chain slot at the point of use.
    pub(in crate::project) fn resolve_mixer_entry(
        &self,
        target: &str,
    ) -> Result<(NodeId, MixerEntryLocation), EditError> {
        let key = target
            .strip_prefix(ENTRY_PREFIX)
            .and_then(|target| target_key(&self.document, target))
            .ok_or(EditError::InvalidMixerEntryTarget)?;
        let location = self
            .identities
            .mixer_entry_location(key)
            .ok_or(EditError::MissingMixerEntryTarget)?;
        Ok((key, location))
    }

    pub(in crate::project) fn swap_mixer(
        &mut self,
        action: &mut MixerAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let validating = matches!(action, MixerAction::Edit(_));
        let inverse = match action {
            MixerAction::Edit(
                edit @ (MixerEdit::AddSubchannel {}
                | MixerEdit::RenameSubchannel { .. }
                | MixerEdit::RemoveSubchannel { .. }
                | MixerEdit::SetOutput { .. }),
            ) => {
                let Some(inverse) = self.apply_routing_edit(edit)? else {
                    return Ok(None);
                };
                MixerAction::Routing(inverse)
            }
            MixerAction::Routing(routing) => {
                self.swap_routing(routing)?;
                self.identities.debug_validate(self.project().unwrap());
                return Ok(Some(ChangeKind::Mixer));
            }
            MixerAction::Edit(
                edit @ (MixerEdit::AddSend { .. }
                | MixerEdit::MoveSend { .. }
                | MixerEdit::SetSendDestination { .. }
                | MixerEdit::SetSendAmount { .. }
                | MixerEdit::DuplicateSend { .. }
                | MixerEdit::PasteSend { .. }),
            ) => {
                let Some(inverse) = self.apply_send_edit(edit)? else {
                    return Ok(None);
                };
                inverse
            }
            MixerAction::Send(send) => {
                self.swap_send(send)?;
                return Ok(Some(ChangeKind::Mixer));
            }
            MixerAction::Edit(MixerEdit::SetEnabled { enabled: true })
                if !project.mixer.enabled
                    && project
                        .assignment
                        .iter()
                        .any(|a| a.enabled && a.id == "BlueMixer") =>
            {
                return Err(EditError::MixerNameConflict);
            }
            MixerAction::Edit(MixerEdit::SetEnabled { enabled })
            | MixerAction::RestoreEnabled(enabled) => {
                if validating && *enabled && !project.mixer.enabled {
                    project.mixer.validate_sends(None)?;
                }
                let current = &mut self.current.as_mut().unwrap().mixer.enabled;
                if *enabled == *current {
                    return Ok(None);
                }
                MixerAction::RestoreEnabled(mem::replace(current, *enabled))
            }
            MixerAction::Edit(MixerEdit::SetMetersEnabled { enabled })
            | MixerAction::RestoreMetersEnabled(enabled) => {
                let current = &mut self.current.as_mut().unwrap().mixer.meters;
                if *enabled == *current {
                    return Ok(None);
                }
                MixerAction::RestoreMetersEnabled(mem::replace(current, *enabled))
            }
            MixerAction::Edit(MixerEdit::SetMeterProfile { profile })
            | MixerAction::RestoreMeterProfile(profile) => {
                if !METER_PROFILES.contains(&profile.as_str()) {
                    return Err(EditError::InvalidMixerMeterProfile);
                }
                let current = &mut self.current.as_mut().unwrap().mixer.profile;
                if *profile == *current {
                    return Ok(None);
                }
                mem::swap(current, profile);
                MixerAction::RestoreMeterProfile(mem::take(profile))
            }
            MixerAction::Edit(MixerEdit::SetExtraRenderTime { beats })
            | MixerAction::RestoreExtraRenderTime(beats) => {
                if !beats.is_finite() || *beats < 0.0 {
                    return Err(EditError::InvalidExtraRenderTime);
                }
                let next = if *beats == 0.0 { 0.0 } else { *beats };
                let current = &mut self.current.as_mut().unwrap().mixer.extra;
                if next == *current {
                    return Ok(None);
                }
                MixerAction::RestoreExtraRenderTime(mem::replace(current, next))
            }
            MixerAction::Edit(MixerEdit::RenameGroup { association, name }) => {
                if association.is_empty() || association == UNLINKED_ASSOCIATION {
                    return Err(EditError::InvalidMixerGroupAssociation);
                }
                if !valid_text(name) {
                    return Err(EditError::InvalidMixerGroupName);
                }
                let next_name = name.trim_matches(crate::project::format::is_ecmascript_whitespace);
                if next_name.is_empty() || next_name == UNLINKED_ASSOCIATION {
                    return Err(EditError::InvalidMixerGroupName);
                }
                let mixer_slot = project
                    .mixer
                    .unique_group_slot(association)
                    .ok_or(EditError::InvalidMixerGroupAssociation)?;
                let score_slot = project
                    .score
                    .unique_track_group_slot(association)
                    .ok_or(EditError::InvalidMixerGroupAssociation)?;
                let old_mixer_name = project.mixer.groups[mixer_slot].name.clone();
                let old_score_name = project
                    .score
                    .track_group_name(score_slot)
                    .ok_or(EditError::InvalidMixerGroupAssociation)?
                    .to_owned();
                if old_mixer_name == next_name && old_score_name == next_name {
                    return Ok(None);
                }
                let project_mut = self.current.as_mut().unwrap();
                project_mut.mixer.groups[mixer_slot].name = next_name.to_owned();
                *project_mut.score.track_group_name_mut(score_slot).unwrap() = next_name.to_owned();
                MixerAction::RestoreGroupNames {
                    association: association.clone(),
                    mixer_name: old_mixer_name,
                    score_name: old_score_name,
                }
            }
            MixerAction::RestoreGroupNames {
                association,
                mixer_name,
                score_name,
            } => {
                let mixer_slot = project
                    .mixer
                    .unique_group_slot(association)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let score_slot = project
                    .score
                    .unique_track_group_slot(association)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let project_mut = self.current.as_mut().unwrap();
                let old_mixer = mem::replace(
                    &mut project_mut.mixer.groups[mixer_slot].name,
                    mixer_name.clone(),
                );
                let old_score = mem::replace(
                    project_mut.score.track_group_name_mut(score_slot).unwrap(),
                    score_name.clone(),
                );
                MixerAction::RestoreGroupNames {
                    association: association.clone(),
                    mixer_name: old_mixer,
                    score_name: old_score,
                }
            }
            MixerAction::Edit(MixerEdit::SetChannelGates {
                target,
                muted,
                solo,
            }) => {
                let (key, slot) = self.resolve_mixer_channel(target)?;
                if !project.mixer.enabled {
                    return Err(EditError::MixerDisabled);
                }
                if slot == MixerChannelSlot::Master && solo.is_some() {
                    return Err(EditError::MasterSoloUnsupported);
                }
                let channel = project.mixer.channel(slot);
                let next_muted = muted.filter(|&value| value != channel.muted);
                let next_solo = solo.filter(|&value| value != channel.solo);
                if next_muted.is_none() && next_solo.is_none() {
                    return Ok(None);
                }
                let channel_mut = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let old_muted = next_muted.map(|value| mem::replace(&mut channel_mut.muted, value));
                let old_solo = next_solo.map(|value| mem::replace(&mut channel_mut.solo, value));
                MixerAction::RestoreChannelGates {
                    key,
                    muted: old_muted,
                    solo: old_solo,
                }
            }
            MixerAction::RestoreChannelGates { key, muted, solo } => {
                let slot = self
                    .identities
                    .mixer_channel_slot(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                if slot == MixerChannelSlot::Master && solo.is_some() {
                    return Err(EditError::HistoryStateMismatch);
                }
                let channel_mut = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let old_muted = muted.map(|value| mem::replace(&mut channel_mut.muted, value));
                let old_solo = solo.map(|value| mem::replace(&mut channel_mut.solo, value));
                MixerAction::RestoreChannelGates {
                    key: *key,
                    muted: old_muted,
                    solo: old_solo,
                }
            }
            MixerAction::Edit(MixerEdit::SetChannelLevel { target, level }) => {
                let (key, slot) = self.resolve_mixer_channel(target)?;
                let volume = &PARAMETERS[LEVEL_INDEX];
                if !(volume.min..=volume.max).contains(level) {
                    return Err(EditError::InvalidMixerChannelLevel);
                }
                let channel = project.mixer.channel(slot);
                if channel.automation[LEVEL_INDEX].enabled {
                    return Err(EditError::AutomatedMixerChannelLevel);
                }
                if *level == channel.values[LEVEL_INDEX] {
                    return Ok(None);
                }
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let (level, fixed) = channel.replace_manual(LEVEL_INDEX, *level, *level);
                MixerAction::RestoreChannelLevel { key, level, fixed }
            }
            MixerAction::RestoreChannelLevel { key, level, fixed } => {
                let slot = self
                    .identities
                    .mixer_channel_slot(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                // The saved level can predate the authoring range.
                let (level, fixed) = channel.replace_manual(LEVEL_INDEX, *level, *fixed);
                MixerAction::RestoreChannelLevel {
                    key: *key,
                    level,
                    fixed,
                }
            }
            MixerAction::Edit(MixerEdit::SetPanningEnabled { enabled })
            | MixerAction::RestorePanningEnabled(enabled) => {
                let current = &mut self.current.as_mut().unwrap().mixer.panning;
                if *enabled == *current {
                    return Ok(None);
                }
                MixerAction::RestorePanningEnabled(mem::replace(current, *enabled))
            }
            MixerAction::Edit(MixerEdit::SetPanLaw { db }) | MixerAction::RestorePanLaw(db) => {
                if !PAN_LAWS_DB.contains(db) {
                    return Err(EditError::InvalidMixerPanLaw);
                }
                let current = &mut self.current.as_mut().unwrap().mixer.law;
                if *db == *current {
                    return Ok(None);
                }
                MixerAction::RestorePanLaw(mem::replace(current, *db))
            }
            MixerAction::Edit(MixerEdit::SetPanBoost { enabled })
            | MixerAction::RestorePanBoost(enabled) => {
                let current = &mut self.current.as_mut().unwrap().mixer.boost;
                if *enabled == *current {
                    return Ok(None);
                }
                MixerAction::RestorePanBoost(mem::replace(current, *enabled))
            }
            MixerAction::Edit(MixerEdit::SetPanMode { target, mode }) => {
                let (key, slot) = self.resolve_mixer_channel(target)?;
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let previous = channel.pan_mode();
                if previous == *mode {
                    return Ok(None);
                }
                channel.mode = mode.name().into();
                MixerAction::RestorePanMode {
                    key,
                    mode: previous,
                }
            }
            MixerAction::RestorePanMode { key, mode } => {
                let slot = self
                    .identities
                    .mixer_channel_slot(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let previous = channel.pan_mode();
                channel.mode = mode.name().into();
                MixerAction::RestorePanMode {
                    key: *key,
                    mode: previous,
                }
            }
            MixerAction::Edit(MixerEdit::SetPanValue {
                target,
                control,
                value,
            }) => {
                let (key, slot) = self.resolve_mixer_channel(target)?;
                let index = control.parameter_index();
                if !(0.0..=1.0).contains(value) {
                    return Err(EditError::InvalidMixerPanValue);
                }
                let channel = project.mixer.channel(slot);
                if channel.automation[index].enabled {
                    return Err(EditError::AutomatedMixerPanControl);
                }
                if *value == channel.values[index] {
                    return Ok(None);
                }
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let (value, fixed) = channel.replace_manual(index, *value, *value);
                MixerAction::RestorePanValue {
                    key,
                    control: *control,
                    value,
                    fixed,
                }
            }
            MixerAction::RestorePanValue {
                key,
                control,
                value,
                fixed,
            } => {
                let slot = self
                    .identities
                    .mixer_channel_slot(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let channel = self.current.as_mut().unwrap().mixer.channel_mut(slot);
                let (value, fixed) =
                    channel.replace_manual(control.parameter_index(), *value, *fixed);
                MixerAction::RestorePanValue {
                    key: *key,
                    control: *control,
                    value,
                    fixed,
                }
            }
            MixerAction::Edit(MixerEdit::SetEntryEnabled { target, enabled })
            | MixerAction::RestoreEntryEnabled { target, enabled } => {
                let (key, location) = self.resolve_mixer_entry(target)?;
                let entry = &project.mixer.channel(location.channel).chains[location.tap.slot()]
                    [location.index];
                if validating && *enabled && matches!(entry, Entry::Send(send) if !send.enabled) {
                    let owner = self.identities.mixer_channel_key(location.channel);
                    self.validate_mixer_send_move(key, owner, location)
                        .map_err(|_| EditError::InvalidMixerSend)?;
                    project.mixer.validate_sends(Some(entry))?;
                }
                let current = match entry {
                    Entry::Effect(effect) => effect.enabled,
                    Entry::Send(send) => send.enabled,
                };
                if *enabled == current {
                    return Ok(None);
                }
                let chain = self.mixer_chain_mut(location);
                let current = match &mut chain[location.index] {
                    Entry::Effect(effect) => &mut effect.enabled,
                    Entry::Send(send) => &mut send.enabled,
                };
                MixerAction::RestoreEntryEnabled {
                    target: target.clone(),
                    enabled: mem::replace(current, *enabled),
                }
            }
            MixerAction::Edit(MixerEdit::EditEffect { target, edits }) => {
                let (key, location) = self.resolve_mixer_entry(target)?;
                let current = effect_at(&project.mixer, location)?;
                let prepared = self.identities.allocate(|next| {
                    let start = *next;
                    let edit = current.prepare_edit(
                        project,
                        location,
                        edits,
                        &self.document,
                        self.identities.effect_opcodes(key),
                        || allocate_id(next),
                    )?;
                    if edit.is_none() {
                        *next = start;
                    }
                    Ok(edit)
                })?;
                let Some(prepared) = prepared else {
                    return Ok(None);
                };
                let Entry::Effect(current) = &mut self.mixer_chain_mut(location)[location.index]
                else {
                    unreachable!("the resolved entry was verified to be an effect");
                };
                let previous = mem::replace(current, Box::new(prepared.effect));
                MixerAction::SwapEffect {
                    key,
                    effect: previous,
                    opcode_keys: prepared
                        .opcode_keys
                        .map(|keys| self.identities.replace_effect_opcodes(key, keys)),
                }
            }
            MixerAction::SwapEffect {
                key,
                effect,
                opcode_keys,
            } => {
                let location = self
                    .identities
                    .mixer_entry_location(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let Entry::Effect(current) = &mut self.mixer_chain_mut(location)[location.index]
                else {
                    return Err(EditError::HistoryStateMismatch);
                };
                mem::swap(current, effect);
                if let Some(keys) = opcode_keys {
                    *keys = self
                        .identities
                        .replace_effect_opcodes(*key, mem::take(keys));
                }
                return Ok(Some(ChangeKind::Mixer));
            }
            MixerAction::Edit(MixerEdit::AddEffect {
                channel,
                tap,
                edits,
            }) => {
                let (_, channel) = self.resolve_mixer_channel(channel)?;
                let location = MixerEntryLocation {
                    channel,
                    tap: *tap,
                    index: project.mixer.channel(channel).chains[tap.slot()].len(),
                };
                let (key, effect, opcode_keys) = self.identities.allocate(|next| {
                    let key = allocate_id(next)?;
                    let effect = Effect::new_project_effect();
                    let (effect, opcode_keys) = match effect.prepare_edit(
                        project,
                        location,
                        edits,
                        &self.document,
                        &[],
                        || allocate_id(next),
                    )? {
                        Some(prepared) => {
                            (prepared.effect, prepared.opcode_keys.unwrap_or_default())
                        }
                        None => (effect, Vec::new()),
                    };
                    effect.validate_destination(project, channel)?;
                    effect.verify_channel_targets(self, project)?;
                    Ok((key, effect, opcode_keys))
                })?;
                self.attach_mixer_entry(location, key, Entry::Effect(Box::new(effect)), opcode_keys)
            }
            MixerAction::Edit(MixerEdit::DuplicateEffect { target }) => {
                let (_, location) = self.resolve_mixer_entry(target)?;
                let source = effect_at(&project.mixer, location)?;
                let effect = EffectTransfer::capture(self, project, source)?.prepare_copy(
                    self,
                    project,
                    location.channel,
                )?;
                self.insert_mixer_entry(
                    MixerEntryLocation {
                        index: location.index + 1,
                        ..location
                    },
                    Entry::Effect(effect),
                )?
            }
            MixerAction::Edit(MixerEdit::PasteChainEntries {
                channel,
                tap,
                after,
                entries,
            }) => MixerAction::Paste(self.paste_chain_entries(
                channel,
                *tap,
                after.as_deref(),
                entries,
            )?),
            MixerAction::Paste(history) => {
                history.swap(self)?;
                self.identities.debug_validate(self.project().unwrap());
                return Ok(Some(ChangeKind::Mixer));
            }
            MixerAction::Edit(MixerEdit::PasteEffect {
                channel,
                tap,
                after,
                effect,
            }) => self.paste_effect_at(
                channel,
                *tap,
                after.as_deref().map(EffectPosition::After),
                effect,
            )?,
            MixerAction::Edit(MixerEdit::PasteEffectBefore {
                channel,
                tap,
                before,
                effect,
            }) => {
                self.paste_effect_at(channel, *tap, Some(EffectPosition::Before(before)), effect)?
            }
            MixerAction::Edit(MixerEdit::MoveEntry { target, tap, index }) => {
                let Some(inverse) = self.place_entry(target, None, *tap, *index)? else {
                    return Ok(None);
                };
                inverse
            }
            MixerAction::Edit(MixerEdit::MoveEntryTo {
                target,
                channel,
                tap,
                index,
            }) => {
                let Some(inverse) = self.place_entry(target, Some(channel), *tap, *index)? else {
                    return Ok(None);
                };
                inverse
            }
            MixerAction::Edit(MixerEdit::RemoveEntry { target }) => {
                let (key, location) = self.resolve_mixer_entry(target)?;
                let entry = &project.mixer.channel(location.channel).chains[location.tap.slot()]
                    [location.index];
                let mut ids = HashSet::new();
                let mut has_automation = false;
                let mut check = |id, automation: &super::Automation| {
                    ids.insert(id);
                    has_automation |= automation.enabled || !automation.points.is_empty();
                };
                match entry {
                    Entry::Effect(effect) => {
                        for parameter in &effect.parameters {
                            check(parameter.id.as_str(), &parameter.automation);
                        }
                    }
                    Entry::Send(send) => check(send.id.as_str(), &send.automation),
                }
                if has_automation || (!ids.is_empty() && project.references_automation(&ids)) {
                    return Err(EditError::MixerAutomationReference);
                }
                self.detach_mixer_entry(key, location)
            }
            MixerAction::Detach { key } => {
                let location = self
                    .identities
                    .mixer_entry_location(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                self.detach_mixer_entry(*key, location)
            }
            MixerAction::Move { key, location } => {
                let from = self
                    .identities
                    .mixer_entry_location(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let len = project.mixer.channel(location.channel).chains[location.tap.slot()].len()
                    - usize::from(from.channel == location.channel && from.tap == location.tap);
                if location.index > len {
                    return Err(EditError::HistoryStateMismatch);
                }
                self.relocate_mixer_entry(*key, from, *location)
            }
            MixerAction::Restore {
                key,
                location,
                entry,
                opcode_keys,
            } => {
                if self.identities.mixer_entry_location(*key).is_some()
                    || location.index
                        > project.mixer.channel(location.channel).chains[location.tap.slot()].len()
                {
                    return Err(EditError::HistoryStateMismatch);
                }
                self.attach_mixer_entry(*location, *key, (**entry).clone(), opcode_keys.clone())
            }
        };
        self.identities.debug_validate(self.project().unwrap());
        // Apply and replay both produce a private inverse. Inspect the same
        // affected owner in either direction, without rebuilding the Score.
        let project = self.project().unwrap();
        let headers = match &inverse {
            MixerAction::RestoreEnabled(_) | MixerAction::RestoreGroupNames { .. } => true,
            MixerAction::RestoreChannelGates { key, .. }
                if project.score.track_flags_use_mixer(project.mixer.enabled) =>
            {
                self.identities
                    .mixer_channel_slot(*key)
                    .is_some_and(|slot| {
                        let channel = project.mixer.channel(slot);
                        let id = &channel.association;
                        project.mixer.track_header_slot(id) == Some(slot)
                            && project
                                .score
                                .track_addresses()
                                .any(|(_, track)| track == id)
                    })
            }
            _ => false,
        };
        *action = inverse;
        Ok(Some(if headers {
            ChangeKind::MixerAndScore
        } else {
            ChangeKind::Mixer
        }))
    }

    fn paste_effect_at(
        &mut self,
        channel: &str,
        tap: MixerTap,
        position: Option<EffectPosition<'_>>,
        effect: &EffectTransfer,
    ) -> Result<MixerAction, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, channel) = self.resolve_mixer_channel(channel)?;
        let index = match position {
            Some(position) => {
                let (anchor, offset) = match position {
                    EffectPosition::Before(anchor) => (anchor, 0),
                    EffectPosition::After(anchor) => (anchor, 1),
                };
                let (_, location) = self.resolve_mixer_entry(anchor)?;
                if location.channel != channel || location.tap != tap {
                    return Err(EditError::MixerEntryIndex);
                }
                location.index + offset
            }
            None => project.mixer.channel(channel).chains[tap.slot()].len(),
        };
        let effect = effect.prepare_copy(self, project, channel)?;
        self.insert_mixer_entry(
            MixerEntryLocation {
                channel,
                tap,
                index,
            },
            Entry::Effect(effect),
        )
    }

    pub(super) fn mixer_chain_mut(&mut self, at: MixerEntryLocation) -> &mut Vec<Entry> {
        &mut self
            .current
            .as_mut()
            .unwrap()
            .mixer
            .channel_mut(at.channel)
            .chains[at.tap.slot()]
    }

    pub(super) fn insert_mixer_entry(
        &mut self,
        at: MixerEntryLocation,
        entry: Entry,
    ) -> Result<MixerAction, EditError> {
        let count = match &entry {
            Entry::Effect(effect) => effect.opcodes.len(),
            Entry::Send(_) => 0,
        };
        let (key, opcode_keys) = self.identities.allocate_mixer_entry(count)?;
        Ok(self.attach_mixer_entry(at, key, entry, opcode_keys))
    }

    fn attach_mixer_entry(
        &mut self,
        at: MixerEntryLocation,
        key: NodeId,
        entry: Entry,
        opcode_keys: Vec<NodeId>,
    ) -> MixerAction {
        self.mixer_chain_mut(at).insert(at.index, entry);
        self.identities.insert_mixer_entry(at, key);
        self.identities.replace_effect_opcodes(key, opcode_keys);
        MixerAction::Detach { key }
    }

    fn detach_mixer_entry(&mut self, key: NodeId, at: MixerEntryLocation) -> MixerAction {
        let (entry, opcode_keys) = self.take_mixer_entry(key, at);
        MixerAction::Restore {
            key,
            location: at,
            entry: Box::new(entry),
            opcode_keys,
        }
    }

    fn take_mixer_entry(&mut self, key: NodeId, at: MixerEntryLocation) -> (Entry, Vec<NodeId>) {
        let entry = self.mixer_chain_mut(at).remove(at.index);
        let removed = self.identities.remove_mixer_entry(at);
        debug_assert_eq!(removed, key);
        (
            entry,
            self.identities.replace_effect_opcodes(key, Vec::new()),
        )
    }

    fn place_entry(
        &mut self,
        target: &str,
        destination: Option<&str>,
        tap: MixerTap,
        index: usize,
    ) -> Result<Option<MixerAction>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (key, from) = self.resolve_mixer_entry(target)?;
        let channel = match destination {
            Some(id) => self.resolve_mixer_channel(id)?.1,
            None => from.channel,
        };
        let same_chain = from.channel == channel && from.tap == tap;
        if index > project.mixer.channel(channel).chains[tap.slot()].len() {
            return Err(EditError::MixerEntryIndex);
        }
        let to = MixerEntryLocation {
            channel,
            tap,
            index: index - usize::from(same_chain && index > from.index),
        };
        if from == to {
            return Ok(None);
        }
        match &project.mixer.channel(from.channel).chains[from.tap.slot()][from.index] {
            Entry::Send(_) if !same_chain => {
                let owner = self.identities.mixer_channel_key(channel);
                self.validate_mixer_send_move(key, owner, from)?;
            }
            Entry::Effect(effect) if channel != from.channel => {
                effect.validate_destination(project, channel)?;
                effect.verify_channel_targets(self, project)?;
            }
            _ => {}
        }
        self.move_mixer_entry(key, from, to).map(Some)
    }

    pub(super) fn move_mixer_entry(
        &mut self,
        key: NodeId,
        from: MixerEntryLocation,
        to: MixerEntryLocation,
    ) -> Result<MixerAction, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        super::routing_references::guard_writer_order(project, from, to)?;
        crate::project::opcode::guard_entry_order_opcodes(
            project,
            super::EntryOrder::Move(from, to),
        )?;
        Ok(self.relocate_mixer_entry(key, from, to))
    }

    fn relocate_mixer_entry(
        &mut self,
        key: NodeId,
        from: MixerEntryLocation,
        to: MixerEntryLocation,
    ) -> MixerAction {
        let entry = self.mixer_chain_mut(from).remove(from.index);
        let removed = self.identities.remove_mixer_entry(from);
        debug_assert_eq!(removed, key);
        self.mixer_chain_mut(to).insert(to.index, entry);
        self.identities.insert_mixer_entry(to, key);
        MixerAction::Move {
            key,
            location: from,
        }
    }
}

fn effect_at(mixer: &super::Mixer, at: MixerEntryLocation) -> Result<&Effect, EditError> {
    match &mixer.channel(at.channel).chains[at.tap.slot()][at.index] {
        Entry::Effect(effect) => Ok(effect),
        Entry::Send(_) => Err(EditError::WrongMixerEntryKind),
    }
}
