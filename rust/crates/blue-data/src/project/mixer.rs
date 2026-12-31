mod automation;
mod dependency;
pub(super) use dependency::PlacementIntent;
pub use dependency::{PendingMixerDependency, SupersededMixerRelease};
mod editing;
mod effect_editing;
mod effect_transfer;
pub(super) mod gates;
pub(super) mod linked;
pub(super) use editing::{CHANNEL_PREFIX, ENTRY_PREFIX, LEVEL_INDEX, MixerAction};
pub use editing::{
    MixerChannel, MixerChannelKind, MixerEdit, MixerEntry, MixerEntryKind, MixerEntryTransfer,
    MixerPanControl, MixerPanMode, MixerPatch, MixerSnapshot, MixerTap,
};
pub use effect_editing::{EffectEdit, EffectSnapshot};
pub use effect_transfer::EffectTransfer;
mod preview;
mod resolution;
mod routing;
mod routing_editing;
pub(super) use routing_editing::check_return_removal;
mod routing_references;
pub(super) use routing_references::{compiled_writer_targets, instrument_writer_targets};
mod send_editing;
pub use automation::AutomationCurve;
pub(super) use automation::{Automation, Control, Curve, Parameter};
use automation::{PARAMETERS, ParameterDefault};
pub(super) use resolution::Resolution;
pub use routing::{MixerOutputChoice, MixerRoutingIssue};
pub use send_editing::{MixerSend, MixerSendMoveChoice, SendTransfer};
mod effects;
use super::EditError;
use super::editing::identity::MixerEntryLocation;
use super::xml::Issue;
use super::xml::{Element, Result, Writer, double, valid_text};
pub(super) use effects::{Effect, Entry, Send};

pub(super) const UNLINKED_ASSOCIATION: &str = "null";
const MASTER: &str = "Master";
const LEGACY_METER_PROFILE: &str = "peak-rms-linear-plus-6";
const METER_PROFILES: [&str; 5] = [
    LEGACY_METER_PROFILE,
    "peak-rms-mixing-plus-6",
    "k20-rms-peak",
    "k14-rms-peak",
    "k12-rms-peak",
];
const DEFAULT_PAN_LAW_DB: f64 = -3.0;
pub(super) const PAN_LAWS_DB: [f64; 4] = [0.0, DEFAULT_PAN_LAW_DB, -4.5, -6.0];

const LISTS: [(&str, &str); 2] = [("channels", "Orchestra"), ("subChannels", "SubChannels")];

#[derive(Retained, Clone, Debug)]
pub(super) struct Channel {
    pub name: String,
    pub output: String,
    pub association: String,
    // Pre-07d7439d1 metadata, separate from the dB fader and automation.
    legacy_volume: Option<f64>,
    pub values: [f64; 5],
    pub ids: [String; 5],
    labels: [String; 5],
    pub automation: [Automation; 5],
    pub muted: bool,
    pub solo: bool,
    pub chains: [Vec<Entry>; 2],
    pub mode: String,
}
impl Channel {
    pub(super) fn canonical_name(name: &str) -> &str {
        if name == "master" { MASTER } else { name }
    }

    fn parameter(&self, index: usize) -> ParameterDefault<'_> {
        ParameterDefault {
            label: &self.labels[index],
            ..PARAMETERS[index]
        }
    }

    // Compilation and the editing catalog walk the same stored controls.
    pub(super) fn controls(
        &self,
        pan: bool,
    ) -> impl Iterator<Item = (ChannelControlSlot, Control<'_>)> {
        let chains = MixerTap::ALL
            .into_iter()
            .zip(&self.chains)
            .flat_map(|(tap, chain)| {
                chain.iter().enumerate().flat_map(move |(entry, item)| {
                    let (effect, send) = match item {
                        Entry::Effect(effect) => (effect.parameters.as_slice(), None),
                        Entry::Send(send) => (&[][..], Some(send)),
                    };
                    effect
                        .iter()
                        .enumerate()
                        .map(move |(parameter, value)| {
                            (
                                ChannelControlSlot::Effect {
                                    tap,
                                    entry,
                                    parameter,
                                },
                                value.control(),
                            )
                        })
                        .chain(send.map(move |send| {
                            (ChannelControlSlot::Send { tap, entry }, send.control())
                        }))
                })
            });
        let count = if pan { PARAMETERS.len() } else { 1 };
        let faders = (0..count).map(|i| {
            (
                ChannelControlSlot::Fader(i),
                self.parameter(i)
                    .control(&self.ids[i], &self.automation[i], Some(self.values[i])),
            )
        });
        chains.chain(faders)
    }

    pub(super) fn visit_controls<'a>(
        &'a self,
        pan: bool,
        mut visit: impl FnMut(&'a str, &str, f64, &Automation),
    ) {
        for (_, control) in self.controls(pan) {
            visit(
                control.id,
                control.name,
                control.manual.unwrap_or(control.automation.fixed),
                control.automation,
            );
        }
    }

    pub(super) fn control_mut(&mut self, slot: ChannelControlSlot) -> &mut Automation {
        match slot {
            ChannelControlSlot::Fader(i) => &mut self.automation[i],
            ChannelControlSlot::Effect {
                tap,
                entry,
                parameter,
            } => {
                let Entry::Effect(effect) = &mut self.chains[tap.slot()][entry] else {
                    unreachable!("control slot came from the current channel");
                };
                &mut effect.parameters[parameter].automation
            }
            ChannelControlSlot::Send { tap, entry } => {
                let Entry::Send(send) = &mut self.chains[tap.slot()][entry] else {
                    unreachable!("control slot came from the current channel");
                };
                &mut send.automation
            }
        }
    }

    fn replace_manual(&mut self, slot: usize, value: f64, fixed: f64) -> (f64, f64) {
        (
            std::mem::replace(&mut self.values[slot], value),
            std::mem::replace(&mut self.automation[slot].fixed, fixed),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum ChannelControlSlot {
    Effect {
        tap: MixerTap,
        entry: usize,
        parameter: usize,
    },
    Send {
        tap: MixerTap,
        entry: usize,
    },
    Fader(usize),
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            name: MASTER.into(),
            output: MASTER.into(),
            association: String::new(),
            legacy_volume: None,
            values: std::array::from_fn(|i| PARAMETERS[i].value),
            ids: Default::default(),
            labels: PARAMETERS.map(|p| p.label.to_owned()),
            automation: std::array::from_fn(|i| {
                let mut automation = Automation::default();
                automation.fixed = PARAMETERS[i].value;
                automation
            }),
            muted: false,
            solo: false,
            chains: Default::default(),
            mode: "balance".into(),
        }
    }
}
pub(super) type GroupHeader = (String, Option<String>);

