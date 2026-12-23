//! Output routes in the same order as the mixer instruments (MIT TypeScript
//! mixer/mute-solo-policy.ts and blue-data/csd-mixer-codegen.ts). For channels
//! without an association use the persisted level parameter ID in place of the
//! TypeScript process-local Channel counter. Neither is written back into XML.
use super::{CompileError, PlaybackParameter};
use crate::project::{
    Mixer,
    mixer::{
        Automation, Channel, Entry,
        gates::{compute_for_channels, resolve_routes},
    },
};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGateBindings {
    pub signature: String,
    pub commit_channel: &'static str,
    pub applied_channel: &'static str,
    pub gates: Vec<MixerGate>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGate {
    pub ordinal: usize,
    pub bank_symbols: [String; 2],
    pub initial: u8,
    pub locator: GateLocator,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateLocator {
    pub route: &'static str,
    pub channel_ordinal: usize,
    pub channel_kind: &'static str,
    pub channel_identity: String,
    pub entry_identity: String,
    pub association: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain_kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
}

#[derive(Serialize)]
struct Node<'a> {
    ordinal: usize,
    kind: &'static str,
    identity: String,
    name: &'a str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Edge<'a> {
    gate_ordinal: usize,
    source_ordinal: usize,
    source_identity: &'a str,
    kind: &'static str,
    chain_kind: &'static str,
    chain_index: i32,
    entry_identity: &'a str,
    target_ordinal: Option<usize>,
    target_identity: &'a str,
    target_name: &'a str,
}
#[derive(Serialize)]
struct Routes<'a> {
    nodes: &'a [Node<'a>],
    edges: Vec<Edge<'a>>,
}

type Channels<'a> = [(&'static str, &'a Channel)];

/// Whether the pass has code for an effect or Send, given its identity and
/// whether it is switched on.
pub(in crate::project) type Compiled<'a> = dyn Fn(&str, bool) -> bool + 'a;

pub(in crate::project) fn channel_identity(kind: &str, c: &Channel) -> String {
    match c.association.trim() {
        "" => format!("channel:{kind}:{}", c.ids[0]),
        association => format!("association:{association}"),
    }
}

pub(in crate::project) fn send_identity(id: &str) -> String {
    format!("send:{id}")
}

/// The Mixer switches as a running pass hears them: one value per gate of
/// `compiled`, in order. `None` once the routes no longer match it.
pub(in crate::project) fn running(
    mixer: &Mixer,
    sounding: &MixerGateBindings,
) -> Result<Option<Vec<u8>>, CompileError> {
    let has: std::collections::HashSet<_> = sounding
        .gates
        .iter()
        .map(|gate| gate.locator.entry_identity.as_str())
        .collect();
    let channels = ordered_channels(mixer);
    let compiled = |identity: &str, _| has.contains(identity);
    let next = bindings(&channels, &initial(&channels, &compiled).0, &compiled)?;
    if next.signature != sounding.signature {
        return Ok(None);
    }
    // Effect switches are no part of the signature, so match them by owner.
    let next: std::collections::HashMap<_, _> = next
        .gates
        .iter()
        .map(|gate| (gate.locator.entry_identity.as_str(), gate.initial))
        .collect();
    Ok(Some(
        sounding
            .gates
            .iter()
            .map(|gate| {
                *next
                    .get(gate.locator.entry_identity.as_str())
                    .unwrap_or(&gate.initial)
            })
            .collect(),
    ))
}

