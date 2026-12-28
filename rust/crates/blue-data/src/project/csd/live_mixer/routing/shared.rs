//! An embedded Track has a generated number, but its authority comes from
//! the linked layer and its instrument generation, not from the number.
use super::{MixerChannelSlot, NodeId, ProjectDocument};
use crate::project::{BlueData, PreparedClipScore, instrument::GENERIC};

#[derive(Debug, PartialEq)]
pub(super) struct SharedSources {
    numbers: Vec<u32>,
    track: Option<TrackOwner>,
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
    pub(super) fn track_slot(&self) -> Option<usize> {
        self.track.as_ref().map(|owner| owner.slot)
    }

    pub(super) fn matches_launcher(&self, score: &PreparedClipScore) -> bool {
        let Some(graph) = &score.compiled_graph else {
            return false;
        };
        let Some(owner) = &self.track else {
            return graph.track_instruments.is_empty();
        };
        let number = self.numbers[owner.slot];
        graph.track_instruments.len() == 1
            && graph.emitted_targets.contains(&number)
            && graph.track_instruments.get(&owner.id).is_some_and(|voice| {
                voice.number == number && voice.kind == GENERIC && voice.mark == owner.mark
            })
    }
}

pub(super) struct Layout<'a> {
    numbers: Vec<u32>,
    track: Option<Track<'a>>,
}

struct Track<'a> {
    id: &'a str,
    group: usize,
    row: usize,
    slot: usize,
}

impl Layout<'_> {
    pub(super) fn bind(self, doc: &ProjectDocument) -> Option<SharedSources> {
        let track = if let Some(track) = self.track {
            let index = &doc.identities;
            let group = *index.groups().get(track.group)?;
            let layer = *index.children(group).get(track.row)?;
            let mark = index
                .track_marks()
                .find(|(key, _)| *key == layer)
                .map_or(0, |(_, mark)| mark.scheduled_event_id());
            Some(TrackOwner {
                id: track.id.to_owned(),
                layer,
                group,
                strip: index.mixer_channel_key(MixerChannelSlot::Source(track.slot)),
                slot: track.slot,
                mark,
            })
        } else {
            None
        };
        Some(SharedSources {
            numbers: self.numbers,
            track,
        })
    }
}

pub(super) fn shared_source_owners(project: &BlueData) -> Option<Layout<'_>> {
    let mixer = &project.mixer;
    let mut tracks = project
        .score
        .track_instruments()
        .filter(|(_, voice)| voice.enabled());
    let track = tracks.next();
    // Track binding still proves just one generated writer with at most
    // one Orchestra peer. Numbered Orchestra writers use the strip budget.
    // Only source owners matter here. Pending Subchannels may overflow
    // the next graph without displacing an installed voice.
    if mixer.sources.is_empty()
        || mixer.sources.len() >= super::MAX_SITES / 2
        || (track.is_some() && mixer.sources.len() > 2)
        || tracks.next().is_some()
        || project.assignment.iter().len() + usize::from(track.is_some()) != mixer.sources.len()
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
    let track = if let Some((id, voice)) = track {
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
        // prepare_track_instruments appends this sole voice after all
        // reserved numbers. Cross-check the sealed graph before attachment.
        numbers[slot] = numbers.iter().copied().max()?.checked_add(1)?;
        Some(Track {
            id,
            group,
            row,
            slot,
        })
    } else {
        None
    };
    Some(Layout { numbers, track })
}
