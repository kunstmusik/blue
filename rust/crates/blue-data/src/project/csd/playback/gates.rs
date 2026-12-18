//! Output routes in the same order as the mixer instruments (MIT TypeScript
//! mixer/mute-solo-policy.ts and blue-data/csd-mixer-codegen.ts). For channels
//! without an association use the persisted level parameter ID in place of the
//! TypeScript process-local Channel counter. Neither is written back into XML.
use super::{CompileError, PlaybackParameter};
use crate::project::{
    Mixer,
    mixer::{Automation, Entry},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGateBindings {
    pub signature: String,
    pub commit_channel: &'static str,
    pub applied_channel: &'static str,
    pub gates: Vec<MixerGate>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerGate {
    pub ordinal: usize,
    pub bank_symbols: [String; 2],
    pub initial: u8,
    pub locator: GateLocator,
}
#[derive(Debug, Clone, Serialize)]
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

pub(super) fn build(
    m: &Mixer,
    initial: &[u8],
    start: f64,
    parameters: &mut Vec<PlaybackParameter>,
) -> Result<MixerGateBindings, CompileError> {
    let channels = m
        .sources
        .iter()
        .map(|c| ("source", c))
        .chain(m.render_subs().into_iter().map(|c| ("sub", c)))
        .chain([("master", &m.master)])
        .collect::<Vec<_>>();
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
    for (ordinal, &(kind, c)) in channels.iter().enumerate() {
        let association = c.association.trim();
        let id = &c.ids[0];
        let (identity, entry_identity) = if association.is_empty() {
            (format!("channel:{kind}:{id}"), format!("output:{id}"))
        } else {
            let identity = format!("association:{association}");
            let entry = serde_json::json!({"channel":identity,"route":"output"}).to_string();
            (identity, entry)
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
        for (chain, kind) in c.chains.iter().zip(["pre", "post"]) {
            for (index, entry) in chain.iter().enumerate() {
                let Entry::Send(send) = entry else { continue };
                if send.enabled {
                    add_gate(GateLocator {
                        route: "send",
                        entry_identity: format!("send:{}", send.id),
                        chain_kind: Some(kind),
                        chain_index: Some(index),
                        target_name: Some(if send.target.is_empty() {
                            "Master".into()
                        } else {
                            send.target.clone()
                        }),
                        ..output.clone()
                    });
                }
            }
        }
        add_gate(output);
    }
    append_parameters(m, start, parameters);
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
    let edges = gates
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
        for entry in c.chains.iter().flatten() {
            match entry {
                Entry::Effect(fx) => {
                    for param in &fx.parameters {
                        append(
                            &param.id,
                            &param.name,
                            param.automation.fixed,
                            &param.automation,
                        );
                    }
                }
                Entry::Send(send) => append(&send.id, "Send Amount", send.level, &send.automation),
            }
        }
        let fields = ["Volume", "Pan", "Width", "Dual Left", "Dual Right"];
        for (i, name) in fields
            .into_iter()
            .enumerate()
            .take(if m.panning { 5 } else { 1 })
        {
            append(&c.ids[i], name, c.values[i], &c.automation[i]);
        }
    }
}