/// Effects and Sends that are on but have no code in the pass. Master Post
/// effects are left out, since the Master chain changes through its own path.
pub(in crate::project) fn uncompiled(mixer: &Mixer, sounding: &MixerGateBindings) -> Vec<String> {
    let has: std::collections::HashSet<_> = sounding
        .gates
        .iter()
        .map(|gate| gate.locator.entry_identity.as_str())
        .collect();
    let mut missing = vec![];
    for (kind, channel) in ordered_channels(mixer) {
        let owner = channel_identity(kind, channel);
        for (chain, tap) in channel.chains.iter().zip(["pre", "post"]) {
            for (index, entry) in chain.iter().enumerate() {
                let identity = match entry {
                    Entry::Send(send) if send.enabled => send_identity(&send.id),
                    Entry::Effect(fx)
                        if fx.enabled
                            && !fx.code.is_empty()
                            && !(kind == "master" && tap == "post") =>
                    {
                        format!("effect:{owner}:{tap}:{index}")
                    }
                    _ => continue,
                };
                if !has.contains(identity.as_str()) {
                    missing.push(identity);
                }
            }
        }
    }
    missing
}

/// Route gates first, then one gate for each compiled effect.
/// The second value counts the route gates.
pub(in crate::project) fn initial(
    channels: &Channels<'_>,
    compiled: &Compiled<'_>,
) -> (Vec<u8>, usize) {
    let refs: Vec<_> = channels.iter().map(|&(_, channel)| channel).collect();
    let routes = resolve_routes(&refs);
    // Mute and solo selection sees only the Sends that are on.
    let mut selected = compute_for_channels(&refs, &routes).gates.into_iter();
    let mut values = Vec::new();
    let mut effects = Vec::new();
    for &(kind, channel) in channels {
        let owner = channel_identity(kind, channel);
        for (chain, tap) in channel.chains.iter().zip(["pre", "post"]) {
            for (index, entry) in chain.iter().enumerate() {
                match entry {
                    Entry::Send(send) => {
                        let on = send.enabled.then(|| selected.next().unwrap_or(0));
                        if compiled(&send_identity(&send.id), send.enabled) {
                            values.push(on.unwrap_or(0));
                        }
                    }
                    Entry::Effect(fx) => {
                        let identity = format!("effect:{owner}:{tap}:{index}");
                        if !fx.code.is_empty() && compiled(&identity, fx.enabled) {
                            effects.push(u8::from(fx.enabled));
                        }
                    }
                }
            }
        }
        values.push(selected.next().unwrap_or(0));
    }
    let routes = values.len();
    values.extend(effects);
    (values, routes)
}

pub(super) fn build(
    m: &Mixer,
    values: &[u8],
    compiled: &Compiled<'_>,
    switched: bool,
    start: f64,
    parameters: &mut Vec<PlaybackParameter>,
) -> Result<MixerGateBindings, CompileError> {
    append_parameters(m, start, parameters);
    let channels = ordered_channels(m);
    if switched {
        return bindings(&channels, values, compiled);
    }
    bindings(&channels, values, &|identity, enabled| {
        enabled && identity.starts_with("send:")
    })
}

pub(in crate::project) fn ordered_channels(m: &Mixer) -> Vec<(&'static str, &Channel)> {
    m.sources
        .iter()
        .map(|c| ("source", c))
        .chain(m.render_subs().into_iter().map(|c| ("sub", c)))
        .chain([("master", &m.master)])
        .collect()
}