#[derive(Retained, Clone, Debug, Default)]
struct Group {
    association: Option<String>,
    name: String,
    end: usize,
}
#[derive(Retained, Clone, Debug, Default)]
pub(super) struct Mixer {
    groups: Vec<Group>,
    list_associations: [Option<String>; 2],
    meters: bool,
    profile: String,
    pub panning: bool,
    pub law: f64,
    pub boost: bool,
    pub enabled: bool,
    pub extra: f64,
    pub sources: Vec<Channel>,
    pub subs: Vec<Channel>,
    pub master: Channel,
}
/// A temporary view shared by routing, writer and opcode validation.
#[derive(Clone, Copy)]
pub(super) enum EntryOrder<'a> {
    Current,
    Move(MixerEntryLocation, MixerEntryLocation),
    Paste(MixerEntryLocation, &'a [Entry]),
}

/// Positions within authored channel lists.
#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) enum MixerChannelSlot {
    Source(usize),
    Submix(usize),
    Master,
}

impl Mixer {
    pub(in crate::project) fn channels(
        &self,
    ) -> impl Iterator<Item = (MixerChannelSlot, &Channel)> {
        self.sources
            .iter()
            .enumerate()
            .map(|(i, channel)| (MixerChannelSlot::Source(i), channel))
            .chain(
                self.subs
                    .iter()
                    .enumerate()
                    .map(|(i, channel)| (MixerChannelSlot::Submix(i), channel)),
            )
            .chain([(MixerChannelSlot::Master, &self.master)])
    }

    fn channel(&self, slot: MixerChannelSlot) -> &Channel {
        match slot {
            MixerChannelSlot::Source(i) => &self.sources[i],
            MixerChannelSlot::Submix(i) => &self.subs[i],
            MixerChannelSlot::Master => &self.master,
        }
    }

    pub(in crate::project) fn channel_mut(&mut self, slot: MixerChannelSlot) -> &mut Channel {
        match slot {
            MixerChannelSlot::Source(i) => &mut self.sources[i],
            MixerChannelSlot::Submix(i) => &mut self.subs[i],
            MixerChannelSlot::Master => &mut self.master,
        }
    }

    pub(super) fn score_associations(&self) -> impl Iterator<Item = &str> {
        self.groups
            .iter()
            .filter_map(|group| group.association.as_deref())
            .chain(self.list_associations.iter().filter_map(Option::as_deref))
            .chain(
                self.channels()
                    .map(|(_, channel)| channel.association.as_str()),
            )
    }

    pub(super) fn references_score_association(&self, id: &str) -> bool {
        self.score_associations().any(|candidate| candidate == id)
    }

    pub(super) fn score_group_name(
        &mut self,
        id: &str,
    ) -> std::result::Result<Option<&mut String>, EditError> {
        let mut groups = self
            .groups
            .iter_mut()
            .filter(|group| group.association.as_deref() == Some(id));
        let name = groups.next().map(|group| &mut group.name);
        if groups.next().is_some() {
            return Err(EditError::InvalidMixerGroupAssociation);
        }
        Ok(name)
    }

    pub(super) fn remove_track_group_channel_list(&mut self, group_id: &str) {
        for (group_index, range) in self.channel_lists(group_id).into_iter().rev() {
            let count = range.len();
            self.sources.drain(range);
            self.groups.remove(group_index);
            for remaining in &mut self.groups[group_index..] {
                remaining.end -= count;
            }
        }
    }

    pub(super) fn unique_group_slot(&self, association: &str) -> Option<usize> {
        let mut found = None;
        for (index, group) in self.groups.iter().enumerate() {
            if group.association.as_deref() == Some(association) {
                if found.is_some() {
                    return None;
                }
                found = Some(index);
            }
        }
        found
    }

    /// A new source channel with default values. `reserved` holds the control
    /// identities in use and receives the new ones.
    pub(super) fn authored_source_channel(
        reserved: &mut std::collections::HashSet<String>,
        prefix: String,
        name: &str,
        association: &str,
    ) -> Channel {
        let mut channel = Channel {
            name: name.to_owned(),
            association: association.to_owned(),
            ..Channel::default()
        };
        let mut fresh = (0..).map(|i| format!("{prefix}-parameter-{i}"));
        channel.ids = std::array::from_fn(|_| {
            fresh
                .find(|id| reserved.insert(id.clone()))
                .expect("finite binding set")
        });
        channel
    }

