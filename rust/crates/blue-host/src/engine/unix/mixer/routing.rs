//! Qualified routing for the ordinary host's fixed source, return and Master.
//! The route image follows blue-engine's MIT MixerRoutingProtocol contract.
use super::{EffectProposal, EffectSlot, RevisionRequests, wire};
use crate::engine::{
    DeliveryError, EngineError, EngineState, MixerApplied, RoutedMixerEdit,
    unix::{Peer, Request, TICK},
};
use blue_data::project::{LiveMixerRouteStrip, LiveMixerRoutingGraph};
use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Instant,
};

const VERSION: u8 = 1;
const MASTER: u16 = 2;
const RETURN: u16 = 1;
const NO_OUTPUT: u16 = u16::MAX;
const MASTER_POST: usize = MASTER as usize * 2 + 1;
const ROUTING: RevisionRequests = RevisionRequests {
    prepare: Request::RoutePrepare,
    publish: Request::RoutePublish,
    cancel: Request::RouteCancel,
    inspect: Request::RouteInspect,
};

fn malformed() -> EngineError {
    EngineError::Protocol("invalid or inconsistent live mixer routing")
}

pub(in crate::engine) struct Startup {
    document: String,
    revision: u32,
    graph: LiveMixerRoutingGraph,
    post_site: usize,
}

impl Startup {
    pub(in crate::engine) fn new(
        document: &str,
        revision: u32,
        graph: LiveMixerRoutingGraph,
        post_site: usize,
    ) -> Result<Self, EngineError> {
        if !wire::document_id(document) || !qualified(&graph) || post_site != MASTER_POST {
            return Err(EngineError::InvalidInput(
                "Invalid compiled mixer routing layout".into(),
            ));
        }
        Ok(Self {
            document: document.into(),
            revision,
            graph,
            post_site,
        })
    }
}

pub(in crate::engine::unix) struct Session {
    startup: Startup,
    generation: u64,
    base: u64,
    request: u64,
    quantum: u32,
    rate: u32,
    last_frame: Option<u64>,
    strips: [LiveMixerRouteStrip; 3],
    effect: EffectSlot,
}

impl Peer<'_> {
    pub(in crate::engine::unix) fn admit_routing(
        &mut self,
        startup: Startup,
        mut state: EngineState,
        deadline: Instant,
    ) -> Result<EngineState, EngineError> {
        loop {
            let observed = status(self.send(Request::RouteStatus, &[], deadline)?)?;
            if observed.epoch != startup.graph.ingress_epoch
                || observed.strips != startup.graph.strips
                || observed.mixer.generation == 0
                || observed.mixer.audible != 0
            {
                return Err(malformed());
            }
            if let (true, Some(snapshot)) = (observed.mixer.ready, observed.mixer.snapshot) {
                if !observed.mixer.cold
                    || !snapshot.document.is_empty()
                    || snapshot.chains != startup.graph.chains
                    || f64::from(snapshot.rate) != state.sample_rate
                    || state.ksmps == 0
                {
                    return Err(malformed());
                }
                self.routing = Some(Session {
                    strips: startup.graph.strips,
                    startup,
                    generation: observed.mixer.generation,
                    base: 0,
                    request: 0,
                    quantum: state.ksmps,
                    rate: snapshot.rate,
                    last_frame: None,
                    effect: EffectSlot::default(),
                });
                return Ok(state);
            }
            if !state.running {
                return Err(EngineError::Protocol(
                    "live routing did not bind before playback ended",
                ));
            }
            thread::sleep(TICK);
            state = self.state(deadline)?;
        }
    }

    pub(in crate::engine::unix) fn publish_routing(
        &mut self,
        revision: u32,
        edit: RoutedMixerEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let result = session.publish(self, revision, edit, desired, deadline);
        self.routing = Some(session);
        result
    }
}

