//! Coalesce adjacent route candidates, keeping gates and control writes
//! as ordering barriers. Never hold the UI lock
//! across compilation or native delivery.
use super::{DeliveryError, EngineSession, Live, Pending, ProjectDocument, Queue};
use crate::engine::Log;
use blue_data::project::{
    CompileError, EngineLiveState, LiveControlError, LiveEdit, LiveMixerCandidate,
    LiveMixerPrivateGainOwner, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingStartup, LiveMixerStartup, MixerChannelKind,
};
use blue_host::engine::{EngineError, MixerApplied};
use std::sync::{
    Arc, PoisonError,
    atomic::{AtomicU32, Ordering},
};

pub(super) type RoutedState = (Arc<LiveMixerRoutingStartup>, Arc<EngineLiveState>);
pub(super) struct Routes {
    // Authored positions can look identical after replacing a return or Send.
    // The host alone assigns physical slots and incarnations.
    dynamic_keys: Option<Vec<String>>,
    // Authored site and Send offset. A placement-only edit can leave
    // the graph, processor list and all switches unchanged.
    transfer: Option<(usize, usize)>,
    cold: Vec<(String, usize, usize)>,
    private_gain: Option<LiveMixerPrivateGainOwner>,
    parked: bool,
    return_decision: Option<Box<LiveMixerRoutingCandidate>>,
    pinned_taps: Vec<usize>,
    graph: LiveMixerRoutingGraph,
    rack: Option<LiveMixerCandidate>,
    mutes: Vec<bool>,
}
// Even an unsupported chain has authored bypass states. An unrelated
// unsupported edit must not free the gain of a still-sounding processor.
pub(super) type Rack = Result<LiveMixerCandidate, (String, Vec<(String, bool)>)>;

impl Routes {
    pub(super) fn placed_inserts(&self) -> bool {
        self.transfer.is_some() || !self.cold.is_empty()
    }

    // The model still classifies removing a bus as a structural edit.
    // Only a verified proposal or restoring that exact parked owner
    // changes this pass immediately. Keep ordinary deferrals elsewhere.
    pub(super) fn transfers_return(&self, previous: Option<&Self>) -> bool {
        self.return_decision
            .as_ref()
            .is_some_and(|c| c.master_fallback())
            || (!self.parked && previous.is_some_and(|p| p.parked))
    }
}

/// The graph and rack that a publication of `doc` would send.
pub(super) fn routes(
    queue: &Queue,
    layout: &LiveMixerRoutingStartup,
    doc: &ProjectDocument,
) -> Option<Routes> {
    let candidate = queue.compiled(doc.live_mixer_routing_update(layout)).ok()?;
    // Retain is a request to leave the installed rack alone, even when
    // the model last projected a different rack before rejection.
    Some(Routes {
        transfer: candidate.warm_transfer(),
        cold: candidate.cold_placements(),
        private_gain: candidate.cold_private_gain_owner(),
        dynamic_keys: candidate.is_dynamic().then(|| {
            let mut keys = Vec::new();
            for strip in doc.mixer_snapshot().channels {
                if strip.kind == MixerChannelKind::Submix {
                    keys.push(strip.id);
                }
                for entry in strip.pre.into_iter().chain(strip.post) {
                    if entry.send.is_some() {
                        keys.push(entry.id);
                    }
                }
            }
            keys
        }),
        parked: candidate.parked_return(),
        pinned_taps: candidate.pinned_send_taps().to_vec(),
        graph: candidate.graph().clone(),
        rack: (!candidate.retain_effect()).then(|| candidate.effect().clone()),
        mutes: candidate.strip_mutes().to_vec(),
        return_decision: candidate
            .preserve_return_projection()
            .then(|| Box::new(candidate)),
    })
}

/// A retained processor keeps its original owner after leaving Master Post.
/// Reading just the authored Master chain would record a removal here.
pub(super) fn queued_rack(queue: &Queue, doc: &ProjectDocument, routes: Option<&Routes>) -> Rack {
    match routes
        .filter(|r| r.placed_inserts())
        .and_then(|r| r.rack.as_ref())
    {
        Some(rack) => Ok(rack.clone()),
        None => rack(queue, doc),
    }
}

/// A chain that the rack refuses still changes with every effect switch, so
/// that each switch is reported.
pub(super) fn rack(queue: &Queue, doc: &ProjectDocument) -> Rack {
    queue.compiled(doc.live_master_rack()).map_err(|error| {
        let channels = doc.mixer_snapshot().channels;
        let switches: Vec<_> = (channels
            .iter()
            .filter(|c| c.kind == MixerChannelKind::Master))
        .flat_map(|master| &master.post)
        .map(|entry| (entry.id.clone(), entry.enabled))
        .collect();
        (error.to_string(), switches)
    })
}

/// Only fresh returns read levels from the route graph. The ordinary
/// writer retains the compiled source, Master and fixed return faders.
fn same_routes(a: &Routes, b: &Routes) -> bool {
    let unlevelled = |graph: &LiveMixerRoutingGraph| {
        let mut graph = graph.clone();
        for strip in &mut graph.strips {
            if a.dynamic_keys.is_none() || strip.role != 1 {
                strip.level_db = 0.;
            }
        }
        graph
    };
    a.dynamic_keys == b.dynamic_keys
        && a.transfer == b.transfer
        && a.cold == b.cold
        && a.private_gain == b.private_gain
        && a.parked == b.parked
        && a.return_decision.is_some() == b.return_decision.is_some()
        && a.pinned_taps == b.pinned_taps
        && a.mutes == b.mutes
        && a.rack == b.rack
        && unlevelled(&a.graph) == unlevelled(&b.graph)
}

/// Whether the two graphs open and close the same routes.
fn same_gates(a: &LiveMixerRoutingGraph, b: &LiveMixerRoutingGraph) -> bool {
    let strips = |g: &LiveMixerRoutingGraph| g.strips.iter().map(|s| s.gate).collect::<Vec<_>>();
    let sends = |g: &LiveMixerRoutingGraph| {
        let sends = g.sends.iter().map(|s| (s.enabled, s.gate));
        sends.collect::<Vec<_>>()
    };
    strips(a) == strips(b) && sends(a) == sends(b)
}

/// The host publishes the graph atomically. A mixed close/open must wait
/// as a unit, but a pure closure can still reach the engine.
fn opens_gate(old: &LiveMixerRoutingGraph, next: &LiveMixerRoutingGraph) -> bool {
    next.strips
        .iter()
        .zip(&old.strips)
        // Rerouting can expose a signal around a muted return without
        // changing any gate scalar. A new tap can bypass attenuation too.
        .any(|(new, old)| new.gate > old.gate || new.gate > 0. && new.output != old.output)
        || next.sends.iter().zip(&old.sends).any(|(send, prior)| {
            send.gate > prior.gate
                || send.enabled
                    && (!prior.enabled
                        || send.gate > 0.
                            && (send.destination != prior.destination
                                || next.chains.iter().zip(&old.chains).any(|(new, old)| {
                                    new != old
                                        && new.contains(&send.token)
                                        && !old.contains(&send.token)
                                })))
        })
}

#[derive(Clone)]
pub(crate) enum MixerStartup {
    Effects(LiveMixerStartup),
    /// The routed startup, its fixed-effects fallback and the pass state
    /// with routed Sends, for use once routing is admitted.
    Routing(
        Arc<LiveMixerRoutingStartup>,
        LiveMixerStartup,
        Arc<EngineLiveState>,
    ),
}

impl Queue {
    pub(in crate::engine) fn before_start(
        &self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<(), EngineError> {
        self.check().map_err(EngineError::Performance)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(EngineError::Cancelled);
        }
        Ok(())
    }
}

fn dynamic_layout(doc: &ProjectDocument, fixed: Option<&LiveMixerStartup>) -> bool {
    // Preserve fixed delivery for existing Sends, returns, panners with
    // inserts and all other racks. The portable compiler validates the
    // processor definition and ownership before this profile can start.
    let warm = fixed.is_some_and(|startup| {
        matches!(
            startup.initial().processors.as_slice(),
            [p] if p.enabled && (p.stateful.is_some() != p.binding.is_some())
        )
    });
    doc.mixer_snapshot().channels.iter().all(|strip| {
        strip.kind != MixerChannelKind::Submix
            && strip.pre.is_empty()
            && (strip.post.is_empty() || (warm && strip.kind == MixerChannelKind::Master))
    })
}

impl MixerStartup {
    #[cfg(test)]
    pub(crate) fn prepare(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
    ) -> Option<Self> {
        Self::try_prepare(doc, plan).unwrap()
    }

    pub(crate) fn try_prepare(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
    ) -> Result<Option<Self>, String> {
        // A compiled panner keeps its ordinary writer across a capability
        // refusal. Qualify its companion only for a bare, routable Score.
        if plan.ordinary_pan_channels().next().is_some() {
            if !blue_host::engine::supports_ordinary_panners(plan) || !dynamic_layout(doc, None) {
                return Ok(None);
            }
            let routing = match doc.prepare_dynamic_mixer_routing(plan) {
                Ok(routing) => routing,
                Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
                Err(_) => return Ok(None),
            };
            let fixed = match doc.prepare_dynamic_mixer_fallback(plan) {
                Ok(fixed) => fixed,
                Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
                Err(_) => return Ok(None),
            };
            return Self::routed(doc, plan, routing, fixed);
        }
        let fixed = match doc.prepare_live_mixer_startup(plan) {
            Ok(fixed) => fixed,
            Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
            Err(_) => return Ok(None),
        };
        let routed = if dynamic_layout(doc, Some(&fixed)) {
            if fixed.initial().processors.is_empty() {
                doc.prepare_cold_mixer_routing(plan).or_else(|error| {
                    if error.is_live_state_unavailable() {
                        Err(error)
                    } else {
                        doc.prepare_dynamic_mixer_routing(plan)
                    }
                })
            } else {
                doc.prepare_dynamic_mixer_routing(plan)
            }
        } else {
            doc.prepare_live_mixer_routing(plan)
        };
        let routing = match routed {
            Ok(routing) => routing,
            Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
            Err(_) => return Ok(Some(Self::Effects(fixed))),
        };
        Self::routed(doc, plan, routing, fixed)
    }

    fn routed(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
        routing: LiveMixerRoutingStartup,
        fixed: LiveMixerStartup,
    ) -> Result<Option<Self>, String> {
        match routing.live_state(plan, doc) {
            Ok(state) => Ok(Some(Self::Routing(
                Arc::new(routing),
                fixed,
                Arc::new(state),
            ))),
            Err(LiveControlError::StateUnavailable) => Err(super::UNAVAILABLE.into()),
            Err(_) => Ok(Some(Self::Effects(fixed))),
        }
    }

    /// Take out the code `plan` left out of its own orchestra.
    pub(in crate::engine) fn leave_out(&mut self, plan: &blue_data::project::EnginePlan) {
        match self {
            Self::Effects(fixed) => plan.stub_closed_effects(&mut fixed.csd_text),
            Self::Routing(routing, fixed, _) => {
                plan.stub_closed_effects(&mut Arc::make_mut(routing).csd_text);
                plan.stub_closed_effects(&mut fixed.csd_text);
            }
        }
    }

    // UnsupportedCapability is conclusive before Play. Never retry a
    // timeout, performer failure or ambiguous reply on a new engine.
    pub(in crate::engine) fn admit<T>(
        &mut self,
        queue: &Queue,
        cancelled: &std::sync::atomic::AtomicBool,
        mut start: impl FnMut(&Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        queue.before_start(cancelled)?;
        let result = start(self);
        if let Err(EngineError::UnsupportedCapability(_)) = result
            && let Self::Routing(_, fixed, _) = self
        {
            queue.before_start(cancelled)?;
            *self = Self::Effects(fixed.clone());
            return start(self);
        }
        result
    }
}

#[derive(Default)]
pub(super) enum Mailbox {
    #[default]
    Closed,
    Active(Option<Box<ProjectDocument>>),
}

impl Mailbox {
    pub(super) fn retire(&mut self) -> bool {
        matches!(std::mem::take(self), Self::Active(Some(_)))
    }
}

// An opening cannot be reconstructed once a later projection has parked
// its return. These decisions need their original comparison base.
// Receipt, run, revision and control checks still happen at delivery.
fn return_decision(routes: &Option<Routes>) -> Option<Box<LiveMixerRoutingCandidate>> {
    routes.as_ref()?.return_decision.clone()
}

pub(super) type DeclinedBypasses = Arc<std::collections::BTreeMap<String, (u32, bool)>>;

/// Owned by a single admitted launcher. A parked transport can still own
/// held input voices, so never force a restart or disable its other controls.
#[derive(Default)]
pub(super) struct SharedRouteFeedback {
    latest: Option<u32>,
    refused: Option<RefusalScope>,
    pub(super) notice: Option<String>,
}

enum RefusalScope {
    Gates,
    Routing,
}

impl SharedRouteFeedback {
    /// Return true when this outcome replaces the ordinary Score notice.
    fn report(&mut self, revision: u32, gates_only: bool, refusal: Option<&DeliveryError>) -> bool {
        if self.latest.is_some_and(|r| r >= revision) {
            return true;
        }
        self.latest = Some(revision);
        if let Some(error) = refusal {
            if !gates_only {
                self.refused = Some(RefusalScope::Routing);
            } else if self.refused.is_none() {
                self.refused = Some(RefusalScope::Gates);
            }
            self.notice = Some(format!(
                "Live mixer revision {revision} was not applied. {error} The previous mix continues. To hear the committed Mixer edits, stop playback, turn Project Audio off, then restart playback."
            ));
            return true;
        }
        // An acknowledged gate on the previous graph cannot confirm the
        // missing route. A full receipt (including Undo to the already
        // sounding graph) supersedes both kinds of refusal.
        if gates_only && matches!(self.refused, Some(RefusalScope::Routing)) {
            return true;
        }
        if self.refused.take().is_some() {
            self.notice = Some(format!(
                "Live mixer revision {revision} confirmed. No restart is needed for this Mixer edit."
            ));
            return true;
        }
        false
    }
}

pub(super) struct RoutingUpdate {
    // Freeze the refusal in force at this barrier. A later invalid toggle
    // cannot release an earlier edit still awaiting delivery.
    declined_bypasses: DeclinedBypasses,
    cold_refusal: Option<u32>,
    decision: Option<Box<LiveMixerRoutingCandidate>>,
    pub(super) block_open: bool,
    layout: Arc<LiveMixerRoutingStartup>,
    document: Box<ProjectDocument>,
    desired: Arc<AtomicU32>,
    gate: bool,
    barrier: bool,
}

#[cfg(test)]
impl RoutingUpdate {
    pub(super) fn switch_barrier(&self) -> bool {
        self.gate && self.barrier && self.decision.as_ref().is_some_and(|c| c.gates_only())
    }
}

impl super::Desired {
    // Initially empty racks and a single movable bound gain are disjoint
    // startup profiles. Both use the same ordered insert refusal barrier.
    fn bound_gain(&self) -> bool {
        self.routing.as_ref().is_some_and(|layout| {
            layout.is_dynamic()
                && matches!(layout.initial().processors.as_slice(), [p] if p.binding.is_some())
        })
    }

    pub(super) fn tracks_insert_refusals(&self) -> bool {
        self.bound_gain()
            || self
                .gate_owners
                .as_ref()
                .is_some_and(|o| o.supports_cold_placements())
    }

    fn unresolved_inserts(&self, doc: &ProjectDocument) -> bool {
        self.pending_inserts.upgrade().is_some()
            || self
                .routing
                .as_ref()
                .zip(self.gate_owners.as_ref())
                .is_some_and(|(layout, owners)| {
                    if self.bound_gain() {
                        !doc.live_mixer_routing_gates(layout)
                            .is_ok_and(|proposal| owners.matches_warm_placement(&proposal))
                    } else {
                        owners.supports_cold_placements()
                            && !doc
                                .live_mixer_routing_gates(layout)
                                .is_ok_and(|proposal| owners.matches_cold_inserts(&proposal))
                    }
                })
    }

    pub(super) fn fence_unresolved_inserts(&mut self, doc: &ProjectDocument) {
        if self.unresolved_inserts(doc) {
            self.blocked_cold_inserts = Some(doc.revision());
            self.routed_queued = None;
        }
    }

    /// The startup handoff holds one final snapshot, not individual edits.
    /// Only installed switches can cross here. Never admit structural edits
    /// from that same snapshot. Queue closures ahead of any ordinary boost.
    pub(super) fn handover_switches(
        &mut self,
        layout: &Arc<LiveMixerRoutingStartup>,
        doc: &ProjectDocument,
        edits: &mut Vec<Pending>,
    ) -> Result<(), String> {
        let switches = doc
            .live_mixer_routing_gates(layout)
            .map_err(|e| e.to_string())?;
        // A pure opening waits for the folded attenuation. Resolve a copy
        // against confirmed owners. The worker resolves again at delivery.
        if !edits.is_empty()
            && let (Some(owners), Some(old)) = (&self.gate_owners, &self.audible_graph)
        {
            let mut resolved = switches.clone();
            resolved
                .resolve_dynamic(owners, 256, 1024)
                .map_err(|e| e.to_string())?;
            if opens_gate(old, resolved.graph()) && !opens_gate(resolved.graph(), old) {
                self.pending.extend(edits.drain(..));
            }
        }
        self.queue_route(
            layout.clone(),
            Box::new(doc.clone()),
            true,
            true,
            Some(Box::new(switches)),
        )?;
        self.routed_queued = None;
        self.changed = true;
        Ok(())
    }

    /// Publish a whole step's routes, gates and Sends once the route owner is
    /// admitted. A step that changes none of them publishes nothing, so that
    /// it can neither be refused nor end the pass.
    pub(super) fn publish_routes(
        &mut self,
        layout: Arc<LiveMixerRoutingStartup>,
        doc: &ProjectDocument,
        next: Option<Routes>,
        switches_changed: bool,
    ) -> Result<(), String> {
        if !matches!(self.mixer, Mailbox::Active(_)) {
            return Err("This pass cannot change the live mixer.".into());
        }
        if layout.is_dynamic() && next.is_none() {
            self.fence_unresolved_inserts(doc);
            // A folded preparation edit can contain both an unsupported
            // assignment and a switch for an existing audible channel.
            self.notice = Some(super::DEFERRED.into());
            if !switches_changed {
                return Ok(());
            }
            self.routed_queued = None;
            let switches = doc
                .live_mixer_routing_gates(&layout)
                .map_err(|e| e.to_string())?;
            self.queue_route(
                layout,
                Box::new(doc.clone()),
                true,
                true,
                Some(Box::new(switches)),
            )?;
            self.changed = true;
            return Ok(());
        }
        if let (Some(last), Some(next)) = (&self.routed_queued, &next)
            && same_routes(last, next)
        {
            return Ok(());
        }
        // Only a gate change may end the pass when the engine can't confirm it.
        let gate = !matches!((&self.routed_queued, &next), (Some(a), Some(b)) if same_gates(&a.graph, &b.graph));
        self.queue_route(
            layout,
            Box::new(doc.clone()),
            gate,
            true,
            return_decision(&next),
        )?;
        self.routed_queued = next.or(self.routed_queued.take());
        self.changed = true;
        Ok(())
    }

    /// Add a route update in its audible order.
    fn queue_route(
        &mut self,
        layout: Arc<LiveMixerRoutingStartup>,
        document: Box<ProjectDocument>,
        mut gate: bool,
        barrier: bool,
        decision: Option<Box<LiveMixerRoutingCandidate>>,
    ) -> Result<(), String> {
        // A later amount edit must use the result of the removal. Keep
        // both it and its immediate predecessor in audible order.
        let protected = |proposal: &Option<Box<LiveMixerRoutingCandidate>>| {
            proposal
                .as_ref()
                .is_some_and(|c| c.master_fallback() || c.protected_route_edit())
        };
        let barrier = barrier || protected(&decision);
        // An unconfirmed mute must never be superseded by a later insert
        // or overtaken by a gain increase. Bound the retained snapshots.
        let mut replace = !barrier
            && matches!(self.pending.back(), Some(Pending::Routing(previous)) if !previous.barrier);
        let routes = (self.pending.iter())
            .filter(|p| matches!(p, Pending::Routing(_)))
            .count();
        // Coalesce ordinary adjacent routes first. Keep each return
        // decision and the route that it must follow, even under pressure.
        // Only that revision can authorize its gate, tap or destination
        // change. These barriers share the hard 128-write bound below.
        // Keep dynamic barriers intact: dropping one can undo a close,
        // change an owner lifetime or reorder a level across a control.
        if !layout.is_dynamic() && !replace && routes >= 4 {
            let count = self.pending.len();
            let ordinary = |i| matches!(self.pending.get(i), Some(Pending::Routing(r)) if !protected(&r.decision));
            let superseded = (0..count).find(|&i| {
                ordinary(i)
                    && if i + 1 == count {
                        !protected(&decision)
                    } else {
                        ordinary(i + 1)
                    }
            });
            if let Some(index) = superseded
                && let Some(Pending::Routing(dropped)) = self.pending.remove(index)
            {
                gate |= dropped.gate;
            }
        }
        if !replace && self.pending.len() >= 128 {
            self.fence_unresolved_inserts(&document);
            return Err("Too many pending live controls.".into());
        }
        if barrier {
            self.routing_fence = None;
        }
        let fence = self.routing_fence.get_or_insert_with(Default::default);
        let fence = fence.clone();
        fence.store(document.revision(), Ordering::Release);
        replace &= matches!(self.pending.back(), Some(Pending::Routing(_)));
        self.dynamic_pending |= layout.is_dynamic();
        // Dynamic barriers each own their fence through delivery. A queued
        // restoration can change inserts after an earlier move succeeds,
        // even if it matches today's receipt. Gate-only barriers cannot.
        if layout.is_dynamic()
            && barrier
            && !decision.as_ref().is_some_and(|c| c.gates_only())
            && self.unresolved_inserts(&document)
        {
            self.pending_inserts = Arc::downgrade(&fence);
        }
        let update = Pending::Routing(RoutingUpdate {
            declined_bypasses: self.declined_bypasses.clone(),
            cold_refusal: self.blocked_cold_inserts,
            decision,
            block_open: false,
            layout,
            document,
            gate,
            barrier: barrier || gate,
            desired: fence,
        });
        if barrier {
            self.routing_fence = None;
        }
        if replace {
            *self.pending.back_mut().unwrap() = update;
        } else {
            self.pending.push_back(update);
        }
        Ok(())
    }
}

impl Live {
    /// An incompatible sibling can prevent even constructing a candidate.
    /// Preserve that refusal independently of the next valid route image.
    pub(super) fn remember_declined_bypass(&self, doc: &ProjectDocument) {
        let channels = doc.mixer_snapshot().channels;
        let Ok(mut state) = self.queue.desired() else {
            return;
        };
        if state.epoch != self.epoch
            || !matches!(state.mixer, Mailbox::Active(_))
            || !state.routing.as_ref().is_some_and(|r| r.is_dynamic())
        {
            return;
        }
        for entry in channels
            .into_iter()
            .flat_map(|c| c.pre.into_iter().chain(c.post))
        {
            // A queued switch can still fail, and a gate-only edit can hide
            // an in-flight processor from the projected rack. Remember the
            // authored bits and compare them with confirmed owners at delivery.
            if entry.send.is_none() {
                Arc::make_mut(&mut state.declined_bypasses)
                    .insert(entry.id, (doc.revision(), entry.enabled));
            }
        }
    }

