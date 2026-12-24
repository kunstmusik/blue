//! One source channel for each instrument ID. The changes are planned against
//! the arrangement an edit will leave, before anything is written.
use super::{Restore, compare_ids};
use crate::project::{
    BlueData, EditError,
    bsb::editing::project_binding_ids,
    editing::identity::IdentityIndex,
    mixer::{Channel, Mixer, UNLINKED_ASSOCIATION, linked::ChannelChange},
};
use std::collections::HashSet;

#[derive(Clone, Copy)]
struct Row<'a> {
    id: &'a str,
    name: &'a str,
}

/// An ID that a channel association can hold.
fn linkable(id: &str) -> bool {
    !id.is_empty() && id != UNLINKED_ASSOCIATION
}

/// The sources as the planned changes leave them.
struct Sources {
    /// Association and name.
    rows: Vec<(String, String)>,
    flat_start: usize,
}

impl Sources {
    fn linked(&self, id: &str) -> Option<usize> {
        self.rows.iter().position(|(link, _)| link.trim() == id)
    }

    /// The channel linked to an ID, or else the flat channel without a link
    /// that is named after it, as Blue 2 writes it.
    fn channel_of(&self, id: &str) -> Option<usize> {
        if !linkable(id) {
            return None;
        }
        self.linked(id).or_else(|| {
            (self.flat_start..self.rows.len()).find(|&slot| {
                let (link, name) = &self.rows[slot];
                link.trim().is_empty() && name.trim() == id
            })
        })
    }

    /// Where the flat channel of `rows[row]` belongs: after the channels of the
    /// earlier rows and before those of the later ones.
    fn position(&self, rows: &[Row], row: usize) -> Option<usize> {
        let flat = |id: &str| self.linked(id).filter(|&slot| slot >= self.flat_start);
        rows[row + 1..].iter().filter_map(|r| flat(r.id)).min()
    }
}

