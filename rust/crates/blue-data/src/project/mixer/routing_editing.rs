//! Validated routing edits and keyed inverse transitions.
use super::{
    Channel, Entry, MixerChannelSlot, MixerEdit,
    routing::{DestinationChange, RouteKey, RoutingGraph},
    routing_references::project_writers,
};
use crate::project::{
    BlueData, EditError, ProjectDocument,
    bsb::editing::project_binding_ids,
    editing::identity::{MixerChannelKeys, MixerEntryLocation, NodeId},
    format::is_ecmascript_whitespace,
    xml::valid_text,
};
use std::{collections::HashSet, mem};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum RoutingAction {
    Edges(Vec<DestinationChange>),
    Rename {
        key: NodeId,
        name: String,
        edges: Vec<DestinationChange>,
    },
    Remove {
        key: NodeId,
        edges: Vec<DestinationChange>,
    },
    Restore {
        index: usize,
        keys: MixerChannelKeys,
        channel: Box<Channel>,
        edges: Vec<DestinationChange>,
    },
}

#[derive(Clone, Copy)]
enum DestinationSlot {
    Output(MixerChannelSlot),
    Send(MixerEntryLocation),
}

impl ProjectDocument {
    pub(super) fn apply_routing_edit(
        &mut self,
        edit: &MixerEdit,
    ) -> Result<Option<RoutingAction>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let graph = RoutingGraph::new(&project.mixer, &self.identities);
        let mut action = match edit {
            MixerEdit::AddSubchannel {} => {
                let mut n = project
                    .mixer
                    .subs
                    .iter()
                    .map(|channel| &channel.name)
                    .collect::<HashSet<_>>()
                    .len()
                    + 1;
                let stored = stored_bsb_targets(project, None);
                let writers = project_writers(project, None);
                let name = loop {
                    let candidate = format!("SubChannel{n}");
                    if !graph.name_conflicts(None, &candidate)
                        && !graph.references_name(&candidate)
                        && !stored.contains(candidate.as_str())
                        && !writers.contains(&candidate)
                    {
                        break candidate;
                    }
                    n += 1;
                };
                graph.resolve().validate_master()?;
                let mut channel = Channel {
                    name,
                    ..Channel::default()
                };
                let mut reserved = project_binding_ids(project);
                let revision = self.revision();
                let mut fresh = (0..).map(|i| format!("mixer-subchannel-{revision}-parameter-{i}"));
                channel.ids = std::array::from_fn(|_| {
                    fresh
                        .find(|id| reserved.insert(id.clone()))
                        .expect("finite binding set")
                });
                RoutingAction::Restore {
                    index: project.mixer.subs.len(),
                    keys: self.identities.allocate_mixer_channel()?,
                    channel: Box::new(channel),
                    edges: vec![],
                }
            }
            MixerEdit::RenameSubchannel { target, name } => {
                let (key, index) = self.resolve_subchannel(target)?;
                let channel = &project.mixer.subs[index];
                if !valid_text(name) {
                    return Err(EditError::InvalidMixerSubchannelName);
                }
                let name = name.trim_matches(is_ecmascript_whitespace);
                if channel.name == name {
                    return Ok(None);
                }
                if name.is_empty() || matches!(name, "Master" | "master" | "null") {
                    return Err(EditError::InvalidMixerSubchannelName);
                }
                if graph.name_conflicts(Some(key), name) {
                    return Err(EditError::DuplicateMixerSubchannelName);
                }
                protect_subchannel_references(project, index, Some(name))?;
                RoutingAction::Rename {
                    key,
                    name: name.to_owned(),
                    edges: graph.change_subchannel(key, Some(name))?,
                }
            }
            MixerEdit::RemoveSubchannel { target } => {
                let (key, index) = self.resolve_subchannel(target)?;
                check_return_removal(project, index)?;
                RoutingAction::Remove {
                    key,
                    edges: graph.change_subchannel(key, None)?,
                }
            }
            MixerEdit::SetOutput {
                target,
                destination,
            } => {
                let (source, _) = self.resolve_mixer_channel(target)?;
                let (target, _) = self.resolve_mixer_channel(destination)?;
                let Some(edge) = graph
                    .resolve()
                    .output_change(source, target)
                    .map_err(EditError::MixerRouting)?
                else {
                    return Ok(None);
                };
                RoutingAction::Edges(vec![edge])
            }
            _ => unreachable!("only routing commands reach this handler"),
        };
        self.swap_routing(&mut action)?;
        Ok(Some(action))
    }

    fn resolve_subchannel(&self, target: &str) -> Result<(NodeId, usize), EditError> {
        match self.resolve_mixer_channel(target)? {
            (key, MixerChannelSlot::Submix(index)) => Ok((key, index)),
            _ => Err(EditError::MixerSubchannelRequired),
        }
    }

    pub(super) fn swap_routing(&mut self, action: &mut RoutingAction) -> Result<(), EditError> {
        // Resolve edge owners before touching any slot. A return splice is
        // the final step and can move the slots of its surviving neighbors.
        match action {
            RoutingAction::Edges(edges) => self.swap_destinations(edges)?,
            RoutingAction::Rename { key, name, edges } => {
                let index = self.routing_history_slot(*key)?;
                self.swap_destinations(edges)?;
                mem::swap(
                    &mut self.current.as_mut().unwrap().mixer.subs[index].name,
                    name,
                );
            }
            RoutingAction::Remove { key, edges } => {
                let index = self.routing_history_slot(*key)?;
                self.swap_destinations(edges)?;
                let channel = self.current.as_mut().unwrap().mixer.subs.remove(index);
                let keys = self.identities.remove_mixer_channel(index);
                debug_assert_eq!(*key, keys.key);
                *action = RoutingAction::Restore {
                    index,
                    keys,
                    channel: Box::new(channel),
                    edges: mem::take(edges),
                };
            }
            RoutingAction::Restore {
                index,
                keys,
                channel,
                edges,
            } => {
                if *index > self.project().unwrap().mixer.subs.len()
                    || self.identities.mixer_channel_slot(keys.key).is_some()
                {
                    return Err(EditError::HistoryStateMismatch);
                }
                self.swap_destinations(edges)?;
                self.current
                    .as_mut()
                    .unwrap()
                    .mixer
                    .subs
                    .insert(*index, (**channel).clone());
                self.identities.insert_mixer_channel(*index, keys.clone());
                *action = RoutingAction::Remove {
                    key: keys.key,
                    edges: mem::take(edges),
                };
            }
        }
        Ok(())
    }

    fn routing_history_slot(&self, key: NodeId) -> Result<usize, EditError> {
        if let Some(MixerChannelSlot::Submix(index)) = self.identities.mixer_channel_slot(key) {
            return Ok(index);
        }
        Err(EditError::HistoryStateMismatch)
    }

    fn swap_destinations(&mut self, edges: &mut [DestinationChange]) -> Result<(), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let resolved = edges
            .iter()
            .map(|edge| match edge.key {
                RouteKey::Output(key) => self
                    .identities
                    .mixer_channel_slot(key)
                    .map(DestinationSlot::Output),
                RouteKey::Send(key) => self
                    .identities
                    .mixer_entry_location(key)
                    .filter(|at| {
                        matches!(
                            project.mixer.channel(at.channel).chains[at.tap.slot()][at.index],
                            Entry::Send(_)
                        )
                    })
                    .map(DestinationSlot::Send),
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(EditError::HistoryStateMismatch)?;
        let mixer = &mut self.current.as_mut().unwrap().mixer;
        for (edge, slot) in edges.iter_mut().zip(resolved) {
            let destination = match slot {
                DestinationSlot::Output(slot) => &mut mixer.channel_mut(slot).output,
                DestinationSlot::Send(at) => {
                    let Entry::Send(send) =
                        &mut mixer.channel_mut(at.channel).chains[at.tap.slot()][at.index]
                    else {
                        unreachable!("a send was resolved before publication");
                    };
                    &mut send.target
                }
            };
            mem::swap(destination, &mut edge.name);
        }
        Ok(())
    }
}

