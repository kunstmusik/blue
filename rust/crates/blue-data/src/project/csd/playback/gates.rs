//! Output routes in the same order as the mixer instruments (MIT TypeScript
//! mixer/mute-solo-policy.ts and blue-data/csd-mixer-codegen.ts). For channels
//! without an association use the persisted level parameter ID in place of the
//! TypeScript process-local Channel counter. Neither is written back into XML.
use super::{CompileError, PlaybackParameter};
use crate::project::{
    LiveControlError, Mixer,
    editing::identity::NodeId,
    mixer::{
        Automation, Channel, Entry,
        gates::{compute_for_channels, destination, resolve_routes},
    },
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGateBindings {
    pub signature: String,
    pub commit_channel: &'static str,
    pub applied_channel: &'static str,
    pub gates: Vec<MixerGate>,
    /// The channels the pass compiled, in gate order, as they were then.
    #[serde(skip)]
    compiled: Arc<Vec<(&'static str, Channel)>>,
    /// The document entry behind each effect identity, which is positional.
    #[serde(skip)]
    effects: Arc<HashMap<String, NodeId>>,
    /// Whether each effect and Send was on, and each channel muted, when the
    /// pass last had it.
    #[serde(skip)]
    pub(in crate::project) last_on: GateHistory,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGate {
    pub ordinal: usize,
    pub bank_symbols: [String; 2],
    pub initial: u8,
    pub locator: GateLocator,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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

/// The Mixer as a running pass hears it.
pub(in crate::project) struct Running {
    /// One value per gate of the pass. `None` once the routes no longer
    /// match it.
    pub values: Option<Vec<u8>>,
    /// Effects and Sends without code in the pass, each with its settings, so
    /// that any change to one shows. Master Post effects are left out, since
    /// the Master chain changes through its own path.
    pub uncompiled: Vec<String>,
    /// Level identities of the channels that the pass has.
    pub heard: HashSet<String>,
}

/// The entry identity of an effect by its channel's level identity, chain and
/// position.
pub(in crate::project) type EntryKeys<'a> = dyn Fn(&str, usize, usize) -> Option<NodeId> + 'a;

pub(in crate::project) type GateHistory = Arc<Mutex<GateMemory>>;

#[derive(Debug, Default)]
pub(in crate::project) struct GateMemory {
    pub revision: u32,
    pub values: HashMap<String, bool>,
}

impl MixerGateBindings {
    // Check the ordered catalog without reading or mutating its live memory.
    pub(in crate::project) fn same_catalog(&self, original: &Self) -> bool {
        Arc::ptr_eq(&self.last_on, &original.last_on)
            && Arc::ptr_eq(&self.compiled, &original.compiled)
            && self.effects == original.effects
            && self.signature == original.signature
            && self.commit_channel == original.commit_channel
            && self.applied_channel == original.applied_channel
            && self.gates == original.gates
    }

    pub(in crate::project) fn memory(
        &self,
    ) -> Result<MutexGuard<'_, GateMemory>, LiveControlError> {
        self.last_on
            .lock()
            .map_err(|_| LiveControlError::StateUnavailable)
    }

    /// Note which entry each compiled effect is, before any edit moves it.
    pub(in crate::project) fn bind_entries(&mut self, keys: &EntryKeys<'_>) {
        let effects = self
            .gates
            .iter()
            .filter(|gate| gate.locator.route == "effect")
            .filter_map(|gate| {
                let level = &self.compiled[gate.locator.channel_ordinal].1.ids[0];
                let tap = usize::from(gate.locator.chain_kind == Some("post"));
                let key = keys(level, tap, gate.locator.chain_index?)?;
                Some((gate.locator.entry_identity.clone(), key))
            })
            .collect();
        self.effects = Arc::new(effects);
    }
}

/// Find the channels of the pass by their level parameter, which no rename,
/// renumber or move changes. `holds` rejects a new control that reuses the
/// identity of one that left.
///
/// A `running` pass keeps the effects, Sends and routes it compiled. Each
/// follows its own entry, or keeps what was last heard once that has gone.
pub(in crate::project) fn running(
    mixer: &Mixer,
    sounding: &MixerGateBindings,
    holds: &dyn Fn(&str) -> bool,
    keys: &EntryKeys<'_>,
    running: bool,
    last_on: &mut HashMap<String, bool>,
    startup_sends: Option<&HashMap<String, bool>>,
) -> Result<Running, LiveControlError> {
    let has: HashSet<_> = sounding
        .gates
        .iter()
        .map(|gate| gate.locator.entry_identity.as_str())
        .collect();
    let current = ordered_channels(mixer);
    let by_level: HashMap<_, _> = current
        .iter()
        .filter(|(_, channel)| holds(&channel.ids[0]))
        .map(|&(kind, channel)| ((kind, channel.ids[0].as_str()), channel))
        .collect();
    let compiled_effects: HashMap<_, _> = (sounding.effects.iter())
        .map(|(identity, key)| (*key, identity.as_str()))
        .collect();
    // What each compiled entry says now, and the entries without code.
    let mut on = HashMap::new();
    let mut uncompiled = vec![];
    for &(kind, channel) in &current {
        for (tap, chain) in channel.chains.iter().enumerate() {
            for (index, entry) in chain.iter().enumerate() {
                match entry {
                    Entry::Send(send) => {
                        let identity = send_identity(&send.id);
                        if !has.contains(identity.as_str()) {
                            let target = destination(mixer, &send.target);
                            let level = send.level;
                            uncompiled
                                .push(format!("{identity}:{target}:{level}:{}", send.enabled));
                        }
                        on.insert(identity, send.enabled);
                    }
                    Entry::Effect(fx) => {
                        let key = keys(&channel.ids[0], tap, index);
                        match key.and_then(|key| compiled_effects.get(&key)) {
                            Some(&identity) => {
                                on.insert(identity.to_owned(), fx.enabled);
                            }
                            None if !(fx.code.is_empty() || kind == "master" && tap == 1) => {
                                uncompiled.push(format!("effect:{key:?}:{}", fx.enabled));
                            }
                            None => {}
                        }
                    }
                }
            }
        }
    }
    let mut heard = HashSet::new();
    // Names and links of instrument channels follow Orchestra edits. The
    // pass knows them as it compiled them.
    let restored: Vec<_> = sounding
        .compiled
        .iter()
        .map(|(kind, old)| {
            let id = old.ids[0].as_str();
            let now = by_level.get(&(*kind, id)).copied();
            if let Some(channel) = now {
                heard.insert(id.to_owned());
                if !running {
                    let mut channel = channel.clone();
                    if *kind == "source" {
                        channel.name.clone_from(&old.name);
                        channel.association.clone_from(&old.association);
                    }
                    return (*kind, channel);
                }
            }
            let mut next = old.clone();
            let muted = format!("mute:{id}");
            match now {
                Some(channel) => {
                    last_on.insert(muted, channel.muted);
                    (next.muted, next.solo) = (channel.muted, channel.solo);
                }
                // A channel that left stays as muted as it was. No button is
                // left to release its Solo, so that no longer counts.
                None => {
                    next.muted = *last_on.get(&muted).unwrap_or(&next.muted);
                    next.solo = false;
                }
            }
            let owner = channel_identity(kind, old);
            for (chain, tap) in next.chains.iter_mut().zip(["pre", "post"]) {
                for (index, entry) in chain.iter_mut().enumerate() {
                    let (identity, enabled) = match entry {
                        Entry::Send(send) => (send_identity(&send.id), &mut send.enabled),
                        Entry::Effect(fx) => {
                            (format!("effect:{owner}:{tap}:{index}"), &mut fx.enabled)
                        }
                    };
                    match on.get(&identity) {
                        Some(&now) => {
                            last_on.insert(identity, now);
                            *enabled = now;
                        }
                        None => *enabled = *last_on.get(&identity).unwrap_or(enabled),
                    }
                    // Native routing owns Send switches. Mask only its gate
                    // image after remembering the authored state for ordinary
                    // playback, including a Send later removed from the strip.
                    if let Entry::Send(send) = entry
                        && let Some(&startup) = startup_sends.and_then(|sends| sends.get(&send.id))
                    {
                        send.enabled = startup;
                    }
                }
            }
            (*kind, next)
        })
        .collect();
    let channels: Vec<_> = restored
        .iter()
        .map(|(kind, channel)| (*kind, channel))
        .collect();
    let compiled = |identity: &str, _| has.contains(identity);
    let next = bindings(&channels, &initial(&channels, &compiled).0, &compiled)
        .map_err(|_| LiveControlError::BindingChanged)?;
    let values = if running {
        // Running projections restore the compiled topology. An output or
        // effect locator could alias a sibling without changing the route
        // signature, so check the exact gate identities and order as well.
        fn identity(gate: &MixerGate) -> (usize, &str) {
            (gate.ordinal, &gate.locator.entry_identity)
        }
        if next.signature != sounding.signature
            || !next
                .gates
                .iter()
                .map(identity)
                .eq(sounding.gates.iter().map(identity))
        {
            return Err(LiveControlError::StateUnavailable);
        }
        Some(next.gates.iter().map(|gate| gate.initial).collect())
    } else {
        (next.signature == sounding.signature).then(|| {
            // Strict projections use authored chains. Effect switches are
            // outside the signature, so match them by owner.
            let next: HashMap<_, _> = next
                .gates
                .iter()
                .map(|gate| (gate.locator.entry_identity.as_str(), gate.initial))
                .collect();
            sounding
                .gates
                .iter()
                .map(|gate| {
                    *next
                        .get(gate.locator.entry_identity.as_str())
                        .unwrap_or(&gate.initial)
                })
                .collect()
        })
    };
    Ok(Running {
        values,
        uncompiled,
        heard,
    })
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
        .collect::<HashMap<_, _>>();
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
        compiled: Arc::new(
            channels
                .iter()
                .map(|&(kind, channel)| (kind, channel.clone()))
                .collect(),
        ),
        effects: Default::default(),
        last_on: Default::default(),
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
