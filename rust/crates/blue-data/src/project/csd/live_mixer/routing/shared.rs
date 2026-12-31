//! An embedded Track has a generated number, but its authority comes from
//! the linked layer and its instrument generation, not from the number.
use super::{MixerChannelSlot, NodeId, ProjectDocument};
use crate::project::{BlueData, PreparedClipScore, instrument::GENERIC};

#[derive(Debug, PartialEq)]
pub(super) struct SharedSources {
    numbers: Vec<u32>,
    tracks: Vec<TrackOwner>,
}

#[derive(Debug, PartialEq)]
struct TrackOwner {
    id: String,
    layer: NodeId,
    group: NodeId,
    strip: NodeId,
    slot: usize,
    mark: u64,
}

impl SharedSources {
    pub(super) fn has_tracks(&self) -> bool {
        !self.tracks.is_empty()
    }

    pub(super) fn owns_track_slot(&self, slot: MixerChannelSlot) -> bool {
        self.tracks
            .iter()
            .any(|owner| slot == MixerChannelSlot::Source(owner.slot))
    }

    pub(super) fn matches_launcher(&self, score: &PreparedClipScore) -> bool {
        let Some(graph) = &score.compiled_graph else {
            return false;
        };
        graph.track_instruments.len() == self.tracks.len()
            && self.tracks.iter().all(|owner| {
                let number = self.numbers[owner.slot];
                graph.emitted_targets.contains(&number)
                    && graph.track_instruments.get(&owner.id).is_some_and(|voice| {
                        voice.number == number && voice.kind == GENERIC && voice.mark == owner.mark
                    })
            })
    }
}

pub(super) struct Layout<'a> {
    numbers: Vec<u32>,
    tracks: Vec<Track<'a>>,
}

struct Track<'a> {
    id: &'a str,
    group: usize,
    row: usize,
    slot: usize,
}

impl Layout<'_> {
    pub(super) fn bind(self, doc: &ProjectDocument) -> Option<SharedSources> {
        let index = &doc.identities;
        let mut tracks = Vec::with_capacity(self.tracks.len());
        for track in self.tracks {
            let group = *index.groups().get(track.group)?;
            let layer = *index.children(group).get(track.row)?;
            let mark = index
                .track_marks()
                .find(|(key, _)| *key == layer)
                .map_or(0, |(_, mark)| mark.scheduled_event_id());
            tracks.push(TrackOwner {
                id: track.id.to_owned(),
                layer,
                group,
                strip: index.mixer_channel_key(MixerChannelSlot::Source(track.slot)),
                slot: track.slot,
                mark,
            });
        }
        Some(SharedSources {
            numbers: self.numbers,
            tracks,
        })
    }
}

pub(super) fn shared_source_owners(project: &BlueData) -> Option<Layout<'_>> {
    let mixer = &project.mixer;
    // Only source owners matter here. Pending Subchannels may overflow
    // the next graph without displacing an installed voice.
    if mixer.sources.is_empty()
        || mixer.sources.len() >= super::MAX_SITES / 2
        || project.assignment.iter().len() > mixer.sources.len()
    {
        return None;
    }

    // Match the stock writer's exact lookup, without admitting a name
    // fallback on another owner's linked strip.
    let mut numbers = vec![0; mixer.sources.len()];
    for assignment in project.assignment.iter() {
        let number = assignment.number()?;
        let id = assignment.id.as_str();
        // The stock fallback chooses the first matching label. Only a
        // unique label is safe for edits, regardless of source order.
        let slot = if let Some(slot) = mixer.source_slot(id) {
            slot
        } else {
            let mut labels = mixer
                .sources
                .iter()
                .enumerate()
                .filter(|(_, ch)| ch.name == id);
            let (slot, _) = labels.next()?;
            if labels.next().is_some() {
                return None;
            }
            slot
        };
        if numbers.contains(&number) || numbers[slot] != 0 || slot < mixer.flat_start() {
            return None;
        }
        let source = &mixer.sources[slot];
        if !source.association.is_empty()
            && (source.association != id
                || project
                    .score
                    .track_addresses()
                    .any(|(_, track)| track == id)
                || mixer
                    .subs
                    .iter()
                    .chain([&mixer.master])
                    .any(|channel| channel.association.trim() == id))
        {
            return None;
        }
        numbers[slot] = number;
    }
    // Match prepare_track_instruments: enabled voices follow all reserved
    // assignment numbers in Score order, independently of Mixer strip order.
    let mut last = numbers.iter().copied().max()?;
    let mut tracks = Vec::new();
    for (id, voice) in project
        .score
        .track_instruments()
        .filter(|(_, voice)| voice.enabled())
    {
        if voice.kind != GENERIC
            || id.is_empty()
            || id.trim() != id
            || mixer.links_beyond_sources(id)
            || mixer
                .sources
                .iter()
                .filter(|ch| ch.association.trim() == id)
                .count()
                != 1
            || project.assignment.iter().any(|a| a.id == id)
        {
            return None;
        }
        let slot = mixer.source_slot(id)?;
        if numbers[slot] != 0 {
            return None;
        }
        let mut layers = project
            .score
            .instrument_track_layers()
            .filter(|(_, _, _, key, _)| *key == id);
        let (group, row, group_id, _, _) = layers.next()?;
        if layers.next().is_some() || project.score.unique_track_group_slot(group_id) != Some(group)
        {
            return None;
        }
        if slot < mixer.flat_start() {
            let lists = mixer.channel_lists(group_id);
            if !matches!(lists.as_slice(), [(_, range)] if range.contains(&slot)) {
                return None;
            }
        } else if mixer.sources[slot].name.trim().is_empty() {
            return None;
        }
        last = last.checked_add(1).filter(|&number| number < u32::MAX)?;
        numbers[slot] = last;
        tracks.push(Track {
            id,
            group,
            row,
            slot,
        });
    }
    // Each writer claimed a distinct slot. Do not admit an orphan strip.
    (project.assignment.iter().len() + tracks.len() == numbers.len())
        .then_some(Layout { numbers, tracks })
}

impl super::LiveMixerRoutingStartup {
    /// Public writer number in each compiled source strip, in Mixer order.
    pub(in crate::project::csd) fn shared_writer_numbers(&self) -> Option<&[u32]> {
        Some(&self.strips.shared_sources.as_ref()?.numbers)
    }
}

impl BlueData {
    /// Re-resolve live links before restoring startup seeds on a projection.
    /// A name-only strip can become ambiguous when promoted to an explicit link.
    pub(in crate::project::csd) fn shared_assignment_numbers(&self) -> Option<Vec<u32>> {
        let layout = shared_source_owners(self)?;
        layout.tracks.is_empty().then_some(layout.numbers)
    }
}
