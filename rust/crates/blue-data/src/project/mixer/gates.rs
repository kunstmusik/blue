//! Pure mixer mute/solo route policy shared by CSD compilation and UI projections.
//! Matches `packages/blue-data/src/mixer/mute-solo-policy.ts`:
//! - Explicit mute blocks every outgoing route of a channel (sends and output).
//! - Explicit non-master solos select edges on paths leaving and reaching each solo.
//!   Reverse traversal still includes incoming edges from unmuted sources into a
//!   muted solo, even though that muted solo blocks every route toward Master.
//! - Master solo is retained compatibility data and never participates in discovery.
use super::{Channel, Entry, MASTER, Mixer, MixerChannelSlot};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::project) struct ChannelGateIndicator {
    pub solo_available: bool,
    pub solo_effective: bool,
    pub output_included: bool,
    pub output_excluded_by_solo: bool,
    pub has_included_send: bool,
    pub has_audible_route: bool,
    pub reaches_audible_output: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeKind {
    Send,
    Output,
}

#[derive(Clone, Copy, Debug)]
struct RouteEdge {
    gate_ordinal: usize,
    source: usize,
    target: Option<usize>,
    kind: EdgeKind,
}

#[derive(Clone, Debug)]
pub(in crate::project) struct ComputedGates {
    pub gates: Vec<u8>,
    pub indicators: Vec<ChannelGateIndicator>,
}

#[derive(Debug)]
pub(in crate::project) struct ChannelRoutes {
    pub sends: Vec<Option<usize>>,
    pub output: Option<usize>,
}

pub(in crate::project) fn target_name(name: &str) -> &str {
    if name.is_empty() { MASTER } else { name }
}

/// The identity of the bus that a route names, which no rename changes. A
/// name that matches no bus stands for itself.
pub(in crate::project) fn destination<'a>(mixer: &'a Mixer, name: &'a str) -> &'a str {
    let name = target_name(name);
    let mut buses = mixer.subs.iter().chain([&mixer.master]);
    buses
        .find(|bus| bus.name == name)
        .map_or(name, |bus| &bus.ids[0])
}

/// Resolve exact authored destinations in the same order as the playback signature.
/// Sources and the Master's authored target participate in selection even when
/// the Csound writer uses different buses or a terminal output.
pub(in crate::project) fn resolve_routes(channels: &[&Channel]) -> Vec<ChannelRoutes> {
    let ordinals: HashMap<_, _> = channels
        .iter()
        .enumerate()
        .map(|(i, channel)| (channel.name.as_str(), i))
        .collect();
    let resolve = |name| ordinals.get(target_name(name)).copied();
    channels
        .iter()
        .map(|channel| ChannelRoutes {
            sends: channel
                .chains
                .iter()
                .flatten()
                .filter_map(|entry| match entry {
                    Entry::Send(send) if send.enabled => Some(resolve(&send.target)),
                    _ => None,
                })
                .collect(),
            output: resolve(&channel.output),
        })
        .collect()
}

/// Sends at either tap precede their owning channel's output gate.
pub(in crate::project) fn compute_for_channels(
    channels: &[&Channel],
    routes: &[ChannelRoutes],
) -> ComputedGates {
    let mut edges = Vec::new();
    for (source, routes) in routes.iter().enumerate() {
        for (target, kind) in routes
            .sends
            .iter()
            .copied()
            .map(|target| (target, EdgeKind::Send))
            .chain([(routes.output, EdgeKind::Output)])
        {
            edges.push(RouteEdge {
                gate_ordinal: edges.len(),
                source,
                target,
                kind,
            });
        }
    }
    compute_edges(channels, &edges)
}

pub(in crate::project) fn indicators_for_mixer(
    mixer: &Mixer,
) -> HashMap<MixerChannelSlot, ChannelGateIndicator> {
    if !mixer.enabled {
        return mixer
            .channels()
            .map(|(slot, _)| {
                (
                    slot,
                    ChannelGateIndicator {
                        solo_available: slot != MixerChannelSlot::Master,
                        ..ChannelGateIndicator::default()
                    },
                )
            })
            .collect();
    }
    let sub_slots = mixer.render_sub_slots();
    let mut slots = Vec::with_capacity(mixer.sources.len() + sub_slots.len() + 1);
    let mut channels = Vec::with_capacity(slots.capacity());
    for (i, c) in mixer.sources.iter().enumerate() {
        slots.push(MixerChannelSlot::Source(i));
        channels.push(c);
    }
    for sub in sub_slots {
        slots.push(MixerChannelSlot::Submix(sub));
        channels.push(&mixer.subs[sub]);
    }
    slots.push(MixerChannelSlot::Master);
    channels.push(&mixer.master);

    let routes = resolve_routes(&channels);
    let computed = compute_for_channels(&channels, &routes);
    slots.into_iter().zip(computed.indicators).collect()
}

fn compute_edges(channels: &[&Channel], edges: &[RouteEdge]) -> ComputedGates {
    let count = channels.len();
    let last = count - 1;
    let muted: Vec<bool> = channels.iter().map(|c| c.muted).collect();

    let mut outgoing: Vec<Vec<RouteEdge>> = vec![Vec::new(); count];
    let mut incoming: Vec<Vec<RouteEdge>> = vec![Vec::new(); count];
    let mut edges_by_source: Vec<Vec<RouteEdge>> = vec![Vec::new(); count];
    for &edge in edges {
        edges_by_source[edge.source].push(edge);
        if !muted[edge.source] {
            outgoing[edge.source].push(edge);
            if let Some(target) = edge.target {
                incoming[target].push(edge);
            }
        }
    }

    let solo_ordinals: Vec<usize> = (0..last).filter(|&i| channels[i].solo).collect();
    let mut included = vec![false; edges.len()];
    if solo_ordinals.is_empty() {
        for &edge in edges {
            if !muted[edge.source] {
                included[edge.gate_ordinal] = true;
            }
        }
    } else {
        for solo in solo_ordinals {
            select_forward(&outgoing, &muted, solo, &mut included);
            select_reverse(&incoming, &muted, solo, &mut included);
        }
    }

    let gates: Vec<u8> = included.iter().map(|&on| u8::from(on)).collect();

    let mut incoming_included: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &edge in edges {
        if gates[edge.gate_ordinal] == 1
            && let Some(target) = edge.target
        {
            incoming_included[target].push(edge.source);
        }
    }

    let mut reaches = vec![false; count];
    let terminal = edges
        .iter()
        .find(|edge| edge.source == last && edge.kind == EdgeKind::Output);
    if terminal.is_some_and(|edge| gates[edge.gate_ordinal] == 1) {
        let mut queue = VecDeque::from([last]);
        reaches[last] = true;
        while let Some(node) = queue.pop_front() {
            for &source in &incoming_included[node] {
                if !reaches[source] {
                    reaches[source] = true;
                    queue.push_back(source);
                }
            }
        }
    }

    let indicators = (0..count)
        .map(|i| {
            let output_included = edges_by_source[i]
                .iter()
                .find(|edge| edge.kind == EdgeKind::Output)
                .is_some_and(|edge| gates[edge.gate_ordinal] == 1);
            let has_included_send = edges_by_source[i]
                .iter()
                .any(|edge| edge.kind == EdgeKind::Send && gates[edge.gate_ordinal] == 1);
            let has_audible_route = edges_by_source[i]
                .iter()
                .any(|edge| gates[edge.gate_ordinal] == 1);
            let is_master = i == last;
            ChannelGateIndicator {
                solo_available: !is_master,
                solo_effective: !is_master && channels[i].solo,
                output_included,
                output_excluded_by_solo: !output_included && !channels[i].muted,
                has_included_send,
                has_audible_route,
                reaches_audible_output: reaches[i],
            }
        })
        .collect();

    ComputedGates { gates, indicators }
}

fn select_forward(
    outgoing: &[Vec<RouteEdge>],
    muted: &[bool],
    start: usize,
    included: &mut [bool],
) {
    let mut visited = vec![false; outgoing.len()];
    visited[start] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        for &edge in &outgoing[node] {
            included[edge.gate_ordinal] = true;
            if let Some(target) = edge.target
                && !visited[target]
                && !muted[target]
            {
                visited[target] = true;
                queue.push_back(target);
            }
        }
    }
}

fn select_reverse(
    incoming: &[Vec<RouteEdge>],
    muted: &[bool],
    start: usize,
    included: &mut [bool],
) {
    let mut visited = vec![false; incoming.len()];
    visited[start] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        for &edge in &incoming[node] {
            included[edge.gate_ordinal] = true;
            if !visited[edge.source] && !muted[edge.source] {
                visited[edge.source] = true;
                queue.push_back(edge.source);
            }
        }
    }
}