impl Session {
    fn publish(
        &mut self,
        peer: &mut Peer<'_>,
        revision: u32,
        edit: RoutedMixerEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        if revision <= self.startup.revision {
            return Err(DeliveryError::InvalidInput(
                "Stale project routing revision".into(),
            ));
        }
        let graph = edit.graph;
        if !qualified(&graph) || !self.accepts(&graph) {
            return Err(DeliveryError::Unsupported);
        }
        if desired.load(Ordering::Acquire) != revision {
            return Err(DeliveryError::Fenced);
        }
        let effect = self.effect.propose(edit.effect)?;
        if graph.strips[0].output == self.strips[0].output && effect.token() == self.effect.token()
        {
            self.startup.revision = revision;
            return Ok(None);
        }
        let request = self
            .request
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        let fence = wire::Fence {
            document: &self.startup.document,
            generation: self.generation,
            request,
            base: self.base,
            desired: revision,
        };
        let site = self.startup.post_site;
        let candidate = encode(&fence, &graph, site, &effect)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        self.request = request;
        self.startup.revision = revision;
        self.effect.reserve(&effect);
        let receipt = peer
            .mixer_transaction(ROUTING, &candidate, desired, &fence, deadline)
            .map_err(DeliveryError::Unresolved)?;
        let applied = match receipt.outcome {
            wire::Outcome::Applied => receipt.applied,
            wire::Outcome::Unknown | wire::Outcome::Stale => {
                // A missing retained receipt only proves adoption if the
                // native snapshot names this exact request and graph.
                let observed = peer
                    .send(Request::RouteStatus, &[], deadline)
                    .and_then(status)
                    .map_err(DeliveryError::Unresolved)?;
                exact_snapshot(observed, &fence, &graph, self.rate, site, effect.token())
                    .ok_or(DeliveryError::Unresolved(malformed()))?
            }
            _ if receipt.audible != self.base => {
                return Err(DeliveryError::Unresolved(malformed()));
            }
            wire::Outcome::Cancelled => return Err(DeliveryError::Fenced),
            wire::Outcome::Unsupported | wire::Outcome::Failed | wire::Outcome::Capacity => {
                let detail = if receipt.detail.is_empty() {
                    "The running mixer could not prepare or adopt the output route.".into()
                } else {
                    receipt.detail
                };
                return Err(DeliveryError::Rejected(detail));
            }
            _ => return Err(DeliveryError::Unresolved(malformed())),
        };
        if self
            .last_frame
            .is_some_and(|previous| applied.frame <= previous)
            || applied.frame % u64::from(self.quantum) != 0
            || applied.order != 0
        {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        self.base = fence
            .base
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        self.last_frame = Some(applied.frame);
        self.strips = graph.strips;
        self.effect.adopt(effect);
        Ok(Some(MixerApplied {
            revision,
            audible_revision: self.base,
            sample_frame: applied.frame,
            order: applied.order,
        }))
    }

    fn accepts(&self, graph: &LiveMixerRoutingGraph) -> bool {
        let reference = &self.startup.graph;
        let mut strips = graph.strips;
        strips[0].output = reference.strips[0].output;
        for (strip, initial) in strips.iter_mut().zip(reference.strips) {
            // These gains are owned by the surviving ordinary DSP channels.
            // Their authored metadata can change independently of routing.
            strip.level_db = initial.level_db;
        }
        reference.ingress_epoch == graph.ingress_epoch && reference.strips == strips
    }
}

fn qualified(graph: &LiveMixerRoutingGraph) -> bool {
    let [source, return_bus, master] = graph.strips;
    graph.ingress_epoch != 0
        && graph.chains.len() == wire::MAX_SITES
        && graph.chains.iter().all(Vec::is_empty)
        && matches!(source.output, RETURN | MASTER)
        && return_bus.output == MASTER
        && master.output == NO_OUTPUT
        && graph.strips.iter().enumerate().all(|(index, strip)| {
            usize::from(strip.slot) == index
                && usize::from(strip.role) == index
                && strip.incarnation != 0
                && strip.pan == 0.0
                && strip.gate == 1.0
                && (strip.level_db == f64::NEG_INFINITY
                    || (strip.level_db.is_finite() && strip.level_db < 20.0 * f64::MAX.log10()))
        })
}

fn encode(
    fence: &wire::Fence<'_>,
    graph: &LiveMixerRoutingGraph,
    post_site: usize,
    effect: &EffectProposal,
) -> Result<Vec<u8>, EngineError> {
    let mixer = wire::candidate(
        &fence.encode(),
        graph.chains.len(),
        post_site,
        effect.token(),
        effect.cold(),
    )?;
    let mut bytes = vec![VERSION];
    bytes.extend_from_slice(&graph.ingress_epoch.to_le_bytes());
    bytes.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&mixer);
    bytes.extend_from_slice(&(graph.strips.len() as u16).to_le_bytes());
    for strip in graph.strips {
        bytes.extend_from_slice(&strip.slot.to_le_bytes());
        bytes.push(strip.role);
        bytes.extend_from_slice(&strip.output.to_le_bytes());
        bytes.extend_from_slice(&strip.incarnation.to_le_bytes());
        for value in [strip.level_db, strip.pan, strip.gate] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No sends.
    Ok(bytes)
}

struct Status<'a> {
    epoch: u64,
    mixer: wire::Status<'a>,
    strips: [LiveMixerRouteStrip; 3],
}

fn status(bytes: &[u8]) -> Result<Status<'_>, EngineError> {
    let mut reader = wire::Reader(bytes);
    if reader.byte()? != VERSION {
        return Err(malformed());
    }
    let epoch = reader.u64()?;
    let strips = reader.u16()?;
    let sends = reader.u16()?;
    let mixer_len = reader.u32()? as usize;
    let mixer = wire::status(reader.take(mixer_len)?)?;
    if epoch == 0 || !(3..=256).contains(&strips) || sends > 1024 || reader.u16()? != 3 {
        return Err(malformed());
    }
    let mut strips = Vec::with_capacity(3);
    for _ in 0..3 {
        strips.push(LiveMixerRouteStrip {
            slot: reader.u16()?,
            role: reader.byte()?,
            output: reader.u16()?,
            incarnation: reader.u64()?,
            level_db: f64::from_bits(reader.u64()?),
            pan: f64::from_bits(reader.u64()?),
            gate: f64::from_bits(reader.u64()?),
        });
    }
    if reader.u16()? != 0 {
        return Err(malformed());
    }
    reader.end()?;
    Ok(Status {
        epoch,
        mixer,
        strips: strips.try_into().map_err(|_| malformed())?,
    })
}

fn exact_snapshot(
    status: Status<'_>,
    fence: &wire::Fence<'_>,
    desired: &LiveMixerRoutingGraph,
    rate: u32,
    post_site: usize,
    token: Option<u16>,
) -> Option<wire::Applied> {
    let snapshot = status.mixer.snapshot?;
    (status.mixer.ready
        && status.mixer.cold
        && status.epoch == desired.ingress_epoch
        && status.mixer.generation == fence.generation
        && status.mixer.audible == fence.base.checked_add(1)?
        && status.strips == desired.strips
        && snapshot.document == fence.document
        && snapshot.rate == rate
        && snapshot.chains.len() == desired.chains.len()
        && snapshot.chains.iter().enumerate().all(|(site, chain)| {
            chain.as_slice()
                == if site == post_site {
                    token.as_slice()
                } else {
                    &[]
                }
        })
        && snapshot.applied.request == fence.request
        && snapshot.applied.desired == u64::from(fence.desired))
    .then_some(snapshot.applied)
}
