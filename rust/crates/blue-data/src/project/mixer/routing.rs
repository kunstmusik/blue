//! Resolves authored outputs and sends for proposed topology changes.
use super::{
    Entry, Mixer, MixerChannelSlot, MixerSendMoveChoice, MixerTap, bus_alias, gates::target_name,
};
use crate::project::editing::identity::{IdentityIndex, NodeId};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fmt,
};

/// Why a stored route needs repair or a proposed destination cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MixerRoutingIssue {
    MissingDestination,
    InvalidDestination,
    InvalidSendAmount,
    AmbiguousDestination,
    SourceDestination,
    Feedback,
    AliasOnly,
    MasterCannotRoute,
}

impl fmt::Display for MixerRoutingIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSendAmount => "Set the send amount between 0 and 1 before moving it",
            Self::InvalidDestination => "Rename the subchannel before using it as a destination",
            Self::MissingDestination => "The mixer destination no longer exists",
            Self::AmbiguousDestination => {
                "The mixer destination shares its audio bus with another subchannel"
            }
            Self::SourceDestination => "Choose a subchannel or Master as the mixer destination",
            Self::Feedback => "This route would create mixer feedback",
            Self::AliasOnly => {
                "Select the subchannel by its current name to repair this legacy output"
            }
            Self::MasterCannotRoute => "Master cannot route to another mixer strip",
        })
    }
}

