//! Read projections and reversible edits for authored mixer chains.
use super::{Effect, EffectEdit, EffectSnapshot, Entry, LISTS, MASTER, MixerChannelSlot};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{
        identity::{MixerEntryLocation, NodeId},
        target_key,
    },
    operation::{named, named_patch},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, mem};

const ENTRY_PREFIX: &str = "mixer-entry:";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerSnapshot {
    pub enabled: bool,
    pub extra_render_time: f64,
    pub channels: Vec<MixerChannel>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MixerChannel {
    pub kind: MixerChannelKind,
    pub group: String,
    /// First source row of this track list. Equal display names do not merge lists.
    #[serde(rename = "trackGroupStart")]
    pub track_group_start: Option<usize>,
    pub name: String,
    pub association: String,
    pub output: String,
    pub muted: bool,
    pub solo: bool,
    pub level: f64,
    pub pre: Vec<MixerEntry>,
    pub post: Vec<MixerEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MixerEntry {
    /// Opaque identity valid in the originating loaded document.
    pub id: String,
    /// The effect's name or the send's authored destination.
    pub name: String,
    pub kind: MixerEntryKind,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum MixerEdit {
    SetEnabled {
        enabled: bool,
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
    RemoveEntry {
        target: String,
    },
    EditEffect {
        target: String,
        edits: Vec<EffectEdit>,
    },
}

impl MixerEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SetEnabled { enabled: true } => "Enable Mixer",
            Self::SetEnabled { enabled: false } => "Disable Mixer",
            Self::SetEntryEnabled { enabled: true, .. } => "Enable Mixer Entry",
            Self::SetEntryEnabled { enabled: false, .. } => "Bypass Mixer Entry",
            Self::MoveEntry { .. } => "Move Mixer Chain Entry",
            Self::RemoveEntry { .. } => "Remove Mixer Chain Entry",
            Self::EditEffect { .. } => "Edit Project Effect",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MixerPatch {
    pub document: String,
    pub revision: u32,
    pub op: MixerEdit,
}

named_patch! { MixerPatch {
    #[serde(deserialize_with = "named")]
    op: MixerEdit,
} }

#[derive(Clone, Debug)]
pub(in crate::project) enum MixerAction {
    Edit(MixerEdit),
    RestoreEnabled(bool),
    SwapEffect {
        key: NodeId,
        effect: Box<Effect>,
    },
    RestoreEntryEnabled {
        target: String,
        enabled: bool,
    },
    Move {
        key: NodeId,
        tap: MixerTap,
        /// Destination slot after removal from the source.
        index: usize,
    },
    Restore {
        key: NodeId,
        location: MixerEntryLocation,
        entry: Box<Entry>,
    },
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
    pub fn mixer_snapshot(&self) -> MixerSnapshot {
        let Some(project) = self.project() else {
            return MixerSnapshot {
                enabled: false,
                extra_render_time: 0.,
                channels: vec![],
            };
        };
        let mixer = &project.mixer;
        let mut groups = mixer.groups.iter().peekable();
        let mut group_start = 0;
        let channels = mixer
            .channels()
            .map(|(slot, channel)| {
                let (kind, group) = match slot {
                    MixerChannelSlot::Source(i) => {
                        while groups.peek().is_some_and(|group| group.end <= i) {
                            group_start = groups.next().unwrap().end;
                        }
                        let group = groups.peek().map_or(LISTS[0].1, |group| &group.name);
                        (MixerChannelKind::Source, group)
                    }
                    MixerChannelSlot::Submix(_) => (MixerChannelKind::Submix, LISTS[1].1),
                    MixerChannelSlot::Master => (MixerChannelKind::Master, MASTER),
                };
                let [pre, post] = MixerTap::ALL.map(|tap| {
                    channel.chains[tap.slot()]
                        .iter()
                        .zip(self.identities.mixer_entry_keys(slot, tap))
                        .map(|(entry, &key)| {
                            let (name, kind, enabled) = match entry {
                                Entry::Effect(effect) => {
                                    (&effect.name, MixerEntryKind::Effect, effect.enabled)
                                }
                                Entry::Send(send) => {
                                    (&send.target, MixerEntryKind::Send, send.enabled)
                                }
                            };
                            MixerEntry {
                                id: self.mixer_entry_id(key),
                                name: name.clone(),
                                kind,
                                enabled,
                            }
                        })
                        .collect()
                });
                MixerChannel {
                    kind,
                    group: group.to_owned(),
                    track_group_start: (kind == MixerChannelKind::Source
                        && groups.peek().is_some())
                    .then_some(group_start),
                    name: channel.name.clone(),
                    association: channel.association.clone(),
                    output: channel.output.clone(),
                    muted: channel.muted,
                    solo: channel.solo,
                    level: channel.values[0],
                    pre,
                    post,
                }
            })
            .collect();
        MixerSnapshot {
            enabled: mixer.enabled,
            extra_render_time: mixer.extra,
            channels,
        }
    }

    pub fn effect_snapshot(&self, target: &str) -> Result<EffectSnapshot, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, location) = self.resolve_mixer_entry(target)?;
        effect_at(&project.mixer, location)?.snapshot(project)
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

    fn mixer_entry_id(&self, key: NodeId) -> String {
        format!("{ENTRY_PREFIX}{}", key.score_target_id(&self.document))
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
            MixerAction::Edit(MixerEdit::SetEntryEnabled { target, enabled })
            | MixerAction::RestoreEntryEnabled { target, enabled } => {
                let (_, location) = self.resolve_mixer_entry(target)?;
                let entry = &project.mixer.channel(location.channel).chains[location.tap.slot()]
                    [location.index];
                if validating && *enabled && matches!(entry, Entry::Send(send) if !send.enabled) {
                    project.mixer.validate_sends(Some(entry))?;
                }
                let chain = self.mixer_chain_mut(location);
                let current = match &mut chain[location.index] {
                    Entry::Effect(effect) => &mut effect.enabled,
                    Entry::Send(send) => &mut send.enabled,
                };
                if *enabled == *current {
                    return Ok(None);
                }
                MixerAction::RestoreEntryEnabled {
                    target: target.clone(),
                    enabled: mem::replace(current, *enabled),
                }
            }
            MixerAction::Edit(MixerEdit::EditEffect { target, edits }) => {
                let (key, location) = self.resolve_mixer_entry(target)?;
                let current = effect_at(&project.mixer, location)?;
                let Some(effect) = current.prepare_edit(project, location.channel, edits)? else {
                    return Ok(None);
                };
                let Entry::Effect(current) = &mut self.mixer_chain_mut(location)[location.index]
                else {
                    unreachable!("the resolved entry was verified to be an effect");
                };
                MixerAction::SwapEffect {
                    key,
                    effect: mem::replace(current, effect),
                }
            }
            MixerAction::SwapEffect { key, effect } => {
                let location = self
                    .identities
                    .mixer_entry_location(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let Entry::Effect(current) = &mut self.mixer_chain_mut(location)[location.index]
                else {
                    return Err(EditError::HistoryStateMismatch);
                };
                mem::swap(current, effect);
                return Ok(Some(ChangeKind::Mixer));
            }
            MixerAction::Edit(MixerEdit::MoveEntry { target, tap, index }) => {
                let (key, from) = self.resolve_mixer_entry(target)?;
                let destination_len = project.mixer.channel(from.channel).chains[tap.slot()].len();
                if *index > destination_len {
                    return Err(EditError::MixerEntryIndex);
                }
                let insert = *index - usize::from(from.tap == *tap && *index > from.index);
                if from.tap == *tap && from.index == insert {
                    return Ok(None);
                }
                self.move_mixer_entry(key, from, *tap, insert)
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
                let entry = self.mixer_chain_mut(location).remove(location.index);
                let removed = self.identities.remove_mixer_entry(location);
                debug_assert_eq!(removed, key);
                MixerAction::Restore {
                    key,
                    location,
                    entry: Box::new(entry),
                }
            }
            MixerAction::Move { key, tap, index } => {
                let from = self
                    .identities
                    .mixer_entry_location(*key)
                    .ok_or(EditError::HistoryStateMismatch)?;
                let len = project.mixer.channel(from.channel).chains[tap.slot()].len()
                    - usize::from(from.tap == *tap);
                if *index > len {
                    return Err(EditError::HistoryStateMismatch);
                }
                self.move_mixer_entry(*key, from, *tap, *index)
            }
            MixerAction::Restore {
                key,
                location,
                entry,
            } => {
                if self.identities.mixer_entry_location(*key).is_some()
                    || location.index
                        > project.mixer.channel(location.channel).chains[location.tap.slot()].len()
                {
                    return Err(EditError::HistoryStateMismatch);
                }
                self.mixer_chain_mut(*location)
                    .insert(location.index, (**entry).clone());
                self.identities.insert_mixer_entry(*location, *key);
                MixerAction::Edit(MixerEdit::RemoveEntry {
                    target: self.mixer_entry_id(*key),
                })
            }
        };
        self.identities.debug_validate(self.project().unwrap());
        *action = inverse;
        Ok(Some(ChangeKind::Mixer))
    }

    fn mixer_chain_mut(&mut self, at: MixerEntryLocation) -> &mut Vec<Entry> {
        &mut self
            .current
            .as_mut()
            .unwrap()
            .mixer
            .channel_mut(at.channel)
            .chains[at.tap.slot()]
    }

    fn move_mixer_entry(
        &mut self,
        key: NodeId,
        from: MixerEntryLocation,
        tap: MixerTap,
        index: usize,
    ) -> MixerAction {
        let to = MixerEntryLocation {
            channel: from.channel,
            tap,
            index,
        };
        let entry = self.mixer_chain_mut(from).remove(from.index);
        let removed = self.identities.remove_mixer_entry(from);
        debug_assert_eq!(removed, key);
        self.mixer_chain_mut(to).insert(to.index, entry);
        self.identities.insert_mixer_entry(to, key);
        MixerAction::Move {
            key,
            tap: from.tap,
            index: from.index,
        }
    }
}

fn effect_at(mixer: &super::Mixer, at: MixerEntryLocation) -> Result<&Effect, EditError> {
    match &mixer.channel(at.channel).chains[at.tap.slot()][at.index] {
        Entry::Effect(effect) => Ok(effect),
        Entry::Send(_) => Err(EditError::WrongMixerEntryKind),
    }
}