fn bindings(
    channels: &Channels<'_>,
    initial: &[u8],
    compiled: &Compiled<'_>,
) -> Result<MixerGateBindings, CompileError> {
    let mut gates = vec![];
    let mut add_gate = |locator: GateLocator| {
        let ordinal = gates.len();
        gates.push(MixerGate {
            ordinal,
            bank_symbols: [0, 1].map(|i| format!("gk_blue_mixgate_{ordinal}_{i}")),
            initial: initial.get(ordinal).copied().unwrap_or(0),
            locator,
        });
    };
    let mut nodes = vec![];
    let mut effects = vec![];
    for (ordinal, &(kind, c)) in channels.iter().enumerate() {
        let association = c.association.trim();
        let identity = channel_identity(kind, c);
        let entry_identity = if association.is_empty() {
            format!("output:{}", c.ids[0])
        } else {
            serde_json::json!({"channel":identity,"route":"output"}).to_string()
        };
        nodes.push(Node {
            ordinal,
            kind,
            identity: identity.clone(),
            name: &c.name,
        });
        let output = GateLocator {
            route: "output",
            channel_ordinal: ordinal,
            channel_kind: kind,
            channel_identity: identity,
            entry_identity,
            association: association.into(),
            chain_kind: None,
            chain_index: None,
            target_name: None,
        };
        for (chain, tap) in c.chains.iter().zip(["pre", "post"]) {
            for (index, entry) in chain.iter().enumerate() {
                let locator = GateLocator {
                    chain_kind: Some(tap),
                    chain_index: Some(index),
                    ..output.clone()
                };
                match entry {
                    Entry::Send(send) if compiled(&send_identity(&send.id), send.enabled) => {
                        add_gate(GateLocator {
                            route: "send",
                            entry_identity: send_identity(&send.id),
                            target_name: Some(if send.target.is_empty() {
                                "Master".into()
                            } else {
                                send.target.clone()
                            }),
                            ..locator
                        });
                    }
                    Entry::Effect(fx) => {
                        let identity = format!("effect:{}:{tap}:{index}", locator.channel_identity);
                        if !fx.code.is_empty() && compiled(&identity, fx.enabled) {
                            effects.push(GateLocator {
                                route: "effect",
                                entry_identity: identity,
                                ..locator
                            });
                        }
                    }
                    Entry::Send(_) => {}
                }
            }
        }
        add_gate(output);
    }
    // Effect switches are no route edges and follow every route gate.
    let routes = gates.len();
    for locator in effects {
        let ordinal = gates.len();
        gates.push(MixerGate {
            ordinal,
            bank_symbols: [0, 1].map(|i| format!("gk_blue_mixgate_{ordinal}_{i}")),
            initial: initial.get(ordinal).copied().unwrap_or(0),
            locator,
        });
    }
    if initial.len() != gates.len() {
        return Err(CompileError::new(
            "/blueData/mixer",
            "Route graph does not match emitted gates.",
        ));
    }
    let ordinals = nodes
        .iter()
        .map(|n| (n.name, n.ordinal))
        .collect::<std::collections::HashMap<_, _>>();
    let edges = gates[..routes]
        .iter()
        .map(|gate| {
            let loc = &gate.locator;
            let i = loc.channel_ordinal;
            let c = channels[i].1;
            let target_name = loc
                .target_name
                .as_deref()
                .unwrap_or(if c.output.is_empty() {
                    "Master"
                } else {
                    &c.output
                });
            let target_ordinal = ordinals.get(target_name).copied();
            Edge {
                gate_ordinal: gate.ordinal,
                source_ordinal: i,
                source_identity: &nodes[i].identity,
                kind: loc.route,
                chain_kind: loc.chain_kind.unwrap_or("post"),
                chain_index: loc.chain_index.map_or(-1, |j| j as i32),
                entry_identity: &loc.entry_identity,
                target_ordinal,
                target_identity: target_ordinal.map_or("", |j| &nodes[j].identity),
                target_name,
            }
        })
        .collect();
    let signature = serde_json::to_string(&Routes {
        nodes: &nodes,
        edges,
    })
    .map_err(|e| CompileError::new("/blueData/mixer", e.to_string()))?;
    Ok(MixerGateBindings {
        signature,
        commit_channel: "gk_blue_mixgate_commit",
        applied_channel: "gk_blue_mixgate_applied",
        gates,
    })
}

// Parameter names follow authored order, independent of topological route order.
fn append_parameters(m: &Mixer, start: f64, parameters: &mut Vec<PlaybackParameter>) {
    let mut append = |id: &str, name: &str, fixed: f64, automation: &Automation| {
        parameters.push(PlaybackParameter::control(
            parameters.len(),
            id,
            name,
            fixed,
            automation,
            start,
        ));
    };
    for c in m.sources.iter().chain(&m.subs).chain([&m.master]) {
        c.visit_controls(m.panning, &mut append);
    }
}