    pub(super) fn commit_mixer(
        &mut self,
        doc: &ProjectDocument,
        kind: LiveEdit,
    ) -> Result<(), String> {
        if doc.document_id() != self.plan.document || self.revision >= doc.revision() {
            return Err("Stale live mixer edit.".into());
        }
        let routing = self.queue.routing();
        self.queue.check()?;
        let next = match (kind, &routing) {
            (
                LiveEdit::MixerRouting
                | LiveEdit::MixerEffects
                | LiveEdit::MixerSendAmount
                | LiveEdit::MixerSendEnabled
                | LiveEdit::Bypass
                | LiveEdit::Gates,
                Some(startup),
            ) => startup.installed_controls(&self.plan, doc),
            (LiveEdit::MixerEffects, None) => self.plan.running_state(doc),
            _ => return Err("This change requires a different mixer layout.".into()),
        };
        let next = self.queue.projection(next);
        self.queue.check()?;
        // A switch of a channel the pass has no strip for only waits.
        let waits = next
            .as_ref()
            .ok()
            .and_then(|next| self.queue.projection(self.state.update_to(next)).ok())
            .is_some_and(|change| change.deferred.is_some());
        let snapshot = Box::new(doc.clone());
        let routes = routing
            .as_deref()
            .filter(|_| !self.held_layout)
            .and_then(|layout| routes(&self.queue, layout, doc));
        let rack = queued_rack(&self.queue, doc, routes.as_ref());
        let mut desired = self.queue.desired()?;
        if desired.epoch != self.epoch || !matches!(desired.mixer, Mailbox::Active(_)) {
            return Err("This pass cannot change the live mixer.".into());
        }
        if let Some(layout) = routing {
            let gate = kind == LiveEdit::Gates;
            if layout.is_dynamic() && !gate && (routes.is_none() || next.is_err()) {
                return Err("This edit needs a different Mixer compilation.".into());
            }
            let barrier = gate || kind == LiveEdit::MixerSendEnabled || layout.is_dynamic();
            let decision = if gate && layout.is_dynamic() {
                // The worker applies only the switches to the last accepted
                // graph, even if other edits are waiting for playback.
                Some(Box::new(
                    doc.live_mixer_routing_gates(&layout)
                        .map_err(|err| err.to_string())?,
                ))
            } else {
                return_decision(&routes)
            };
            desired.queue_route(layout, snapshot, gate, barrier, decision)?;
            desired.routed_queued = routes.or(desired.routed_queued.take());
        } else {
            desired
                .mixer_revision
                .store(doc.revision(), Ordering::Release);
            desired.mixer = Mailbox::Active(Some(snapshot));
        }
        desired.rack_queued = Some(rack);
        desired.changed |= desired.preview.take().is_some();
        if waits {
            desired.notice = Some(super::DEFERRED.into());
        }
        self.revision = doc.revision();
        self.routed = None;
        // Unsupported inserts can introduce new bindings. Undo may return
        // to the startup set. Keep controls fenced until that happens.
        self.bindings_current = next.is_ok();
        // The route owner publishes gates and Sends from the document. Values
        // the writer owns stay to be handed over by the next control commit.
        self.state = Arc::new(match next {
            Ok(next) => next,
            Err(_) => self.state.at_revision(doc.revision()),
        });
        Ok(())
    }
}

fn delivery_failure(reason: String) -> DeliveryError {
    DeliveryError::Unresolved(EngineError::Performance(reason))
}

/// Match the document revision sent, even if a newer edit arrived in the
/// meantime. The native audible revision counts publications independently.
fn confirmed(
    revision: u32,
    receipt: Option<MixerApplied>,
) -> Result<Option<MixerApplied>, DeliveryError> {
    if let Some(applied) = receipt
        && applied.revision != revision
    {
        return Err(delivery_failure(format!(
            "Live mixer expected revision {revision}, received {}.",
            applied.revision
        )));
    }
    Ok(receipt)
}

impl Queue {
    pub(super) fn delivery_check(&self) -> Result<(), DeliveryError> {
        self.check().map_err(delivery_failure)
    }

    fn compiled<T>(&self, result: Result<T, CompileError>) -> Result<T, CompileError> {
        result.inspect_err(|error| {
            if error.is_live_state_unavailable() {
                self.fail();
            }
        })
    }

    /// This pass will try to admit a live mixer.
    pub(in crate::engine) fn await_mixer(&self) {
        if let Ok(mut state) = self.desired() {
            state.awaiting_mixer = true;
        }
    }

    /// It plays with the ordinary writer after all.
    pub(in crate::engine) fn abandon_mixer(&self) {
        let Ok(mut state) = self.desired() else {
            return;
        };
        state.finish_negotiation(false);
        state.unadmitted = None;
        state.admission_switches.clear();
    }
}

impl super::Desired {
    fn finish_negotiation(&mut self, dynamic: bool) {
        self.awaiting_mixer = false;
        if std::mem::take(&mut self.awaiting_transfer)
            && !dynamic
            && let Some(doc) = self.unadmitted.as_ref()
        {
            self.waits = doc.revision();
            self.notice.get_or_insert_with(|| super::DEFERRED.into());
        }
    }

    pub(super) fn has_new_switch(&self) -> bool {
        self.unadmitted.is_some()
            && matches!(self.pending.back(), Some(Pending::Controls(batch)) if batch.gates.is_some())
            && self
                .admission_switches
                .last()
                .is_none_or(|(at, _)| *at != self.pending.len())
    }

    /// Record the same revision as the pending controls, under the queue
    /// lock. Score preparation can fold switches into a single Compiled edit.
    pub(super) fn remember_mixer(
        &mut self,
        doc: &ProjectDocument,
        kind: LiveEdit,
        previous_switch: bool,
    ) {
        let switch = matches!(
            kind,
            LiveEdit::Compiled
                | LiveEdit::Gates
                | LiveEdit::Bypass
                | LiveEdit::MixerSendEnabled
                | LiveEdit::MixerSendAmount
                | LiveEdit::MixerEffects
                | LiveEdit::MixerRouting
                | LiveEdit::MixerStructure
                | LiveEdit::Mixed { .. }
        );
        if self.awaiting_mixer && (switch || self.unadmitted.is_some()) {
            if previous_switch && let Some(previous) = self.unadmitted.take() {
                self.admission_switches.push((self.pending.len(), previous));
            }
            self.unadmitted = Some(Box::new(doc.clone()));
            #[cfg(test)]
            {
                self.snapshots += 1;
            }
        }
    }
}

impl Queue {
    pub(super) fn routing(&self) -> Option<Arc<LiveMixerRoutingStartup>> {
        self.desired().ok()?.routing.clone()
    }

    pub(in crate::engine) fn activate_mixer(&self, startup: &MixerStartup) {
        match startup {
            MixerStartup::Routing(route, ..) => self.install_routing(route, false),
            MixerStartup::Effects(fixed) => {
                let Ok(mut state) = self.desired() else {
                    return;
                };
                state.finish_negotiation(false);
                state.audible_rack = Some(fixed.initial().clone());
                let unadmitted = state.unadmitted.take();
                state.admission_switches.clear();
                state.master_pre_owner = fixed.master_pre_owner().map(str::to_owned);
                state.rack_queued = Some(match &unadmitted {
                    Some(document) => rack(self, document),
                    None => Ok(fixed.initial().clone()),
                });
                if let Some(document) = &unadmitted {
                    state
                        .mixer_revision
                        .store(document.revision(), Ordering::Release);
                }
                state.mixer = Mailbox::Active(unadmitted);
            }
        }
    }

    /// Shared sessions have no fixed-rack fallback. Install exactly the
    /// routing layout the running engine acknowledged.
    pub(in crate::engine) fn activate_routing(&self, route: &Arc<LiveMixerRoutingStartup>) {
        self.install_routing(route, true);
    }

    fn install_routing(&self, route: &Arc<LiveMixerRoutingStartup>, shared: bool) {
        let Ok(mut state) = self.desired() else {
            return;
        };
        state.shared_routes = shared.then(SharedRouteFeedback::default);
        state.finish_negotiation(route.is_dynamic());
        state.audible_rack = Some(route.initial().clone());
        let unadmitted = state.unadmitted.take();
        let switches = std::mem::take(&mut state.admission_switches);
        state.routing = Some(route.clone());
        state.audible_graph = Some(route.graph.clone());
        state.gate_owners = route.dynamic_owners().map(Arc::new);
        state.declined_bypasses = Default::default();
        state.bypasses_confirmed_at = 0;
        state.blocked_warm_switch = false;
        state.blocked_cold_inserts = None;
        state.cold_delivery_refusal = None;
        state.confirmed_mutes = route.strip_mutes().to_vec();
        state.return_transferred = false;
        state.routed_queued = match &unadmitted {
            Some(document) => routes(self, route, document),
            None => Some(Routes {
                dynamic_keys: route.is_dynamic().then(Vec::new),
                transfer: None,
                cold: Vec::new(),
                private_gain: None,
                parked: false,
                return_decision: None,
                pinned_taps: vec![],
                graph: route.graph.clone(),
                rack: Some(route.initial().clone()),
                mutes: route.strip_mutes().to_vec(),
            }),
        };
        state.rack_queued = Some(match &unadmitted {
            Some(document) => queued_rack(self, document, state.routed_queued.as_ref()),
            None => Ok(route.initial().clone()),
        });
        state.mixer = Mailbox::Active(None);
        // The route owner publishes gates and Sends, not the ordinary writer.
        for edit in &mut state.pending {
            if let Pending::Controls(update) = edit {
                update.gates = None;
                update.values.retain(|value| !route.owns_send(&value.owner));
            }
        }
        // Keep an earlier mute before a later gain change. Insert in
        // reverse order so the original queue positions remain valid.
        if route.is_dynamic() {
            for (at, document) in switches.into_iter().rev() {
                let Ok(switch) = document.live_mixer_routing_gates(route) else {
                    state.notice = Some(super::DEFERRED.into());
                    continue;
                };
                let update = RoutingUpdate {
                    declined_bypasses: state.declined_bypasses.clone(),
                    cold_refusal: state.blocked_cold_inserts,
                    decision: Some(Box::new(switch)),
                    block_open: false,
                    layout: route.clone(),
                    desired: Arc::new(AtomicU32::new(document.revision())),
                    document,
                    gate: true,
                    barrier: true,
                };
                let offset = at.min(state.pending.len());
                state.pending.insert(offset, Pending::Routing(update));
            }
        }
        if let Some(document) = unadmitted {
            let decision = if route.is_dynamic() && state.routed_queued.is_none() {
                state.fence_unresolved_inserts(&document);
                state.notice = Some(super::DEFERRED.into());
                let Ok(switch) = document.live_mixer_routing_gates(route) else {
                    return;
                };
                Some(Box::new(switch))
            } else {
                return_decision(&state.routed_queued)
            };
            if state
                .queue_route(route.clone(), document, true, true, decision)
                .is_err()
            {
                state.notice = Some(super::DEFERRED.into());
            }
            state.changed = true;
        }
    }

    pub(in crate::engine) fn flush_mixer(
        &self,
        startup: &MixerStartup,
        delivery: &super::Delivery,
        session: &mut EngineSession,
        log: &Log,
    ) -> Result<(), String> {
        let desired = self.desired()?.mixer_revision.clone();
        match startup {
            MixerStartup::Effects(layout) => {
                self.deliver_fixed(layout, delivery, log, |revision, candidate| {
                    session.publish_current_mixer(revision, candidate, desired)
                })
            }
            MixerStartup::Routing(..) => Ok(()),
        }
    }

    pub(super) fn awaiting_bypasses(&self) -> Result<Vec<String>, String> {
        let state = self.desired()?;
        let (Some(next), Some(audible)) = (&state.rack_queued, &state.audible_rack) else {
            return Ok(Vec::new());
        };
        Ok(audible
            .processors
            .iter()
            .filter(|p| p.binding.is_some() && p.enabled)
            .filter(|p| match next {
                Ok(chain) => !chain
                    .processors
                    .iter()
                    .any(|new| new.key == p.key && new.enabled),
                Err((_, switches)) => !switches
                    .iter()
                    .any(|(key, enabled)| key == &p.key && *enabled),
            })
            .map(|p| p.key.clone())
            .collect())
    }

    fn deliver_fixed(
        &self,
        layout: &LiveMixerStartup,
        delivery: &super::Delivery,
        log: &Log,
        publish: impl FnOnce(u32, LiveMixerCandidate) -> Result<Option<MixerApplied>, DeliveryError>,
    ) -> Result<(), String> {
        self.deliver_mixer(
            |doc| doc.live_mixer_candidate(layout),
            log,
            |revision, candidate| {
                let blocked = delivery.blocks_opening()
                    || !delivery.declined.is_empty()
                    || delivery.stalled != 0;
                self.check_open(&candidate, blocked)?;
                let applied = confirmed(revision, publish(revision, candidate.clone())?)?;
                if applied.is_some() {
                    let mut state = self.desired().map_err(delivery_failure)?;
                    // Reconcile any gain increase held behind this bypass.
                    state.changed |= candidate
                        .processors
                        .iter()
                        .any(|p| p.binding.is_some() && !p.enabled);
                    state.audible_rack = Some(candidate);
                }
                Ok(applied)
            },
        )
    }

    /// A refused attenuation or preview restore can leave a louder value on
    /// the channel. Keep bypass in place until a fresh edit can safely open it.
    fn check_open(
        &self,
        candidate: &LiveMixerCandidate,
        blocked: bool,
    ) -> Result<(), DeliveryError> {
        if blocked {
            let state = self.desired().map_err(delivery_failure)?;
            if candidate.processors.iter().any(|next| {
                next.enabled
                    && next.binding.is_some()
                    && !state.audible_rack.as_ref().is_some_and(|rack| {
                        rack.processors
                            .iter()
                            .any(|old| old.key == next.key && old.enabled)
                    })
            }) {
                return Err(DeliveryError::Rejected(
                    "The effect stays bypassed because a control value was declined.".into(),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn deliver_routing(
        &self,
        update: RoutingUpdate,
        session: &mut EngineSession,
        log: &Log,
    ) -> Result<(), DeliveryError> {
        let layout = update.layout.clone();
        let mut gates_only = false;
        let revision = update.document.revision();
        let mut confirmed_controls = None;
        let mut adoption = None;
        self.deliver_routing_with(update, log, |candidate, desired| {
            gates_only = candidate.gates_only();
            let receipt = session.publish_current_routing_and_effect(candidate, desired)?;
            adoption = receipt.as_ref().map(|r| r.audible_revision);
            confirmed_controls = session.confirmed_dynamic_routes();
            Ok(receipt)
        })?;
        if layout.is_dynamic() {
            let mut state = self.desired().map_err(delivery_failure)?;
            if matches!(state.mixer, Mailbox::Active(_))
                && state
                    .routing
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &layout))
            {
                // A gate-only receipt can refresh existing handles, but
                // cannot establish a topology after a refused publication.
                if adoption.is_some() {
                    state.dynamic_adoption = adoption;
                }
                if revision >= state.dynamic_floor
                    && (!gates_only || state.dynamic_controls.is_some())
                {
                    state.dynamic_controls = confirmed_controls;
                }
                state.dynamic_pending = state
                    .pending
                    .iter()
                    .any(|p| matches!(p, Pending::Routing(_)));
            }
        }
        Ok(())
    }

    fn deliver_routing_with(
        &self,
        update: RoutingUpdate,
        log: &Log,
        publish: impl FnOnce(
            blue_data::project::LiveMixerRoutingCandidate,
            Arc<AtomicU32>,
        ) -> Result<Option<MixerApplied>, DeliveryError>,
    ) -> Result<(), DeliveryError> {
        self.delivery_check()?;
        let RoutingUpdate {
            declined_bypasses,
            cold_refusal,
            decision,
            layout,
            document,
            desired,
            gate,
            block_open,
            ..
        } = update;
        let revision = document.revision();
        let (epoch, owners, gain_rack, shared) = {
            let mut state = self.desired().map_err(delivery_failure)?;
            if desired.load(Ordering::Acquire) != revision {
                // A superseded switch cannot authorize the next gain.
                if gate && layout.is_dynamic() {
                    state.pending_switch =
                        Some(revision.max(state.pending_switch.unwrap_or_default()));
                }
                return Ok(());
            }
            (
                state.epoch,
                state.gate_owners.clone(),
                state.bound_gain().then(|| state.audible_rack.clone()),
                state.shared_routes.is_some(),
            )
        };
        let mut deferred_definition = false;
        // The final startup image may combine controls and gates. If
        // attenuation failed, keep only closures on the confirmed buses.
        let mut candidate = match decision {
            Some(proposal) => Ok(*proposal),
            None => self.compiled(document.live_mixer_routing_update(&layout)),
        };
        // The original request may contain a bypass even when only the
        // safety mute will be sent. Record the attempted switch before
        // discarding the rest of that image. A pure gate has no such intent.
        let mut deferred_switch = false;
        // Check the complete image before a failed attenuation reduces
        // it to a gate-only request. Pure switches never offer inserts.
        let cold_change = owners.as_ref().is_some_and(|o| {
            o.supports_cold_placements()
                && candidate
                    .as_ref()
                    .is_ok_and(|c| !c.gates_only() && !o.matches_cold_inserts(c))
        });
        // A declined move or enable cannot hitch a ride on a later graph.
        // Compare stable owners, not physical slots that can be recycled.
        let gain_change = gain_rack.is_some_and(|rack| {
            candidate.as_ref().is_ok_and(|c| {
                !c.gates_only()
                    && (!owners.as_ref().is_some_and(|o| o.matches_warm_placement(c))
                        || !c.retain_effect() && rack.as_ref() != Some(c.effect()))
            })
        });
        let insert_change = cold_change || gain_change;
        let mut deferred_inserts = false;
        if block_open && layout.is_dynamic() {
            if owners.as_ref().and_then(|o| o.warm_placement()).is_some()
                && let Ok(proposal) = &candidate
                && !proposal.gates_only()
                && let [initial] = layout.initial().processors.as_slice()
            {
                let mut state = self.desired().map_err(delivery_failure)?;
                if state.epoch == epoch
                    && state
                        .routing
                        .as_ref()
                        .is_some_and(|active| Arc::ptr_eq(active, &layout))
                    && desired.load(Ordering::Acquire) == revision
                    && let Some(audible) = &state.audible_rack
                    && audible.processors.iter().any(|old| {
                        old.matches_owner(initial)
                            && proposal
                                .effect()
                                .processors
                                .iter()
                                .any(|p| p.matches_owner(old) && p.enabled != old.enabled)
                    })
                {
                    state.blocked_warm_switch = true;
                    deferred_switch = true;
                }
            }
            if gate {
                deferred_inserts = insert_change;
                candidate = self.compiled(document.live_mixer_routing_gates(&layout));
            }
        }
        let gates_only = candidate.as_ref().is_ok_and(|c| c.gates_only());
        // Classify the unrestricted switch on a detached copy. A blocked
        // unmute must still let a corrected attenuation through, but a mixed
        // close/open is indivisible. The host alone admits the actual write.
        let mut resolved = None;
        if layout.is_dynamic() {
            if let (Some(owners), Ok(proposal)) = (owners, &candidate) {
                let mut copy = proposal.clone();
                // Model address bounds, independent of native admission limits.
                if let Ok(next) = copy.resolve_dynamic(&owners, 256, 1024) {
                    resolved = Some((Arc::new(next), copy.graph().clone()));
                }
            }
            let mut state = self.desired().map_err(delivery_failure)?;
            let opening_only = gates_only
                && resolved
                    .as_ref()
                    .zip(state.audible_graph.as_ref())
                    .is_some_and(|((_, next), old)| !opens_gate(next, old));
            if gate && !opening_only {
                state.pending_switch = Some(revision.max(state.pending_switch.unwrap_or_default()));
            }
        }
        self.delivery_check()?;
        let outcome = candidate
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))
            .and_then(|mut candidate| {
                // A newer document may already have been projected here.
                // Rebase only missing owners on the preceding receipt before
                // checking gate openings and recording cancellation amounts.
                let (confirmed_graph, mutes, transferred) = {
                    let state = self.desired().map_err(delivery_failure)?;
                    if let Some(rack) = &state.audible_rack {
                        deferred_definition =
                            candidate.retain_unavailable_effects(rack.processors.iter());
                    }
                    (
                        state.audible_graph.clone().ok_or(DeliveryError::Fenced)?,
                        state.confirmed_mutes.clone(),
                        state.return_transferred,
                    )
                };
                // Dynamic candidates are in authored order. The host resolves
                // them once against the most recent confirmed identities.
                if !candidate.is_dynamic() {
                    candidate
                        .resolve_confirmed_routes(&confirmed_graph, &mutes, transferred)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                }
                let transferred = candidate.transferred_after_receipt(transferred);
                let mutes = candidate.strip_mutes().to_vec();
                let rack = (!candidate.retain_effect()).then(|| candidate.effect().clone());
                if layout.is_dynamic() {
                    let state = self.desired().map_err(delivery_failure)?;
                    let site = state
                        .gate_owners
                        .as_ref()
                        .and_then(|owners| owners.warm_placement());
                    if let (Some(next), Some(audible)) = (&rack, &state.audible_rack)
                        && next.processors.iter().any(|p| {
                            declined_bypasses.get(&p.key).is_some_and(|&(at, enabled)| {
                                revision > at
                                    && at >= state.bypasses_confirmed_at
                                    && p.enabled == enabled
                                    && audible
                                        .processors
                                        .iter()
                                        .any(|old| old.matches_owner(p) && old.enabled != enabled)
                            })
                        })
                    {
                        return Err(DeliveryError::Rejected(
                            "Restore the declined effect bypass before applying further edits."
                                .into(),
                        ));
                    }
                    // UI refusals after this barrier belong to future edits.
                    // Worker refusals before it may postdate its enqueue.
                    if [cold_refusal, state.cold_delivery_refusal]
                        .into_iter()
                        .flatten()
                        .any(|at| revision > at && at >= state.bypasses_confirmed_at)
                        && !gates_only
                        && (insert_change || state.gate_owners.is_none())
                    {
                        return Err(DeliveryError::Rejected(
                            "Restore the confirmed Mixer inserts before applying further edits."
                                .into(),
                        ));
                    }
                    if state.blocked_warm_switch {
                        if gates_only {
                            candidate.restrict_gate_openings();
                        } else if rack.is_none()
                            || rack != state.audible_rack
                            || site.is_none()
                            || resolved
                                .as_ref()
                                .and_then(|(owners, _)| owners.warm_placement())
                                != site
                        {
                            return Err(DeliveryError::Rejected(
                                "Restore the confirmed effect switch before applying further edits."
                                    .into(),
                            ));
                        }
                    }
                }
                if let Some(next) = &rack {
                    self.check_open(next, block_open)?;
                }
                let graph = candidate.graph().clone();
                if block_open && gates_only {
                    candidate.restrict_gate_openings();
                } else if block_open
                    && (layout.is_dynamic() || opens_gate(&confirmed_graph, &graph))
                {
                    return Err(DeliveryError::Rejected(
                        "Mixer gates cannot open because a control value was declined.".into(),
                    ));
                }
                publish(candidate, desired.clone())
                    .and_then(|receipt| confirmed(revision, receipt))
                    .map(|applied| (applied, graph, rack, mutes, transferred))
            });
        // What the engine applied is audible even if a newer edit superseded it.
        let outcome = outcome.and_then(|(applied, graph, rack, mutes, transferred)| {
            // Gate-only requests are resolved by the host against its
            // confirmed graph. Never install the placeholder as a receipt.
            if gates_only {
                return Ok(applied);
            }
            let mut state = self.desired().map_err(delivery_failure)?;
            // A mute under Solo can be a confirmed no-op on the wire.
            state.confirmed_mutes = mutes;
            state.return_transferred = transferred;
            if let Some(receipt) = applied {
                if receipt.retained_rack {
                    deferred_definition = true;
                } else if let Some(mut rack) = rack {
                    // A disabled insertion didn't claim a processor. A bypassed
                    // survivor, however, still owns its previous definition.
                    rack.processors.retain(|p| {
                        p.enabled
                            || state.audible_rack.as_ref().is_some_and(|previous| {
                                previous
                                    .processors
                                    .iter()
                                    .any(|owner| owner.matches_owner(p))
                            })
                    });
                    state.changed |= rack
                        .processors
                        .iter()
                        .any(|p| p.binding.is_some() && !p.enabled);
                    state.audible_rack = Some(rack);
                }
                // Only startup Sends have previewable token addresses.
                if !layout.is_dynamic() {
                    state.applied_routed = Some(
                        graph
                            .sends
                            .iter()
                            .map(|send| (send.token, send.amount))
                            .collect(),
                    );
                }
                state.audible_graph = Some(graph);
            }
            Ok(applied)
        });
        if !matches!(outcome, Err(DeliveryError::Unresolved(_))) {
            self.delivery_check()?;
        }
        if (deferred_inserts || insert_change && outcome.is_err())
            && desired.load(Ordering::Acquire) == revision
        {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.epoch == epoch
                && state
                    .routing
                    .as_ref()
                    .is_some_and(|route| Arc::ptr_eq(route, &layout))
            {
                state.cold_delivery_refusal = Some(revision);
            }
        }
        if layout.is_dynamic() && outcome.is_ok() {
            let mut state = self.desired().map_err(delivery_failure)?;
            // A successful no-op also confirms the switches on the
            // host's current graph. An old or retired receipt never does.
            if state.epoch == epoch
                && matches!(state.mixer, Mailbox::Active(_))
                && state
                    .routing
                    .as_ref()
                    .is_some_and(|route| Arc::ptr_eq(route, &layout))
                && state.pending_switch.is_none_or(|old| revision >= old)
            {
                // Even a superseded receipt changes the sounding graph,
                // but it cannot release the pending level barrier.
                if let Some((owners, graph)) = resolved {
                    state.audible_graph = Some(graph);
                    state.gate_owners = Some(owners);
                } else {
                    state.gate_owners = None;
                }
                if desired.load(Ordering::Acquire) == revision {
                    state.pending_switch = None;
                    if !gates_only && !deferred_definition {
                        state.bypasses_confirmed_at = state.bypasses_confirmed_at.max(revision);
                        if !state.declined_bypasses.is_empty() {
                            Arc::make_mut(&mut state.declined_bypasses)
                                .retain(|_, (at, _)| *at >= revision);
                        }
                        state.blocked_warm_switch = false;
                        if state.blocked_cold_inserts.is_some_and(|at| revision > at) {
                            state.blocked_cold_inserts = None;
                        }
                        state.cold_delivery_refusal = None;
                    }
                }
            }
        }
        if desired.load(Ordering::Acquire) != revision
            && !matches!(outcome, Err(DeliveryError::Unresolved(_)))
        {
            return Ok(());
        }
        // A refused gate change keeps the previous mix and is reported below.
        if gate && let Err(error @ DeliveryError::Unresolved(_)) = outcome {
            return Err(DeliveryError::Unresolved(EngineError::Performance(
                format!(
                    "Could not confirm the mixer gates at revision {revision}. Playback stopped. {error}"
                ),
            )));
        }
        if (deferred_inserts || deferred_switch || deferred_definition) && outcome.is_ok() {
            let detail = if deferred_inserts {
                "The previous Mixer inserts are still in use."
            } else if deferred_switch {
                "The previous effect bypass setting is still in use."
            } else {
                "The previous Master Post effect definition is still in use."
            };
            let message = format!("{} {detail}", super::DEFERRED);
            self.desired().map_err(delivery_failure)?.notice = Some(message.clone());
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .notice(message);
            return Ok(());
        }
        if shared && !matches!(outcome, Err(DeliveryError::Unresolved(_))) {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.epoch != epoch
                || !matches!(state.mixer, Mailbox::Active(_))
                || !state
                    .routing
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &layout))
                || desired.load(Ordering::Acquire) != revision
            {
                return Ok(());
            }
            if let Some(feedback) = &mut state.shared_routes
                && feedback.report(revision, gates_only, outcome.as_ref().err())
            {
                return Ok(());
            }
        }
        self.report_mixer(revision, outcome, log)
    }