/// The mixer and automation changes that belong to one arrangement edit.
pub(super) fn follow(
    project: &BlueData,
    index: &IdentityIndex,
    edit: &Restore,
    // Whether the arrangement sorts itself after this edit.
    sorts: bool,
) -> Result<Vec<ChannelChange>, EditError> {
    let assignments = &project.assignment.0;
    let slot_of = |key| {
        index
            .assignment_slot(key)
            .ok_or(EditError::MissingAssignmentTarget)
    };
    let mut rows: Vec<Row> = assignments
        .iter()
        .map(|assignment| Row {
            id: assignment.id.trim(),
            name: &assignment.instrument.name,
        })
        .collect();
    let mut sources = Sources {
        rows: project
            .mixer
            .sources
            .iter()
            .map(|channel| (channel.association.clone(), channel.name.clone()))
            .collect(),
        flat_start: project.mixer.flat_start(),
    };
    let mut changes = vec![];
    let mut reserved: Option<HashSet<String>> = None;
    let mut added = None;
    // An ID that an instrument takes and no other one has.
    let mut taken = None;
    // The ID that moves, with its new value.
    let mut renumbered = None;
    let mut renamed = None;
    match edit {
        Restore::Attach(detached) => {
            let assignment = &detached.assignment;
            rows.insert(
                detached.slot,
                Row {
                    id: &assignment.id,
                    name: &assignment.instrument.name,
                },
            );
            added = Some(assignment);
        }
        Restore::Detach { key, .. } => {
            let slot = slot_of(*key)?;
            let removed = rows.remove(slot);
            let mut ids: HashSet<String> = assignments[slot]
                .instrument
                .automation_parameters()
                .iter()
                .map(|parameter| parameter.id.clone())
                .collect();
            let mut channels = HashSet::new();
            if !rows.iter().any(|row| row.id == removed.id)
                && let Some(channel) = sources.channel_of(removed.id)
            {
                ids.extend(project.mixer.source_control_ids([channel]));
                channels.insert(channel);
                changes.push(ChannelChange::Remove { slot: channel });
                sources.rows.remove(channel);
                if channel < sources.flat_start {
                    sources.flat_start -= 1;
                }
            }
            if !ids.is_empty() {
                let surviving =
                    project.surviving_control_ids(Some(slot), &HashSet::new(), &channels);
                ids.retain(|id| !surviving.contains(id));
                if project.references_automation(&ids.iter().map(String::as_str).collect()) {
                    changes.push(ChannelChange::StripLines(ids));
                }
            }
        }
        Restore::Id { key, id } => {
            let slot = slot_of(*key)?;
            let old = rows[slot].id;
            rows[slot].id = id;
            renumbered = Some((old, id.as_str()));
        }
        // A Track's channel is named after its Track.
        Restore::Name { key, .. } if index.assignment_slot(*key).is_none() => {
            return Ok(changes);
        }
        Restore::Name { key, name } => {
            let row = &mut rows[slot_of(*key)?];
            renamed = Some((row.id, row.name, name.as_str()));
            row.name = name;
        }
        Restore::Enable { .. } | Restore::Convert { .. } | Restore::Replace { .. } => {}
        // Edits inside one instrument leave the arrangement as it is.
        Restore::Bsb { .. } | Restore::BlueX7 { .. } | Restore::Opcode { .. } => {
            return Ok(changes);
        }
    }
    if sorts {
        rows.sort_by(|a, b| compare_ids(a.id, b.id));
    }

    if let Some(id) = added
        .map(|assignment| assignment.id.as_str())
        .or(renumbered.map(|(_, next)| next))
        && rows.iter().filter(|row| row.id == id).count() == 1
    {
        taken = Some(id);
        // Loading would normalize this value and break the link.
        if (renumbered.is_some() && id == UNLINKED_ASSOCIATION)
            || project.mixer.links_beyond_sources(id)
            || !project.mixer.channel_lists(id).is_empty()
        {
            return Err(EditError::ArrangementMixerReference);
        }
        // A leftover channel keeps its settings and gives up the link.
        while let Some(slot) = linkable(id).then(|| sources.linked(id)).flatten() {
            if slot < sources.flat_start {
                return Err(EditError::ArrangementMixerReference);
            }
            let name = sources.rows[slot].1.clone();
            sources.rows[slot].0.clear();
            changes.push(ChannelChange::Link {
                slot,
                association: String::new(),
                name,
            });
        }
    }

    if let Some((old, next)) = renumbered
        && !rows.iter().any(|row| row.id == old)
        && let Some(slot) = sources.channel_of(old)
    {
        let (_, name) = &sources.rows[slot];
        let follows = name == old;
        // Loading would normalize this value and break the link.
        if follows && Channel::canonical_name(next) != next {
            return Err(EditError::ArrangementMixerReference);
        }
        let name = if follows {
            next.to_owned()
        } else {
            name.clone()
        };
        sources.rows[slot] = (next.to_owned(), name.clone());
        changes.push(ChannelChange::Link {
            slot,
            association: next.to_owned(),
            name,
        });
        if slot >= sources.flat_start
            && let Some(row) = rows.iter().position(|row| row.id == next)
        {
            // Keep the flat channels in arrangement order.
            let later = sources.position(&rows, row);
            let earlier = rows[..row]
                .iter()
                .filter_map(|r| sources.linked(r.id))
                .filter(|&s| s >= sources.flat_start)
                .max();
            let to = match (earlier, later) {
                (_, Some(later)) if later < slot => Some(later),
                (Some(earlier), _) if earlier > slot => {
                    Some(later.map_or(sources.rows.len() - 1, |later| later - 1))
                }
                _ => None,
            };
            if let Some(to) = to {
                let moved = sources.rows.remove(slot);
                sources.rows.insert(to, moved);
                changes.push(ChannelChange::Move { from: slot, to });
            }
        }
    }

    if let Some((id, old, new)) = renamed
        && let Some(slot) = sources.channel_of(id)
        && sources.rows[slot].1 == channel_name(old, id)
    {
        // A source needs a name. The ID stands in for an empty one.
        let name = channel_name(new, id).to_owned();
        sources.rows[slot] = (id.to_owned(), name.clone());
        changes.push(ChannelChange::Link {
            slot,
            association: id.to_owned(),
            name,
        });
    }

    for row in 0..rows.len() {
        let Row { id, name } = rows[row];
        if !linkable(id) {
            continue;
        }
        // A leftover never serves an instrument that takes its ID, by link
        // or by name.
        let existing = if taken == Some(id) {
            sources.linked(id)
        } else {
            sources.channel_of(id)
        };
        if let Some(slot) = existing {
            if sources.rows[slot].0.trim().is_empty() {
                sources.rows[slot].0 = id.to_owned();
                changes.push(ChannelChange::Link {
                    slot,
                    association: id.to_owned(),
                    name: sources.rows[slot].1.clone(),
                });
            }
            continue;
        }
        let reserved = reserved.get_or_insert_with(|| {
            let mut ids = project_binding_ids(project);
            ids.extend(
                added
                    .iter()
                    .flat_map(|a| a.instrument.automation_parameters())
                    .map(|parameter| parameter.id.clone()),
            );
            ids
        });
        let slot = sources.position(&rows, row).unwrap_or(sources.rows.len());
        let name = channel_name(name, id);
        let channel =
            Mixer::authored_source_channel(reserved, format!("mixer-instrument-{id}"), name, id);
        sources.rows.insert(slot, (id.to_owned(), name.to_owned()));
        changes.push(ChannelChange::Insert {
            slot,
            group: None,
            channel: Box::new(channel),
            keys: index.allocate_mixer_channel()?,
        });
    }
    Ok(changes)
}

fn channel_name<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.trim().is_empty() {
        id
    } else {
        Channel::canonical_name(name)
    }
}
