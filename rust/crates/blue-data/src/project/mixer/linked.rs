//! Source channels that follow their instrument or Track, as reversible changes.
use super::{Channel, Group, Mixer};
use crate::project::{
    BlueData, EditError,
    editing::identity::{IdentityIndex, MixerChannelKeys},
    score::automation::LayerLines,
};
use std::collections::HashSet;

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ChannelChange {
    Link {
        slot: usize,
        association: String,
        name: String,
    },
    /// `group` is the channel list that receives the channel. A flat source
    /// has none.
    Insert {
        slot: usize,
        group: Option<usize>,
        channel: Box<Channel>,
        keys: MixerChannelKeys,
    },
    Remove {
        slot: usize,
    },
    /// Reorder flat sources.
    Move {
        from: usize,
        to: usize,
    },
    InsertGroup {
        index: usize,
        name: String,
        association: Option<String>,
    },
    /// The channel list must be empty.
    RemoveGroup {
        index: usize,
    },
    StripLines(HashSet<String>),
    RestoreLines(LayerLines),
}

#[cfg(test)]
mod tests;

/// Stage the whole owner edit, including any steps before or after the
/// channel plan. Cloned indexes share the monotonic identity allocator.
/// Only the compact inverse leaves the transaction.
pub(in crate::project) fn atomic<T>(
    project: &mut BlueData,
    index: &mut IdentityIndex,
    edit: impl FnOnce(&mut BlueData, &mut IdentityIndex) -> Result<T, EditError>,
) -> Result<T, EditError> {
    let mut candidate = project.clone();
    let mut keys = index.clone();
    let result = edit(&mut candidate, &mut keys)?;
    *project = candidate;
    *index = keys;
    Ok(result)
}

/// Apply in order and return the changes that reverse them. Nonempty
/// plans run inside the owner's atomic edit, never on published state.
pub(in crate::project) fn swap(
    changes: Vec<ChannelChange>,
    project: &mut BlueData,
    index: &mut IdentityIndex,
) -> Result<Vec<ChannelChange>, EditError> {
    #[cfg(test)]
    let changes = tests::inject_stale_step(changes);
    let mut inverse = changes
        .into_iter()
        .map(|change| change.swap(project, index))
        .collect::<Result<Vec<_>, _>>()?;
    inverse.reverse();
    Ok(inverse)
}

impl ChannelChange {
    fn swap(self, project: &mut BlueData, index: &mut IdentityIndex) -> Result<Self, EditError> {
        const STALE: EditError = EditError::HistoryStateMismatch;
        let mixer = &mut project.mixer;
        Ok(match self {
            Self::Link {
                slot,
                association,
                name,
            } => {
                let channel = mixer.sources.get_mut(slot).ok_or(STALE)?;
                Self::Link {
                    slot,
                    association: std::mem::replace(&mut channel.association, association),
                    name: std::mem::replace(&mut channel.name, name),
                }
            }
            Self::Insert {
                slot,
                group,
                channel,
                keys,
            } => {
                if slot > mixer.sources.len() || group.is_some_and(|g| g >= mixer.groups.len()) {
                    return Err(STALE);
                }
                mixer.sources.insert(slot, *channel);
                if let Some(group) = group {
                    for group in &mut mixer.groups[group..] {
                        group.end += 1;
                    }
                }
                index.insert_mixer_source_channel(slot, keys);
                Self::Remove { slot }
            }
            Self::Remove { slot } => {
                if slot >= mixer.sources.len() {
                    return Err(STALE);
                }
                let group = mixer.group_of(slot);
                if let Some(group) = group {
                    for group in &mut mixer.groups[group..] {
                        group.end -= 1;
                    }
                }
                Self::Insert {
                    slot,
                    group,
                    channel: Box::new(mixer.sources.remove(slot)),
                    keys: index.remove_mixer_source_channel(slot),
                }
            }
            Self::Move { from, to } => {
                if from >= mixer.sources.len() || to >= mixer.sources.len() {
                    return Err(STALE);
                }
                let channel = mixer.sources.remove(from);
                mixer.sources.insert(to, channel);
                let keys = index.remove_mixer_source_channel(from);
                index.insert_mixer_source_channel(to, keys);
                Self::Move { from: to, to: from }
            }
            Self::InsertGroup {
                index: at,
                name,
                association,
            } => {
                if at > mixer.groups.len() {
                    return Err(STALE);
                }
                let end = at.checked_sub(1).map_or(0, |i| mixer.groups[i].end);
                mixer.groups.insert(
                    at,
                    Group {
                        association,
                        name,
                        end,
                    },
                );
                Self::RemoveGroup { index: at }
            }
            Self::RemoveGroup { index: at } => {
                let start = at
                    .checked_sub(1)
                    .and_then(|i| mixer.groups.get(i))
                    .map_or(0, |group| group.end);
                if mixer.groups.get(at).is_none_or(|group| group.end != start) {
                    return Err(STALE);
                }
                let group = mixer.groups.remove(at);
                Self::InsertGroup {
                    index: at,
                    name: group.name,
                    association: group.association,
                }
            }
            Self::StripLines(ids) => Self::RestoreLines(project.strip_automation_lines(&ids)),
            Self::RestoreLines(mut lines) => {
                project.swap_automation_lines(&mut lines);
                Self::RestoreLines(lines)
            }
        })
    }
}