    fn deliver_mixer<T>(
        &self,
        prepare: impl FnOnce(&ProjectDocument) -> Result<T, CompileError>,
        log: &Log,
        publish: impl FnOnce(u32, T) -> Result<Option<MixerApplied>, DeliveryError>,
    ) -> Result<(), String> {
        let (doc, placement) = {
            let mut state = self.desired()?;
            // A control or cancelled preview may have arrived between
            // the drain and this poll. Preview restores have no pending edit.
            if (state.changed || !state.pending.is_empty())
                && state
                    .audible_rack
                    .as_ref()
                    .is_some_and(|rack| rack.processors.iter().any(|p| p.binding.is_some()))
            {
                return Ok(());
            }
            let Mailbox::Active(slot) = &mut state.mixer else {
                return Ok(());
            };
            let Some(doc) = slot.take() else {
                return Ok(());
            };
            let placement = state
                .audible_rack
                .as_ref()
                .map_or(Ok(()), |rack| rack.check_post_placement(&doc));
            (doc, placement)
        };
        let revision = doc.revision();
        let candidate = self.compiled(placement.and_then(|()| prepare(&doc)));
        if !matches!(self.desired()?.mixer, Mailbox::Active(None)) {
            return Ok(());
        }
        let outcome = candidate
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|candidate| publish(revision, candidate))
            .and_then(|receipt| confirmed(revision, receipt));
        if !matches!(outcome, Err(DeliveryError::Unresolved(_)))
            && !matches!(self.desired()?.mixer, Mailbox::Active(None))
        {
            return Ok(());
        }
        self.report_mixer(revision, outcome, log).map_err(|error| {
            format!("Unconfirmed live mixer revision {revision}. {error} Play again.")
        })
    }

    fn report_mixer(
        &self,
        revision: u32,
        outcome: Result<Option<MixerApplied>, DeliveryError>,
        log: &Log,
    ) -> Result<(), DeliveryError> {
        match outcome {
            Ok(receipt) => {
                let detail = receipt.map_or_else(
                    || "audio unchanged".to_string(),
                    |applied| {
                        format!(
                            "audible revision {} at frame {}",
                            applied.audible_revision, applied.sample_frame
                        )
                    },
                );
                let waits = self.desired().map_err(delivery_failure)?.waits;
                let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
                // That part of this same edit waits for the next Play matters
                // more. A later edit reports as usual.
                if revision > waits || !log.shown().is_some_and(|text| text.contains("next Play")) {
                    log.notice(format!("Live mixer revision {revision} · {detail}"));
                }
            }
            Err(error @ DeliveryError::Unresolved(_)) => return Err(error),
            Err(error) => {
                self.desired().map_err(delivery_failure)?.notice = Some(format!(
                    "Live mixer revision {revision} was not applied. {error} The previous mix continues. Play again to hear committed edits."
                ))
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    mod cold_inserts;
    mod dynamic;
    mod gain_automation;
    mod return_removal;
    mod warm_transfers;
    use super::*;
    use blue_data::project::{EffectEdit, LiveEdit, MixerEdit, MixerTap, ProjectOperation};

    #[test]
    fn failed_pass_is_terminal_even_when_a_newer_mix_arrives_during_preparation() {
        let queue = Queue::default();
        queue.lock().mixer = Mailbox::Active(Some(Box::default()));
        let result = queue.deliver_mixer(
            |doc| {
                queue.lock().mixer = Mailbox::Active(Some(Box::new(doc.clone())));
                queue.fail();
                Ok(())
            },
            &Log::default(),
            |_, _| panic!("failed preparation published"),
        );
        assert!(result.is_err());
        assert!(
            queue
                .deliver_mixer(
                    |_| Ok(()),
                    &Log::default(),
                    |_, _| panic!("retried failed pass")
                )
                .is_err()
        );
    }

    #[test]
    fn only_a_capability_refusal_can_fall_back_to_fixed_effects() {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>", r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel><level>-12</level></channel></channelList><channel><name>Master</name>"#);
        assert!(doc.load_xml(&xml, "mix.blue", "test").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let mut attempts = 0;
        for stop in [true, false] {
            let queue = Queue::default();
            let cancelled = std::sync::atomic::AtomicBool::new(false);
            let mut retry = startup.clone();
            let error = retry.admit::<()>(&queue, &cancelled, |layout| {
                assert!(matches!(layout, MixerStartup::Routing(..)));
                if stop {
                    cancelled.store(true, Ordering::Release);
                } else {
                    drop(queue.fail());
                }
                Err(EngineError::UnsupportedCapability("routing"))
            });
            assert!(matches!(
                error,
                Err(EngineError::Cancelled | EngineError::Performance(_))
            ));
            assert!(matches!(retry, MixerStartup::Routing(..)));
        }
        let queue = Queue::default();
        let cancelled = Default::default();
        let error = startup.admit::<()>(&queue, &cancelled, |_| {
            attempts += 1;
            Err(EngineError::Timeout("start"))
        });
        assert!(error.is_err());
        assert_eq!(attempts, 1);
        startup
            .admit(&queue, &cancelled, |layout| {
                attempts += 1;
                match layout {
                    MixerStartup::Routing(..) => Err(EngineError::UnsupportedCapability("routing")),
                    MixerStartup::Effects(fixed) => {
                        assert!(fixed.matches_plan(&plan));
                        Ok(())
                    }
                }
            })
            .unwrap();
        assert_eq!(attempts, 3);
        assert!(matches!(startup, MixerStartup::Effects(_)));
    }

    // Filling Blue Engine's 128-write queue takes about a second, one round
    // trip at a time, and Csound allows no control period over one second. From
    // 7 to 16 seconds of audio the instrument therefore holds each block for
    // BLOCK of wall time, and the last writes wait until shortly before the
    // next block, so the restore gets through before Delivery gives up at the
    // production drain cadence.
    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
    fn a_send_refused_by_the_full_engine_queue_returns_to_its_committed_level() {
        use crate::engine::{Player, live::Delivery};
        use blue_host::engine::{EngineConfig, MixerRouteControlKind, ProjectOutput};
        use std::time::{Duration, Instant};

        const RATE: u64 = 44_100;
        const KSMPS: u64 = 44_100;
        const BLOCK: f64 = 1.5;
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue")
            .replace("<ksmps>64</ksmps>", &format!("<ksmps>{KSMPS}</ksmps>"))
            .replace(
                "<csoundBeats>6</csoundBeats>",
                "<csoundBeats>60</csoundBeats>",
            )
            .replace("i1 0 6", "i1 0 60")
            .replace(
                "aTone poscil",
                &format!(
                    "kTime times\nkStart rtclock\nwait:\nkNow rtclock\n\
                     if kTime &gt;= 7 &amp;&amp; kTime &lt; 16 &amp;&amp; \
                     kNow - kStart &lt; {BLOCK} kgoto wait\naTone poscil"
                ),
            );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "sends.blue", "full-queue").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, ..) = &startup else {
            panic!("the Send study uses routed playback");
        };
        // The routed state, as `routed_send_previews_precede_commit...` builds it.
        let live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        let mut player = Player::default();
        player.live = Some(live);
        player.position = Some(0.5);
        let send = doc.mixer_snapshot().channels[0].post[0].clone();
        let token = layout.send_token(&send.id).unwrap();
        let target = |amount| {
            let parameter = send.send.as_ref().unwrap().parameter_id.clone();
            vec![(send.id.clone(), parameter, amount)]
        };

        let dir = tempfile::tempdir().unwrap();
        let capture = dir.path().join("send.pcm");
        let mut config = EngineConfig::new(
            crate::engine::executable().unwrap(),
            std::env::var_os("BLUE_ZMQ_LIBRARY").unwrap().into(),
        );
        config.project = Some(ProjectOutput::default());
        config.capture_path = Some(capture.clone());
        config.paced_capture = true;
        let mut session = EngineSession::start_live_routing(config, &plan, layout, 1).unwrap();
        queue.activate_mixer(&startup);
        let log = Log::default();
        let mut delivery = Delivery::default();
        let render = |session: &mut EngineSession, seconds: f64| {
            let end = session.state().unwrap().sample_frames + (seconds * RATE as f64) as u64;
            let deadline = Instant::now() + Duration::from_secs(40);
            while session.state().unwrap().sample_frames < end {
                assert!(Instant::now() < deadline, "the engine stopped rendering");
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        render(&mut session, 4.0);

        let preview = player
            .preview(&plan.document, plan.revision, target(1.0))
            .unwrap();
        delivery.flush(&plan, &queue, &mut session, &log).unwrap();
        assert_eq!(delivery.sounding_routed[&token], 1.0);
        render(&mut session, 3.0);

        let fill = |session: &mut EngineSession, writes| {
            (0..writes).any(|_| {
                match session.write_mixer_routing_control(token, MixerRouteControlKind::Send, 0.9) {
                    Ok(()) => false,
                    Err(DeliveryError::Rejected(reason)) => {
                        assert!(reason.contains("queue is full"), "{reason}");
                        true
                    }
                    Err(error) => panic!("{error}"),
                }
            })
        };
        // A block can still empty the queue between the fill and the preview
        // write, so repeat until Delivery itself is refused.
        let mut full_queues = 0;
        let mut amount = 1.0;
        let deadline = Instant::now() + Duration::from_secs(30);
        while delivery.refused.is_none() {
            assert!(Instant::now() < deadline, "Delivery was never refused");
            amount = if amount == 1.0 { 0.8 } else { 1.0 };
            assert!(preview.update(target(amount)));
            let frames = session.state().unwrap().sample_frames;
            while session.state().unwrap().sample_frames == frames {
                assert!(Instant::now() < deadline, "the engine stopped rendering");
            }
            let block = Instant::now();
            assert!(!fill(&mut session, 120), "the queue was not empty");
            std::thread::sleep(
                Duration::from_secs_f64(BLOCK)
                    .saturating_sub(block.elapsed() + Duration::from_millis(180)),
            );
            full_queues += usize::from(fill(&mut session, 16));
            delivery.flush(&plan, &queue, &mut session, &log).unwrap();
        }
        let notice = queue.take_notice().expect("the refusal notice");
        assert!(notice.contains("queue is full"), "{notice}");
        assert!(queue.lock().preview.is_none());

        let mut refused_restores = 0;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            delivery.flush(&plan, &queue, &mut session, &log).unwrap();
            if delivery.refused.is_none() {
                break;
            }
            refused_restores += 1;
            assert!(Instant::now() < deadline, "the Send was never restored");
            std::thread::sleep(Duration::from_millis(16));
        }
        assert_eq!(queue.take_notice(), None, "the restore was abandoned");
        assert_eq!(delivery.sounding_routed, delivery.committed_routed);
        assert_eq!(delivery.sounding_routed[&token], 0.25);
        render(&mut session, 12.0);
        // Cleanup allows 500 ms and STOP waits for the current block, so send
        // it late in a one-second block.
        render(&mut session, 0.5);
        std::thread::sleep(Duration::from_millis(700));
        session.stop().unwrap();

        // Left-channel peak of each tenth of a second.
        let bytes = std::fs::read(&capture).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        let (frames, _) = bytes[16..].as_chunks::<16>();
        let peaks: Vec<f64> = frames
            .as_chunks::<{ RATE as usize / 10 }>()
            .0
            .iter()
            .map(|window| {
                window.iter().fold(0.0, |peak: f64, frame| {
                    peak.max(f64::from_le_bytes(frame[..8].try_into().unwrap()).abs())
                })
            })
            .collect();
        let steady = |section: &[f64]| {
            let low = section.iter().copied().fold(f64::MAX, f64::min);
            let high = section.iter().copied().fold(0.0, f64::max);
            assert!(high - low < 1e-4, "unsteady level {low}..{high}");
            high
        };
        let reference = steady(&peaks[3..30]);
        let loudest = peaks.iter().copied().fold(0.0, f64::max);
        let last = steady(&peaks[peaks.len() - 10..]);
        println!(
            "reference {reference:.6} loudest {loudest:.6} final {last:.6}, \
             {full_queues} full queues, {refused_restores} refused restores"
        );
        // 0.16 sine, dry plus Send into Master at -6 dB.
        let expected = |send: f64| 0.16 * (1.0 + send) * 10_f64.powf(-6.0 / 20.0);
        assert!(full_queues > 0);
        assert!((reference - expected(0.25)).abs() < 1e-4);
        assert!(loudest > expected(0.9) - 1e-4, "the preview never sounded");
        assert!((last - reference).abs() < 1e-5);
    }

    #[test]
    fn a_route_change_on_a_channel_added_during_the_pass_says_it_waits() {
        use blue_data::project::{ArrangementEdit, MixerChannelKind};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>",
            r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel></channel></channelList><channel><name>Master</name>"#,
        );
        assert!(doc.load_xml(&xml, "mix.blue", "added-routing").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(matches!(startup, MixerStartup::Routing(..)));
        queue.activate_mixer(&startup);
        let mut play = |doc: &mut ProjectDocument, op| {
            let change = doc.submit(op).unwrap().unwrap();
            live.commit(doc, change.inverse.live_edit().unwrap());
            queue.take_notice()
        };
        let add = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Add {}));
        play(&mut doc, add);
        let id = |kind, index| doc.mixer_channel_id_at(kind, Some(index)).unwrap();
        let added = id(MixerChannelKind::Source, 1);
        let destination = id(MixerChannelKind::Submix, 0);
        for edit in [
            MixerEdit::SetOutput {
                target: added.clone(),
                destination,
            },
            MixerEdit::SetChannelLevel {
                target: added,
                level: -6.0,
            },
        ] {
            let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
            assert!(play(&mut doc, op).is_some());
        }
    }

    #[test]
    fn routed_gates_and_manual_levels_keep_edit_order() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>",
            r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel><level>-12</level></channel></channelList><channel><name>Master</name>"#,
        );
        assert!(doc.load_xml(&xml, "mix.blue", "ordered-routing").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&MixerStartup::prepare(&doc, &plan).unwrap());
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let gate = |muted| MixerEdit::SetChannelGates {
            target: source.clone(),
            muted: Some(muted),
            solo: None,
        };
        let level = |level| MixerEdit::SetChannelLevel {
            target: source.clone(),
            level,
        };
        for edit in [level(-12.0), gate(true), level(-3.0), gate(false)] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        }
        let mut writes = Vec::new();
        Delivery::default()
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Controls(values) => writes.push(values[0].1),
                    Write::Routing(update) => {
                        assert_eq!(
                            update.desired.load(Ordering::Acquire),
                            update.document.revision()
                        );
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        writes.push(graph.strips[0].gate);
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [-12.0, 0.0, -3.0, 1.0]);

        let unsupported = MixerEdit::AddEffect {
            channel: doc.mixer_snapshot().channels.last().unwrap().id.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Unsupported".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 + ain2 * 0.5\naout2 = ain2".into(),
                comments: String::new(),
            }],
        };
        for edit in [gate(true), unsupported, gate(false), level(0.0)] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            live.commit(&doc, change.inverse.live_edit().unwrap());
        }
        let mut gates = Vec::new();
        let result = Delivery::default().drain(&plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("gain overtook unconfirmed gate")
            };
            assert_eq!(
                update.desired.load(Ordering::Acquire),
                update.document.revision()
            );
            if update.gate {
                // The unsupported chain stays out of the candidate, so the
                // Mute before and after it still reaches the engine.
                let candidate = update.document.live_mixer_routing_candidate(&update.layout);
                let gate = candidate.unwrap().strips[0].gate;
                if gate == 1.0 {
                    return Err(DeliveryError::Rejected("gate refused".into()));
                }
                gates.push(gate);
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(gates, [0.0]);
    }

    #[test]
    fn committed_master_insert_reject_undo_redo_and_pass_fences() {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "test"
            )
            .ok
        );
        let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let insert = |doc: &mut ProjectDocument, code: &str| {
            let patch = doc.mixer_patch(MixerEdit::AddEffect {
                channel: channel.clone(),
                tap: MixerTap::Post,
                edits: vec![EffectEdit::Definition {
                    name: "Stereo processor".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: false,
                    code: code.into(),
                    comments: String::new(),
                }],
            });
            doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap()
        };
        insert(&mut doc, "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5");
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let admitted = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Effects(startup) = &admitted else {
            panic!("Master Post uses fixed effects playback");
        };
        assert_eq!(startup.initial().processors.len(), 1);
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let log = Log::default();
        let change = insert(&mut doc, "aout1 = ain2\naout2 = ain1");
        let kind = change.inverse.live_edit().unwrap();
        assert_eq!(kind, LiveEdit::MixerEffects);
        assert!(live.try_commit(&doc, kind).is_err());
        queue.activate_mixer(&admitted);
        assert!(!live.commit(&doc, kind));
        assert!(live.try_commit(&doc, kind).is_err());
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(startup),
                &log,
                |revision, candidate| {
                    assert_eq!(revision, doc.revision());
                    assert_eq!(candidate.processors.len(), 2);
                    assert_eq!(candidate.processors[0], startup.initial().processors[0]);
                    Err(DeliveryError::Rejected("test refusal".into()))
                },
            )
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("test refusal"));
        let redo = doc.replay(&change.inverse).unwrap();
        assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(startup),
                &log,
                |_, candidate| {
                    assert_eq!(&candidate, startup.initial());
                    Ok(None)
                },
            )
            .unwrap();
        let undo = doc.replay(&redo.inverse).unwrap();
        assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
        let target = doc.mixer_snapshot().channels.last().unwrap().post[1]
            .id
            .clone();
        let op = MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 0,
        };
        let mut movement = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
            .unwrap()
            .unwrap();
        for i in 0..3 {
            if i > 0 {
                movement = doc.replay(&movement.inverse).unwrap();
            }
            let kind = movement.inverse.live_edit().unwrap();
            assert_eq!(kind, LiveEdit::MixerEffects);
            assert!(!live.commit(&doc, kind));
            queue
                .deliver_mixer(
                    |doc| doc.live_mixer_candidate(startup),
                    &log,
                    |_, candidate| {
                        assert_eq!(candidate.processors[usize::from(i == 1)].key, target);
                        Ok(None)
                    },
                )
                .unwrap();
        }
        let undo = doc.replay(&movement.inverse).unwrap();
        assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
        queue.finish_pass().unwrap();
        // The retired pass refuses a later order change, which only waits.
        let redo = doc.replay(&undo.inverse).unwrap();
        let kind = redo.inverse.live_edit().unwrap();
        assert!(live.try_commit(&doc, kind).is_err());
        assert!(live.commit(&doc, kind));
        assert!(queue.take_notice().unwrap().contains("next Play"));
    }

    #[test]
    fn rejected_parameterized_paste_preserves_the_installed_fader() {
        let mut source = ProjectDocument::default();
        assert!(
            source
                .load_xml(
                    include_str!("../../../../../rust/fixtures/mixer-insert-study.blue"),
                    "source.blue",
                    "source"
                )
                .ok
        );
        let key = source.mixer_snapshot().channels.last().unwrap().pre[0]
            .id
            .clone();
        let effect = source.copy_effect(&key).unwrap();
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "test"
            )
            .ok
        );
        let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        // Explicitly exercise fixed fallback even when a native worker
        // would also offer dynamic routing for this initially empty rack.
        let admitted = MixerStartup::Effects(doc.prepare_live_mixer_startup(&plan).unwrap());
        let MixerStartup::Effects(startup) = &admitted else {
            unreachable!()
        };
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&admitted);
        let paste = MixerEdit::PasteEffect {
            channel: channel.clone(),
            tap: MixerTap::Post,
            after: None,
            effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(paste)))
            .unwrap()
            .unwrap();
        assert!(plan.live_state(&doc).is_err());
        assert!(doc.live_mixer_candidate(startup).is_err());
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        assert!(live.bindings_current);
        let level = MixerEdit::SetChannelLevel {
            target: channel,
            level: -12.,
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(level)))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        assert!(live.bindings_current);
    }
    #[test]
    fn refused_tap_move_cannot_reappear_after_removal_on_a_return_edit() {
        refused_tap_followup(false);
    }

    #[test]
    fn undo_removal_republishes_the_refused_tap_when_its_owner_returns() {
        refused_tap_followup(true);
    }

    fn refused_tap_followup(undo_removal: bool) {
        use crate::engine::live::{Delivery, Write};
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue");
        assert!(doc.load_xml(xml, "taps.blue", "tap-refusal").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, ..) = &startup else {
            panic!("expected native routing")
        };
        let mut live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let channels = doc.mixer_snapshot().channels;
        let target = channels[0].post[0].id.clone();
        let mut commit = |edit| {
            let change = doc
                .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                .unwrap()
                .unwrap();
            (
                live.commit(&doc, change.inverse.live_edit().unwrap()),
                change,
            )
        };
        let mut delivery = Delivery::default();
        let mut tick = |reject| {
            let mut graphs = Vec::new();
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::Routing(update) = write else {
                        panic!("expected route publication")
                    };
                    queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                        graphs.push(candidate.graph().clone());
                        if reject {
                            Err(DeliveryError::Rejected("refused tap".into()))
                        } else if candidate.graph() == &layout.graph {
                            Ok(None)
                        } else {
                            gain_receipt(candidate.revision(), 1)
                        }
                    })
                })
                .unwrap();
            graphs
        };
        assert!(
            !commit(MixerEdit::MoveEntryTo {
                target: target.clone(),
                channel: channels[0].id.clone(),
                tap: MixerTap::Pre,
                index: 0
            })
            .0
        );
        let refused = tick(true);
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].chains[0], layout.graph.chains[1]);
        assert!(queue.take_notice().unwrap().contains("refused tap"));
        let (waiting, removed) = commit(MixerEdit::RemoveEntry { target });
        assert!(waiting);
        if undo_removal {
            let retained = tick(false);
            assert_eq!(retained.as_slice(), std::slice::from_ref(&layout.graph));
            let undone = doc.replay(&removed.inverse).unwrap();
            live.commit(&doc, undone.inverse.live_edit().unwrap());
            let restored = tick(false);
            assert_eq!(restored, refused);
            assert_eq!(queue.lock().audible_graph.as_ref(), restored.first());
            return;
        }
        commit(MixerEdit::SetEntryEnabled {
            target: channels[1].post[0].id.clone(),
            enabled: true,
        });
        let applied = tick(false);
        assert_eq!(applied.last().unwrap().chains, layout.graph.chains);
        assert_eq!(applied.last().unwrap().sends[0], layout.graph.sends[0]);
        assert!(applied.last().unwrap().sends[1].enabled);
    }

    #[test]
    fn ordered_send_bypass_and_fader_share_one_route_owner() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "ordered-sends",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(matches!(startup, MixerStartup::Routing(..)));
        queue.activate_mixer(&startup);
        let channels = doc.mixer_snapshot().channels;
        let send = &channels[0].post[0];
        let entry = send.id.clone();
        for edit in [
            MixerEdit::SetSendAmount {
                target: entry.clone(),
                amount: 0.5,
            },
            MixerEdit::SetEntryEnabled {
                target: entry.clone(),
                enabled: false,
            },
            MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -12.0,
            },
            MixerEdit::SetEntryEnabled {
                target: entry.clone(),
                enabled: true,
            },
            MixerEdit::SetSendDestination {
                target: entry,
                destination: channels[2].id.clone(),
            },
        ] {
            let change = doc
                .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                .unwrap()
                .unwrap();
            assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        }
        assert!(
            live.state
                .manual_preview(&send.id, &send.send.as_ref().unwrap().parameter_id, 0.75)
                .is_err()
        );
        let mut writes = Vec::new();
        Delivery::default()
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Controls(values) => writes.push((0, values[0].1)),
                    Write::Routing(update) => {
                        assert_eq!(
                            update.desired.load(Ordering::Acquire),
                            update.document.revision()
                        );
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        let send = graph.sends[0];
                        writes.push((
                            send.destination,
                            if send.enabled { send.amount } else { 0.0 },
                        ));
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [(1, 0.5), (1, 0.0), (0, -12.0), (1, 0.5), (2, 0.5)]);
    }
    #[test]
    fn first_automation_edit_after_route_admission_keeps_bindings() {
        use crate::engine::live::Delivery;
        use blue_data::project::AutomationEdit;

        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue").replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#,
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "sends.blue", "route-automation").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(matches!(startup, MixerStartup::Routing(..)));
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);

        let binding = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "study-gain")
            .unwrap();
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::Color {
                owner: binding.owner.clone(),
                id: binding.parameter_id.clone(),
                color: 0x3399ff,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        // A colour makes no sound.
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Stored));
        assert!(!live.commit(&doc, LiveEdit::Stored));
        assert_eq!(live.revision, doc.revision());
        Delivery::default()
            .drain(&plan, &queue, |_| panic!("color sends no engine write"))
            .unwrap();
        assert!(queue.take_notice().is_none());
        let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
            target: doc.mixer_snapshot().channels[0].post[0].id.clone(),
            amount: 0.5,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        let mut sent = false;
        Delivery::default()
            .drain(&plan, &queue, |write| {
                let crate::engine::live::Write::Routing(update) = write else {
                    panic!("expected a routing revision")
                };
                let graph = update
                    .document
                    .live_mixer_routing_candidate(&update.layout)
                    .unwrap();
                assert_eq!(graph.sends[0].amount, 0.5);
                sent = true;
                Ok(())
            })
            .unwrap();
        assert!(sent);
        assert!(queue.take_notice().is_none());
        queue.finish_pass().unwrap();
    }

    #[test]
    fn deferred_pre_send_move_retires_preview_even_when_the_original_route_still_sounds() {
        let xml = include_str!("../../../../../rust/fixtures/live-two-tap.blue");
        check_deferred_pre_send(xml, 0);
        let paired = xml.replacen(
            "</send>",
            "</send><send><sendChannel>Delay</sendChannel><level>0.375</level><enabled>true</enabled></send>",
            1,
        );
        check_deferred_pre_send(&paired, 1);
    }

    fn check_deferred_pre_send(xml: &str, index: usize) {
        use crate::engine::live::{Delivery, Write};
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "pre.blue", "two-tap").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, ..) = &startup else {
            panic!("expected native routing");
        };
        let live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let mut player = crate::engine::Player::default();
        player.live = Some(live);
        player.position = Some(0.5);
        let channels = doc.mixer_snapshot().channels;
        let strip = &channels[0];
        let pre = &strip.pre[index];
        let post = &strip.post[0];
        let token = layout.send_token(&pre.id).unwrap();
        let target = |entry: &blue_data::project::MixerEntry| {
            vec![(
                entry.id.clone(),
                entry.send.as_ref().unwrap().parameter_id.clone(),
                0.71,
            )]
        };
        let mut delivery = Delivery::default();
        let mut drain = || {
            let mut heard = vec![];
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::RoutingControl(id, amount) = write else {
                        panic!("expected only a Send control");
                    };
                    heard.push((id, amount));
                    Ok(())
                })
                .unwrap();
            heard
        };
        let preview = player
            .preview(&plan.document, doc.revision(), target(pre))
            .unwrap();
        assert_eq!(drain(), [(token, 0.71)]);
        drop(preview);
        assert_eq!(drain(), [(token, layout.graph.sends[index].amount)]);
        let held = player
            .preview(&plan.document, doc.revision(), target(pre))
            .unwrap();
        assert_eq!(drain(), [(token, 0.71)]);
        let op = doc.mixer_patch(MixerEdit::MoveEntry {
            target: pre.id.clone(),
            tap: MixerTap::Post,
            index: 0,
        });
        let moved = doc.submit(ProjectOperation::Mixer(op)).unwrap().unwrap();
        player.live.as_mut().unwrap().defer(&doc, "queue saturated");
        assert!(!held.update(target(pre)));
        assert_eq!(drain(), [(token, layout.graph.sends[index].amount)]);
        assert!(
            player
                .preview(&plan.document, doc.revision(), target(pre))
                .is_none()
        );
        assert!(
            player
                .preview(&plan.document, doc.revision(), target(post))
                .is_some()
        );
        if index == 1 {
            let sibling = &strip.pre[0];
            let active = player
                .preview(&plan.document, doc.revision(), target(sibling))
                .unwrap();
            assert!(!held.update(target(pre)));
            assert_eq!(drain(), [(layout.send_token(&sibling.id).unwrap(), 0.71)]);
            drop(active);
            assert_eq!(
                drain(),
                [(
                    layout.send_token(&sibling.id).unwrap(),
                    layout.graph.sends[0].amount
                )]
            );
        }
        doc.replay(&moved.inverse).unwrap();
        player
            .live
            .as_mut()
            .unwrap()
            .defer(&doc, "queue still saturated");
        let restored = player
            .preview(&plan.document, doc.revision(), target(pre))
            .unwrap();
        assert!(!held.update(target(pre)));
        drop(held);
        assert_eq!(drain(), [(token, 0.71)]);
        drop(restored);
        assert_eq!(drain(), [(token, layout.graph.sends[index].amount)]);
    }

    #[test]
    fn routed_send_previews_precede_commit_respect_barriers_restore_and_handle_refusal() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "routed-send-preview",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(routing, ..) = &startup else {
            panic!("expected routing startup");
        };
        let mut player = crate::engine::Player::default();
        let live = Live::new(plan.clone(), routing.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        player.live = Some(live);
        player.position = Some(0.5);

        let channels = doc.mixer_snapshot().channels;
        let send = &channels[0].post[0];
        let owner = send.id.clone();
        let param = send.send.as_ref().unwrap().parameter_id.clone();
        let token = routing.send_token(&owner).unwrap();
        let committed = routing.graph.sends[0].amount;
        assert_ne!(committed, 0.75);

        let mut delivery = Delivery::default();
        let mut events = Vec::new();

        // 1. Preview then cancel restores committed amount.
        let drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.75)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::RoutingControl(t, v) => events.push(("control", t, v)),
                    other => panic!("unexpected write: {:?}", std::mem::discriminant(&other)),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(events, [("control", token, 0.75)]);
        drop(drag);
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::RoutingControl(t, v) => events.push(("restore", t, v)),
                    other => panic!("unexpected write: {:?}", std::mem::discriminant(&other)),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [("control", token, 0.75), ("restore", token, committed)]
        );

        // 2. Preview then commit: preview control write precedes committed routing revision.
        events.clear();
        let _drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.6)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                let Write::RoutingControl(t, v) = write else {
                    panic!("expected preview control write");
                };
                events.push(("preview", t, v));
                Ok(())
            })
            .unwrap();
        let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
            target: owner.clone(),
            amount: 0.85,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected routing revision");
                };
                let graph = update
                    .document
                    .live_mixer_routing_candidate(&update.layout)
                    .unwrap();
                events.push(("commit", graph.sends[0].token, graph.sends[0].amount));
                queue.record_applied_routed(&graph);
                Ok(())
            })
            .unwrap();
        assert_eq!(events, [("preview", token, 0.6), ("commit", token, 0.85)]);

        // 3. Barrier exclusion: queued gate or Send toggle blocks preview writes until confirmed.
        events.clear();
        let gate_patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: channels[0].id.clone(),
            muted: Some(true),
            solo: None,
        });
        let gate_change = doc
            .submit(ProjectOperation::Mixer(gate_patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, gate_change.inverse.live_edit().unwrap())));
        let _after_gate = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.4)],
            )
            .unwrap();
        // Also simulate a preview arriving while a barrier is still pending.
        assert!(queue.has_pending());
        // Deliver the gate barrier; while a second barrier is queued mid-drain,
        // the preview must NOT overtake either barrier, and once both confirm,
        // the next drain delivers the preview.
        let mut queued_second = false;
        let mut saw_preview_before_barrier = false;
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.gate);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push(("gate", graph.sends[0].token, graph.strips[0].gate));
                        queue.record_applied_routed(&graph);
                        if !queued_second {
                            queued_second = true;
                            let unmute = doc.mixer_patch(MixerEdit::SetChannelGates {
                                target: channels[0].id.clone(),
                                muted: Some(false),
                                solo: None,
                            });
                            let change = doc
                                .submit(ProjectOperation::Mixer(unmute))
                                .unwrap()
                                .unwrap();
                            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
                        }
                    }
                    Write::RoutingControl(t, v) => {
                        saw_preview_before_barrier = true;
                        events.push(("after-gate", t, v));
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert!(!saw_preview_before_barrier);
        assert_eq!(events, [("gate", token, 0.0)]);
        // Re-start preview after the mid-drain commit cleared the previous overlay,
        // confirm the second barrier, then verify the preview lands after it.
        let _after_unmute = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.4)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.gate);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push(("unmute", graph.sends[0].token, graph.strips[0].gate));
                        queue.record_applied_routed(&graph);
                    }
                    Write::RoutingControl(t, v) => events.push(("after-gate", t, v)),
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [
                ("gate", token, 0.0),
                ("unmute", token, 1.0),
                ("after-gate", token, 0.4)
            ]
        );

        // Same check for a Send toggle barrier.
        events.clear();
        let toggle_patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target: owner.clone(),
            enabled: false,
        });
        let toggle_change = doc
            .submit(ProjectOperation::Mixer(toggle_patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, toggle_change.inverse.live_edit().unwrap())));
        let _after_toggle = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.3)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.barrier);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push((
                            "toggle",
                            graph.sends[0].token,
                            f64::from(graph.sends[0].enabled),
                        ));
                        queue.record_applied_routed(&graph);
                    }
                    Write::RoutingControl(t, v) => events.push(("after-toggle", t, v)),
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [("toggle", token, 0.0), ("after-toggle", token, 0.3)]
        );

        // 4. Refused preview ends the preview with a notice, leaves history unchanged and stays alive.
        let revision_before = doc.revision();
        let _refused = player
            .preview(&plan.document, doc.revision(), vec![(owner, param, 0.2)])
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                assert!(matches!(write, Write::RoutingControl(_, 0.2)));
                Err(DeliveryError::Rejected("control refused".into()))
            })
            .unwrap();
        assert_eq!(doc.revision(), revision_before);
        assert!(queue.lock().preview.is_none());
        assert!(queue.take_notice().unwrap().contains("control refused"));
    }

    #[test]
    fn rejected_pre_send_cannot_return_through_a_sibling_after_move_or_removal() {
        use crate::engine::live::{Delivery, Write};

        enum Change {
            Move,
            Remove,
            NewReturn,
        }
        let xml = include_str!("../../../../../rust/fixtures/live-two-tap.blue").replacen(
            "</send>",
            "</send><send><sendChannel>Delay</sendChannel><level>0.375</level><enabled>true</enabled></send>",
            1,
        );
        for change in [Change::Move, Change::Remove, Change::NewReturn] {
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(&xml, "paired.blue", "paired-rejection").ok);
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let startup = MixerStartup::prepare(&doc, &plan).unwrap();
            let MixerStartup::Routing(layout, ..) = &startup else {
                panic!("expected routing")
            };
            let mut live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
            let queue = live.queue();
            queue.activate_mixer(&startup);
            let channels = doc.mixer_snapshot().channels;
            let first = &channels[0].pre[0].id;
            let second = &channels[0].pre[1].id;
            let new_return = if matches!(change, Change::NewReturn) {
                let added = doc
                    .submit(ProjectOperation::Mixer(
                        doc.mixer_patch(MixerEdit::AddSubchannel {}),
                    ))
                    .unwrap()
                    .unwrap();
                live.commit(&doc, added.inverse.live_edit().unwrap());
                doc.mixer_channel_id_at(MixerChannelKind::Submix, Some(2))
            } else {
                None
            };
            let mut commit = |edit| {
                let change = doc
                    .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                    .unwrap()
                    .unwrap();
                live.commit(&doc, change.inverse.live_edit().unwrap());
            };
            let mut delivery = Delivery::default();
            let log = Log::default();
            let mut tick = |reject| {
                let mut graphs = Vec::new();
                delivery
                    .drain(&plan, &queue, |write| {
                        let Write::Routing(update) = write else {
                            panic!("expected route publication")
                        };
                        queue.deliver_routing_with(update, &log, |candidate, _| {
                            graphs.push(candidate.graph().clone());
                            if reject {
                                Err(DeliveryError::Rejected("refused paired edit".into()))
                            } else {
                                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                            }
                        })
                    })
                    .unwrap();
                graphs
            };

            if new_return.is_some() {
                tick(false);
                let _ = queue.take_notice();
                commit(MixerEdit::SetOutput {
                    target: channels[0].id.clone(),
                    destination: channels[2].id.clone(),
                });
            }
            commit(MixerEdit::SetSendDestination {
                target: second.clone(),
                destination: channels[1].id.clone(),
            });
            commit(MixerEdit::SetSendAmount {
                target: second.clone(),
                amount: 0.875,
            });
            let refused = tick(true);
            assert_eq!(refused.len(), 1);
            assert_eq!(refused[0].sends[1].amount, 0.875);
            assert_eq!(
                refused[0].sends[1].destination,
                layout.graph.sends[0].destination
            );
            assert!(queue.take_notice().unwrap().contains("refused paired edit"));
            let mut expected = layout.graph.sends[1];
            match change {
                Change::Remove => commit(MixerEdit::RemoveEntry {
                    target: second.clone(),
                }),
                Change::Move => commit(MixerEdit::MoveEntry {
                    target: second.clone(),
                    tap: MixerTap::Post,
                    index: 0,
                }),
                Change::NewReturn => {
                    assert_ne!(refused[0].strips[0].output, layout.graph.strips[0].output);
                    commit(MixerEdit::SetOutput {
                        target: channels[0].id.clone(),
                        destination: new_return.clone().unwrap(),
                    });
                    commit(MixerEdit::SetSendDestination {
                        target: second.clone(),
                        destination: new_return.unwrap(),
                    });
                    let redirected = tick(false);
                    assert_eq!(
                        redirected.last().unwrap().strips[0].output,
                        layout.graph.strips[0].output
                    );
                    expected.amount = 0.875;
                    assert_eq!(redirected.last().unwrap().sends[1], expected);
                    commit(MixerEdit::SetSendAmount {
                        target: second.clone(),
                        amount: 0.625,
                    });
                    expected.amount = 0.625;
                    assert_eq!(tick(false).last().unwrap().sends[1], expected);
                    commit(MixerEdit::SetEntryEnabled {
                        target: second.clone(),
                        enabled: false,
                    });
                    expected.enabled = false;
                    expected.gate = 0.;
                    assert_eq!(tick(false).last().unwrap().sends[1], expected);
                }
            }
            commit(MixerEdit::SetSendAmount {
                target: first.clone(),
                amount: 0.25,
            });
            let accepted = tick(false);
            assert!(!accepted.is_empty());
            for graph in &accepted {
                assert_eq!(graph.strips[0].output, layout.graph.strips[0].output);
                assert_eq!(graph.sends[1], expected);
            }
            assert_eq!(accepted.last().unwrap().sends[0].amount, 0.25);
            assert_eq!(queue.lock().audible_graph.as_ref(), accepted.last());
        }
    }

    #[test]
    fn a_superseded_applied_revision_still_sets_the_amounts_a_restore_returns_to() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "superseded-send",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(routing, ..) = &startup else {
            panic!("expected routing startup");
        };
        let mut live = Live::new(plan.clone(), routing.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let send = doc.mixer_snapshot().channels[0].post[0].clone();
        let parameter = send.send.as_ref().unwrap().parameter_id.clone();
        let amount = |doc: &mut ProjectDocument, live: &mut Live, amount| {
            let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount,
            });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            assert!(!live.commit(doc, change.inverse.live_edit().unwrap()));
        };
        amount(&mut doc, &mut live, 0.85);

        let log = Log::default();
        let mut delivery = Delivery::default();
        // The engine applies 0.85 after a newer edit has already superseded it.
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected a routing revision");
                };
                queue.deliver_routing_with(update, &log, |_, desired| {
                    let revision = desired.load(Ordering::Acquire);
                    amount(&mut doc, &mut live, 0.4);
                    Ok(Some(MixerApplied {
                        retained_rack: false,
                        revision,
                        audible_revision: 1,
                        sample_frame: 64,
                        order: 0,
                    }))
                })
            })
            .unwrap();
        // The newer revision is refused, so 0.85 remains the audible amount.
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected a routing revision");
                };
                queue.deliver_routing_with(update, &log, |_, _| {
                    Err(DeliveryError::Rejected("routing refused".into()))
                })
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("routing refused"));

        let mut player = crate::engine::Player::default();
        player.live = Some(live);
        player.position = Some(0.5);
        let drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(send.id.clone(), parameter, 0.6)],
            )
            .unwrap();
        let mut writes = Vec::new();
        let mut record = |delivery: &mut Delivery| {
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::RoutingControl(_, value) = write else {
                        panic!("expected a Send control write");
                    };
                    writes.push(value);
                    Ok(())
                })
                .unwrap();
        };
        record(&mut delivery);
        drop(drag);
        record(&mut delivery);
        assert_eq!(writes, [0.6, 0.85]);
    }

    fn routed() -> (ProjectDocument, Live, MixerStartup, String) {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue");
        assert!(doc.load_xml(xml, "sends.blue", "routed").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(.., state) = &startup else {
            panic!("the Send study uses routed playback");
        };
        let live = Live::new(plan.clone(), state.as_ref().clone());
        live.queue().await_mixer();
        let source = doc.mixer_snapshot().channels[0].id.clone();
        (doc, live, startup, source)
    }

    fn mute(doc: &mut ProjectDocument, live: &mut Live, target: &str, muted: bool) {
        let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: target.into(),
            muted: Some(muted),
            solo: None,
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(doc, LiveEdit::Gates));
    }

    fn queued_routes(live: &Live) -> Vec<(u32, bool)> {
        live.queue()
            .lock()
            .pending
            .iter()
            .filter_map(|edit| match edit {
                Pending::Routing(update) => Some((update.document.revision(), update.gate)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_gain_write_never_passes_an_earlier_route_change() {
        let (mut doc, mut live, startup, source) = routed();
        live.queue().activate_mixer(&startup);
        for press in 0..4 {
            mute(&mut doc, &mut live, &source, press % 2 == 0);
        }
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: 3.,
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(&doc, LiveEdit::Manual));
        let held = queued_routes(&live).last().unwrap().0;
        mute(&mut doc, &mut live, &source, true);
        let order: Vec<_> = live
            .queue()
            .lock()
            .pending
            .iter()
            .filter_map(|edit| match edit {
                Pending::Routing(update) => Some(update.document.revision()),
                Pending::Controls(_) => Some(0),
                Pending::Automation(..) => None,
            })
            .collect();
        let write = order.iter().position(|&step| step == 0).unwrap();
        assert_eq!(order[write - 1], held, "{order:?}");
    }

    #[test]
    fn the_project_is_copied_only_while_a_mixer_admission_is_pending() {
        let (mut doc, mut live, _, source) = routed();
        live.queue().abandon_mixer();
        mute(&mut doc, &mut live, &source, true);
        assert_eq!(live.queue().lock().snapshots, 0);
        live.queue().await_mixer();
        mute(&mut doc, &mut live, &source, false);
        assert_eq!(live.queue().lock().snapshots, 1);
        live.queue().abandon_mixer();
        mute(&mut doc, &mut live, &source, true);
        assert_eq!(live.queue().lock().snapshots, 1);
        assert!(live.queue().lock().unadmitted.is_none());
    }

    #[test]
    fn a_mute_made_before_routing_is_admitted_is_published_on_admission() {
        let (mut doc, mut live, startup, source) = routed();
        mute(&mut doc, &mut live, &source, true);
        live.queue().activate_mixer(&startup);
        assert_eq!(queued_routes(&live), [(doc.revision(), true)]);
    }

    #[test]
    fn a_slow_engine_never_loses_the_last_mute() {
        let (mut doc, mut live, startup, source) = routed();
        live.queue().activate_mixer(&startup);
        for press in 0..9 {
            mute(&mut doc, &mut live, &source, press % 2 == 0);
        }
        let routes = queued_routes(&live);
        assert!(routes.len() <= 4, "{routes:?}");
        assert_eq!(routes.last(), Some(&(doc.revision(), true)));
    }

    fn effect_xml(name: &str) -> String {
        format!(
            r#"<effect><name>{name}</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
            <code>aout1 = ain1 * &lt;gain&gt;
aout2 = ain2 * &lt;gain&gt;</code>
            <graphicInterface editEnabled="false"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="{name}-knob" version="2">
            <objectName>gain</objectName><x>1</x><y>1</y><minimum>0</minimum><maximum>1</maximum><value>0.5</value>
            <automationAllowed>true</automationAllowed></bsbObject></bsbObject></graphicInterface>
            <parameterList><parameter name="gain" uniqueId="{name}-gain" min="0" max="1" value="0.5" bdresolution="-1"/></parameterList></effect>"#
        )
    }

    fn master_gain_pass(routed: bool) -> (Pass, MixerStartup, Queue) {
        master_gain_study(routed, false)
    }

    fn master_gain_study(routed: bool, pre: bool) -> (Pass, MixerStartup, Queue) {
        use crate::project::PlaybackSnapshot;
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue");
        let (before, after) = xml.rsplit_once(r#"<effectsChain bin="post"/>"#).unwrap();
        // Same name, different owner. Only the first effect uses the knob.
        let mut xml = format!(
            r#"{before}<effectsChain bin="post">{}
                <effect><name>Gain</name><code>aout1 = ain2
aout2 = ain1</code></effect></effectsChain>{after}"#,
            effect_xml("Gain")
        );
        if pre {
            let (before, after) = xml.rsplit_once(r#"<effectsChain bin="pre"/>"#).unwrap();
            xml = format!(
                r#"{before}<effectsChain bin="pre">{}</effectsChain>{after}"#,
                effect_xml("Pre")
            );
        }
        if routed {
            xml = xml.replace("<channel>\n      <name>Master</name>",
                    r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel></channel></channelList><channel><name>Master</name>"#);
        }
        let xml = xml.replace(
            "<mixer>",
            r#"<mixer panningEnabled="false"><enableMeters>true</enableMeters>"#,
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "gain.blue", "gain-test").ok);
        let playback = PlaybackSnapshot::for_test(doc.clone(), true)
            .compile(Default::default(), Default::default());
        let plan = playback.result.unwrap();
        assert!(playback.meter_layout.is_some() && playback.shared_score.is_none());
        let startup = playback.mixer.unwrap();
        let routed = routed && !pre;
        assert_eq!(matches!(startup, MixerStartup::Routing(..)), routed);
        let state = match &startup {
            MixerStartup::Routing(_, _, state) => state.as_ref().clone(),
            MixerStartup::Effects(_) => playback.live.unwrap(),
        };
        let live = Live::new(plan.clone(), state);
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let mut player = crate::engine::Player::default();
        player.position = Some(0.5);
        player.live = Some(live);
        let pass = Pass {
            doc,
            player,
            plan,
            routed,
            applied: vec![],
        };

        (pass, startup, queue)
    }

    #[test]
    fn master_pre_gain_waits_for_a_declined_bypass_to_close() {
        use crate::engine::live::{Delivery, Write};
        let (mut pass, _, queue) = master_gain_study(true, true);
        let plan = pass.plan.clone();
        let owner = pass.doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        let channel = pass.compiled("Pre-gain");
        let gate = plan
            .playback
            .mixer_gate_bindings
            .as_ref()
            .unwrap()
            .gates
            .iter()
            .find(|g| g.locator.route == "effect" && g.locator.chain_kind == Some("pre"))
            .unwrap()
            .ordinal;
        let mut delivery = Delivery::default();
        let mut tick = |reject: bool| {
            let mut events = Vec::new();
            delivery
                .drain(&plan, &queue, |write| {
                    match write {
                        Write::Gates(bank) => {
                            assert_eq!(bank[gate], 0);
                            events.push("close");
                            if reject {
                                return Err(DeliveryError::Rejected("declined bypass".into()));
                            }
                        }
                        Write::Controls(values) => {
                            for (key, value) in values {
                                if key == channel {
                                    assert_eq!(value, 0.9);
                                    events.push("gain");
                                } else {
                                    assert_eq!(value, -12.);
                                    events.push("level");
                                }
                            }
                        }
                        _ => panic!("unexpected writer"),
                    }
                    Ok(())
                })
                .unwrap();
            events
        };
        pass.apply(MixerEdit::SetEntryEnabled {
            target: owner.clone(),
            enabled: false,
        });
        assert_eq!(tick(true), ["close"]);
        pass.apply(MixerEdit::EditEffect {
            target: owner,
            edits: vec![EffectEdit::Widget {
                edit: blue_data::project::BsbEdit::SetValue {
                    widget: "Pre-knob".into(),
                    value: 0.9,
                },
            }],
        });
        assert_eq!(tick(true), ["close"]);
        assert!(tick(false).is_empty());
        // An independent attenuation can pass. It offers the refused
        // gate again and the held gain must follow its acknowledgement.
        pass.apply(MixerEdit::SetChannelLevel {
            target: pass.channel("1"),
            level: -12.,
        });
        assert_eq!(tick(false), ["level", "close", "gain"]);
        assert!(tick(false).is_empty());
    }

    #[test]
    fn master_pre_cancelled_preview_must_restore_before_opening_its_gate() {
        use crate::engine::live::{Delivery, Write};
        // Include a return so routing would otherwise have been admitted.
        let (mut pass, startup, queue) = master_gain_study(true, true);
        let MixerStartup::Effects(fixed) = startup else {
            panic!("Pre needs the stock gate bank")
        };
        let plan = pass.plan.clone();
        let owner = pass.doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        let channel = pass.compiled("Pre-gain");
        let gate = plan
            .playback
            .mixer_gate_bindings
            .as_ref()
            .unwrap()
            .gates
            .iter()
            .find(|g| g.locator.route == "effect" && g.locator.chain_kind == Some("pre"))
            .unwrap()
            .ordinal;
        let mut delivery = Delivery::default();
        let mut tick = |decline: bool| {
            let mut controls = vec![];
            let mut gates = vec![];
            delivery
                .drain(&plan, &queue, |write| match write {
                    Write::Controls(values) => {
                        controls.extend(values);
                        if decline {
                            Err(DeliveryError::Rejected("declined restore".into()))
                        } else {
                            Ok(())
                        }
                    }
                    Write::Gates(vector) => {
                        gates.push(vector[gate]);
                        Ok(())
                    }
                    _ => panic!("unexpected writer"),
                })
                .unwrap();
            queue
                .deliver_fixed(&fixed, &delivery, &Log::default(), |_, _| {
                    panic!("Pre changed the Post rack")
                })
                .unwrap();
            (controls, gates)
        };
        let toggle = |enabled| MixerEdit::SetEntryEnabled {
            target: owner.clone(),
            enabled,
        };
        pass.apply(toggle(false));
        assert_eq!(tick(false), (vec![], vec![0]));
        let drag = pass
            .player
            .preview(
                &plan.document,
                pass.doc.revision(),
                vec![(owner.clone(), "Pre-gain".into(), 0.9)],
            )
            .unwrap();
        assert_eq!(tick(false), (vec![(channel.clone(), 0.9)], vec![]));
        drop(drag);
        pass.apply(toggle(true));
        let (writes, gates) = tick(true);
        assert!(!writes.is_empty() && writes.iter().all(|(key, v)| key == &channel && *v == 0.5));
        assert!(gates.is_empty());
        assert!(pass.notice().is_some());
        pass.apply(MixerEdit::EditEffect {
            target: owner,
            edits: vec![EffectEdit::Widget {
                edit: blue_data::project::BsbEdit::SetValue {
                    widget: "Pre-knob".into(),
                    value: 0.25,
                },
            }],
        });
        assert_eq!(tick(false), (vec![(channel, 0.25)], vec![1]));
    }

    impl Queue {
        // Keep the workbench request, queue and receipt handling intact.
        // Only the native acknowledgement is simulated.
        pub(in crate::engine) fn acknowledge_transfer(
            &self,
            plan: &blue_data::project::EnginePlan,
            log: &Log,
            fixed: Option<&LiveMixerStartup>,
        ) -> Vec<u32> {
            use crate::engine::live::{Delivery, Write};
            let mut receipts = vec![];
            let mut delivery = Delivery::default();
            delivery
                .drain(plan, self, |write| {
                    let Write::Routing(update) = write else {
                        panic!("unexpected ordinary write for a delay transfer")
                    };
                    self.deliver_routing_with(update, log, |candidate, _| {
                        assert_eq!(candidate.warm_transfer(), Some((1, 0)));
                        receipts.push(candidate.revision());
                        gain_receipt(candidate.revision(), 1)
                    })
                })
                .unwrap();
            if let Some(layout) = fixed {
                self.deliver_fixed(layout, &delivery, log, |_, _| {
                    panic!("fixed rack cannot move the delay")
                })
                .unwrap();
            }
            receipts
        }
    }

    fn gain_receipt(
        revision: u32,
        audible_revision: u64,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        Ok(Some(MixerApplied {
            retained_rack: false,
            revision,
            audible_revision,
            sample_frame: 64 * audible_revision,
            order: 0,
        }))
    }

    fn delay_startup(
        doc: &ProjectDocument,
        player: &mut crate::engine::Player,
    ) -> (LiveMixerStartup, Queue) {
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
        let live = Live::new(plan.clone(), plan.live_state(doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&MixerStartup::Effects(fixed.clone()));
        player.position = Some(0.5);
        player.live = Some(live);
        (fixed, queue)
    }

    #[test]
    fn master_post_delay_refusal_undo_and_a_late_receipt_after_stop() {
        use crate::engine::live::Delivery;
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/live-delay.blue");
        assert!(doc.load_xml(xml, "delay.blue", "delay").ok);
        let mut player = crate::engine::Player::default();
        let (fixed, queue) = delay_startup(&doc, &mut player);
        let original = fixed.initial();
        let mut moved = original.clone();
        moved.processors.swap(0, 1);
        let edit = MixerEdit::MoveEntry {
            target: original.processors[0].key.clone(),
            tap: MixerTap::Post,
            index: 2,
        };
        let patch = doc.mixer_patch(edit);
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        let log = Log::default();
        let delivery = Delivery::default();
        queue
            .deliver_fixed(&fixed, &delivery, &log, |_, candidate| {
                assert_eq!(candidate, moved);
                Err(DeliveryError::Rejected("test refusal".into()))
            })
            .unwrap();
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("previous mix continues")
        );
        assert_eq!(queue.lock().audible_rack.as_ref(), Some(original));
        assert_eq!(doc.live_master_rack().unwrap(), moved);

        // Undo is already audible. Redo is independent of the failed attempt.
        let undo = doc.replay(&change.inverse).unwrap();
        player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
        queue
            .deliver_fixed(&fixed, &delivery, &log, |_, candidate| {
                assert_eq!(&candidate, original);
                Ok(None)
            })
            .unwrap();
        assert!(
            log.lock()
                .unwrap()
                .shown()
                .unwrap()
                .contains("audio unchanged")
        );
        let redo = doc.replay(&undo.inverse).unwrap();
        player.reconcile(Some((&doc, redo.inverse.live_edit().unwrap())));

        // Stop with Redo in flight, undo while stopped and replay the very
        // same document. Only the retired queue may see this late success.
        let mut replay = None;
        queue
            .deliver_fixed(&fixed, &delivery, &log, |revision, candidate| {
                assert_eq!(candidate, moved);
                player.stop();
                let _ = doc.replay(&redo.inverse).unwrap();
                replay = Some(delay_startup(&doc, &mut player).1);
                gain_receipt(revision, 1)
            })
            .unwrap();
        let replay = replay.unwrap();
        assert_eq!(queue.lock().audible_rack.as_ref(), Some(&moved));
        assert_eq!(replay.lock().audible_rack.as_ref(), Some(original));
        assert!(replay.take_notice().is_none());
        assert!(player.live.is_some());
    }

    #[test]
    fn a_gate_receipt_cannot_acknowledge_a_rack_that_exceeded_capacity() {
        use crate::engine::live::{Delivery, Write};
        let mut pass = Pass::new(true);
        let master = pass.channel("Master");
        let queue = pass.player.live.as_ref().unwrap().queue();
        let original = queue.lock().audible_rack.clone().unwrap();
        let plan = pass.plan.clone();
        let mut delivery = Delivery::default();
        let log = Log::default();
        let mut publish = |gate: bool| {
            let mut sent = false;
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::Routing(update) = write else {
                        panic!("expected routing")
                    };
                    queue.deliver_routing_with(update, &log, |candidate, _| {
                        sent = true;
                        assert_ne!(candidate.effect(), &original);
                        assert_eq!(candidate.strip_mutes().last(), Some(&gate));
                        if !gate {
                            return Err(DeliveryError::Rejected("live effect capacity".into()));
                        }
                        let mut confirmed = gain_receipt(candidate.revision(), 1)?.unwrap();
                        confirmed.retained_rack = true;
                        Ok(Some(confirmed))
                    })
                })
                .unwrap();
            assert!(sent);
        };
        pass.apply(MixerEdit::DuplicateEffect {
            target: pass.entry("Master", 0),
        });
        publish(false);
        pass.apply(MixerEdit::SetChannelGates {
            target: master,
            muted: Some(true),
            solo: None,
        });
        publish(true);
        assert!(queue.take_notice().unwrap().contains("next Play"));
        let state = queue.lock();
        assert_eq!(state.audible_rack.as_ref(), Some(&original));
        assert_eq!(state.confirmed_mutes.last(), Some(&true));
        assert_eq!(
            state
                .audible_graph
                .as_ref()
                .unwrap()
                .strips
                .last()
                .unwrap()
                .gate,
            0.
        );
    }

    #[test]
    fn a_changed_cold_delay_waits_while_the_confirmed_master_mutes() {
        use crate::engine::live::{Delivery, Write};
        let mut pass = Pass::new(true);
        let master = pass.channel("Master");
        let queue = pass.player.live.as_ref().unwrap().queue();
        let plan = pass.plan.clone();
        let mut delivery = Delivery::default();
        let log = Log::default();
        let mut drain = |retain: bool, muted: bool| {
            let mut sent = false;
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::Routing(update) = write else {
                        panic!("expected routed update")
                    };
                    queue.deliver_routing_with(update, &log, |candidate, _| {
                        sent = true;
                        assert_eq!(candidate.retain_effect(), retain);
                        assert_eq!(candidate.strip_mutes().last(), Some(&muted));
                        if retain && !muted {
                            Ok(None)
                        } else {
                            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                        }
                    })
                })
                .unwrap();
            assert!(sent);
        };
        let code = include_str!("../../../../../rust/fixtures/live-delay.blue")
            .split_once("<code>")
            .unwrap()
            .1
            .split_once("</code>")
            .unwrap()
            .0;
        let definition = |seconds: &str| EffectEdit::Definition {
            name: "Delay".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.replace("0.04", seconds),
            comments: String::new(),
        };
        pass.apply(MixerEdit::AddEffect {
            channel: master.clone(),
            tap: MixerTap::Post,
            edits: vec![definition("0.04")],
        });
        drain(false, false);
        let original = queue.lock().audible_rack.clone().unwrap();
        assert!(original.processors[1].stateful.is_some());
        pass.apply(MixerEdit::EditEffect {
            target: pass.entry("Master", 1),
            edits: vec![definition("0.08")],
        });
        drain(true, false);
        assert!(queue.take_notice().unwrap().contains("next Play"));
        pass.apply(MixerEdit::SetChannelGates {
            target: master,
            muted: Some(true),
            solo: None,
        });
        drain(true, true);
        let state = queue.lock();
        assert_eq!(state.audible_rack.as_ref(), Some(&original));
        assert_eq!(state.confirmed_mutes.last(), Some(&true));
        assert_eq!(
            state
                .audible_graph
                .as_ref()
                .unwrap()
                .strips
                .last()
                .unwrap()
                .gate,
            0.0
        );
    }

    #[test]
    fn master_gain_retains_only_the_acknowledged_bypass_on_incompatible_edits() {
        use crate::engine::live::{Delivery, Write};
        for outcome in ["refused", "coalesced", "applied"] {
            let (mut pass, _, queue) = master_gain_pass(true);
            let target = pass.entry("Master", 0);
            let mut delivery = Delivery::default();
            let log = Log::default();
            let plan = pass.plan.clone();
            let mut drain = |retain: bool| {
                let mut sent = 0;
                delivery
                    .drain(&plan, &queue, |write| {
                        let Write::Routing(update) = write else {
                            panic!("expected routed rack")
                        };
                        queue.deliver_routing_with(update, &log, |candidate, _| {
                            sent += 1;
                            assert_eq!(candidate.retain_effect(), retain, "{outcome}");
                            if !retain {
                                assert!(!candidate.effect().processors[0].enabled);
                                if outcome == "refused" {
                                    return Err(DeliveryError::Rejected("refused".into()));
                                }
                            }
                            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                        })
                    })
                    .unwrap();
                assert_eq!(sent, 1);
                let state = queue.lock();
                assert_eq!(
                    state.audible_rack.as_ref().unwrap().processors[0].enabled,
                    outcome != "applied"
                );
            };
            pass.apply(MixerEdit::SetEntryEnabled {
                target: target.clone(),
                enabled: false,
            });
            if outcome != "coalesced" {
                drain(false);
            }
            pass.apply(MixerEdit::RemoveEntry { target });
            drain(true);
            pass.apply(MixerEdit::SetOutput {
                target: pass.channel("1"),
                destination: pass.channel("Return"),
            });
            drain(true);
        }
    }

    fn master_gain_edit(owner: &str, value: f64) -> MixerEdit {
        MixerEdit::EditEffect {
            target: owner.into(),
            edits: vec![EffectEdit::Widget {
                edit: blue_data::project::BsbEdit::SetValue {
                    widget: "Gain-knob".into(),
                    value,
                },
            }],
        }
    }

    #[test]
    fn master_gain_cannot_open_on_a_declined_attenuation_or_cancelled_preview() {
        use crate::engine::live::{Delivery, Write};
        for (routed, strip) in [(false, false), (true, false), (true, true)] {
            for (preview, fader) in [(false, false), (true, false), (true, true)] {
                let (mut pass, startup, queue) = master_gain_pass(routed);
                let owner = pass.entry("Master", 0);
                let channel = pass.compiled("Gain-gain");
                let plan = pass.plan.clone();
                let mut delivery = Delivery::default();
                let log = Log::default();
                let mut tick = |decline: bool| {
                    let mut writes = Vec::new();
                    let publish = |revision| {
                        assert!(!decline, "opened before attenuation");
                        gain_receipt(revision, 1)
                    };
                    delivery
                        .drain(&plan, &queue, |write| match write {
                            Write::Controls(values) => {
                                writes.extend(values);
                                if decline {
                                    Err(DeliveryError::Rejected("declined attenuation".into()))
                                } else {
                                    Ok(())
                                }
                            }
                            Write::Gates(_) if !routed => Ok(()),
                            Write::Routing(update) => {
                                queue.deliver_routing_with(update, &log, |candidate, _| {
                                    publish(candidate.revision())
                                })
                            }
                            _ => panic!("unexpected write"),
                        })
                        .unwrap();
                    if let MixerStartup::Effects(fixed) = &startup {
                        queue
                            .deliver_fixed(fixed, &delivery, &log, |revision, _| publish(revision))
                            .unwrap();
                    }
                    writes
                };
                let source = pass.channel("1");
                let toggle = |enabled: bool| {
                    if strip {
                        MixerEdit::SetChannelGates {
                            target: source.clone(),
                            muted: Some(!enabled),
                            solo: None,
                        }
                    } else {
                        MixerEdit::SetEntryEnabled {
                            target: owner.clone(),
                            enabled,
                        }
                    }
                };
                let open = || {
                    let state = queue.lock();
                    let enabled = state.audible_rack.as_ref().unwrap().processors[0].enabled;
                    if strip {
                        assert!(enabled, "the gain remains enabled across strip edits");
                        state.audible_graph.as_ref().unwrap().strips[0].gate == 1.0
                    } else {
                        enabled
                    }
                };
                let gain = |value| master_gain_edit(&owner, value);
                pass.apply(toggle(false));
                assert!(tick(false).is_empty());
                assert!(!open());
                if preview {
                    let drag = pass
                        .player
                        .preview(
                            &plan.document,
                            pass.doc.revision(),
                            vec![(owner.clone(), "Gain-gain".into(), 0.9)],
                        )
                        .unwrap();
                    assert_eq!(tick(false), [(channel.clone(), 0.9)]);
                    drop(drag);
                    if fader {
                        // Force the restore into a commit batch even though
                        // no gain has ever been committed on this pass.
                        pass.apply(MixerEdit::SetChannelLevel {
                            target: pass.channel("Master"),
                            level: -12.0,
                        });
                    }
                } else {
                    pass.apply(gain(0.9));
                    assert_eq!(tick(false), [(channel.clone(), 0.9)]);
                    pass.apply(gain(0.25));
                }
                pass.apply(toggle(true));
                let attempts = tick(true);
                let expected = (channel.clone(), if preview { 0.5 } else { 0.25 });
                assert!(attempts.contains(&expected), "{attempts:?}");
                if fader {
                    assert!(attempts.contains(&(pass.compiled("study-gain"), -12.0)));
                }
                assert!(!open());
                assert!(pass.notice().is_some());
                pass.apply(gain(0.375));
                assert!(tick(false).contains(&(channel, 0.375)));
                pass.apply(toggle(false));
                pass.apply(toggle(true));
                tick(false);
                assert!(open());
            }
        }
    }

    #[test]
    fn a_declined_level_allows_send_closure_but_not_reopening_with_a_retained_rack() {
        use crate::engine::live::{Delivery, Write};
        let mut pass = Pass::new(true);
        let queue = pass.player.live.as_ref().unwrap().queue();
        let plan = pass.plan.clone();
        let log = Log::default();
        let mut delivery = Delivery::default();
        let mut tick = |blocked| {
            let mut published = vec![];
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::Routing(mut update) = write else {
                        panic!("expected routing")
                    };
                    update.block_open = blocked;
                    queue.deliver_routing_with(update, &log, |candidate, _| {
                        assert!(candidate.retain_effect());
                        published.push(candidate.graph().sends[0].enabled);
                        gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                    })
                })
                .unwrap();
            published
        };
        pass.apply(MixerEdit::AddEffect {
            channel: pass.channel("Master"),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Unsupported".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 + ain2 * 0.5\naout2 = ain2".into(),
                comments: String::new(),
            }],
        });
        assert_eq!(tick(false), [true]);
        let target = pass.entry("1", 0);
        let toggle = |enabled| MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled,
        };
        pass.apply(toggle(false));
        assert_eq!(tick(true), [false]);
        pass.apply(toggle(true));
        assert!(tick(true).is_empty());
        assert!(!queue.lock().audible_graph.as_ref().unwrap().sends[0].enabled);
        assert!(pass.notice().unwrap().contains("cannot open"));
        // Another route edit retries the opening only after correction.
        pass.apply(MixerEdit::SetOutput {
            target: pass.channel("2"),
            destination: pass.channel("Room"),
        });
        assert_eq!(tick(false), [true]);
    }

    #[test]
    fn master_gain_waits_for_the_fixed_bypass_receipt_before_increasing() {
        use crate::engine::live::{Delivery, Write};
        for reject in [false, true] {
            let (mut pass, startup, queue) = master_gain_pass(false);
            let MixerStartup::Effects(fixed) = startup else {
                unreachable!()
            };
            let target = pass.entry("Master", 0);
            let plan = pass.plan.clone();
            let mut delivery = Delivery::default();
            let log = Log::default();
            let mut tick = |reject: bool| {
                let mut writes = vec![];
                delivery
                    .drain(&plan, &queue, |write| {
                        match write {
                            Write::Controls(values) => writes.extend(values),
                            Write::Gates(_) => (),
                            _ => panic!("unexpected write"),
                        }
                        Ok(())
                    })
                    .unwrap();
                let mut bypass = None;
                queue
                    .deliver_fixed(&fixed, &delivery, &log, |revision, rack| {
                        bypass = Some(!rack.processors[0].enabled);
                        if reject {
                            Err(DeliveryError::Rejected("refused bypass".into()))
                        } else {
                            gain_receipt(revision, 1)
                        }
                    })
                    .unwrap();
                (writes, bypass)
            };
            let toggle = |enabled| MixerEdit::SetEntryEnabled {
                target: target.clone(),
                enabled,
            };
            pass.apply(toggle(false));
            pass.apply(master_gain_edit(&target, 0.9));
            assert_eq!(tick(reject), (vec![], Some(true)));
            let channel = pass.compiled("Gain-gain");
            if reject {
                assert!(pass.notice().is_some());
                assert_eq!(tick(false), (vec![], None));
                pass.apply(master_gain_edit(&target, 0.25));
                assert_eq!(tick(false), (vec![(channel.clone(), 0.25)], None));
                pass.apply(toggle(true));
                assert_eq!(tick(false), (vec![], Some(false)));
                pass.apply(master_gain_edit(&target, 0.9));
            }
            assert_eq!(tick(false), (vec![(channel, 0.9)], None));
        }
    }

    #[test]
    fn master_gain_refused_bypass_restores_a_quiet_preview_and_keeps_the_old_limit() {
        use crate::engine::live::{Delivery, Write};
        for routed in [false, true] {
            for preview in [false, true] {
                let (mut pass, startup, queue) = master_gain_pass(routed);
                let target = pass.entry("Master", 0);
                let channel = pass.compiled("Gain-gain");
                let plan = pass.plan.clone();
                let mut delivery = Delivery::default();
                let log = Log::default();
                let mut tick = || {
                    let mut writes = vec![];
                    let mut refused = false;
                    let mut reject = || {
                        refused = true;
                        Err(DeliveryError::Rejected("refused bypass".into()))
                    };
                    delivery
                        .drain(&plan, &queue, |write| match write {
                            Write::Controls(values) => {
                                writes.extend(values);
                                Ok(())
                            }
                            Write::Gates(_) => Ok(()),
                            Write::Routing(update) => {
                                queue.deliver_routing_with(update, &log, |_, _| reject())
                            }
                            _ => panic!("unexpected write"),
                        })
                        .unwrap();
                    if let MixerStartup::Effects(fixed) = &startup {
                        queue
                            .deliver_fixed(fixed, &delivery, &log, |_, _| reject())
                            .unwrap();
                    }
                    (writes, refused)
                };
                if preview {
                    let drag = pass
                        .player
                        .preview(
                            &plan.document,
                            pass.doc.revision(),
                            vec![(target.clone(), "Gain-gain".into(), 0.)],
                        )
                        .unwrap();
                    assert_eq!(tick(), (vec![(channel.clone(), 0.)], false));
                    drop(drag);
                }
                pass.apply(MixerEdit::SetEntryEnabled {
                    target: target.clone(),
                    enabled: false,
                });
                if !preview {
                    pass.apply(master_gain_edit(&target, 0.9));
                }
                let restore = if preview {
                    vec![(channel.clone(), 0.5)]
                } else {
                    vec![]
                };
                assert_eq!(tick(), (restore, true));
                assert!(queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled);

                // An unsupported sibling must not release the refused owner's
                // higher gain on the next ordinary channel write.
                pass.apply(MixerEdit::EditEffect {
                    target: pass.entry("Master", 1),
                    edits: vec![EffectEdit::Definition {
                        name: "Gain".into(),
                        inputs: 2,
                        outputs: 2,
                        modern: false,
                        code: "aout1 = tanh(ain1)\naout2 = ain2".into(),
                        comments: String::new(),
                    }],
                });
                pass.apply(MixerEdit::SetChannelLevel {
                    target: pass.channel("Master"),
                    level: -9.,
                });
                let (writes, _) = tick();
                assert!(!writes.is_empty());
                assert!(!writes.iter().any(|(key, _)| key == &channel));
                pass.apply(master_gain_edit(&target, 0.25));
                assert_eq!(tick().0, vec![(channel, 0.25)]);
            }
        }
    }

    #[test]
    fn master_gain_keeps_its_writer_across_bypass_refusal_and_reorder() {
        use crate::engine::live::{Delivery, Write};
        use blue_data::project::BsbEdit;

        for routed in [false, true] {
            let (mut pass, startup, queue) = master_gain_pass(routed);
            let plan = pass.plan.clone();
            let fixed = match &startup {
                MixerStartup::Effects(fixed) | MixerStartup::Routing(_, fixed, _) => fixed,
            };
            let owner = pass.entry("Master", 0);
            let control = plan
                .controls
                .iter()
                .find(|c| c.parameter_id == "Gain-gain")
                .unwrap();
            assert_eq!(control.owner, owner);
            let mut expected = fixed.initial().clone();
            assert_eq!(expected.processors[0].key, owner);
            assert!(expected.processors[0].binding.is_some());
            assert!(expected.processors[1].binding.is_none());
            let gain = |value| MixerEdit::EditEffect {
                target: owner.clone(),
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "Gain-knob".into(),
                        value,
                    },
                }],
            };
            let mut delivery = Delivery::default();
            let log = Log::default();
            let flush =
                |delivery: &mut Delivery, expected: &LiveMixerCandidate, revision: u32, result| {
                    let mut result = Some(result);
                    let mut publish = |sent: u32, candidate: &LiveMixerCandidate| {
                        assert_eq!(sent, revision);
                        assert_eq!(candidate, expected);
                        result.take().unwrap()
                    };
                    let outcome = if routed {
                        delivery.drain(&plan, &queue, |write| {
                            let Write::Routing(update) = write else {
                                panic!("expected route and rack")
                            };
                            queue.deliver_routing_with(update, &log, |candidate, _| {
                                publish(candidate.revision(), candidate.effect())
                            })
                        })
                    } else {
                        delivery
                            .drain(&plan, &queue, |write| {
                                assert!(matches!(write, Write::Gates(_)));
                                Ok(())
                            })
                            .unwrap();
                        queue.deliver_fixed(fixed, delivery, &log, |revision, candidate| {
                            publish(revision, &candidate)
                        })
                    };
                    assert!(result.is_none());
                    outcome
                };
            let bypass = MixerEdit::SetEntryEnabled {
                target: owner.clone(),
                enabled: false,
            };
            pass.apply(bypass);
            expected.processors[0].enabled = false;
            flush(
                &mut delivery,
                &expected,
                pass.doc.revision(),
                Err(DeliveryError::Rejected("test refusal".into())),
            )
            .unwrap();
            assert!(pass.notice().unwrap().contains("previous mix continues"));
            assert!(log.lock().unwrap().shown().is_none());

            let undo = pass
                .doc
                .replay(&pass.applied.pop().unwrap().inverse)
                .unwrap();
            pass.follow(&undo);
            expected.processors[0].enabled = true;
            flush(&mut delivery, &expected, pass.doc.revision(), Ok(None)).unwrap();
            let redo = pass.doc.replay(&undo.inverse).unwrap();
            pass.follow(&redo);
            expected.processors[0].enabled = false;
            flush(
                &mut delivery,
                &expected,
                pass.doc.revision(),
                gain_receipt(pass.doc.revision(), 1),
            )
            .unwrap();
            assert!(
                log.lock()
                    .unwrap()
                    .shown()
                    .unwrap()
                    .contains("audible revision 1 at frame 64")
            );
            pass.apply(MixerEdit::MoveEntry {
                target: owner.clone(),
                tap: MixerTap::Post,
                index: 2,
            });
            expected.processors.swap(0, 1);
            flush(
                &mut delivery,
                &expected,
                pass.doc.revision(),
                gain_receipt(pass.doc.revision(), 2),
            )
            .unwrap();
            assert_eq!(pass.entry("Master", 1), owner);
            pass.apply(MixerEdit::SetEntryEnabled {
                target: owner.clone(),
                enabled: true,
            });
            expected.processors[1].enabled = true;
            flush(
                &mut delivery,
                &expected,
                pass.doc.revision(),
                gain_receipt(pass.doc.revision(), 3),
            )
            .unwrap();

            pass.apply(gain(0.25));
            let undo = pass
                .doc
                .replay(&pass.applied.pop().unwrap().inverse)
                .unwrap();
            pass.follow(&undo);
            let redo = pass.doc.replay(&undo.inverse).unwrap();
            pass.follow(&redo);
            let mut writes = vec![];
            delivery
                .drain(&plan, &queue, |write| {
                    match write {
                        Write::Controls(values) => writes.extend(values),
                        Write::Gates(_) if !routed => {}
                        _ => panic!("manual gain must use its installed channel"),
                    }
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                writes,
                [0.25, 0.5, 0.25].map(|value| (control.channel.clone(), value))
            );
            assert!(matches!(queue.lock().mixer, Mailbox::Active(None)));

            // A reply for another edit is uncertain. Never show success, or
            // accept the graph's Send seeds as the new restore baseline.
            pass.apply(MixerEdit::SetEntryEnabled {
                target: owner.clone(),
                enabled: false,
            });
            expected.processors[1].enabled = false;
            let revision = pass.doc.revision();
            let error = flush(
                &mut delivery,
                &expected,
                revision,
                gain_receipt(revision - 1, 4),
            )
            .unwrap_err();
            assert!(error.contains("expected revision"), "{error}");
            assert!(queue.take_applied_routed().is_none());
            assert!(
                log.lock()
                    .unwrap()
                    .shown()
                    .unwrap()
                    .contains("audible revision 3 at frame 192")
            );
        }
    }

    /// A playing pass of three instruments with two buses. A panned one, as
    /// new projects are, has effects A and B and a Send on channel 1. A routed
    /// one has two Sends there. Both have effect M on Master Post.
    struct Pass {
        doc: ProjectDocument,
        player: crate::engine::Player,
        plan: Arc<blue_data::project::EnginePlan>,
        routed: bool,
        applied: Vec<blue_data::project::ProjectChange>,
    }

    /// What reached the engine: level and knob writes, the gate vector and
    /// the routed graph.
    #[derive(Debug, Default)]
    struct Sent {
        /// Owner, parameter, compiled channel and value.
        values: Vec<(String, String, String, f64)>,
        gates: Option<Vec<u8>>,
        graph: Option<blue_data::project::LiveMixerRoutingGraph>,
        /// The Master Post rack published with the last graph.
        rack: Option<LiveMixerCandidate>,
        /// Whether the last graph may end the pass if it is unconfirmed.
        gate: bool,
    }

    impl Pass {
        fn new(routed: bool) -> Self {
            Self::with_score(routed, "", "<score/>")
        }

        fn with_score(routed: bool, groups: &str, score: &str) -> Self {
            let send = |to: &str| {
                format!(
                    "<send><sendChannel>{to}</sendChannel><level>0.5</level><enabled>true</enabled></send>"
                )
            };
            let chain = |entries: String| {
                format!(
                    r#"<effectsChain bin="pre"/><effectsChain bin="post">{entries}</effectsChain>"#
                )
            };
            let first = if routed {
                chain(send("Room") + &send("Delay"))
            } else {
                chain(effect_xml("A") + &effect_xml("B") + &send("Room"))
            };
            let channel = |name: &str, entries: &str| {
                format!(
                    "<channel><name>{name}</name><outChannel>Master</outChannel>{entries}</channel>"
                )
            };
            let instruments: String = (1..=3)
                .map(|id| {
                    format!(
                        r#"<instrumentAssignment arrangementId="{id}"><instrument type="blue.orchestra.GenericInstrument"><name>{id}</name><instrumentText>blueMixerOut a(0), a(0)</instrumentText></instrument></instrumentAssignment>"#
                    )
                })
                .collect();
            let panned = !routed;
            let xml = format!(
                r#"<blueData version="2.10.1"><projectProperties><sampleRate>44100</sampleRate><ksmps>64</ksmps><channels>2</channels></projectProperties>
                <arrangement>{instruments}</arrangement>
                <mixer panningEnabled="{panned}" panLawDb="-3" panOffCenterBoost="false"><enabled>true</enabled>
                <channelList list="channels">{}{}{}</channelList>
                <channelList list="subChannels">{}{}</channelList>
                <channel><name>Master</name><outChannel>Master</outChannel>{}</channel>{groups}</mixer>{score}</blueData>"#,
                channel("1", &first),
                channel("2", ""),
                channel("3", ""),
                channel("Room", ""),
                channel("Delay", ""),
                // Use a constant gain for the route-only tests.
                chain(if routed {
                    "<effect><name>M</name><code>aout1 = ain1 * 0.5\naout2 = ain2 * 0.5</code></effect>".into()
                } else {
                    effect_xml("M")
                }),
            );
            let mut doc = ProjectDocument::default();
            let report = doc.load_xml(&xml, "edits.blue", "mixer-edits");
            assert!(report.ok, "{report:?}");
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let live = match MixerStartup::prepare(&doc, &plan) {
                Some(startup @ MixerStartup::Routing(..)) if routed => {
                    let MixerStartup::Routing(.., state) = &startup else {
                        unreachable!()
                    };
                    let live = Live::new(plan.clone(), state.as_ref().clone());
                    live.queue().activate_mixer(&startup);
                    live
                }
                _ => {
                    assert!(!routed);
                    Live::new(plan.clone(), plan.live_state(&doc).unwrap())
                }
            };
            let mut player = crate::engine::Player::default();
            player.position = Some(0.5);
            player.live = Some(live);
            Self {
                doc,
                player,
                plan,
                routed,
                applied: vec![],
            }
        }

        fn channel(&self, name: &str) -> String {
            let channels = self.doc.mixer_snapshot().channels;
            channels.into_iter().find(|c| c.name == name).unwrap().id
        }

        /// An entry of channel 1's Post chain, or effect M.
        fn entry(&self, channel: &str, index: usize) -> String {
            let channels = self.doc.mixer_snapshot().channels;
            let found = channels.iter().find(|c| c.name == channel).unwrap();
            found.post[index].id.clone()
        }

        fn follow(&mut self, change: &blue_data::project::ProjectChange) {
            let kind = change.inverse.live_edit().unwrap();
            self.player.reconcile(Some((&self.doc, kind)));
            assert!(self.player.live.is_some() && self.player.position.is_some());
            assert!(!self.player.failed);
        }

        fn apply(&mut self, edit: MixerEdit) {
            let patch = self.doc.mixer_patch(edit);
            let change = self
                .doc
                .submit(ProjectOperation::Mixer(patch))
                .unwrap()
                .unwrap();
            self.follow(&change);
            self.applied.push(change);
        }

        /// Undo until only the first `count` edits are left.
        fn undo_to(&mut self, count: usize) {
            while self.applied.len() > count {
                let change = self.applied.pop().unwrap();
                let undone = self.doc.replay(&change.inverse).unwrap();
                self.follow(&undone);
            }
        }

        fn notice(&self) -> Option<String> {
            self.player.live.as_ref().unwrap().queue().take_notice()
        }

        fn sent(&self) -> Sent {
            let queue = self.player.live.as_ref().unwrap().queue();
            let pending = std::mem::take(&mut queue.lock().pending);
            let mut sent = Sent::default();
            for edit in pending {
                match edit {
                    Pending::Controls(update) => {
                        sent.values.extend(
                            (update.values.into_iter())
                                .map(|v| (v.owner, v.parameter_id, v.channel, v.value)),
                        );
                        sent.gates = update.gates.or(sent.gates);
                    }
                    Pending::Routing(update) => {
                        let candidate = update.document.live_mixer_routing_update(&update.layout);
                        let candidate = candidate.unwrap();
                        sent.graph = Some(candidate.graph().clone());
                        sent.rack =
                            (!candidate.retain_effect()).then(|| candidate.effect().clone());
                        sent.gate = update.gate;
                    }
                    Pending::Automation(..) => {}
                }
            }
            sent
        }

        /// The compiled channel of a parameter.
        fn compiled(&self, parameter: &str) -> String {
            let mut controls = self.plan.controls.iter();
            let control = controls.find(|c| c.parameter_id == parameter);
            control.unwrap().channel.clone()
        }

        fn gate(&self, route: &str, channel: usize, index: Option<usize>) -> usize {
            let bindings = self.plan.playback.mixer_gate_bindings.as_ref().unwrap();
            let found = bindings.gates.iter().find(|gate| {
                let at = &gate.locator;
                at.route == route && at.channel_ordinal == channel && at.chain_index == index
            });
            found.unwrap().ordinal
        }

        fn knob(&mut self, channel: &str, index: usize, name: &str, value: f64) {
            use blue_data::project::BsbEdit;
            let target = self.entry(channel, index);
            let edit = BsbEdit::SetValue {
                widget: format!("{name}-knob"),
                value,
            };
            self.apply(MixerEdit::EditEffect {
                target,
                edits: vec![EffectEdit::Widget { edit }],
            });
            let written = self.sent().values;
            let compiled = self.compiled(&format!("{name}-gain"));
            assert!(
                written.iter().any(|w| w.2 == compiled && w.3 == value),
                "{name}: {written:?}"
            );
        }

        /// Channel 3's level and Mute and a remaining effect's knob still
        /// reach the engine.
        fn assert_still_live(&mut self, label: &str, level: f64) {
            let target = self.channel("3");
            let fader = self.doc.mixer_control_parameter_id(&target, None);
            let compiled = self.compiled(fader.unwrap());
            self.apply(MixerEdit::SetChannelLevel {
                target: target.clone(),
                level,
            });
            let written = self.sent().values;
            assert!(
                written.iter().any(|w| w.2 == compiled && w.3 == level),
                "{label}: {written:?}"
            );
            for muted in [true, false] {
                self.apply(MixerEdit::SetChannelGates {
                    target: target.clone(),
                    muted: Some(muted),
                    solo: None,
                });
                let sent = self.sent();
                let open = if self.routed {
                    sent.graph.expect(label).strips[2].gate == 1.0
                } else {
                    sent.gates.expect(label)[self.gate("output", 2, None)] == 1
                };
                assert_eq!(open, !muted, "{label}");
            }
            let knob = level / -100.0;
            let effects = self.doc.mixer_snapshot().channels;
            let has = |channel: &str, name: &str| {
                let found = effects.iter().find(|c| c.name == channel).unwrap();
                found.post.iter().position(|entry| entry.name == name)
            };
            if let Some(index) = has("1", "B") {
                self.knob("1", index, "B", knob);
            } else if let (false, Some(index)) = (self.routed, has("Master", "M")) {
                self.knob("Master", index, "M", knob);
            }
            self.notice();
        }
    }

    /// Each edit with whether it waits for the next Play.
    fn waiting_edits(pass: &Pass) -> Vec<(MixerEdit, bool)> {
        use blue_data::project::{MixerPanMode, MixerTap::Post};
        let [one, two, room, delay, master] =
            ["1", "2", "Room", "Delay", "Master"].map(|name| pass.channel(name));
        let add = |channel: &String| MixerEdit::AddEffect {
            channel: channel.clone(),
            tap: Post,
            edits: vec![],
        };
        let send = pass.entry("1", if pass.routed { 0 } else { 2 });
        // Master Post is live where its insert rack was admitted.
        let rack = pass.routed;
        let mut edits = vec![
            (MixerEdit::AddSubchannel {}, true),
            (
                MixerEdit::RenameSubchannel {
                    target: room.clone(),
                    name: "Hall".into(),
                },
                false,
            ),
            (MixerEdit::RemoveSubchannel { target: room }, true),
            (
                MixerEdit::SetOutput {
                    target: two.clone(),
                    destination: delay.clone(),
                },
                !pass.routed,
            ),
            (
                MixerEdit::SetSendDestination {
                    target: send.clone(),
                    destination: delay.clone(),
                },
                !pass.routed,
            ),
            (
                MixerEdit::AddSend {
                    channel: one.clone(),
                    tap: Post,
                    destination: delay,
                },
                true,
            ),
            (
                MixerEdit::MoveSend {
                    target: send.clone(),
                    channel: two.clone(),
                    tap: Post,
                },
                true,
            ),
            (
                MixerEdit::DuplicateSend {
                    target: send.clone(),
                },
                true,
            ),
            (MixerEdit::RemoveEntry { target: send }, true),
            (add(&two), true),
            // A new effect has no code yet, which the rack cannot take.
            (add(&master), true),
            (
                MixerEdit::RemoveEntry {
                    target: pass.entry("Master", 0),
                },
                !rack,
            ),
            (
                MixerEdit::SetPanningEnabled {
                    enabled: pass.routed,
                },
                true,
            ),
            (MixerEdit::SetEnabled { enabled: false }, true),
        ];
        if !pass.routed {
            let effect = pass.entry("1", 0);
            edits.extend([
                (
                    MixerEdit::SetPanMode {
                        target: one.clone(),
                        mode: MixerPanMode::DualPan,
                    },
                    true,
                ),
                (
                    MixerEdit::DuplicateEffect {
                        target: effect.clone(),
                    },
                    true,
                ),
                // A's new range no longer fits what the pass compiled.
                (
                    MixerEdit::EditEffect {
                        target: effect.clone(),
                        edits: vec![EffectEdit::Widget {
                            edit: blue_data::project::BsbEdit::SetProperty {
                                widget: "A-knob".into(),
                                property: blue_data::project::BsbProperty::Range {
                                    minimum: 0.0,
                                    maximum: 2.0,
                                },
                            },
                        }],
                    },
                    true,
                ),
                (
                    MixerEdit::MoveEntry {
                        target: effect.clone(),
                        tap: Post,
                        index: 2,
                    },
                    true,
                ),
                (MixerEdit::RemoveEntry { target: effect }, true),
            ]);
        }
        edits
    }

    #[test]
    fn a_mixer_edit_and_its_undo_leave_the_pass_under_control() {
        for routed in [false, true] {
            for case in 0..waiting_edits(&Pass::new(routed)).len() {
                let mut pass = Pass::new(routed);
                let (edit, waits) = waiting_edits(&pass).swap_remove(case);
                let label = format!("routed {routed}: {edit:?}");
                pass.apply(edit);
                assert_eq!(pass.notice().is_some(), waits, "{label}");
                pass.sent();
                // A project with its Mixer off refuses further Mixer edits.
                if pass.doc.mixer_snapshot().enabled {
                    pass.assert_still_live(&label, -12.0);
                }
                pass.undo_to(0);
                pass.notice();
                pass.sent();
                pass.assert_still_live(&format!("undo {label}"), -18.0);
            }
        }
    }

    #[test]
    fn moved_and_removed_entries_never_take_another_entrys_values() {
        use blue_data::project::MixerTap::Post;
        for moved in [false, true] {
            let mut pass = Pass::new(false);
            let (a, b) = (pass.entry("1", 0), pass.entry("1", 1));
            let send = pass.entry("1", 2);
            let gate = |pass: &Pass, route: &str, index| pass.gate(route, 0, Some(index));
            let (a_gate, b_gate) = (gate(&pass, "effect", 0), gate(&pass, "effect", 1));
            let send_gate = gate(&pass, "send", 2);
            pass.apply(if moved {
                MixerEdit::MoveEntry {
                    target: b.clone(),
                    tap: Post,
                    index: 0,
                }
            } else {
                MixerEdit::RemoveEntry { target: a.clone() }
            });
            pass.sent();
            pass.apply(MixerEdit::SetEntryEnabled {
                target: b,
                enabled: false,
            });
            let gates = pass.sent().gates.unwrap();
            assert_eq!((gates[a_gate], gates[b_gate]), (1, 0), "moved {moved}");
            // Undo returns live control of the entry that had gone.
            pass.undo_to(0);
            pass.sent();
            pass.apply(MixerEdit::SetEntryEnabled {
                target: a,
                enabled: false,
            });
            assert_eq!(pass.sent().gates.unwrap()[a_gate], 0);

            // A removed effect keeps the switch it was last heard with.
            let b = pass.entry("1", 1);
            pass.apply(MixerEdit::SetEntryEnabled {
                target: b.clone(),
                enabled: false,
            });
            pass.apply(MixerEdit::RemoveEntry { target: b });
            pass.sent();
            let one = pass.channel("1");
            pass.apply(MixerEdit::SetChannelGates {
                target: one,
                muted: Some(false),
                solo: Some(true),
            });
            assert_eq!(pass.sent().gates.unwrap()[b_gate], 0);
            pass.undo_to(0);
            pass.sent();

            // A removed Send keeps sounding, and still follows its channel.
            pass.apply(MixerEdit::RemoveEntry { target: send });
            pass.sent();
            let one = pass.channel("1");
            for muted in [true, false] {
                pass.apply(MixerEdit::SetChannelGates {
                    target: one.clone(),
                    muted: Some(muted),
                    solo: None,
                });
                let gates = pass.sent().gates.unwrap();
                assert_eq!(gates[send_gate], u8::from(!muted));
            }
        }
    }

    #[test]
    fn routes_still_change_after_an_insert_that_the_graph_cannot_hold() {
        use blue_data::project::MixerTap::Post;
        let mut pass = Pass::new(true);
        let [one, two, room, delay] = ["1", "2", "Room", "Delay"].map(|name| pass.channel(name));
        pass.sent();
        pass.apply(MixerEdit::AddSend {
            channel: one.clone(),
            tap: Post,
            destination: room.clone(),
        });
        pass.apply(MixerEdit::AddSubchannel {});
        let added = pass.entry("1", 2);
        pass.notice();
        pass.sent();

        pass.apply(MixerEdit::SetOutput {
            target: two.clone(),
            destination: room,
        });
        assert_eq!(pass.sent().graph.unwrap().strips[1].output, 3);
        assert!(pass.notice().is_none());
        let kept = pass.entry("1", 0);
        pass.apply(MixerEdit::SetSendDestination {
            target: kept,
            destination: delay.clone(),
        });
        assert_eq!(pass.sent().graph.unwrap().sends[0].destination, 4);

        // The added Send has no live control, and says so.
        for edit in [
            MixerEdit::SetSendDestination {
                target: added.clone(),
                destination: delay,
            },
            MixerEdit::SetSendAmount {
                target: added.clone(),
                amount: 0.25,
            },
            MixerEdit::SetEntryEnabled {
                target: added,
                enabled: false,
            },
        ] {
            let label = format!("{edit:?}");
            pass.apply(edit);
            assert!(pass.notice().is_some(), "{label}");
        }
        // A moved Send stays where it was, and its edits say that they wait.
        let moved = pass.entry("1", 0);
        pass.apply(MixerEdit::MoveSend {
            target: moved.clone(),
            channel: pass.channel("3"),
            tap: Post,
        });
        pass.notice();
        pass.apply(MixerEdit::SetSendAmount {
            target: moved,
            amount: 0.125,
        });
        assert!(pass.notice().is_some());
        // Nor can a route lead to the added bus yet.
        let new = pass.doc.mixer_snapshot().channels;
        let known = ["1", "2", "3", "Room", "Delay", "Master"];
        let new = new
            .iter()
            .find(|c| !known.contains(&c.name.as_str()))
            .unwrap();
        pass.sent();
        pass.apply(MixerEdit::SetOutput {
            target: two,
            destination: new.id.clone(),
        });
        assert_eq!(pass.sent().graph.unwrap().strips[1].output, 3);
        assert!(pass.notice().is_some());
    }

    #[test]
    fn a_route_change_before_routing_is_admitted_or_refused_waits() {
        for admitted in [true, false] {
            let mut pass = Pass::new(true);
            let queue = pass.player.live.as_ref().unwrap().queue();
            let startup = MixerStartup::prepare(&pass.doc, &pass.plan).unwrap();
            {
                let mut state = queue.lock();
                (state.routing, state.mixer) = (None, Mailbox::Closed);
            }
            queue.await_mixer();
            let (target, destination) = (pass.channel("2"), pass.channel("Delay"));
            pass.apply(MixerEdit::SetOutput {
                target,
                destination,
            });
            assert!(pass.notice().is_some());
            if admitted {
                queue.activate_mixer(&startup);
                assert_eq!(pass.sent().graph.unwrap().strips[1].output, 4);
            } else {
                queue.abandon_mixer();
                let target = pass.channel("2");
                let destination = pass.channel("Room");
                pass.apply(MixerEdit::SetOutput {
                    target,
                    destination,
                });
                assert!(pass.notice().is_some());
            }
        }
    }

    /// One step of several kinds, as the undo of a tool's edit is.
    #[test]
    fn a_step_of_several_kinds_publishes_its_gates_and_routes() {
        for routed in [false, true] {
            for routes in [false, true] {
                let mut pass = Pass::new(routed);
                let (one, two) = (pass.channel("1"), pass.channel("2"));
                let level = MixerEdit::SetChannelLevel {
                    target: two,
                    level: -9.0,
                };
                let other = if routes {
                    MixerEdit::SetOutput {
                        target: one,
                        destination: pass.channel("Room"),
                    }
                } else {
                    MixerEdit::SetChannelGates {
                        target: one,
                        muted: Some(true),
                        solo: None,
                    }
                };
                for edit in [level, other] {
                    let patch = pass.doc.mixer_patch(edit);
                    let op = ProjectOperation::Mixer(patch);
                    pass.doc.submit(op).unwrap().unwrap();
                }
                pass.player.reconcile(Some((
                    &pass.doc,
                    LiveEdit::Mixed {
                        structural: false,
                        routes,
                        effects: false,
                    },
                )));
                let label = format!("routed {routed}, routes {routes}");
                // Only an unadmitted route has to wait.
                assert_eq!(pass.notice().is_some(), routes && !routed, "{label}");
                let sent = pass.sent();
                assert!(sent.values.iter().any(|v| v.3 == -9.0), "{label}");
                if routed {
                    let strip = sent.graph.expect(&label).strips[0];
                    let expected = if routes { (3, 1.0) } else { (5, 0.0) };
                    assert_eq!((strip.output, strip.gate), expected, "{label}");
                } else if !routes {
                    let gates = sent.gates.expect(&label);
                    assert_eq!(gates[pass.gate("output", 0, None)], 0, "{label}");
                }
            }
        }
    }

    #[test]
    fn confirmed_mute_masked_by_solo_survives_removal_even_with_no_wire_change() {
        use blue_data::project::ArrangementEdit;

        let mut pass = Pass::new(true);
        let queue = pass.player.live.as_ref().unwrap().queue();
        let log = Log::default();
        let deliver = |no_change| {
            let edits = std::mem::take(&mut queue.lock().pending);
            let mut graphs = Vec::new();
            for edit in edits {
                if let Pending::Routing(update) = edit {
                    queue
                        .deliver_routing_with(update, &log, |candidate, _| {
                            graphs.push(candidate.graph().clone());
                            if no_change {
                                Ok(None)
                            } else {
                                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                            }
                        })
                        .unwrap();
                }
            }
            graphs
        };
        let second = pass.channel("2");
        let solo = |enabled| MixerEdit::SetChannelGates {
            target: second.clone(),
            muted: None,
            solo: Some(enabled),
        };
        pass.apply(solo(true));
        let heard = deliver(false).pop().unwrap();
        assert_eq!(heard.strips[0].gate, 0.);
        pass.apply(MixerEdit::SetChannelGates {
            target: pass.channel("1"),
            muted: Some(true),
            solo: None,
        });
        assert_eq!(deliver(true), [heard]);
        assert!(queue.lock().confirmed_mutes[0]);
        let target = pass.doc.instrument_targets()[0].id.clone();
        let patch = pass
            .doc
            .arrangement_patch(ArrangementEdit::Remove { target });
        let removed = pass
            .doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        pass.follow(&removed);
        pass.apply(solo(false));
        let after = deliver(false).pop().unwrap();
        assert_eq!(after.strips[0].gate, 0.);
        assert!(after.sends.iter().all(|s| s.gate == 0.));
        assert_eq!(after.strips[2].gate, 1.);
    }

    #[test]
    fn a_sibling_bypass_waits_for_the_relocated_master_rack() {
        for routed in [false, true] {
            let (mut pass, _, queue) = master_gain_pass(routed);
            let original = queue.lock().audible_rack.clone().unwrap();
            let target = pass.entry("Master", 1);
            let sibling = pass.entry("Master", 0);
            pass.apply(MixerEdit::MoveEntryTo {
                target,
                channel: pass.channel("1"),
                tap: MixerTap::Post,
                index: 0,
            });
            assert!(pass.notice().is_some());
            pass.apply(MixerEdit::SetEntryEnabled {
                target: sibling,
                enabled: false,
            });
            assert!(pass.notice().unwrap().contains("Master Post"));
            assert!(!pass.doc.mixer_snapshot().channels.last().unwrap().post[0].enabled);
            assert_eq!(queue.lock().audible_rack.as_ref(), Some(&original));
            pass.undo_to(0);
            assert_eq!(pass.doc.live_master_rack().unwrap(), original);
        }
    }

    #[test]
    fn a_cross_strip_effect_move_cannot_publish_only_the_master_removal() {
        use crate::engine::live::{Delivery, Write};
        for routed in [false, true] {
            // One literal gain in Master Post. The Source and Send are live.
            let mut pass = Pass::new(true);
            let fixed = pass.doc.prepare_live_mixer_startup(&pass.plan).unwrap();
            if !routed {
                let live = Live::new(pass.plan.clone(), pass.plan.live_state(&pass.doc).unwrap());
                live.queue()
                    .activate_mixer(&MixerStartup::Effects(fixed.clone()));
                pass.player.live = Some(live);
            }
            let queue = pass.player.live.as_ref().unwrap().queue();
            let log = Log::default();
            let mut delivery = Delivery::default();
            let plan = pass.plan.clone();
            let target = pass.entry("Master", 0);
            let source = pass.channel("1");
            let send = pass.entry("1", 0);
            let mut drain = |moved: bool| {
                let mut fader = false;
                let mut amount = None;
                let mut heard = false;
                delivery
                    .drain(&plan, &queue, |write| {
                        match write {
                            Write::Controls(values) => {
                                fader |= values.iter().any(|(_, level)| *level == -9.0)
                            }
                            Write::Gates(_) => {}
                            Write::Routing(update) => {
                                return queue.deliver_routing_with(update, &log, |candidate, _| {
                                    assert_eq!(candidate.retain_effect(), moved);
                                    if !moved {
                                        assert_eq!(candidate.effect(), fixed.initial());
                                        heard = true;
                                    }
                                    amount = Some(candidate.graph().sends[0].amount);
                                    gain_receipt(
                                        candidate.revision(),
                                        u64::from(candidate.revision()),
                                    )
                                });
                            }
                            _ => panic!("unexpected control"),
                        }
                        Ok(())
                    })
                    .unwrap();
                if !routed {
                    queue
                        .deliver_fixed(&fixed, &delivery, &log, |revision, candidate| {
                            assert!(!moved, "a partial removal reached the fixed engine");
                            assert_eq!(&candidate, fixed.initial());
                            heard = true;
                            gain_receipt(revision, u64::from(revision))
                        })
                        .unwrap();
                }
                assert_eq!(queue.lock().audible_rack.as_ref(), Some(fixed.initial()));
                (fader, amount, heard)
            };

            pass.apply(MixerEdit::MoveEntryTo {
                target,
                channel: source.clone(),
                tap: MixerTap::Post,
                index: 0,
            });
            assert!(pass.notice().is_some());
            assert!(pass.doc.live_mixer_candidate(&fixed).is_err());
            drain(true);
            pass.apply(MixerEdit::SetChannelLevel {
                target: source,
                level: -9.0,
            });
            assert!(drain(true).0);
            if routed {
                pass.apply(MixerEdit::SetSendAmount {
                    target: send,
                    amount: 0.25,
                });
                assert_eq!(drain(true).1, Some(0.25));
            }
            pass.undo_to(1);
            drain(true);
            let change = pass.applied.pop().unwrap();
            let undo = pass.doc.replay(&change.inverse).unwrap();
            pass.follow(&undo);
            assert!(drain(false).2, "Undo must restore a qualified rack");
            let redo = pass.doc.replay(&undo.inverse).unwrap();
            pass.follow(&redo);
            assert!(pass.notice().is_some());
            assert!(pass.doc.live_mixer_candidate(&fixed).is_err());
            drain(true);
        }
    }

    #[test]
    fn an_edit_that_changes_no_route_publishes_nothing() {
        use blue_data::project::ArrangementEdit;
        let add = |pass: &mut Pass| {
            let patch = pass.doc.arrangement_patch(ArrangementEdit::Add {});
            let change = pass.doc.submit(ProjectOperation::Arrangement(patch));
            pass.follow(&change.unwrap().unwrap());
        };
        let routes = |pass: &Pass| {
            let queue = pass.player.live.as_ref().unwrap().queue();
            let pending = std::mem::take(&mut queue.lock().pending);
            (pending.into_iter())
                .filter(|p| matches!(p, Pending::Routing(_)))
                .count()
        };

        // A fader move is the ordinary writer's, so it doesn't count either.
        let mut pass = Pass::new(true);
        let target = pass.channel("2");
        let level = -6.0;
        pass.apply(MixerEdit::SetChannelLevel { target, level });
        pass.sent();
        add(&mut pass);
        assert_eq!(routes(&pass), 0);
        // An effect without code is a chain that the rack can't take.
        let channel = pass.channel("Master");
        pass.apply(MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![],
        });
        assert!(pass.doc.live_master_rack().is_err());
        pass.sent();
        add(&mut pass);
        assert_eq!(routes(&pass), 0);

        // The fixed mixer, which only has the rack.
        let mut pass = Pass::new(true);
        let fixed = pass.doc.prepare_live_mixer_startup(&pass.plan).unwrap();
        let state = pass.plan.live_state(&pass.doc).unwrap();
        let live = Live::new(pass.plan.clone(), state);
        let queue = live.queue();
        queue.activate_mixer(&MixerStartup::Effects(fixed));
        pass.player.live = Some(live);
        add(&mut pass);
        assert!(matches!(queue.lock().mixer, Mailbox::Active(None)));
        let (target, tap) = (pass.entry("Master", 0), MixerTap::Pre);
        pass.apply(MixerEdit::MoveEntry {
            target,
            tap,
            index: 0,
        });
        assert!(matches!(queue.lock().mixer, Mailbox::Active(Some(_))));

        // The rack can't take an effect without code. Switching another one
        // of that chain isn't heard, and has to say so each time.
        let mut pass = Pass::new(true);
        let fixed = pass.doc.prepare_live_mixer_startup(&pass.plan).unwrap();
        let state = pass.plan.live_state(&pass.doc).unwrap();
        let live = Live::new(pass.plan.clone(), state);
        let queue = live.queue();
        queue.activate_mixer(&MixerStartup::Effects(fixed));
        pass.player.live = Some(live);
        let channel = pass.channel("Master");
        pass.apply(MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![],
        });
        for enabled in [false, true] {
            queue.lock().mixer = Mailbox::Active(None);
            let target = pass.entry("Master", 0);
            pass.apply(MixerEdit::SetEntryEnabled { target, enabled });
            assert!(matches!(queue.lock().mixer, Mailbox::Active(Some(_))));
        }
    }

    #[test]
    fn a_published_step_keeps_the_next_play_notice() {
        use blue_data::project::ArrangementEdit;
        let mut pass = Pass::new(true);
        let target = pass.channel("1");
        pass.apply(MixerEdit::SetChannelGates {
            target,
            muted: None,
            solo: Some(true),
        });
        pass.sent();
        // Removing the soloed instrument opens the other strips.
        let target = pass.doc.instrument_targets()[0].id.clone();
        let edit = ArrangementEdit::Remove { target };
        let patch = pass.doc.arrangement_patch(edit);
        let change = pass.doc.submit(ProjectOperation::Arrangement(patch));
        pass.follow(&change.unwrap().unwrap());

        // As the player shows it, before the worker reports.
        let queue = pass.player.live.as_ref().unwrap().queue();
        let log = crate::engine::Log::default();
        log.lock().unwrap().notice(queue.take_notice().unwrap());
        let pending = std::mem::take(&mut queue.lock().pending);
        let mut published = 0;
        for edit in pending {
            if let Pending::Routing(update) = edit {
                queue
                    .deliver_routing_with(update, &log, |_, _| Ok(None))
                    .unwrap();
                published += 1;
            }
        }
        assert_eq!(published, 1);
        let shown = log.lock().unwrap().snapshot().unwrap();
        assert!(shown.contains("next Play"), "{shown}");

        // A later mute is heard, so its report replaces the notice.
        let target = pass.channel("2");
        pass.apply(MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        });
        assert_eq!(queue.take_notice(), None);
        let pending = std::mem::take(&mut queue.lock().pending);
        for edit in pending {
            if let Pending::Routing(update) = edit {
                queue
                    .deliver_routing_with(update, &log, |_, _| Ok(None))
                    .unwrap();
            }
        }
        let shown = log.lock().unwrap().snapshot().unwrap();
        assert!(shown.contains("audio unchanged"), "{shown}");
    }

    /// What one compiled strip should sound like, worked out from the
    /// document alone, by identity.
    #[derive(Clone)]
    struct Model {
        id: String,
        muted: bool,
        solo: bool,
        output: String,
        /// Post entries: identity, whether it is a Send, on and destination.
        entries: Vec<(String, bool, bool, String)>,
    }

    /// Which routes are open: explicit mutes, then the paths through solos.
    fn open_routes(strips: &[Model], edges: &[(usize, usize, bool)]) -> Vec<bool> {
        let usable = |e: &(usize, usize, bool)| e.2 && !strips[e.0].muted;
        let soloed: Vec<_> = (0..strips.len() - 1).filter(|&i| strips[i].solo).collect();
        if soloed.is_empty() {
            return edges.iter().map(usable).collect();
        }
        let mut open = vec![false; edges.len()];
        for start in soloed {
            for forward in [true, false] {
                let (mut seen, mut queue) = (vec![start], vec![start]);
                while let Some(node) = queue.pop() {
                    for (i, edge) in edges.iter().enumerate() {
                        let (here, next) = if forward {
                            (edge.0, edge.1)
                        } else {
                            (edge.1, edge.0)
                        };
                        if here != node || !usable(edge) {
                            continue;
                        }
                        open[i] = true;
                        if !seen.contains(&next) && !(forward && strips[next].muted) {
                            seen.push(next);
                            queue.push(next);
                        }
                    }
                }
            }
        }
        open
    }

    /// Outputs, then each strip's Sends, as (from, to, switched on).
    fn edges(strips: &[Model]) -> (Vec<(usize, usize, bool)>, Vec<String>) {
        let at = |id: &String| strips.iter().position(|s| s.id == *id).unwrap();
        let mut edges: Vec<_> = (strips.iter().enumerate())
            .map(|(from, s)| (from, at(&s.output), true))
            .collect();
        let mut sends = vec![];
        for (from, strip) in strips.iter().enumerate() {
            for entry in strip.entries.iter().filter(|e| e.1) {
                edges.push((from, at(&entry.3), entry.2));
                sends.push(entry.0.clone());
            }
        }
        (edges, sends)
    }

    fn loops(strips: &[Model]) -> bool {
        let (edges, _) = edges(strips);
        let mut left: Vec<_> = edges.iter().filter(|e| e.0 != strips.len() - 1).collect();
        loop {
            let before = left.len();
            let sources: Vec<_> = left.iter().map(|e| e.0).collect();
            left.retain(|e| sources.contains(&e.1));
            if left.len() == before {
                return before != 0;
            }
        }
    }

    impl Model {
        fn start(doc: &ProjectDocument) -> Vec<Self> {
            let channels = doc.mixer_snapshot().channels;
            // Master, last, is its own output.
            let master = channels.last().unwrap().id.clone();
            channels
                .into_iter()
                .map(|c| Model {
                    id: c.id,
                    muted: c.muted,
                    solo: c.solo,
                    output: c.output_target.unwrap_or_else(|| master.clone()),
                    entries: (c.post.into_iter())
                        .map(|e| {
                            let target = e.send.as_ref().and_then(|s| s.destination.clone());
                            let send = e.send.is_some();
                            (e.id, send, e.enabled, target.unwrap_or_default())
                        })
                        .collect(),
                })
                .collect()
        }

        /// A routed pass changes routes; the ordinary one keeps its own.
        fn follow(strips: &mut [Self], doc: &ProjectDocument, routed: bool) {
            let now = doc.mixer_snapshot().channels;
            let compiled: Vec<_> = strips.iter().map(|s| s.id.clone()).collect();
            let before = strips.to_vec();
            for strip in strips.iter_mut() {
                let channel = now.iter().find(|c| c.id == strip.id);
                match channel {
                    Some(c) => (strip.muted, strip.solo) = (c.muted, c.solo),
                    None => strip.solo = false,
                }
                // Removing a bus sets its routes to Master. They stay until
                // one is set elsewhere.
                let master = compiled.last().unwrap();
                let removal = |last: &String, next: &String| {
                    next == master && !now.iter().any(|c| c.id == *last)
                };
                if routed
                    && let Some(output) = channel.and_then(|c| c.output_target.clone())
                    && compiled.contains(&output)
                    && !removal(&strip.output, &output)
                    && strip.id != *master
                {
                    strip.output = output;
                }
                for entry in &mut strip.entries {
                    // A routed Send stays on its strip; a switch of the
                    // ordinary pass follows its entry anywhere.
                    let found = (now.iter())
                        .filter(|c| !routed || c.id == strip.id)
                        .flat_map(|c| c.pre.iter().chain(&c.post))
                        .find(|e| e.id == entry.0);
                    let Some(found) = found else { continue };
                    let in_post =
                        !routed || channel.is_some_and(|c| c.post.iter().any(|e| e.id == entry.0));
                    if !in_post {
                        continue;
                    }
                    entry.2 = found.enabled;
                    let target = found.send.as_ref().and_then(|s| s.destination.clone());
                    if routed
                        && let Some(target) = target
                        && compiled.contains(&target)
                        && !removal(&entry.3, &target)
                    {
                        entry.3 = target;
                    }
                }
            }
            if routed && loops(strips) {
                for (strip, last) in strips.iter_mut().zip(before) {
                    strip.output = last.output;
                    for (entry, last) in strip.entries.iter_mut().zip(last.entries) {
                        entry.3 = last.3;
                    }
                }
            }
        }
    }

    /// A small fixed-seed generator.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as usize % sides.max(1)
        }

        fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
            items.get(self.roll(items.len()))
        }
    }

    fn random_edit(pass: &Pass, dice: &mut Dice) -> Option<ProjectOperation> {
        use blue_data::project::{ArrangementEdit, BsbEdit, MixerTap};
        let doc = &pass.doc;
        let channels = doc.mixer_snapshot().channels;
        let channel = dice.pick(&channels)?.id.clone();
        let other = dice.pick(&channels)?.id.clone();
        let buses: Vec<_> = (channels.iter())
            .filter(|c| c.kind != channels[0].kind)
            .collect();
        let bus = dice.pick(&buses)?.id.clone();
        let entries: Vec<_> = (channels.iter())
            .flat_map(|c| c.pre.iter().chain(&c.post))
            .collect();
        let entry = dice.pick(&entries)?;
        let target = entry.id.clone();
        let sends: Vec<_> = entries.iter().filter(|e| e.send.is_some()).collect();
        let send = dice.pick(&sends).map(|e| e.id.clone());
        let flag = dice.roll(2) == 0;
        // Mostly the Post chain, which the pass compiled.
        let tap = if dice.roll(4) == 0 {
            MixerTap::Pre
        } else {
            MixerTap::Post
        };
        let edit = match dice.roll(23) {
            0 => MixerEdit::SetChannelLevel {
                target: channel,
                level: -(dice.roll(40) as f64),
            },
            1 | 2 => MixerEdit::SetChannelGates {
                target: channel,
                muted: Some(flag),
                solo: None,
            },
            3 | 4 => MixerEdit::SetChannelGates {
                target: channel,
                muted: None,
                solo: Some(flag),
            },
            5 => MixerEdit::SetEntryEnabled {
                target,
                enabled: flag,
            },
            6 => MixerEdit::SetSendAmount {
                target: send?,
                amount: dice.roll(8) as f64 / 8.0,
            },
            7 => MixerEdit::SetOutput {
                target: channel,
                destination: bus,
            },
            8 => MixerEdit::SetSendDestination {
                target: send?,
                destination: bus,
            },
            9 => MixerEdit::AddSend {
                channel,
                tap,
                destination: bus,
            },
            10 => MixerEdit::RemoveEntry { target },
            11 => MixerEdit::MoveEntry {
                target,
                tap,
                index: dice.roll(3),
            },
            12 => MixerEdit::MoveSend {
                target: send?,
                channel: other,
                tap,
            },
            13 => MixerEdit::DuplicateSend { target: send? },
            14 => MixerEdit::DuplicateEffect { target },
            15 => MixerEdit::AddSubchannel {},
            16 => MixerEdit::RemoveSubchannel { target: bus },
            17 => MixerEdit::RenameSubchannel {
                target: bus,
                name: (*dice.pick(&["Room", "Delay", "T", "Hall"])?).into(),
            },
            18 => {
                let targets = doc.instrument_targets();
                let target = dice.pick(&targets)?.id.clone();
                let edit = ArrangementEdit::Remove { target };
                return Some(ProjectOperation::Arrangement(doc.arrangement_patch(edit)));
            }
            19 => {
                let edit = ArrangementEdit::Add {};
                return Some(ProjectOperation::Arrangement(doc.arrangement_patch(edit)));
            }
            20 => {
                let targets = doc.instrument_targets();
                let target = dice.pick(&targets)?.id.clone();
                let id = (7 + dice.roll(6)).to_string();
                let edit = ArrangementEdit::Renumber { target, id };
                return Some(ProjectOperation::Arrangement(doc.arrangement_patch(edit)));
            }
            _ => MixerEdit::EditEffect {
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: format!("{}-knob", entry.name),
                        value: dice.roll(9) as f64 / 8.0,
                    },
                }],
                target,
            },
        };
        Some(ProjectOperation::Mixer(doc.mixer_patch(edit)))
    }

    /// All that the document says and the pass can't sound, by identity.
    fn waiting(
        strips: &[Model],
        doc: &ProjectDocument,
        routed: bool,
    ) -> std::collections::BTreeSet<String> {
        let snapshot = doc.mixer_snapshot();
        let master = &strips.last().unwrap().id;
        let mut waiting = std::collections::BTreeSet::new();
        // A chain that the routed pass's rack can't take keeps the last one.
        if routed && doc.live_master_rack().is_err() {
            let post = &snapshot.channels.last().unwrap().post;
            let effects = post.iter().filter(|e| e.send.is_none());
            let on: Vec<_> = effects.map(|e| e.enabled).collect();
            waiting.insert(format!("rack:{on:?}"));
        }
        for channel in &snapshot.channels {
            let strip = strips.iter().find(|s| s.id == channel.id);
            let output = channel.output_target.clone().unwrap_or_default();
            match strip {
                Some(strip) if channel.id != *master && output != strip.output => {
                    waiting.insert(format!("output:{}:{output}", channel.id));
                }
                Some(_) => {}
                None => {
                    let (id, level) = (&channel.id, channel.level);
                    let (muted, solo) = (channel.muted, channel.solo);
                    waiting.insert(format!("new:{id}:{muted}:{solo}:{level}:{output}"));
                }
            }
            for (tap, chain) in [&channel.pre, &channel.post].into_iter().enumerate() {
                // The Master Post chain belongs to the live mixer's rack.
                if channel.id == *master && tap == 1 {
                    continue;
                }
                for entry in chain {
                    let send = entry.send.as_ref();
                    let target = send.and_then(|s| s.destination.clone());
                    let target = target.unwrap_or_default();
                    // A routed Send sounds only on its own strip's Post chain.
                    // Other entries are followed wherever they are.
                    let compiled = (strips.iter())
                        .filter(|s| !routed || send.is_none() || s.id == channel.id && tap == 1)
                        .flat_map(|s| &s.entries)
                        .find(|e| e.0 == entry.id);
                    match compiled {
                        Some(compiled) if strip.is_some() => {
                            if send.is_some() && target != compiled.3 {
                                waiting.insert(format!("to:{}:{target}", entry.id));
                            }
                        }
                        _ => {
                            let amount = send.map(|s| s.amount);
                            let site = (routed && send.is_some()).then_some(tap);
                            waiting.insert(format!(
                                "extra:{}:{}:{site:?}:{target}:{}:{amount:?}",
                                channel.id, entry.id, entry.enabled
                            ));
                        }
                    }
                }
            }
        }
        waiting
    }

    #[test]
    fn a_long_mix_of_edits_keeps_the_pass_true_to_the_document() {
        // Many short passes: a long one soon has no instrument or Send left.
        for (seed, routed) in (0..30).flat_map(|seed| [(seed, false), (seed, true)]) {
            let mut pass = Pass::new(routed);
            let mut dice = Dice(seed * 7919 + 1);
            let mut model = Model::start(&pass.doc);
            // Compiled gates order the buses by route and name.
            let order = [0, 1, 2, 4, 3, 5];
            let bindings = pass.plan.playback.mixer_gate_bindings.clone().unwrap();
            let mut gates: Vec<_> = bindings.gates.iter().map(|g| g.initial).collect();
            let compiled_entries: Vec<_> = bindings
                .gates
                .iter()
                .map(|g| {
                    let strip = &model[order[g.locator.channel_ordinal]];
                    (g.locator.chain_index).map(|i| strip.entries[i].0.clone())
                })
                .collect();
            let mut redo: Vec<blue_data::project::ProjectChange> = vec![];
            let mut queued = (pass.player.live.as_ref().unwrap().queue().routing())
                .map(|layout| (layout.graph.clone(), Some(layout.initial().clone())));
            let mut last_on = std::collections::HashMap::new();
            let mut history = vec![];
            let mut waited = waiting(&model, &pass.doc, routed);
            for step in 0..60 {
                let change = match dice.roll(8) {
                    0 => match pass.applied.pop() {
                        Some(change) => {
                            history.push("undo".to_string());
                            Some((pass.doc.replay(&change.inverse).unwrap(), false))
                        }
                        None => continue,
                    },
                    1 => match redo.pop() {
                        Some(change) => {
                            history.push("redo".to_string());
                            Some((pass.doc.replay(&change.inverse).unwrap(), true))
                        }
                        None => continue,
                    },
                    _ => {
                        let Some(op) = random_edit(&pass, &mut dice) else {
                            continue;
                        };
                        let described = format!("{op:?}");
                        let Ok(Some(change)) = pass.doc.submit(op) else {
                            continue;
                        };
                        history.push(described);
                        redo.clear();
                        Some((change, true))
                    }
                };
                // Keep the change, or what redoes it, once the pass has it.
                let (change, forward) = change.unwrap();
                let kind = match change.inverse.live_edit().unwrap() {
                    LiveEdit::MixerStructure => LiveEdit::Compiled,
                    other => other,
                };
                pass.follow(&change);
                if forward {
                    pass.applied.push(change);
                } else {
                    redo.push(change);
                }
                let text = pass.notice();
                let noticed = text.is_some();
                let label = format!(
                    "seed {seed}, routed {routed}, step {step}, after {:#?}",
                    &history[history.len().saturating_sub(4)..]
                );

                let sent = pass.sent();
                let parameters = pass.doc.automation_snapshot().parameters;
                for (owner, id, channel, value) in &sent.values {
                    let mut controls = pass.plan.controls.iter();
                    let control = controls.find(|c| c.channel == *channel).unwrap();
                    assert_eq!((&control.owner, &control.parameter_id), (owner, id));
                    let found = parameters.iter().find(|p| p.owner == *owner && p.id == *id);
                    let found = found.unwrap_or_else(|| panic!("{label}"));
                    assert_eq!(found.manual.unwrap_or(found.fixed), *value, "{label}");
                }
                if let Some(next) = sent.gates {
                    gates = next;
                }

                let prior_mutes = model.iter().map(|strip| strip.muted).collect();
                Model::follow(&mut model, &pass.doc, routed);
                // A structural edit always waits. Another one does when it
                // changes something that the pass can't sound.
                let waits = waiting(&model, &pass.doc, routed);
                let expected = match kind {
                    // Undone back to what was compiled, nothing waits.
                    LiveEdit::Compiled => !pass.plan.compiled_from(&pass.doc),
                    // The ordinary pass here takes no route or effect edit,
                    // and says so for its undo too.
                    LiveEdit::MixerRouting | LiveEdit::MixerEffects if !routed => true,
                    _ => !waits.is_subset(&waited),
                };
                assert_eq!(
                    noticed, expected,
                    "{label}: {text:?} {kind:?} {waited:?} {waits:?}"
                );
                waited = waits;
                let (edges, sends) = edges(&model);
                let open = open_routes(&model, &edges);
                let send_gate = |id: &String| {
                    let at = sends.iter().position(|s| s == id).unwrap();
                    u8::from(open[model.len() + at])
                };
                if routed {
                    // What was last queued, which is what the engine plays.
                    let (last, last_rack) = queued.take().unwrap();
                    let (graph, rack) = match (sent.graph, sent.rack) {
                        (Some(graph), rack) => {
                            if kind == LiveEdit::Compiled {
                                let before = Routes {
                                    dynamic_keys: None,
                                    transfer: None,
                                    cold: Vec::new(),
                                    private_gain: None,
                                    parked: false,
                                    return_decision: None,
                                    pinned_taps: vec![],
                                    graph: last.clone(),
                                    rack: last_rack,
                                    mutes: prior_mutes,
                                };
                                let after = Routes {
                                    dynamic_keys: None,
                                    transfer: None,
                                    cold: Vec::new(),
                                    private_gain: None,
                                    parked: false,
                                    return_decision: None,
                                    pinned_taps: vec![],
                                    graph: graph.clone(),
                                    rack: rack.clone(),
                                    mutes: model.iter().map(|strip| strip.muted).collect(),
                                };
                                assert!(!same_routes(&before, &after), "{label}");
                                // Only a gate change may end the pass.
                                assert_eq!(sent.gate, !same_gates(&last, &graph), "{label}");
                            }
                            (graph, rack)
                        }
                        _ => (last, last_rack),
                    };
                    for (i, strip) in graph.strips.iter().enumerate() {
                        assert_eq!(strip.gate, f64::from(u8::from(open[i])), "{label}: {i}");
                        if i < 5 {
                            let to = &model[usize::from(strip.output)].id;
                            assert_eq!(*to, model[i].output, "{label}: {i}");
                        }
                    }
                    for (send, id) in graph.sends.iter().zip(&sends) {
                        assert_eq!(send.gate, f64::from(send_gate(id)), "{label}");
                        let entry = model.iter().flat_map(|s| &s.entries);
                        let entry = entry.into_iter().find(|e| e.0 == *id).unwrap();
                        let to = &model[usize::from(send.destination)].id;
                        assert_eq!(*to, entry.3, "{label}");
                    }
                    queued = Some((graph, rack));
                } else {
                    for (gate, entry) in bindings.gates.iter().zip(&compiled_entries) {
                        let strip = order[gate.locator.channel_ordinal];
                        let expected = match (gate.locator.route, entry) {
                            ("output", _) => u8::from(open[strip]),
                            ("send", Some(id)) => send_gate(id),
                            (_, Some(id)) => {
                                let channels = pass.doc.mixer_snapshot().channels;
                                let mut all =
                                    (channels.iter()).flat_map(|c| c.pre.iter().chain(&c.post));
                                if let Some(entry) = all.find(|e| e.id == *id) {
                                    last_on.insert(id.clone(), entry.enabled);
                                }
                                u8::from(*last_on.get(id).unwrap_or(&true))
                            }
                            _ => unreachable!(),
                        };
                        let actual = gates[gate.ordinal];
                        assert_eq!(actual, expected, "{label}: {:?}", gate.locator);
                    }
                }
            }
        }
    }

    /// A pass with two Tracks, each playing an interface instrument. An
    /// ordinary one has an automatable knob on each; a routed one has none,
    /// since instrument controls beside Sends play through the ordinary Mixer.
    fn knobbed_tracks(routed: bool) -> Pass {
        let channel = |name: &str| {
            format!(
                "<channel association=\"{name}\"><name>{name}</name><outChannel>Master</outChannel></channel>"
            )
        };
        let groups = format!(
            r#"<channelListGroups><channelList listName="Tracks" association="group">{}{}</channelList></channelListGroups>"#,
            channel("first"),
            channel("second"),
        );
        let track = |name: &str| {
            let mut knobbed = knobbed(name);
            if routed {
                let list = knobbed.find("<parameterList>").unwrap();
                knobbed.truncate(list);
                knobbed += "</instrument>";
                knobbed = knobbed.replace("<automationAllowed>true", "<automationAllowed>false");
            }
            format!(r#"<track name="{name}" uniqueId="{name}">{knobbed}</track>"#)
        };
        let score = format!(
            r#"<score><trackLayerGroup name="Tracks" uniqueId="group"><tracks>{}{}</tracks></trackLayerGroup></score>"#,
            track("first"),
            track("second"),
        );
        Pass::with_score(routed, &groups, &score)
    }

    fn knobbed(name: &str) -> String {
        format!(
            r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>{name}</name>
            <instrumentText>aTone poscil &lt;gain&gt;, 440
blueMixerOut aTone, aTone</instrumentText>
            <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="{name}-knob">
            <objectName>gain</objectName><value>0.5</value><automationAllowed>true</automationAllowed></bsbObject>
            </bsbObject></graphicInterface>
            <parameterList><parameter name="gain" uniqueId="{name}-gain" min="0" max="1" value="0.5" bdresolution="-1"/></parameterList></instrument>"#
        )
    }

    fn track_id(pass: &Pass, row: usize) -> String {
        let mut layers = pass.doc.score_layer_targets().into_iter();
        layers.find(|layer| layer.path == [0, row]).unwrap().id
    }

    fn submit(pass: &mut Pass, operation: ProjectOperation) {
        let change = pass.doc.submit(operation).unwrap().unwrap();
        pass.follow(&change);
        pass.applied.push(change);
    }

    /// Whether moving the Track's knob writes to the sounding instrument.
    fn turns(pass: &mut Pass, target: &str, value: f64) -> bool {
        use blue_data::project::{ArrangementEdit, BsbEdit};
        let widget = pass.doc.bsb_interface(target).unwrap().widgets[0]
            .id
            .clone();
        let edit = BsbEdit::SetValue { widget, value };
        let patch = pass.doc.arrangement_patch(ArrangementEdit::Bsb {
            target: target.into(),
            edit,
        });
        submit(pass, ProjectOperation::Arrangement(patch));
        pass.sent().values.iter().any(|write| write.3 == value)
    }

    /// Channel 3's level and Mute still reach the engine.
    fn mixer_is_live(pass: &mut Pass, label: &str) {
        let target = pass.channel("3");
        pass.apply(MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -12.,
        });
        let written = pass.sent().values;
        assert!(written.iter().any(|w| w.3 == -12.), "{label}: {written:?}");
        let [muted, open] = [true, false].map(|muted| {
            pass.apply(MixerEdit::SetChannelGates {
                target: target.clone(),
                muted: Some(muted),
                solo: None,
            });
            let sent = pass.sent();
            if pass.routed {
                let strips = sent.graph.expect(label).strips;
                strips.iter().map(|strip| strip.gate as u8).collect()
            } else {
                sent.gates.expect(label)
            }
        });
        assert_ne!(muted, open, "{label}");
    }

    #[test]
    fn a_track_instrument_edit_never_stops_a_pass_or_reaches_a_replaced_instrument() {
        use blue_data::project::{
            ArrangementEdit, BsbEdit, BsbWidgetType, InstrumentEdit, LayerEdit, ProjectEdit,
            ProjectOpcodeEdit, TrackInstrumentKind as Kind,
        };

        fn layer(pass: &Pass, target: &str, edit: LayerEdit) -> ProjectOperation {
            ProjectOperation::Layer(pass.doc.layer_patch(target.into(), edit))
        }
        fn arrange(pass: &Pass, edit: ArrangementEdit) -> ProjectOperation {
            ProjectOperation::Arrangement(pass.doc.arrangement_patch(edit))
        }
        fn text(pass: &Pass, target: &str, text: &str, comment: &str) -> ProjectOperation {
            let instrument = InstrumentEdit {
                target: target.into(),
                text: text.into(),
                comment: Some(comment.into()),
                ..Default::default()
            };
            ProjectOperation::Text(pass.doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(instrument),
                    ..Default::default()
                },
            ))
        }

        type Edit = fn(&Pass, &str) -> ProjectOperation;
        // The edit, whether it waits for the next Play, and whether it
        // takes the sounding instrument away.
        let cases: [(&str, Edit, bool, bool); 12] = [
            (
                "generic",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::NewInstrument {
                            instrument: Kind::Generic,
                        },
                    )
                },
                true,
                true,
            ),
            (
                "python",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::NewInstrument {
                            instrument: Kind::Python,
                        },
                    )
                },
                true,
                true,
            ),
            (
                "javascript",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::NewInstrument {
                            instrument: Kind::JavaScript,
                        },
                    )
                },
                true,
                true,
            ),
            (
                "bluex7",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::NewInstrument {
                            instrument: Kind::BlueX7,
                        },
                    )
                },
                true,
                true,
            ),
            (
                "interface",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::NewInstrument {
                            instrument: Kind::BlueSynthBuilder,
                        },
                    )
                },
                true,
                true,
            ),
            (
                "clear",
                |p, t| layer(p, t, LayerEdit::ClearInstrument),
                true,
                true,
            ),
            (
                "paste",
                |p, t| {
                    layer(
                        p,
                        t,
                        LayerEdit::SetInstrument {
                            xml: knobbed("first"),
                        },
                    )
                },
                true,
                true,
            ),
            ("code", |p, t| text(p, t, "outs 0, 0", ""), true, false),
            (
                "comment",
                |p, t| {
                    let now = p.doc.track_instrument_target(t).unwrap();
                    text(p, t, now.text.as_deref().unwrap_or_default(), "a note")
                },
                false,
                false,
            ),
            (
                "rename",
                |p, t| {
                    arrange(
                        p,
                        ArrangementEdit::Rename {
                            target: t.into(),
                            name: "Lead".into(),
                        },
                    )
                },
                false,
                false,
            ),
            (
                "opcode",
                |p, t| {
                    arrange(
                        p,
                        ArrangementEdit::Opcode {
                            target: t.into(),
                            edit: ProjectOpcodeEdit::Add {
                                style: Default::default(),
                                after: None,
                            },
                        },
                    )
                },
                true,
                false,
            ),
            (
                "widget",
                |p, t| {
                    arrange(
                        p,
                        ArrangementEdit::Bsb {
                            target: t.into(),
                            edit: BsbEdit::AddWidget {
                                parent: None,
                                widget: "added".into(),
                                kind: BsbWidgetType::Knob,
                                x: 40,
                                y: 40,
                            },
                        },
                    )
                },
                true,
                false,
            ),
        ];
        for routed in [false, true] {
            for (name, edit, waits, replaces) in cases {
                let label = format!("{name}, routed {routed}");
                let mut pass = knobbed_tracks(routed);
                let [first, second] = [0, 1].map(|row| track_id(&pass, row));
                assert!(routed || turns(&mut pass, &first, 0.1), "{label}");
                pass.notice();
                let start = pass.applied.len();
                let operation = edit(&pass, &first);
                submit(&mut pass, operation);
                let notice = pass.notice();
                let said = notice.is_some_and(|notice| notice.contains("next Play"));
                assert_eq!(said, waits, "{label}");
                pass.sent();
                assert!(routed || turns(&mut pass, &second, 0.2), "{label}");
                // Only an instrument with the knob can be turned.
                if !routed && (!replaces || name == "paste") {
                    assert_eq!(turns(&mut pass, &first, 0.3), !replaces, "{label}");
                }
                pass.notice();
                mixer_is_live(&mut pass, &label);
                pass.undo_to(start);
                pass.sent();
                assert!(routed || turns(&mut pass, &first, 0.4), "{label}: undo");
            }
        }
    }
}