/// A Subchannel or Master, and the reason to disable it for a particular strip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MixerOutputChoice {
    pub id: String,
    pub name: String,
    pub issue: Option<MixerRoutingIssue>,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) enum RouteKey {
    Output(NodeId),
    Send(NodeId),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct DestinationChange {
    pub key: RouteKey,
    pub name: String,
}

#[derive(Clone)]
struct Strip {
    key: NodeId,
    slot: MixerChannelSlot,
    name: String,
    edges: Vec<DestinationChange>,
}

/// Strip and chain entry keys, including dormant sends. Slots identify strip
/// roles. Comparisons use document keys that survive a splice.
#[derive(Clone)]
pub(super) struct RoutingGraph {
    strips: Vec<Strip>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Destination {
    key: NodeId,
    alias_only: bool,
}

type Resolution = Result<Destination, MixerRoutingIssue>;

pub(super) struct ResolvedGraph<'a> {
    strips: &'a [Strip],
    by_key: HashMap<NodeId, &'a Strip>,
    exact: HashMap<&'a str, Option<NodeId>>,
    aliases: HashMap<String, Option<NodeId>>,
    sources: HashSet<&'a str>,
    routes: HashMap<RouteKey, Resolution>,
    incoming: HashMap<NodeId, Vec<(NodeId, RouteKey)>>,
    ineligible: HashMap<NodeId, MixerRoutingIssue>,
}

impl RoutingGraph {
    pub fn new(mixer: &Mixer, keys: &IdentityIndex) -> Self {
        let strips = mixer
            .channels()
            .map(|(slot, channel)| {
                let key = keys.mixer_channel_key(slot);
                let mut edges = vec![DestinationChange {
                    key: RouteKey::Output(key),
                    name: channel.output.clone(),
                }];
                for tap in MixerTap::ALL {
                    edges.extend(
                        channel.chains[tap.slot()]
                            .iter()
                            .zip(keys.mixer_entry_keys(slot, tap))
                            .filter_map(|(entry, &key)| {
                                let Entry::Send(send) = entry else {
                                    return None;
                                };
                                Some(DestinationChange {
                                    key: RouteKey::Send(key),
                                    name: send.target.clone(),
                                })
                            }),
                    );
                }
                Strip {
                    key,
                    slot,
                    name: channel.name.clone(),
                    edges,
                }
            })
            .collect();
        Self { strips }
    }

    pub fn resolve(&self) -> ResolvedGraph<'_> {
        ResolvedGraph::new(&self.strips)
    }

    pub fn name_conflicts(&self, except: Option<NodeId>, name: &str) -> bool {
        let alias = bus_alias(name);
        self.strips.iter().any(|strip| {
            Some(strip.key) != except
                && (strip.name == name
                    || (!matches!(strip.slot, MixerChannelSlot::Source(_))
                        && bus_alias(&strip.name) == alias))
        })
    }

    // A new default label must leave every existing destination unresolved
    // or bound exactly as before, including a compiled alias-only spelling.
    pub fn references_name(&self, name: &str) -> bool {
        let alias = bus_alias(name);
        self.strips
            .iter()
            .flat_map(|strip| &strip.edges)
            .any(|edge| {
                let existing = target_name(&edge.name);
                existing == name
                    || (matches!(edge.key, RouteKey::Output(_)) && bus_alias(existing) == alias)
            })
    }

    pub fn change_subchannel(
        &self,
        key: NodeId,
        name: Option<&str>,
    ) -> Result<Vec<DestinationChange>, crate::project::EditError> {
        use crate::project::EditError;
        let previous = self.resolve();
        let old_name = previous.by_key[&key].name.as_str();
        let mut proposed = self.clone();
        let mut changed = Vec::new();
        if name.is_none() {
            proposed.strips.retain(|strip| strip.key != key);
        }
        for strip in &mut proposed.strips {
            if strip.key == key {
                strip.name = name.expect("a removed strip is absent").to_owned();
            }
            for edge in &mut strip.edges {
                if edge.name == old_name && previous.exact.get(old_name) == Some(&Some(key)) {
                    edge.name = name.unwrap_or(super::MASTER).to_owned();
                    changed.push(edge.clone());
                }
            }
        }
        let next = proposed.resolve();
        let changed_keys: HashSet<_> = changed.iter().map(|edge| edge.key).collect();
        for strip in next.strips {
            let next_feedback = next.upstream_of(strip.key);
            let previous_feedback = previous.upstream_of(strip.key);
            for edge in &strip.edges {
                let old = previous.routes.get(&edge.key);
                let current = next.routes.get(&edge.key);
                let rewritten = changed_keys.contains(&edge.key);
                // The Master cannot be routed in the editor, but a legacy
                // Master edge still affects solo reachability. Its fixed policy
                // error must not mask acquisition or loss of a destination.
                if strip.slot == MixerChannelSlot::Master && !rewritten {
                    let output = matches!(edge.key, RouteKey::Output(_));
                    if previous.destination(&edge.name, output).ok()
                        != next.destination(&edge.name, output).ok()
                    {
                        return Err(EditError::MixerRouteRetargeting);
                    }
                }
                if rewritten {
                    if let Some(Err(issue)) = current {
                        return Err(EditError::MixerRouting(*issue));
                    }
                } else if old != current {
                    // Renaming the other spelling can repair an alias clash
                    // without changing this edge's unique authored target.
                    // A new match for an orphan or alias-only edge is unsafe.
                    let same_name = matches!((old, current),
                        (Some(Err(MixerRoutingIssue::AmbiguousDestination)), Some(Ok(target)))
                            if !target.alias_only && previous.exact.get(target_name(&edge.name)) == Some(&Some(target.key))
                    );
                    if !same_name
                        && (old.is_some_and(|route| route.is_ok())
                            || current.is_some_and(|route| route.is_ok()))
                    {
                        return Err(EditError::MixerRouteRetargeting);
                    }
                    if let Some(Err(issue)) = current {
                        return Err(EditError::MixerRouting(*issue));
                    }
                }
                let feedback = |route: Option<&Resolution>, upstream: &HashSet<NodeId>| {
                    route.is_some_and(|result| {
                        result.is_ok_and(|target| upstream.contains(&target.key))
                    })
                };
                if feedback(current, &next_feedback)
                    && (rewritten || !feedback(old, &previous_feedback))
                {
                    return Err(EditError::MixerRouting(MixerRoutingIssue::Feedback));
                }
            }
        }
        Ok(changed)
    }
}