impl Mixer {
    fn group_of(&self, source: usize) -> Option<usize> {
        self.groups.iter().position(|group| group.end > source)
    }

    /// Flat sources follow the channel lists of Track groups.
    pub(in crate::project) fn flat_start(&self) -> usize {
        self.groups.last().map_or(0, |group| group.end)
    }

    /// Sources that belong to Track channel lists.
    pub(in crate::project) fn grouped_sources(&self) -> &[Channel] {
        &self.sources[..self.flat_start()]
    }

    /// Positions of the channel lists for a Track group, with their sources.
    pub(in crate::project) fn channel_lists(
        &self,
        association: &str,
    ) -> Vec<(usize, std::ops::Range<usize>)> {
        let mut start = 0;
        let mut found = vec![];
        for (index, group) in self.groups.iter().enumerate() {
            if group.association.as_deref() == Some(association) {
                found.push((index, start..group.end));
            }
            start = group.end;
        }
        found
    }

    /// Associations of the submixes, Master and the two authored lists.
    pub(in crate::project) fn links_without_instrument(&self) -> impl Iterator<Item = &str> {
        self.list_associations
            .iter()
            .filter_map(Option::as_deref)
            .chain(
                self.subs
                    .iter()
                    .chain([&self.master])
                    .map(|channel| channel.association.as_str()),
            )
    }

    /// Whether something other than a source or a Track channel list uses this
    /// association. Such a link cannot be removed with a Track.
    pub(in crate::project) fn links_beyond_sources(&self, association: &str) -> bool {
        self.links_without_instrument()
            .any(|candidate| candidate.trim() == association)
    }

    /// Controls of the given sources.
    pub(in crate::project) fn source_control_ids(
        &self,
        slots: impl IntoIterator<Item = usize>,
    ) -> HashSet<String> {
        let mut ids = HashSet::new();
        for slot in slots {
            self.sources[slot].visit_controls(true, |id, _, _, _| {
                ids.insert(id.to_owned());
            });
        }
        ids
    }
}

impl BlueData {
    /// Controls that stay when an assignment, some Track instruments and some
    /// sources are removed.
    pub(in crate::project) fn surviving_control_ids(
        &self,
        removed_assignment: Option<usize>,
        removed_tracks: &HashSet<&str>,
        removed_sources: &HashSet<usize>,
    ) -> HashSet<String> {
        let mut ids = HashSet::new();
        for instrument in self
            .assignment
            .iter()
            .enumerate()
            .filter(|(slot, _)| Some(*slot) != removed_assignment)
            .map(|(_, assignment)| &assignment.instrument)
            .chain(
                self.score
                    .track_instruments()
                    .filter(|(track, _)| !removed_tracks.contains(track))
                    .map(|(_, instrument)| instrument),
            )
            .chain(self.machine_instruments())
        {
            ids.extend(
                instrument
                    .automation_parameters()
                    .iter()
                    .map(|parameter| parameter.id.clone()),
            );
        }
        let mixer = &self.mixer;
        for channel in mixer
            .sources
            .iter()
            .enumerate()
            .filter(|(slot, _)| !removed_sources.contains(slot))
            .map(|(_, channel)| channel)
            .chain(&mixer.subs)
            .chain([&mixer.master])
        {
            channel.visit_controls(true, |id, _, _, _| {
                ids.insert(id.to_owned());
            });
        }
        ids
    }
}