    pub(super) fn plan_track_group_channel<'a>(
        &self,
        following_group_ids: impl IntoIterator<Item = &'a str>,
        group_id: &str,
        track_id: &str,
    ) -> std::result::Result<(usize, usize), EditError> {
        if self.references_score_association(group_id)
            || self.references_score_association(track_id)
        {
            return Err(EditError::InvalidMixerGroupAssociation);
        }
        let group_pos = self.next_linked_group_slot(following_group_ids);
        let source_pos = if group_pos == 0 {
            0
        } else {
            self.groups[group_pos - 1].end
        };
        Ok((group_pos, source_pos))
    }

    fn non_group_references_score_association(&self, id: &str) -> bool {
        self.list_associations
            .iter()
            .filter_map(Option::as_deref)
            .chain(
                self.channels()
                    .map(|(_, channel)| channel.association.as_str()),
            )
            .any(|candidate| candidate == id)
    }

    pub(super) fn plan_track_layer_channel<'a>(
        &self,
        following_group_ids: impl IntoIterator<Item = &'a str>,
        group_id: &str,
        following_track_ids: impl IntoIterator<Item = &'a str>,
        track_id: &str,
    ) -> std::result::Result<(usize, usize, bool), EditError> {
        if self.references_score_association(track_id) {
            return Err(EditError::InvalidMixerGroupAssociation);
        }
        let mut matches = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.association.as_deref() == Some(group_id))
            .map(|(index, _)| index);
        match (matches.next(), matches.next()) {
            (Some(group_idx), None) => {
                if self.non_group_references_score_association(group_id) {
                    return Err(EditError::InvalidMixerGroupAssociation);
                }
                let start = if group_idx == 0 {
                    0
                } else {
                    self.groups[group_idx - 1].end
                };
                let end = self.groups[group_idx].end;
                let source_pos = following_track_ids
                    .into_iter()
                    .find_map(|id| (start..end).find(|&i| self.sources[i].association == id))
                    .unwrap_or(end);
                Ok((group_idx, source_pos, false))
            }
            (None, None) => {
                if group_id == UNLINKED_ASSOCIATION || self.references_score_association(group_id) {
                    return Err(EditError::InvalidMixerGroupAssociation);
                }
                let group_pos = self.next_linked_group_slot(following_group_ids);
                let source_pos = if group_pos == 0 {
                    0
                } else {
                    self.groups[group_pos - 1].end
                };
                Ok((group_pos, source_pos, true))
            }
            (_, Some(_)) => Err(EditError::InvalidMixerGroupAssociation),
        }
    }

    fn next_linked_group_slot<'a>(
        &self,
        following_group_ids: impl IntoIterator<Item = &'a str>,
    ) -> usize {
        following_group_ids
            .into_iter()
            .find_map(|id| self.unique_group_slot(id))
            .unwrap_or(self.groups.len())
    }

    pub(super) fn insert_provisioned_track_channel(
        &mut self,
        group_index: usize,
        source_index: usize,
        created_group: Option<GroupHeader>,
        channel: Channel,
    ) {
        self.sources.insert(source_index, channel);
        if let Some((name, association)) = created_group {
            self.groups.insert(
                group_index,
                Group {
                    association,
                    name,
                    end: source_index + 1,
                },
            );
            for group in &mut self.groups[group_index + 1..] {
                group.end += 1;
            }
        } else {
            for group in &mut self.groups[group_index..] {
                group.end += 1;
            }
        }
    }

    pub(super) fn remove_provisioned_track_channel(
        &mut self,
        group_index: usize,
        source_index: usize,
        remove_group: bool,
    ) -> std::result::Result<(Channel, Option<GroupHeader>), EditError> {
        if group_index >= self.groups.len() || source_index >= self.sources.len() {
            return Err(EditError::HistoryStateMismatch);
        }
        let start = if group_index == 0 {
            0
        } else {
            self.groups[group_index - 1].end
        };
        let end = self.groups[group_index].end;
        if source_index < start || source_index >= end || (remove_group && end - start != 1) {
            return Err(EditError::HistoryStateMismatch);
        }
        let channel = self.sources.remove(source_index);
        if remove_group {
            let group = self.groups.remove(group_index);
            for remaining in &mut self.groups[group_index..] {
                remaining.end -= 1;
            }
            Ok((channel, Some((group.name, group.association))))
        } else {
            for remaining in &mut self.groups[group_index..] {
                remaining.end -= 1;
            }
            Ok((channel, None))
        }
    }

    pub(super) fn can_insert_provisioned_track_channel(
        &self,
        group_index: usize,
        source_index: usize,
        creates_group: bool,
    ) -> bool {
        if source_index > self.sources.len() {
            return false;
        }
        if creates_group {
            if group_index > self.groups.len() {
                return false;
            }
            let expected = if group_index == 0 {
                0
            } else {
                self.groups[group_index - 1].end
            };
            source_index == expected
        } else {
            if group_index >= self.groups.len() {
                return false;
            }
            let start = if group_index == 0 {
                0
            } else {
                self.groups[group_index - 1].end
            };
            let end = self.groups[group_index].end;
            (start..=end).contains(&source_index)
        }
    }

    pub(super) fn validate_track_associations(
        &self,
        score: &super::score::Score,
        mixer_node: Option<&Element>,
    ) -> Result<()> {
        let Some(mixer_node) = mixer_node else {
            return Ok(());
        };
        let Some(groups_node) = mixer_node.one("channelListGroups") else {
            return Ok(());
        };
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for c in self.sources.iter().chain(&self.subs) {
            if !c.association.is_empty() {
                *counts.entry(c.association.as_str()).or_default() += 1;
            }
        }
        let track_ids: std::collections::HashSet<_> =
            score.track_addresses().map(|(_, track)| track).collect();
        let mut source_index = 0;
        for (group_index, list) in groups_node.many("channelList").enumerate() {
            for (channel_index, item) in list.many("channel").enumerate() {
                let channel = &self.sources[source_index];
                source_index += 1;
                if !channel.name.is_empty() {
                    continue;
                }
                let assoc = channel.association.as_str();
                let invalid = if assoc.is_empty() {
                    Some("Empty channel name requires a linked Track association.")
                } else if !track_ids.contains(assoc) {
                    Some("Empty channel name references an unresolved Track association.")
                } else if counts.get(assoc).copied().unwrap_or(0) != 1 {
                    Some("Empty channel name requires a unique Track association.")
                } else {
                    None
                };
                if let Some(message) = invalid {
                    let target = item.one("name").unwrap_or(item);
                    return Err(target.issue(
                        "reference",
                        Some("name"),
                        Some(assoc),
                        &format!(
                            "Channel list {group_index} channel {channel_index}: {message}"
                        ),
                        "Provide a channel name or uniquely link this grouped Track source to an existing Track.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn source_slot(&self, association: &str) -> Option<usize> {
        self.sources
            .iter()
            .position(|channel| channel.association == association)
    }

    pub(super) fn source_name_slot(&self, name: &str) -> Option<usize> {
        self.sources.iter().position(|channel| channel.name == name)
    }

    fn track_header_slot(&self, association: &str) -> Option<MixerChannelSlot> {
        self.channels()
            .find(|(slot, channel)| {
                *slot != MixerChannelSlot::Master && channel.association == association
            })
            .map(|(slot, _)| slot)
    }

    pub(super) fn track_header_channel(&self, association: &str) -> Option<&Channel> {
        self.track_header_slot(association)
            .map(|slot| self.channel(slot))
    }

    pub(super) fn track_header_channel_mut(&mut self, association: &str) -> Option<&mut Channel> {
        let slot = self.track_header_slot(association)?;
        Some(self.channel_mut(slot))
    }

    pub(super) fn source_rename_changes_assignment_route(
        &self,
        slot: usize,
        new_name: &str,
        assignment: &str,
    ) -> bool {
        let old_name = self.sources[slot].name.as_str();
        if old_name == new_name
            || (assignment != old_name && assignment != new_name)
            || self.source_slot(assignment).is_some()
        {
            return false;
        }
        // CSD uses the first name fallback only when no association matches.
        let current = self.source_name_slot(assignment);
        if assignment == old_name {
            current == Some(slot)
        } else {
            current.is_none_or(|current| slot < current)
        }
    }

    pub(super) fn control_count(&self) -> usize {
        let mut count = 0;
        if self.enabled {
            for c in self.sources.iter().chain(&self.subs).chain([&self.master]) {
                c.visit_controls(self.panning, |_, _, _, _| count += 1);
            }
        }
        count
    }

    pub(super) fn read(
        root: &Element,
        parameter_ids: &super::migration::ParameterIds,
        warnings: &mut Vec<Issue>,
    ) -> Result<Self> {
        let node = root.one("mixer");
        let mut result = Self {
            law: DEFAULT_PAN_LAW_DB,
            profile: LEGACY_METER_PROFILE.into(),
            ..Self::default()
        };
        if let Some(mixer) = node {
            mixer.shape(
                &["enabled", "panningEnabled", "panLawDb", "panOffCenterBoost"],
                &[
                    "enabled",
                    "enableMeters",
                    "meterProfile",
                    "channelListGroups",
                    "channelList",
                    "channels",
                    "subChannels",
                    "channel",
                    "extraRenderTime",
                ],
                &["channelList"],
            )?;
            result.enabled = read_enabled(mixer, warnings)?;
            result.panning =
                mixer.attr("panningEnabled").is_some() && mixer.attr_bool("panningEnabled")?;
            result.boost = mixer.attr("panOffCenterBoost").is_some()
                && mixer.attr_bool("panOffCenterBoost")?;
            if mixer.attr("panLawDb").is_some() {
                result.law = mixer.attr_number("panLawDb")?;
                fixed_attr(mixer, "panLawDb", PAN_LAWS_DB.contains(&result.law))?;
            }
            if let Some(meters) = mixer.one("enableMeters") {
                result.meters = meters.boolean()?;
            }
            if let Some(profile) = mixer.one("meterProfile") {
                let key = profile
                    .text()?
                    .trim_matches(super::format::is_ecmascript_whitespace);
                fixed_text(profile, METER_PROFILES.contains(&key))?;
                result.profile = key.into();
            }
            if let Some(extra) = mixer.one("extraRenderTime") {
                result.extra = extra.number()?;
                fixed_text(extra, result.extra >= 0.0)?;
            }
            if let Some(groups) = mixer.one("channelListGroups") {
                groups.shape(&[], &["channelList"], &["channelList"])?;
                for list in groups.many("channelList") {
                    list.shape(&["association", "listName"], &["channel"], &["channel"])?;
                    for item in list.many("channel") {
                        result.sources.push(read_channel(
                            item,
                            ChannelRole::GroupedTrack,
                            mixer.attr("enabled").is_some(),
                            warnings,
                        )?);
                    }
                    result.groups.push(Group {
                        association: list
                            .attr("association")
                            .filter(|&a| a != UNLINKED_ASSOCIATION)
                            .map(str::to_owned),
                        name: list
                            .attr("listName")
                            .filter(|&a| a != UNLINKED_ASSOCIATION)
                            .unwrap_or("")
                            .into(),
                        end: result.sources.len(),
                    });
                }
            }
            read_lists(mixer, &mut result, warnings)?;
            if let Some(master) = mixer.one("channel") {
                result.master = read_channel(
                    master,
                    ChannelRole::Master,
                    mixer.attr("enabled").is_some(),
                    warnings,
                )?;
            }
        }
        let mut unique = std::collections::BTreeSet::new();
        for (i, id) in std::iter::once(&mut result.master)
            .chain(&mut result.sources)
            .chain(&mut result.subs)
            .flat_map(|c| {
                let mut ids = c.ids.iter_mut().collect::<Vec<_>>();
                for entry in c.chains.iter_mut().flatten() {
                    match entry {
                        Entry::Send(send) => ids.push(&mut send.id),
                        Entry::Effect(effect) => {
                            ids.extend(effect.parameters.iter_mut().map(|p| &mut p.id))
                        }
                    }
                }
                ids
            })
            .enumerate()
        {
            if id.is_empty() {
                *id = parameter_ids
                    .mixer_id(i)
                    .ok_or_else(|| node.unwrap_or(root).unsupported("missing ID prefix"))?;
            }
            if !unique.insert(id.as_str()) {
                return Err(node.unwrap_or(root).issue(
                    "reference",
                    Some("uniqueId"),
                    None,
                    "Duplicate parameter identity.",
                    "Provide distinct parameter identities and a fresh prefix.",
                ));
            }
        }
        Ok(result)
    }
    pub(super) fn ids(&self) -> [&str; 5] {
        self.master.ids.each_ref().map(String::as_str)
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open(
            "mixer",
            &[
                ("panningEnabled", &self.panning.to_string()),
                ("panLawDb", &super::xml::number(self.law)),
                ("panOffCenterBoost", &self.boost.to_string()),
            ],
        );
        w.leaf("enabled", self.enabled);
        w.leaf("enableMeters", self.meters);
        w.leaf("meterProfile", &self.profile);
        let mut start = 0;
        if !self.groups.is_empty() {
            w.open("channelListGroups", &[]);
            for g in &self.groups {
                write_list(
                    w,
                    g.association.as_deref(),
                    &g.name,
                    None,
                    &self.sources[start..g.end],
                );
                start = g.end;
            }
            w.close("channelListGroups");
        }
        for (i, ((role, name), channels)) in LISTS
            .into_iter()
            .zip([&self.sources[start..], &self.subs[..]])
            .enumerate()
        {
            write_list(
                w,
                self.list_associations[i].as_deref(),
                name,
                Some(role),
                channels,
            );
        }
        self.master.write(w);
        w.leaf("extraRenderTime", double(self.extra));
        w.close("mixer");
    }
}
impl Channel {
    fn write(&self, w: &mut Writer) {
        if self.association.is_empty() {
            w.open("channel", &[]);
        } else {
            w.open("channel", &[("association", &self.association)]);
        }
        w.leaf("name", &self.name);
        w.leaf("outChannel", &self.output);
        for (parameter, value) in PARAMETERS.iter().zip(self.values) {
            w.leaf(parameter.field, double(value));
            if parameter.field == "level"
                && let Some(volume) = self.legacy_volume
            {
                w.leaf("legacyVolume", double(volume));
            }
            if parameter.field == "pan" {
                w.leaf("stereoPanMode", &self.mode);
            }
        }
        w.leaf("muted", self.muted);
        w.leaf("solo", self.solo);
        for (items, bin) in self.chains.iter().zip(["pre", "post"]) {
            if items.is_empty() {
                w.empty("effectsChain", &[("bin", bin)]);
            } else {
                w.open("effectsChain", &[("bin", bin)]);
                for item in items {
                    item.write(w);
                }
                w.close("effectsChain");
            }
        }
        for i in 0..PARAMETERS.len() {
            self.parameter(i)
                .write(w, &self.ids[i], &self.automation[i]);
        }
        w.close("channel");
    }
}
fn write_list(
    w: &mut Writer,
    association: Option<&str>,
    name: &str,
    role: Option<&str>,
    channels: &[Channel],
) {
    let mut attrs = vec![];
    if let Some(a) = association {
        attrs.push(("association", a));
    }
    attrs.push(("listName", name));
    if let Some(r) = role {
        attrs.push(("list", r));
    }
    if channels.is_empty() {
        w.empty("channelList", &attrs);
    } else {
        w.open("channelList", &attrs);
        for channel in channels {
            channel.write(w);
        }
        w.close("channelList");
    }
}

fn read_enabled(mixer: &Element, warnings: &mut Vec<Issue>) -> Result<bool> {
    let current = mixer.one("enabled").map(Element::boolean).transpose()?;
    let Some(raw) = mixer.attr("enabled") else {
        return Ok(current.unwrap_or(true));
    };
    // The old TypeScript writer emitted Boolean.toString(). Its reader
    // treated everything except literal "false" as true, so normalizing
    // spelling or whitespace here could change what the author heard.
    let legacy = raw.parse::<bool>().map_err(|_| {
        mixer.issue(
            "value",
            Some("@enabled"),
            Some(raw),
            "Invalid historical Mixer enabled attribute.",
            "Use exactly true or false.",
        )
    })?;
    if current.is_some_and(|enabled| enabled != legacy) {
        return Err(mixer.issue(
            "conflict",
            Some("@enabled"),
            Some(raw),
            "The historical Mixer enabled attribute disagrees with the enabled element.",
            "Keep one enabled value for the Mixer.",
        ));
    }
    warnings.push(
        mixer
            .issue(
                "P-MIXER-ENABLED",
                Some("@enabled"),
                Some(raw),
                "Loaded the historical TypeScript Mixer enabled attribute.",
                "Saving writes the enabled element.",
            )
            .warning(),
    );
    Ok(legacy)
}

fn read_lists(mixer: &Element, result: &mut Mixer, warnings: &mut Vec<Issue>) -> Result<()> {
    let mut seen = [false; 2];
    let lists = mixer
        .many("channelList")
        .chain(mixer.one("channels"))
        .chain(mixer.one("subChannels"));
    for list in lists {
        list.shape(
            &["association", "list", "listName"],
            &["channel"],
            &["channel"],
        )?;
        let role = match list.name.as_str() {
            "channelList" => list.require_attr("list")?,
            legacy => legacy,
        };
        let role = if role == "SubChannels" {
            "subChannels"
        } else {
            role
        };
        let Some(index) = LISTS.iter().position(|(name, _)| *name == role) else {
            return Err(list.unsupported("mixer channel list role"));
        };
        if seen[index] {
            return Err(list.issue(
                "conflict",
                Some("@list"),
                Some(role),
                "Competing mixer channel lists.",
                "Keep one list for each role.",
            ));
        }
        seen[index] = true;
        result.list_associations[index] = list
            .attr("association")
            .filter(|&a| a != UNLINKED_ASSOCIATION)
            .map(str::to_owned);
        let (channels, channel_role) = if index == 0 {
            (&mut result.sources, ChannelRole::Orchestra)
        } else {
            (&mut result.subs, ChannelRole::Submix)
        };
        for item in list.many("channel") {
            channels.push(read_channel(
                item,
                channel_role,
                mixer.attr("enabled").is_some(),
                warnings,
            )?);
        }
        if let Some(value) = list.attr("list") {
            fixed_attr(
                list,
                "list",
                value == role || (value == "SubChannels" && role == "subChannels"),
            )?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChannelRole {
    GroupedTrack,
    Orchestra,
    Submix,
    Master,
}

fn read_legacy_volume(
    channel: &Element,
    role: ChannelRole,
    historical_mixer: bool,
    warnings: &mut Vec<Issue>,
) -> Result<Option<f64>> {
    let raw = channel.one("volume");
    let retained = channel.one("legacyVolume");
    if let (Some(volume), Some(_)) = (raw, retained) {
        return Err(volume.issue(
            "conflict",
            None,
            None,
            "Channel has both volume and legacyVolume.",
            "Keep one volume representation matching the mixer format.",
        ));
    }
    let Some(volume) = raw.or(retained) else {
        return Ok(None);
    };
    // The old writer had no grouped tracks. Only its enabled-attribute
    // mixer wrote <volume>; modern saves use a dedicated metadata field.
    if channel.one("level").is_none()
        || raw.is_some() != historical_mixer
        || (historical_mixer && role == ChannelRole::GroupedTrack)
    {
        return Err(volume.unsupported("historical channel volume"));
    }
    let text = volume.text()?;
    let value = volume.parse_number(text, "#text")?;
    if !historical_mixer {
        if value == 1.0 {
            return Err(volume.unsupported("redundant legacyVolume"));
        }
        return Ok(Some(value));
    }
    let (code, message, recovery) = if value == 1.0 {
        (
            "P-MIXER-UNITY",
            "Loaded a historical unity volume alongside the channel level.",
            "Saving keeps the dB level and omits the redundant unity multiplier.",
        )
    } else {
        (
            "P-MIXER-VOLUME",
            "Loaded a historical channel volume separate from the dB level.",
            "Saving preserves it as legacyVolume without changing gain or automation.",
        )
    };
    warnings.push(
        volume
            .issue(code, None, Some(text), message, recovery)
            .warning(),
    );
    Ok((value != 1.0).then_some(value))
}

fn read_channel(
    master: &Element,
    role: ChannelRole,
    historical_mixer: bool,
    warnings: &mut Vec<Issue>,
) -> Result<Channel> {
    master.shape(
        &["association"],
        &[
            "name",
            "outChannel",
            "association",
            "level",
            "volume",
            "legacyVolume",
            "pan",
            "stereoPanMode",
            "panWidth",
            "dualPanLeft",
            "dualPanRight",
            "muted",
            "solo",
            "effectsChain",
            "send",
            "parameter",
        ],
        &["effectsChain", "parameter", "send"],
    )?;
    let mut channel = Channel {
        legacy_volume: read_legacy_volume(master, role, historical_mixer, warnings)?,
        ..Channel::default()
    };
    let name = master.required("name")?;
    channel.name = Channel::canonical_name(name.text()?).into();
    let valid_name = match role {
        ChannelRole::GroupedTrack => true,
        ChannelRole::Orchestra | ChannelRole::Submix => !channel.name.is_empty(),
        ChannelRole::Master => channel.name == MASTER,
    };
    fixed_text(name, valid_name)?;
    channel.output = master.string_or("outChannel", MASTER)?;
    if channel.output == "master" {
        channel.output = MASTER.into();
    }
    if let Some(attr) = master.attr("association") {
        if master.one("association").is_some() {
            return Err(master.unsupported("duplicate association"));
        }
        channel.association = attr.to_owned();
    } else {
        channel.association = master.string_or("association", "")?;
    }
    if channel.association == UNLINKED_ASSOCIATION {
        channel.association.clear();
    }
    channel.mode = master.string_or("stereoPanMode", "balance")?;
    if MixerPanMode::from_name(&channel.mode).is_none() {
        return Err(master.unsupported("stereo pan mode"));
    }
    channel.muted = master.bool_or("muted", false)?;
    channel.solo = master.bool_or("solo", false)?;
    for (i, p) in PARAMETERS.iter().enumerate() {
        if let Some(value) = master.one(p.field) {
            let n = value.number()?;
            fixed_text(value, i == 0 || (0.0..=1.0).contains(&n))?;
            channel.values[i] = n;
        }
    }
    // The only writer of child-form precision used the old mixer switch
    // and predates separate volume metadata and grouped Track strips.
    let early =
        historical_mixer && role != ChannelRole::GroupedTrack && master.one("volume").is_none();
    let mut seen_bins = [false; 2];
    for chain in master.many("effectsChain") {
        chain.shape(&["bin"], &["effect", "send"], &["effect", "send"])?;
        let bin = chain.attr("bin").unwrap_or("post");
        let index = match bin {
            "pre" => 0,
            "post" => 1,
            _ => return Err(chain.unsupported("effects chain bin")),
        };
        if seen_bins[index] {
            return Err(chain.issue(
                "conflict",
                Some("@bin"),
                Some(bin),
                "Competing effect chains.",
                "Keep one chain for each bin.",
            ));
        }
        seen_bins[index] = true;
        if index == 1 && chain.attr("bin").is_some() && master.one("send").is_some() {
            return Err(chain.unsupported("competing direct and post sends"));
        }
        for item in &chain.children {
            channel.chains[index].push(Entry::read(item, early, warnings)?);
        }
    }
    for item in master.many("send") {
        channel.chains[1].push(Entry::read(item, false, warnings)?);
    }
    let mut ids = [None; 5];
    let mut seen = [false; 5];
    for parameter in master.many("parameter") {
        let name = parameter.require_attr("name")?;
        let Some(index) = PARAMETERS.iter().position(|p| p.name == name) else {
            return Err(parameter.unsupported("Master parameter name"));
        };
        if seen[index] {
            return Err(parameter.issue(
                "cardinality",
                Some("@name"),
                Some(name),
                "Duplicate Master parameter.",
                "Keep one parameter with this name.",
            ));
        }
        seen[index] = true;
        // An authored parameter replaces the constructor default. Its
        // omitted label means empty even on a Volume fader.
        channel.labels[index] = parameter.attr("label").unwrap_or_default().to_owned();
        channel.automation[index] = channel
            .parameter(index)
            .read_mixer(parameter, master, early, warnings)?;
        if let Some(id) = parameter.attr("uniqueId") {
            if id.trim().is_empty() {
                return Err(parameter.issue(
                    "value",
                    Some("@uniqueId"),
                    Some(id),
                    "Parameter identity must not be empty.",
                    "Supply a nonempty parameter identity.",
                ));
            }
            if ids.contains(&Some(id)) {
                return Err(parameter.issue(
                    "conflict",
                    Some("@uniqueId"),
                    Some(id),
                    "Duplicate Master parameter identity.",
                    "Supply a distinct identity for each parameter.",
                ));
            }
            ids[index] = Some(id);
        }
    }
    for (automation, value) in channel.automation.iter_mut().zip(channel.values) {
        if !automation.enabled {
            automation.fixed = value;
        }
    }
    channel.ids = ids.map(|id| id.unwrap_or("").to_owned());
    Ok(channel)
}

fn fixed_text(element: &Element, valid: bool) -> Result<()> {
    fixed(element, None, Some(element.text()?), valid)
}

fn fixed_attr(element: &Element, name: &str, valid: bool) -> Result<()> {
    fixed(
        element,
        Some(&format!("@{name}")),
        element.attr(name),
        valid,
    )
}

fn fixed(element: &Element, member: Option<&str>, value: Option<&str>, valid: bool) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(element.issue(
            "value",
            member,
            value,
            "Unsupported mixer setting.",
            "Use supported mixer values.",
        ))
    }
}

struct ReturnRoute {
    target: usize,
    emitted: bool,
}

impl Mixer {
    pub(super) fn render_subs(&self) -> Vec<&Channel> {
        self.render_sub_slots()
            .into_iter()
            .map(|i| &self.subs[i])
            .collect()
    }

    /// Project the proposed chain without touching entries or allocating new
    /// keys. UDO comparisons must identify owners by their original locations.
    pub(super) fn projected_chain<'a>(
        &'a self,
        channel: MixerChannelSlot,
        tap: MixerTap,
        order: EntryOrder<'a>,
    ) -> impl Iterator<Item = (MixerEntryLocation, &'a Entry)> {
        let chain = &self.channel(channel).chains[tap.slot()];
        let same_chain = |at: MixerEntryLocation| at.channel == channel && at.tap == tap;
        let leaving = match order {
            EntryOrder::Move(from, _) if same_chain(from) => Some(from.index),
            _ => None,
        };
        let (start, incoming, origin) = match order {
            EntryOrder::Move(from, to) if same_chain(to) => {
                let moved = &self.channel(from.channel).chains[from.tap.slot()][from.index];
                (to.index, std::slice::from_ref(moved), from)
            }
            // Assign projected owners beyond the old chain. A new member
            // must never look like the displaced owner of its numeric slot.
            EntryOrder::Paste(to, entries) if same_chain(to) => (
                to.index,
                entries,
                MixerEntryLocation {
                    index: chain.len(),
                    ..to
                },
            ),
            _ => (
                0,
                &[][..],
                MixerEntryLocation {
                    channel,
                    tap,
                    index: 0,
                },
            ),
        };
        let len = chain.len() - usize::from(leaving.is_some()) + incoming.len();
        (0..len).map(move |mut index| {
            if index >= start {
                if let Some(entry) = incoming.get(index - start) {
                    return (
                        MixerEntryLocation {
                            index: origin.index + (index - start),
                            ..origin
                        },
                        entry,
                    );
                }
                index -= incoming.len();
            }
            index += usize::from(leaving.is_some_and(|from| index >= from));
            (
                MixerEntryLocation {
                    channel,
                    tap,
                    index,
                },
                &chain[index],
            )
        })
    }

    pub(super) fn render_sub_slots(&self) -> Vec<usize> {
        self.projected_sub_slots(EntryOrder::Current)
    }

    pub(super) fn projected_sub_slots(&self, order: EntryOrder<'_>) -> Vec<usize> {
        let indices = self
            .subs
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name.as_str(), i))
            .collect::<std::collections::BTreeMap<_, _>>();
        let aliases = self
            .subs
            .iter()
            .enumerate()
            .map(|(i, channel)| (bus_alias(&channel.name), i))
            .collect::<std::collections::BTreeMap<_, _>>();
        let routes: Vec<_> = self
            .subs
            .iter()
            .enumerate()
            .map(|(slot, channel)| {
                let output = aliases.get(&bus_alias(gates::target_name(&channel.output)));
                let sends = MixerTap::ALL
                    .into_iter()
                    .flat_map(|tap| {
                        self.projected_chain(MixerChannelSlot::Submix(slot), tap, order)
                    })
                    .filter_map(|(_, entry)| {
                        let Entry::Send(send) = entry else {
                            return None;
                        };
                        let &target = indices.get(send.target.as_str())?;
                        Some(ReturnRoute {
                            target,
                            emitted: send.enabled,
                        })
                    });
                output
                    .into_iter()
                    .map(|&target| ReturnRoute {
                        target,
                        emitted: true,
                    })
                    .chain(sends)
                    .collect::<Vec<_>>()
            })
            .collect();

        let authored_order = return_order(&routes, true);
        // Bypassed sends still participate in edit validation and preserve
        // the usual render order. Legacy feedback involving a bypassed send
        // can make that order put an emitted edge backwards. Recover only if
        // the emitted graph has a valid order of its own.
        if routes.iter().flatten().any(|edge| !edge.emitted)
            && !emitted_routes_run_forward(&authored_order, &routes)
        {
            let emitted_order = return_order(&routes, false);
            if emitted_routes_run_forward(&emitted_order, &routes) {
                return emitted_order;
            }
        }
        authored_order
    }
}

// Iterative reverse postorder keeps deep projects off the WASM stack.
// Rendering validates forward destinations before emitting routing code.
fn return_order(routes: &[Vec<ReturnRoute>], include_bypassed: bool) -> Vec<usize> {
    let mut seen = vec![false; routes.len()];
    let mut ordered = Vec::with_capacity(routes.len());
    for root in 0..routes.len() {
        let mut pending = vec![(root, false)];
        while let Some((i, exit)) = pending.pop() {
            if exit {
                ordered.push(i);
                continue;
            }
            if seen[i] {
                continue;
            }
            seen[i] = true;
            pending.push((i, true));
            pending.extend(
                routes[i]
                    .iter()
                    .rev()
                    .filter(|edge| include_bypassed || edge.emitted)
                    .map(|edge| (edge.target, false)),
            );
        }
    }
    ordered.reverse();
    ordered
}

fn emitted_routes_run_forward(order: &[usize], routes: &[Vec<ReturnRoute>]) -> bool {
    let mut ordinals = vec![0; order.len()];
    for (ordinal, &slot) in order.iter().enumerate() {
        ordinals[slot] = ordinal;
    }
    routes.iter().enumerate().all(|(source, edges)| {
        edges
            .iter()
            .filter(|edge| edge.emitted)
            .all(|edge| ordinals[source] < ordinals[edge.target])
    })
}

/// Audio bus spelling shared by Csound generation and authored routing checks.
pub(super) fn bus_alias(name: &str) -> String {
    let mut normalized = String::new();
    let mut space = false;
    for ch in name.chars() {
        if crate::project::format::is_ecmascript_whitespace(ch) {
            if !space {
                normalized.push('_');
            }
            space = true;
        } else {
            space = false;
            normalized.push(ch);
        }
    }
    if !normalized.is_empty()
        && !normalized.starts_with("_bluebus_")
        && normalized
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return normalized;
    }
    format!(
        "_bluebus_{}",
        normalized
            .chars()
            .map(|ch| format!("{:x}", ch as u32))
            .collect::<Vec<_>>()
            .join("_")
    )
}