impl<'a> ResolvedGraph<'a> {
    fn new(strips: &'a [Strip]) -> Self {
        let by_key = strips.iter().map(|s| (s.key, s)).collect();
        let mut graph = Self {
            strips,
            by_key,
            exact: HashMap::new(),
            aliases: HashMap::new(),
            sources: HashSet::new(),
            routes: HashMap::new(),
            incoming: HashMap::new(),
            ineligible: HashMap::new(),
        };
        for strip in strips {
            if matches!(strip.slot, MixerChannelSlot::Source(_)) {
                graph.sources.insert(&strip.name);
                continue;
            }
            graph
                .exact
                .entry(&strip.name)
                .and_modify(|target| *target = None)
                .or_insert(Some(strip.key));
            graph
                .aliases
                .entry(bus_alias(&strip.name))
                .and_modify(|target| *target = None)
                .or_insert(Some(strip.key));
        }
        for strip in strips {
            let issue = if matches!(strip.slot, MixerChannelSlot::Source(_)) {
                Some(MixerRoutingIssue::SourceDestination)
            } else {
                match graph.destination(&strip.name, false) {
                    Ok(resolved) if resolved.key == strip.key => None,
                    Ok(_) => Some(MixerRoutingIssue::AmbiguousDestination),
                    Err(issue) => Some(issue),
                }
            };
            if let Some(issue) = issue {
                graph.ineligible.insert(strip.key, issue);
            }
            for edge in &strip.edges {
                if strip.slot == MixerChannelSlot::Master
                    && matches!(edge.key, RouteKey::Output(_))
                    && target_name(&edge.name) == super::MASTER
                {
                    continue;
                }
                let resolved = if strip.slot == MixerChannelSlot::Master {
                    Err(MixerRoutingIssue::MasterCannotRoute)
                } else {
                    graph.destination(&edge.name, matches!(edge.key, RouteKey::Output(_)))
                };
                // A damaged project can contain two spellings of one compiled
                // bus. Neither is a legal target, but a unique authored name
                // still carries a dependency, even for a bypassed send.
                let dependency = match resolved {
                    Ok(destination) => Some(destination.key),
                    Err(MixerRoutingIssue::AmbiguousDestination) => {
                        graph.exact.get(target_name(&edge.name)).copied().flatten()
                    }
                    _ => None,
                };
                if let Some(target) = dependency {
                    graph
                        .incoming
                        .entry(target)
                        .or_default()
                        .push((strip.key, edge.key));
                }
                graph.routes.insert(edge.key, resolved);
            }
        }
        graph
    }

    fn destination(&self, name: &str, output: bool) -> Resolution {
        use MixerRoutingIssue::*;
        let name = target_name(name);
        let exact = self.exact.get(name);
        let alias = self.aliases.get(&bus_alias(name));
        if matches!(exact, Some(None)) || matches!(alias, Some(None)) && (output || exact.is_some())
        {
            return Err(AmbiguousDestination);
        }
        if let Some(Some(key)) = exact.or_else(|| output.then_some(alias).flatten())
            && self.by_key[key]
                .name
                .trim_matches(crate::project::format::is_ecmascript_whitespace)
                .is_empty()
        {
            return Err(InvalidDestination);
        }
        if let Some(Some(key)) = exact {
            return Ok(Destination {
                key: *key,
                alias_only: false,
            });
        }
        if output && let Some(Some(key)) = alias {
            return Ok(Destination {
                key: *key,
                alias_only: true,
            });
        }
        Err(if self.sources.contains(name) {
            SourceDestination
        } else {
            MissingDestination
        })
    }

    /// Reverse reachability for a source's proposal is unaffected by replacing
    /// its current output: every path into the source ends at its first visit.
    pub fn upstream_of(&self, source: NodeId) -> HashSet<NodeId> {
        self.upstream_excluding(source, None)
    }

    fn upstream_excluding(&self, source: NodeId, omit: Option<RouteKey>) -> HashSet<NodeId> {
        let mut seen = HashSet::from([source]);
        let mut pending = vec![source];
        while let Some(current) = pending.pop() {
            for &(neighbor, route) in self.incoming.get(&current).into_iter().flatten() {
                if Some(route) != omit && seen.insert(neighbor) {
                    pending.push(neighbor);
                }
            }
        }
        seen
    }

    fn choice_issue(&self, key: NodeId, upstream: &HashSet<NodeId>) -> Option<MixerRoutingIssue> {
        self.ineligible.get(&key).copied().or_else(|| {
            upstream
                .contains(&key)
                .then_some(MixerRoutingIssue::Feedback)
        })
    }