fn stored_bsb_targets(project: &BlueData, removed: Option<usize>) -> HashSet<&str> {
    project
        .assignment
        .iter()
        .map(|assignment| &assignment.instrument)
        .chain(
            project
                .score
                .track_instruments()
                .map(|(_, instrument)| instrument),
        )
        .chain(project.machine_instruments())
        .flat_map(|instrument| instrument.bsb_subchannel_targets())
        .chain(
            project
                .mixer
                .channels()
                .filter(
                    |(slot, _)| !matches!(slot, MixerChannelSlot::Submix(i) if Some(*i) == removed),
                )
                .flat_map(|(_, channel)| channel.chains.iter().flatten())
                .filter_map(|entry| match entry {
                    Entry::Effect(effect) => Some(effect.interface.root.subchannel_targets()),
                    Entry::Send(_) => None,
                })
                .flatten(),
        )
        .collect()
}

fn protect_subchannel_references(
    project: &BlueData,
    index: usize,
    next: Option<&str>,
) -> Result<(), EditError> {
    let channel = &project.mixer.subs[index];
    if !channel.association.is_empty()
        && project
            .score
            .track_addresses()
            .any(|(_, track)| track == channel.association)
    {
        return Err(EditError::MixerTrackReference);
    }
    let stored = stored_bsb_targets(project, next.is_none().then_some(index));
    // A stored choice may be expanded as a bus alias by a Csound writer,
    // but the widget itself keeps its original exact authored name.
    if stored.contains(channel.name.as_str()) || next.is_some_and(|name| stored.contains(name)) {
        return Err(EditError::MixerBsbReference);
    }
    project_writers(project, next.is_none().then_some(index)).guard_change(&channel.name, next)
}

/// Also qualify the original compilation, before later edits can hide a
/// writer or reference that the running orchestra still holds.
pub(in crate::project) fn check_return_removal(
    project: &BlueData,
    index: usize,
) -> Result<(), EditError> {
    protect_removed_controls(project, index)?;
    protect_subchannel_references(project, index, None)
}

fn protect_removed_controls(project: &BlueData, index: usize) -> Result<(), EditError> {
    let mut ids = HashSet::new();
    let mut has_curve = false;
    project.mixer.subs[index].visit_controls(true, |id, _, _, automation| {
        ids.insert(id);
        has_curve |= automation.enabled || !automation.points.is_empty();
    });
    if has_curve || project.references_automation(&ids) {
        return Err(EditError::MixerAutomationReference);
    }
    Ok(())
}