    pub fn validate_master(&self) -> Result<(), crate::project::EditError> {
        self.destination(super::MASTER, false)
            .map(|_| ())
            .map_err(crate::project::EditError::MixerRouting)
    }

    pub fn output_change(
        &self,
        source: NodeId,
        target: NodeId,
    ) -> Result<Option<DestinationChange>, MixerRoutingIssue> {
        let source = self.by_key[&source];
        let target = self.by_key[&target];
        if source.slot == MixerChannelSlot::Master {
            return Err(MixerRoutingIssue::MasterCannotRoute);
        }
        if let Some(issue) = self.choice_issue(target.key, &self.upstream_of(source.key)) {
            return Err(issue);
        }
        Ok(
            (target_name(&source.edges[0].name) != target.name).then(|| DestinationChange {
                key: RouteKey::Output(source.key),
                name: target.name.clone(),
            }),
        )
    }

    pub fn send_destination(&self, send: NodeId) -> Result<NodeId, MixerRoutingIssue> {
        self.routes[&RouteKey::Send(send)].map(|resolved| resolved.key)
    }

    pub fn send_target_name(
        &self,
        source: NodeId,
        target: NodeId,
        moved: Option<NodeId>,
    ) -> Result<String, MixerRoutingIssue> {
        if let Some(issue) = self.send_route_issue(source, target, moved) {
            return Err(issue);
        }
        Ok(self.by_key[&target].name.clone())
    }

    fn send_route_issue(
        &self,
        source: NodeId,
        target: NodeId,
        moved: Option<NodeId>,
    ) -> Option<MixerRoutingIssue> {
        if self.by_key[&source].slot == MixerChannelSlot::Master {
            return Some(MixerRoutingIssue::MasterCannotRoute);
        }
        self.choice_issue(
            target,
            &self.upstream_excluding(source, moved.map(RouteKey::Send)),
        )
    }

    pub fn validate_send_move(
        &self,
        send: NodeId,
        source: NodeId,
    ) -> Result<(), MixerRoutingIssue> {
        if self.by_key[&source].slot == MixerChannelSlot::Master {
            return Err(MixerRoutingIssue::MasterCannotRoute);
        }
        let target = self.send_destination(send)?;
        self.send_route_issue(source, target, Some(send))
            .map_or(Ok(()), Err)
    }

    pub fn send_move_choices(
        &self,
        send: NodeId,
        id: impl Fn(NodeId) -> String,
    ) -> Vec<MixerSendMoveChoice> {
        self.strips
            .iter()
            .map(|strip| MixerSendMoveChoice {
                id: id(strip.key),
                name: strip.name.clone(),
                issue: self.validate_send_move(send, strip.key).err(),
            })
            .collect()
    }

    pub fn project_route(
        &self,
        route: RouteKey,
        upstream: &HashSet<NodeId>,
        id: impl Fn(NodeId) -> String,
    ) -> (Option<String>, Option<MixerRoutingIssue>) {
        match self.routes.get(&route) {
            Some(Ok(target)) => (
                Some(id(target.key)),
                if upstream.contains(&target.key) {
                    Some(MixerRoutingIssue::Feedback)
                } else {
                    target.alias_only.then_some(MixerRoutingIssue::AliasOnly)
                },
            ),
            Some(Err(issue)) => (None, Some(*issue)),
            None => (None, None),
        }
    }

    pub fn destination_choices(
        &self,
        source: NodeId,
        upstream: &HashSet<NodeId>,
        id: impl Fn(NodeId) -> String,
    ) -> Vec<MixerOutputChoice> {
        if self.by_key[&source].slot == MixerChannelSlot::Master {
            return Vec::new();
        }
        self.strips
            .iter()
            .filter(|strip| !matches!(strip.slot, MixerChannelSlot::Source(_)))
            .map(|strip| MixerOutputChoice {
                id: id(strip.key),
                name: strip.name.clone(),
                issue: self.choice_issue(strip.key, upstream),
            })
            .collect()
    }
}
