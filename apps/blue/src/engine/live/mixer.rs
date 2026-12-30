//! Coalesce adjacent route candidates, keeping gates and control writes
//! as ordering barriers. Never hold the UI lock
//! across compilation or native delivery.
use super::{DeliveryError, EngineSession, Live, Pending, ProjectDocument, Queue};
use crate::engine::Log;
use blue_data::project::{
    CompileError, EngineLiveState, LiveControlError, LiveEdit, LiveMixerCandidate,
    LiveMixerPrivateGainOwner, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingOwners, LiveMixerRoutingStartup, LiveMixerStartup, MixerChannelKind,
    MixerEntryKind, MixerSnapshot,
};
use blue_host::engine::{EngineError, MixerApplied};
use std::sync::{
    Arc, PoisonError,
    atomic::{AtomicU32, Ordering},
};

pub(super) mod curve;
mod dependency;
mod sample;
pub(super) use dependency::{
    Dependencies, INSERTION_APPLIED, REMOVAL_APPLIED, RESTORATION_APPLIED,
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
    // The rack identifies the binding. Its committed value can change
    // while the binding, topology and bypass state are all identical.
    manual_gain_values: Vec<(String, f64)>,
    selectors: Vec<(String, String)>,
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
    fn automated_gain(&self) -> Option<&blue_data::project::LiveMixerGainAutomation> {
        self.return_decision.as_ref()?.inserted_gain_automation()
    }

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
    Some(project_routes(doc, candidate, false))
}

fn project_routes(
    doc: &ProjectDocument,
    candidate: LiveMixerRoutingCandidate,
    parallel: bool,
) -> Routes {
    // Retain is a request to leave the installed rack alone, even when
    // the model last projected a different rack before rejection.
    Routes {
        transfer: candidate.warm_transfer(),
        cold: candidate.cold_placements(),
        private_gain: candidate.cold_private_gain_owner(),
        selectors: candidate
            .cold_selectors()
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
        manual_gain_values: candidate
            .cold_manual_gains()
            .into_iter()
            .map(|(key, _, value)| (key.to_owned(), value))
            .collect(),
        dynamic_keys: candidate.is_dynamic().then(|| doc.dynamic_route_keys()),
        parked: candidate.parked_return(),
        pinned_taps: candidate.pinned_send_taps().to_vec(),
        graph: candidate.graph().clone(),
        rack: (!candidate.retain_effect()).then(|| candidate.effect().clone()),
        mutes: candidate.strip_mutes().to_vec(),
        return_decision: (parallel || candidate.preserve_return_projection())
            .then(|| Box::new(candidate)),
    }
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

/// A prediction at the model address ceilings. The host still resolves the
/// original against the actual receipt and negotiated session capacities.
struct RoutePreview {
    candidate: LiveMixerRoutingCandidate,
    owners: LiveMixerRoutingOwners,
}

fn preview_route(
    mut candidate: LiveMixerRoutingCandidate,
    previous: &LiveMixerRoutingOwners,
) -> Result<RoutePreview, CompileError> {
    let owners = candidate.resolve_dynamic(
        previous,
        LiveMixerRoutingCandidate::MAX_STRIPS,
        LiveMixerRoutingCandidate::MAX_SENDS,
    )?;
    Ok(RoutePreview { candidate, owners })
}

// Both admission and delivery require these controls in addition to a
// matching graph before a restricted route can be restored.
fn same_manual_controls(old: &LiveMixerRoutingOwners, next: &LiveMixerRoutingOwners) -> bool {
    old.controls() == next.controls()
        && old.cold_manual_gains() == next.cold_manual_gains()
        && old.cold_selectors() == next.cold_selectors()
        && old.same_switches(next)
}

/// Resolved dynamic slots below the startup count retain independent
/// compiled faders. Unresolved images use authored ordinals instead.
fn same_graph(a: &LiveMixerRoutingGraph, b: &LiveMixerRoutingGraph, compiled: usize) -> bool {
    let unlevelled = |graph: &LiveMixerRoutingGraph| {
        let mut graph = graph.clone();
        for strip in &mut graph.strips {
            if strip.role != 1 || usize::from(strip.slot) < compiled {
                strip.level_db = 0.;
            }
        }
        graph
    };
    unlevelled(a) == unlevelled(b)
}

// Compare only processors with an installation. A newly pasted disabled
// entry can be a no-op while an installed, bypassed one still owns a slot.
// A move across a Send can leave both the processor and Send lists unchanged.
fn ordered_rows_changed(
    installed: &LiveMixerCandidate,
    proposed: &LiveMixerCandidate,
    before: &[(String, usize, usize)],
    after: &[(String, usize, usize)],
) -> bool {
    let keys: std::collections::HashSet<_> = installed
        .processors
        .iter()
        .map(|p| p.key.as_str())
        .collect();
    let owners = proposed
        .processors
        .iter()
        .filter(|p| p.enabled || keys.contains(p.key.as_str()));
    let placed = |p: &&(String, usize, usize)| keys.contains(p.0.as_str());
    !installed.processors.iter().eq(owners)
        || !before.iter().filter(placed).eq(after.iter().filter(placed))
}

// A disabled insertion has no token. A bypassed survivor still owns its
// previous definition. Use the same rule in preflight and on each receipt.
fn retain_installed(rack: &mut LiveMixerCandidate, previous: Option<&LiveMixerCandidate>) {
    rack.processors.retain(|p| {
        p.enabled
            || previous.is_some_and(|old| old.processors.iter().any(|owner| owner.matches_owner(p)))
    });
}

fn same_routes(a: &Routes, b: &Routes) -> bool {
    a.dynamic_keys == b.dynamic_keys
        && a.transfer == b.transfer
        && a.cold == b.cold
        && a.private_gain == b.private_gain
        && a.manual_gain_values == b.manual_gain_values
        && a.selectors == b.selectors
        && a.automated_gain() == b.automated_gain()
        && a.parked == b.parked
        && a.return_decision
            .as_ref()
            .is_some_and(|c| c.preserve_return_projection())
            == b.return_decision
                .as_ref()
                .is_some_and(|c| c.preserve_return_projection())
        && a.pinned_taps == b.pinned_taps
        && a.mutes == b.mutes
        && a.rack == b.rack
        && same_graph(
            &a.graph,
            &b.graph,
            if a.dynamic_keys.is_some() {
                0
            } else {
                usize::MAX
            },
        )
}

// Redirecting a Send whose destination was removed belongs to the
// strip transition. Only a surviving destination can be retargeted here.
fn changed_saved_send(
    startup: &LiveMixerRoutingGraph,
    old: &LiveMixerRoutingGraph,
    next: &LiveMixerRoutingGraph,
) -> bool {
    let site = |graph: &LiveMixerRoutingGraph, token| {
        graph.chains.iter().position(|chain| chain.contains(&token))
    };
    old.sends.iter().any(|before| {
        startup.sends.iter().any(|seed| seed.token == before.token)
            && next.sends.iter().any(|after| {
                after.token == before.token
                    && after.incarnation == before.incarnation
                    && (after.amount != before.amount
                        || after.enabled != before.enabled
                        || site(old, before.token) != site(next, after.token)
                        || after.destination != before.destination
                            && next.strips.iter().any(|s| s.slot == before.destination)
                            && old.strips.iter().any(|s| s.slot == after.destination))
            })
    })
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
    /// The routed startup, its optional fixed-effects fallback and the pass state
    /// with routed Sends, for use once routing is admitted.
    Routing(
        Arc<LiveMixerRoutingStartup>,
        Option<LiveMixerStartup>,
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

fn dynamic_layout(mixer: &MixerSnapshot, fixed: Option<&LiveMixerStartup>) -> bool {
    // The original dynamic companion covers a bare layout or one
    // qualified Master owner. The ordered bank qualifies other racks.
    let warm = fixed.is_some_and(|startup| {
        matches!(
            startup.initial().processors.as_slice(),
            [p] if p.enabled && (p.stateful.is_some() != p.binding.is_some())
        )
    });
    mixer.channels.iter().all(|strip| {
        strip.kind != MixerChannelKind::Submix
            && strip.pre.is_empty()
            && (strip.post.is_empty() || (warm && strip.kind == MixerChannelKind::Master))
    })
}

// Preserve fixed previews on cascaded main outputs. The ordered graph
// still has to qualify the actual Sends and their control dependencies.
fn ordered_send_layout(mixer: &MixerSnapshot) -> bool {
    let Some(master) = mixer.channels.last() else {
        return false;
    };
    let mut subs = mixer
        .channels
        .iter()
        .filter(|strip| strip.kind == MixerChannelKind::Submix);
    if !subs
        .clone()
        .all(|strip| strip.output_target.as_ref() == Some(&master.id))
    {
        return false;
    }
    let Some(first) = subs.next() else {
        return false;
    };
    if subs.next().is_some() || !first.pre.is_empty() {
        return true;
    }
    // With a single parallel Subchannel, a source Pre Send shares its
    // ordered row with gains installed after Play.
    let mut sources = mixer
        .channels
        .iter()
        .filter(|strip| strip.kind == MixerChannelKind::Source);
    sources
        .clone()
        .all(|strip| strip.output_target.as_ref() == Some(&master.id))
        // An unused Subchannel does not force an otherwise empty
        // graph onto the fixed profile. Keep Post-only Send previews
        // on their original path.
        && (sources.any(|strip| !strip.pre.is_empty())
            || mixer.channels.iter().all(|strip| strip.pre.is_empty() && strip.post.is_empty()))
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
            if !blue_host::engine::supports_ordinary_panners(plan)
                || !dynamic_layout(&doc.mixer_snapshot(), None)
            {
                return Ok(None);
            }
            // Only an observed mono Track can switch pan law for a live
            // insert. Other panned Scores keep their route-only companion.
            let companion = doc.prepare_cold_mixer_routing(plan).or_else(|error| {
                if error.is_live_state_unavailable() {
                    Err(error)
                } else {
                    doc.prepare_dynamic_mixer_routing(plan)
                }
            });
            let routing = match companion {
                Ok(routing) => routing,
                Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
                Err(_) => return Ok(None),
            };
            let fixed = match doc.prepare_dynamic_mixer_fallback(plan) {
                Ok(fixed) => fixed,
                Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
                Err(_) => return Ok(None),
            };
            return Self::routed(doc, plan, routing, Some(fixed));
        }
        // A fixed companion exists only for layouts it can reproduce.
        // A route-only startup falls through to ordinary playback on an
        // explicit capability refusal, just like a refused fixed rack.
        let fixed = match doc.prepare_live_mixer_startup(plan) {
            Ok(fixed) => Some(fixed),
            Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
            Err(_) => None,
        };
        let mixer = doc.mixer_snapshot();
        let dynamic = dynamic_layout(&mixer, fixed.as_ref());
        let occupied = mixer.channels.iter().any(|strip| {
            strip
                .pre
                .iter()
                .chain(&strip.post)
                .any(|entry| entry.kind == MixerEntryKind::Effect)
        });
        if dynamic || occupied || ordered_send_layout(&mixer) {
            match doc.prepare_cold_mixer_routing(plan) {
                Ok(routing) => return Self::routed(doc, plan, routing, fixed),
                Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
                Err(_) => {}
            }
        }
        // Fixed four-channel Scores bind their own Master Post owners.
        // Keep stereo admission dependent on its usual rack here.
        let routed = if dynamic {
            doc.prepare_dynamic_mixer_routing(plan)
        } else {
            doc.prepare_live_mixer_routing(plan)
        };
        let routing = match routed {
            Ok(routing) if fixed.is_some() || routing.output_channels() == 4 => routing,
            Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
            _ => return Ok(fixed.map(Self::Effects)),
        };
        Self::routed(doc, plan, routing, fixed)
    }

    fn routed(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
        routing: LiveMixerRoutingStartup,
        fixed: Option<LiveMixerStartup>,
    ) -> Result<Option<Self>, String> {
        match routing.live_state(plan, doc) {
            Ok(state) => Ok(Some(Self::Routing(
                Arc::new(routing),
                fixed,
                Arc::new(state),
            ))),
            Err(LiveControlError::StateUnavailable) => Err(super::UNAVAILABLE.into()),
            Err(_) => Ok(fixed.map(Self::Effects)),
        }
    }

    /// Take out the code `plan` left out of its own orchestra.
    pub(in crate::engine) fn leave_out(&mut self, plan: &blue_data::project::EnginePlan) {
        match self {
            Self::Effects(fixed) => plan.stub_closed_effects(&mut fixed.csd_text),
            Self::Routing(routing, fixed, _) => {
                plan.stub_closed_effects(&mut Arc::make_mut(routing).csd_text);
                if let Some(fixed) = fixed {
                    plan.stub_closed_effects(&mut fixed.csd_text);
                }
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
            && let Self::Routing(_, Some(fixed), _) = self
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

// A delayed Undo can restore the last confirmed image behind its own
// publication barrier. Never treat the pending proposal as a receipt.
pub(super) struct ParallelOrigin {
    compiled: usize,
    pending_gate: Option<Box<LiveMixerRoutingCandidate>>,
    owners: Arc<LiveMixerRoutingOwners>,
    graph: LiveMixerRoutingGraph,
    rack: Option<LiveMixerCandidate>,
}

impl ParallelOrigin {
    fn matches(
        &self,
        candidate: &LiveMixerRoutingCandidate,
        resolved: &LiveMixerRoutingOwners,
    ) -> bool {
        if self.owners.controls() != resolved.controls() {
            return false;
        }
        if !candidate.retain_effect() {
            // A never-installed bypass is absent from the audible rack but
            // still belongs to the authored order that Undo must restore.
            if self.owners.supports_cold_placements() {
                if !self.owners.matches_cold_inserts(candidate) {
                    return false;
                }
            } else if self.rack.as_ref() != Some(candidate.effect()) {
                return false;
            }
        }
        // A queued gate may change the switches but cannot grant a path.
        // Only an exact restoration can wait behind it. Delivery rechecks
        // the actual gate receipt, including a refused or stale switch.
        if let Some(gate) = self.pending_gate.as_deref() {
            return preview_route(gate.clone(), &self.owners).is_ok_and(|preview| {
                same_graph(preview.candidate.graph(), candidate.graph(), self.compiled)
                    && preview.owners.same_switches(resolved)
            });
        }
        same_graph(&self.graph, candidate.graph(), self.compiled)
            && self.owners.same_switches(resolved)
    }

    fn capture(
        state: &super::Desired,
        pending_gate: Option<Box<LiveMixerRoutingCandidate>>,
    ) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            compiled: state.routing.as_ref()?.graph.strips.len(),
            pending_gate,
            owners: state.gate_owners.clone()?,
            graph: state.audible_graph.clone()?,
            rack: state.audible_rack.clone(),
        }))
    }
}

pub(super) struct RoutingUpdate {
    epoch: u64,
    // A receipt-matching restoration can clear a refusal but can never
    // install a writer that disappeared while this update was queued.
    gain_paste: bool,
    // A compiled edit can restore the Mixer while still needing replay.
    compiled_recheck: bool,
    gain_preview: Option<super::Drag<super::PreviewControl>>,
    dependency: Option<dependency::Stage>,
    // Freeze the refusal in force at this barrier. A later invalid toggle
    // cannot release an earlier edit still awaiting delivery.
    declined_bypasses: DeclinedBypasses,
    cold_refusal: Option<u32>,
    decision: Option<Arc<LiveMixerRoutingCandidate>>,
    confirmed_levels: Vec<super::EngineManualValue>,
    pub(super) block_open: bool,
    layout: Arc<LiveMixerRoutingStartup>,
    document: Box<ProjectDocument>,
    desired: Arc<AtomicU32>,
    gate: bool,
    barrier: bool,
}

impl RoutingUpdate {
    pub(super) fn capture_gain(
        &mut self,
        sounding: &mut Option<super::Drag<super::PreviewControl>>,
    ) {
        self.gain_preview =
            sounding.take_if(|drag| matches!(drag.control, super::PreviewControl::Gain(_)));
    }

    pub(super) fn capture_faders(&mut self, committed: &super::Values) {
        // Ordered racks and saved delays both compare the surviving strips
        // against the previous graph. Faders have independent receipts.
        if !self.block_open && self.changes_topology() {
            self.confirmed_levels
                .extend(committed.values().filter(|value| value.level).cloned());
        }
    }

    pub(super) fn changes_topology(&self) -> bool {
        self.layout.is_dynamic() && !self.decision.as_ref().is_some_and(|c| c.gates_only())
    }

    #[cfg(test)]
    pub(super) fn switch_barrier(&self) -> bool {
        self.gate && self.barrier && self.decision.as_ref().is_some_and(|c| c.gates_only())
    }
}

impl super::Desired {
    fn owns_routing(&self, epoch: u64, layout: &Arc<LiveMixerRoutingStartup>) -> bool {
        self.epoch == epoch
            && matches!(self.mixer, Mailbox::Active(_))
            && self
                .routing
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, layout))
    }

    pub(super) fn waiting_for_strip(&self, owner: &str) -> bool {
        self.compiled_subchannels.get(owner).is_some_and(|pending| {
            pending.upgrade().is_some()
                || !self.gate_owners.as_ref().is_some_and(|confirmed| {
                    confirmed
                        .active_subchannels()
                        .any(|(key, _, _)| key == owner)
                })
        })
    }

    fn bound_gain(&self) -> bool {
        self.routing.as_ref().is_some_and(|layout| {
            layout.is_dynamic()
                && matches!(layout.initial().processors.as_slice(), [p] if p.binding.is_some())
        })
    }

    // For a saved delay, placement includes whether the processor exists.
    // An empty Subchannel still has its original site after retirement.
    // Bypass changes at its confirmed site keep their own switch barrier.
    fn tracks_warm_changes(&self) -> bool {
        self.bound_gain()
            || self
                .routing
                .as_ref()
                .is_some_and(|layout| layout.startup_warm_transfer().is_some())
    }

    pub(super) fn tracks_insert_refusals(&self) -> bool {
        self.tracks_warm_changes()
            || self
                .gate_owners
                .as_ref()
                .is_some_and(|o| o.supports_cold_placements())
    }

    pub(super) fn gain_image_unchanged(&self, proof: &LiveMixerRoutingCandidate) -> bool {
        proof.inserted_gain_gate_clock() == Some(self.shared_routes.is_some())
            && (self
                .gate_owners
                .as_ref()
                .is_some_and(|owners| owners.matches_cold_inserts(proof))
                || self
                    .pending_gain
                    .upgrade()
                    .is_some_and(|queued| proof.witnesses_queued_gain(&queued)))
    }

    // The gate witness has already proved the startup topology excluding
    // compiled strip levels and gates. Resolving a clone must also leave the
    // actual Solo and Mute switches unchanged, even under another Solo.
    fn matches_gain_receipt(&self, proof: &LiveMixerRoutingCandidate) -> bool {
        self.gate_owners.as_ref().is_some_and(|owners| {
            proof.proves_inserted_gain_gate()
                && owners.matches_cold_inserts(proof)
                && preview_route(proof.clone(), owners)
                    .is_ok_and(|next| owners.same_switches(&next.owners))
        })
    }

    pub(super) fn needs_gain_recheck(&self, proof: &LiveMixerRoutingCandidate) -> bool {
        self.blocked_cold_inserts.is_some() && self.gain_image_unchanged(proof)
    }

    pub(super) fn recheck_gain(
        &mut self,
        layout: &Arc<LiveMixerRoutingStartup>,
        doc: &ProjectDocument,
        proof: LiveMixerRoutingCandidate,
    ) -> Result<(), String> {
        self.queue_route(
            layout.clone(),
            Box::new(doc.clone()),
            false,
            true,
            Some(Box::new(proof)),
        )?;
        if let Some(Pending::Routing(update)) = self.pending.back_mut() {
            update.compiled_recheck = true;
        }
        self.changed = true;
        Ok(())
    }

    fn confirm_inserts(&mut self, revision: u32) {
        self.bypasses_confirmed_at = self.bypasses_confirmed_at.max(revision);
        if !self.declined_bypasses.is_empty() {
            Arc::make_mut(&mut self.declined_bypasses).retain(|_, (at, _)| *at >= revision);
        }
        self.blocked_warm_switch = false;
        if self.blocked_cold_inserts.is_some_and(|at| revision > at) {
            self.blocked_cold_inserts = None;
        }
        self.cold_delivery_refusal = None;
    }

    fn unresolved_inserts(&self, doc: &ProjectDocument) -> bool {
        self.pending_inserts.upgrade().is_some()
            || self
                .routing
                .as_ref()
                .zip(self.gate_owners.as_ref())
                .is_some_and(|(layout, owners)| {
                    if self.tracks_warm_changes() {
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
    /// Only installed switches and a saved Send amount can cross here.
    /// Queue closures ahead of any ordinary boost.
    pub(super) fn handover_routes(
        &mut self,
        layout: &Arc<LiveMixerRoutingStartup>,
        doc: &ProjectDocument,
        edits: &mut Vec<Pending>,
        switches: bool,
        candidate: LiveMixerRoutingCandidate,
        live: &Live,
    ) -> Result<LiveMixerRoutingGraph, String> {
        // Even an atomic gate swap must wait for attenuation. A preceding
        // mute may still be in flight, so compare with the queued image.
        // The worker resolves again against confirmed owners at delivery.
        let owners = self
            .gate_owners
            .as_ref()
            .ok_or("Missing shared Mixer owners.")?;
        let old = live
            .handover_graph
            .as_ref()
            .or(self.audible_graph.as_ref())
            .ok_or("Missing shared Mixer graph.")?;
        let resolved = preview_route(candidate.clone(), owners)
            .map_err(|e| e.to_string())?
            .candidate;
        let opening = opens_gate(old, resolved.graph())
            || resolved.graph().sends.iter().any(|send| {
                old.sends
                    .iter()
                    .find(|prior| prior.token == send.token)
                    .is_none_or(|prior| send.amount > prior.amount)
            });
        // Split only compiled strip cuts out of this snapshot. Leave other
        // control groups intact and keep boosts behind the route receipt.
        let mut cuts = Vec::new();
        let mut boost = false;
        if let Some(Pending::Controls(update)) = edits.last_mut() {
            update.values.retain(|value| {
                let cut = live.conveyed.is_mixer_attenuation(value);
                if opening && cut {
                    cuts.push(value.clone());
                    false
                } else {
                    boost |= value.level && !cut;
                    true
                }
            });
            if update.values.is_empty() && update.gates.is_none() && update.curved.is_empty() {
                edits.pop();
            }
        }
        if self.pending.len() + edits.len() + 1 + usize::from(!cuts.is_empty()) > 128 {
            return Err("Too many pending live controls.".into());
        }
        if !cuts.is_empty() {
            self.pending
                .push_back(Pending::Controls(super::EngineLiveUpdate {
                    values: cuts,
                    gates: None,
                    deferred: None,
                    curved: vec![],
                }));
        }
        self.queue_route(
            layout.clone(),
            Box::new(doc.clone()),
            switches || boost,
            true,
            Some(Box::new(candidate)),
        )?;
        self.routed_queued = None;
        self.changed = true;
        Ok(resolved.graph().clone())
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
        gate: bool,
        barrier: bool,
        decision: Option<Box<LiveMixerRoutingCandidate>>,
    ) -> Result<(), String> {
        // A later amount edit must use the result of the removal. Keep
        // both it and its immediate predecessor in audible order.
        let protected = |proposal: Option<&LiveMixerRoutingCandidate>| {
            proposal.is_some_and(|c| c.master_fallback() || c.protected_route_edit())
        };
        let barrier = barrier || protected(decision.as_deref());
        // An unconfirmed mute must never be superseded by a later insert
        // or overtaken by a gain increase. Bound the retained snapshots.
        let replace = !barrier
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
            // Only an adjacent switch can replace a switch. Passing
            // its barrier down to the queue tail can put a gain boost
            // ahead of the closure it depends on.
            let ordinary = |i| match self.pending.get(i) {
                Some(Pending::Routing(r)) if !protected(r.decision.as_deref()) => Some(r.gate),
                None if i == count && !protected(decision.as_deref()) => Some(gate),
                _ => None,
            };
            if let Some(index) = (0..count).find(|&i| {
                matches!(
                    (ordinary(i), ordinary(i + 1)),
                    (Some(false), Some(_)) | (Some(true), Some(true))
                )
            }) {
                self.pending.remove(index);
            }
        }
        if !replace && self.pending.len() >= 128 {
            self.fence_unresolved_inserts(&document);
            return Err("Too many pending live controls.".into());
        }
        self.push_route(layout, document, gate, barrier, replace, decision);
        Ok(())
    }

    // The caller has reserved capacity under the same Desired lock.
    fn push_route(
        &mut self,
        layout: Arc<LiveMixerRoutingStartup>,
        document: Box<ProjectDocument>,
        gate: bool,
        barrier: bool,
        mut replace: bool,
        decision: Option<Box<LiveMixerRoutingCandidate>>,
    ) {
        if barrier {
            self.routing_fence = None;
        }
        let fence = self.routing_fence.get_or_insert_with(Default::default);
        let fence = fence.clone();
        fence.store(document.revision(), Ordering::Release);
        replace &= matches!(self.pending.back(), Some(Pending::Routing(_)));
        if layout.is_dynamic() {
            let gates_only = decision.as_ref().is_some_and(|c| c.gates_only());
            if !self.dynamic_lanes.topology_pending && (!self.dynamic_pending || gates_only) {
                self.parallel_origin = if self.dynamic_lanes.has_writers() {
                    ParallelOrigin::capture(self, if gates_only { decision.clone() } else { None })
                } else {
                    None
                };
            }
            if !gates_only && !self.compiled_subchannels.is_empty() {
                // Coalescing is disabled for dynamic routes. A removal may
                // already be with the worker when Undo proposes the same keys
                // as today's receipt. Keep both sides behind the later fence.
                let proposed = document.dynamic_route_keys();
                for (key, pending) in &mut self.compiled_subchannels {
                    let active = self.gate_owners.as_ref().is_some_and(|confirmed| {
                        confirmed.active_subchannels().any(|(id, _, _)| id == key)
                    });
                    if pending.upgrade().is_some() || active != proposed.contains(key) {
                        *pending = Arc::downgrade(&fence);
                    }
                }
            }
            self.dynamic_pending = true;
            if !gates_only {
                self.dynamic_lanes.begin_topology(
                    document.revision(),
                    self.shared_routes.is_some()
                        && self.parallel_origin.is_some()
                        && decision.is_some(),
                );
            }
        }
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
            epoch: self.epoch,
            gain_paste: false,
            compiled_recheck: false,
            gain_preview: None,
            dependency: None,
            declined_bypasses: self.declined_bypasses.clone(),
            cold_refusal: self.blocked_cold_inserts,
            decision: decision.map(Arc::from),
            confirmed_levels: Vec::new(),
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

    /// The compiled writer yields every Send to routing. Only an amount
    /// change on the exact startup graph may join the folded switch write.
    pub(super) fn handover_candidate(
        &self,
        layout: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        switches: bool,
        restoring: bool,
    ) -> Result<Option<LiveMixerRoutingCandidate>, String> {
        if restoring {
            return self
                .queue
                .compiled(doc.live_mixer_routing_update(layout))
                .map(Some)
                .map_err(|e| e.to_string());
        }
        if self.catching_up && !self.held_layout && !layout.graph.sends.is_empty() {
            let previous = self.handover_graph.as_ref().unwrap_or(&layout.graph);
            match self.queue.compiled(doc.live_mixer_routing_update(layout)) {
                Ok(candidate)
                    // Startup layout matching has checked every attachment.
                    // Compare the whole ordered image, including Post-only edits.
                    if candidate.graph().sends.iter().map(|s| (s.token, s.amount))
                        .ne(previous.sends.iter().map(|s| (s.token, s.amount))) =>
                {
                    return Ok(Some(candidate));
                }
                Ok(_) => {}
                Err(error) if !switches => return Err(error.to_string()),
                // Keep the existing switch path even if a sibling edit
                // prevents preparing the complete image.
                Err(_) => self.queue.notify(super::SHARED_DEFERRED),
            }
        }
        if !switches {
            return Ok(None);
        }
        self.queue
            .compiled(doc.live_mixer_routing_gates(layout))
            .map(Some)
            .map_err(|e| e.to_string())
    }

    // Keep compiled fader writes independent of a previously refused route.
    // Only a return to the confirmed graph may clear the attachment fence.
    pub(super) fn strict_routes(
        &self,
        layout: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
    ) -> Option<Routes> {
        let candidate = self
            .queue
            .compiled(doc.live_mixer_routing_update(layout))
            .ok()?;
        let origin = {
            let desired = self.queue.desired().ok()?;
            // Once released, the authored knob qualifies as an ordinary
            // manual insert on paper. This pass still owns the private pair.
            // Don't republish it on a fader, knob or unrelated compiled edit.
            if let Some(lane) = desired
                .gate_owners
                .as_ref()
                .and_then(|o| o.inserted_gain_automation())
                && candidate
                    .cold_manual_gains()
                    .iter()
                    .any(|(key, _, _)| *key == lane.owner)
            {
                return None;
            }
            if desired.dynamic_lanes.deferred_topology.is_some() {
                Some(ParallelOrigin::capture(&desired, None)?)
            } else {
                None
            }
        };
        if let Some(old) = origin {
            let preview = preview_route(candidate.clone(), &old.owners).ok()?;
            if !old.matches(&preview.candidate, &preview.owners) {
                return None;
            }
        }
        Some(project_routes(doc, candidate, false))
    }

    // Resolve against a detached copy of the last receipt. Never lend a
    // pending assignment or the project's most recent refused point.
    pub(super) fn parallel_route(
        &self,
        doc: &ProjectDocument,
        layout: &Arc<LiveMixerRoutingStartup>,
    ) -> Option<(EngineLiveState, Routes)> {
        let (previous, active, origin) = {
            let desired = self.queue.desired().ok()?;
            if self.held_layout
                || self.epoch != desired.epoch
                || desired.shared_routes.is_some() != self.live_input
                || !desired
                    .routing
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, layout))
                || !matches!(desired.mixer, Mailbox::Active(_))
                || desired.pending_switch.is_some()
            {
                return None;
            }
            let origin = if desired.dynamic_pending {
                Some(desired.parallel_origin.clone()?)
            } else {
                None
            };
            let previous = match &origin {
                Some(old) => old.owners.clone(),
                None => desired.gate_owners.clone()?,
            };
            (previous, desired.dynamic_lanes.retained()?, origin)
        };
        let candidate = self
            .queue
            .compiled(if self.live_input {
                doc.shared_live_mixer_routing_with_automation(layout, &self.plan)
            } else {
                doc.live_mixer_routing_with_automation(layout, &self.plan)
            })
            .ok()?;
        let RoutePreview {
            candidate: copy,
            owners: resolved,
        } = preview_route(candidate.clone(), &previous).ok()?;
        if let Some(old) = origin {
            // The worker resolves the original candidate again against the
            // actual outcome, including rejection of the preceding barrier.
            if !old.matches(&copy, &resolved) {
                return None;
            }
        } else {
            // After a refusal, only an exact return to the audible graph
            // may clear the restriction. A fader cannot retry a refused path.
            let desired = self.queue.desired().ok()?;
            if desired.dynamic_lanes.restricted()
                && (!desired
                    .audible_graph
                    .as_ref()
                    .is_some_and(|old| same_graph(old, copy.graph(), layout.graph.strips.len()))
                    || !same_manual_controls(&previous, &resolved))
            {
                return None;
            }
        }
        let state = self
            .queue
            .projection(if self.live_input {
                layout.shared_state_with_automation(&self.plan, doc)
            } else {
                layout.state_with_automation(&self.plan, doc)
            })
            .ok()?;
        if resolved.required_automation().len() != active.len()
            || !active
                .iter()
                .all(|lane| lane.retained_by(&self.queue, &state, doc, &previous, &resolved))
        {
            return None;
        }
        Some((state, project_routes(doc, candidate, true)))
    }

    pub(super) fn gain_witness(
        &self,
        layout: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
    ) -> Option<LiveMixerRoutingCandidate> {
        if self.catching_up || self.held_layout || !self.dependencies.has_gain_paste() {
            return None;
        }
        self.queue
            .compiled(doc.live_mixer_gates_with_inserted_gain(layout, &self.plan))
            .ok()
            .filter(|proof| proof.inserted_gain_gate_clock() == Some(self.live_input))
    }

    // Never let strict_routes (used for arbitrary control and structural
    // updates) stage a new Score writer. Capture this exact proposal for the
    // worker. Rebuilding from the document would lose its clock and binding.
    fn automated_gain_routes(
        &self,
        layout: &LiveMixerRoutingStartup,
        doc: &ProjectDocument,
        original: LiveEdit,
    ) -> Option<Routes> {
        if self.catching_up
            || self.held_layout
            || !layout.is_dynamic()
            || !matches!(
                original,
                LiveEdit::MixerEffects
                    | LiveEdit::MixerStructure
                    | LiveEdit::Bypass
                    | LiveEdit::MixerRouting
                    | LiveEdit::MixerSendEnabled
                    | LiveEdit::MixerSendAmount
            )
        {
            return None;
        }
        let proposal = self
            .queue
            .compiled(if self.live_input {
                doc.shared_live_mixer_routing_with_inserted_gain(layout, &self.plan)
            } else {
                doc.live_mixer_routing_with_inserted_gain(layout, &self.plan)
            })
            .ok();
        let paste = matches!(original, LiveEdit::MixerEffects | LiveEdit::MixerStructure)
            && proposal
                .as_ref()
                .and_then(|c| c.inserted_gain_automation())
                .is_some_and(|lane| {
                    lane.uses_project_beats() == self.live_input
                        && self.dependencies.permits_gain_paste(doc, &lane.owner)
                });
        // A mute or independently compiled fader can rule out the startup
        // graph. An identity witness can still confirm the installed image.
        let candidate = if paste {
            proposal?
        } else {
            let proof = self.gain_witness(layout, doc)?;
            let state = self.queue.desired().ok()?;
            // A mute or fader can have its own history entry between
            // paste and Undo. Match the exact queued image here. Only
            // worker confirmation can prove it is actually installed.
            if !state.gain_image_unchanged(&proof) {
                return None;
            }
            // Keep the full, settled restoration when it qualifies. Pending
            // owners and independently written controls are receipt-only.
            // Shared restorations only attest to the previously installed
            // beat writer. Keep the comparison behind any queued paste.
            proposal
                .filter(|_| !self.live_input && state.pending_inserts.upgrade().is_none())
                .unwrap_or(proof)
        };
        {
            let state = self.queue.desired().ok()?;
            if state.shared_routes.is_some() != self.live_input
                || state.dynamic_lanes.has_writers()
                || state.dynamic_lanes.deferred_topology.is_some()
                || state.dynamic_lanes.deferred_manual.is_some()
                || !state.gate_owners.as_ref()?.supports_cold_placements()
            {
                return None;
            }
        }
        Some(project_routes(doc, candidate, true))
    }

    pub(super) fn commit_mixer(
        &mut self,
        doc: &ProjectDocument,
        original: LiveEdit,
        parallel: Option<(EngineLiveState, Routes)>,
        correction: bool,
    ) -> Result<(), String> {
        let kind = match original {
            _ if correction => LiveEdit::MixerEffects,
            LiveEdit::MixerStructure => LiveEdit::MixerRouting,
            kind => kind,
        };
        if doc.document_id() != self.plan.document || self.revision >= doc.revision() {
            return Err("Stale live mixer edit.".into());
        }
        let routing = self.queue.routing();
        self.queue.check()?;
        let routes = routing
            .as_deref()
            .filter(|_| !self.held_layout && parallel.is_none())
            .and_then(|layout| {
                self.strict_routes(layout, doc).or_else(|| {
                    if correction {
                        return None;
                    }
                    self.automated_gain_routes(layout, doc, original)
                })
            });
        let automated = routes
            .as_ref()
            .is_some_and(|r| r.automated_gain().is_some());
        let confirmation = routes
            .as_ref()
            .and_then(|r| r.return_decision.as_deref())
            .is_some_and(|proof| proof.proves_inserted_gain_gate());
        let (next, routes) = if let Some((state, candidate)) = parallel {
            (Ok(state), Some(candidate))
        } else {
            let next = match (kind, &routing) {
                (
                    LiveEdit::MixerRouting
                    | LiveEdit::MixerEffects
                    | LiveEdit::MixerSendAmount
                    | LiveEdit::MixerSendEnabled
                    | LiveEdit::Bypass
                    | LiveEdit::Gates,
                    Some(startup),
                ) => self.installed_controls(doc, startup),
                (LiveEdit::MixerEffects, None) => self.plan.running_state(doc),
                _ => return Err("This change requires a different mixer layout.".into()),
            };
            (next, routes)
        };
        let next = self.queue.projection(next);
        // Only this paste can claim the non-Master switch for publication.
        // Keep installed_controls for comparing subsequent independent edits:
        // a fader change or mute need not requalify the original paste graph.
        // Shared admission is Master Post only. Its installed controls already
        // carry the launcher clock and need no extra strip switch.
        let projected = if automated && !self.live_input {
            let layout = routing.as_ref().ok_or("Missing Score routing.")?;
            Some(
                self.queue
                    .projection(layout.state_with_inserted_gain(&self.plan, doc))
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        self.queue.check()?;
        // A switch of a channel the pass has no strip for only waits.
        // A confirmation is a read barrier. The exact receipt (including
        // the non-Master enable switch) is checked on the worker. The
        // compiled controls alone cannot describe that private switch.
        let waits = !confirmation
            && projected
                .as_ref()
                .or(next.as_ref().ok())
                .and_then(|next| self.queue.projection(self.state.update_to(next)).ok())
                .is_some_and(|change| change.deferred.is_some());
        if (automated || confirmation) && (next.is_err() || waits) {
            return Err("This automated gain needs a different Mixer compilation.".into());
        }
        let snapshot = Box::new(doc.clone());
        // When a pending effect cannot compile, a manual Send may still be
        // silenced on the confirmed graph. Resolve again at delivery so a
        // queued edit cannot close a replacement owner.
        let mut closure = None;
        if let Some(layout) = routing.as_ref()
            && layout.is_dynamic()
            && kind != LiveEdit::Gates
            && (routes.is_none() || next.is_err())
        {
            if kind != LiveEdit::MixerSendEnabled || self.held_layout {
                return Err("This edit needs a different Mixer compilation.".into());
            }
            let owners = self
                .queue
                .desired()?
                .gate_owners
                .clone()
                .ok_or("No confirmed Mixer graph.")?;
            closure = Some(Box::new(
                doc.live_mixer_send_closure(layout, &owners)
                    .map_err(|e| e.to_string())?,
            ));
        }
        let close_only = closure.is_some();
        let rack = (!close_only).then(|| queued_rack(&self.queue, doc, routes.as_ref()));
        // The proof authorizes only complete insert publications.
        // Safety switches and a manual Send closure project onto the last
        // confirmed owners. Accepting either discards the proof as usual.
        let gate = kind == LiveEdit::Gates || close_only;
        let handoff = !gate && self.dependencies.requires_handoff();
        let release = if !gate
            && !waits
            && next.is_ok()
            && let Some(layout) = &routing
            && routes.as_ref().is_some_and(|routes| routes.rack.is_some())
        {
            self.dependencies
                .release(doc, correction)
                .filter(|release| self.qualifies_release(release, layout, doc))
        } else {
            None
        };
        if handoff && release.is_none() {
            return Err("The preceding Mixer placement was not fully confirmed. Play again to hear the remaining effects.".into());
        }
        if correction && release.is_none() {
            return Err("The corrected Mixer placement could not be confirmed.".into());
        }
        // This proof is never a rack decision. A pending insert can fail
        // before its queued switch reaches the worker.
        let switch_proof = routing
            .as_ref()
            .filter(|_| gate && !close_only)
            .and_then(|layout| self.gain_witness(layout, doc));
        let mut desired = self.queue.desired()?;
        if desired.epoch != self.epoch || !matches!(desired.mixer, Mailbox::Active(_)) {
            return Err("This pass cannot change the live mixer.".into());
        }
        if let Some(layout) = routing {
            let barrier = gate || kind == LiveEdit::MixerSendEnabled || layout.is_dynamic();
            let decision = if close_only {
                closure
            } else if gate && layout.is_dynamic() {
                // An exact insert image may prove a switch safe to reopen,
                // but only against the actual receipt at delivery. This is
                // always a gate-only request, never a retry of the paste.
                let switches = match switch_proof {
                    Some(proof) if desired.shared_routes.is_some() == self.live_input => Ok(proof),
                    _ => doc.live_mixer_routing_gates(&layout),
                };
                Some(Box::new(switches.map_err(|err| err.to_string())?))
            } else {
                return_decision(&routes)
            };
            if let Some(release) = release {
                self.dependencies.queue_release(
                    &mut desired,
                    layout,
                    release,
                    snapshot,
                    decision,
                )?;
            } else {
                desired.queue_route(layout, snapshot, gate, barrier, decision)?;
                if original != LiveEdit::Bypass
                    && let Some(lane) = routes.as_ref().and_then(Routes::automated_gain)
                    && self.dependencies.permits_gain_paste(doc, &lane.owner)
                    && let Some(Pending::Routing(update)) = desired.pending.back_mut()
                    && let Some(proposal) = &update.decision
                {
                    update.gain_paste = true;
                    desired.pending_gain = Arc::downgrade(proposal);
                    self.dependencies.remember_gain_paste(doc);
                }
            }
            if !close_only && !confirmation {
                desired.routed_queued = routes.or(desired.routed_queued.take());
            }
        } else {
            desired
                .mixer_revision
                .store(doc.revision(), Ordering::Release);
            desired.mixer = Mailbox::Active(Some(snapshot));
        }
        if let Some(rack) = rack {
            desired.rack_queued = Some(rack);
        }
        desired.changed |= desired.preview.take().is_some();
        if waits || close_only {
            desired.wait_for_mixer(doc.revision(), super::DEFERRED.into());
        }
        self.revision = doc.revision();
        self.routed = None;
        // Unsupported inserts can introduce new bindings. Undo may return
        // to the startup set. Keep controls fenced until that happens.
        self.bindings_current = !close_only && next.is_ok();
        // The route owner publishes gates and Sends from the document. Values
        // the writer owns stay to be handed over by the next control commit.
        self.state = Arc::new(match next {
            Ok(next) if !close_only => next,
            _ => self.state.at_revision(doc.revision()),
        });
        Ok(())
    }
}

// A clean refusal or no-op leaves the sounding controls intact. A gate
// adoption rotates handles but cannot grant authority to a revoked owner.
fn gains_after_receipt<T>(
    previous: Vec<T>,
    gates_only: bool,
    confirmed: Option<Vec<T>>,
    same_gain: impl Fn(&T, &T) -> bool,
) -> Vec<T> {
    let Some(mut next) = confirmed else {
        return previous;
    };
    if gates_only {
        next.retain(|new| previous.iter().any(|old| same_gain(old, new)));
    }
    next
}

// A retained port changes or restores its queued preview in the host
// transaction. Sending an earlier restore can expose a block with the
// old sibling value. A disappearing port has no such destination.
fn carries_gain(
    candidate: &LiveMixerRoutingCandidate,
    owner: &str,
    binding: &blue_data::project::LiveMixerGain,
) -> bool {
    candidate.retain_effect()
        || candidate.effect().processors.iter().any(|processor| {
            processor.enabled
                && processor.key == owner
                && processor.manual_bindings().contains(binding)
        })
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
    fn seed_controls(&mut self, session: &EngineSession) {
        let handles = session.confirmed_dynamic_routes();
        if handles.is_some() {
            self.dynamic_lanes.receipt(false, true, handles.clone());
        }
        self.dynamic_controls = handles;
    }

    fn confirm_mixer(&mut self, revision: u32, log: &mut crate::engine::output::LogTail) {
        self.mixer_confirmed = Some(revision);
        if self.mixer_warning_resolved() {
            if matches!(self.notice, Some(super::DeliveryNotice::MixerWaiting(_))) {
                self.notice = None;
            }
            log.clear_mixer_warning();
        }
    }

    fn finish_negotiation(&mut self, dynamic: bool) {
        self.awaiting_mixer = false;
        if std::mem::take(&mut self.awaiting_transfer)
            && !dynamic
            && let Some(doc) = self.unadmitted.as_ref()
        {
            self.waits = doc.revision();
            self.notice
                .get_or_insert_with(|| super::DeliveryNotice::MixerWaiting(super::DEFERRED.into()));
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

    #[cfg(test)]
    pub(in crate::engine) fn activate_mixer(&self, startup: &MixerStartup) {
        self.install_mixer(startup, None);
    }

    pub(in crate::engine) fn activate_admitted_mixer(
        &self,
        startup: &MixerStartup,
        session: &EngineSession,
    ) {
        self.install_mixer(startup, Some(session));
    }

    fn install_mixer(&self, startup: &MixerStartup, session: Option<&EngineSession>) {
        match startup {
            MixerStartup::Routing(route, ..) => self.install_routing(route, false, session),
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

    /// Seed previews and automation with the host's actual handles before the UI can
    /// adopt this queue. Reconstructing them from the plan loses authority.
    pub(in crate::engine) fn seed_shared_controls(
        &self,
        session: &EngineSession,
    ) -> Result<(), String> {
        self.desired()?.seed_controls(session);
        Ok(())
    }

    /// Shared sessions have no fixed-rack fallback. Install exactly the
    /// routing layout the running engine acknowledged.
    pub(in crate::engine) fn activate_routing(&self, route: &Arc<LiveMixerRoutingStartup>) {
        self.install_routing(route, true, None);
    }

    fn install_routing(
        &self,
        route: &Arc<LiveMixerRoutingStartup>,
        shared: bool,
        session: Option<&EngineSession>,
    ) {
        let Ok(mut state) = self.desired() else {
            return;
        };
        state.shared_routes = shared.then(SharedRouteFeedback::default);
        state.finish_negotiation(route.is_dynamic());
        // Ordinary Score previews can start as soon as this lock is released.
        // Publish only the handles confirmed by this admission, before any drag.
        if let Some(session) = session {
            state.seed_controls(session);
        }
        let mut installed = route.initial().clone();
        let owners = route.dynamic_owners();
        if owners
            .as_ref()
            .is_some_and(|owners| owners.supports_cold_placements())
        {
            // Match EffectChain::startup. An initially bypassed insert has
            // no owner yet. A later bypass keeps an installed processor.
            installed.processors.retain(|processor| processor.enabled);
        }
        state.audible_rack = Some(installed);
        let unadmitted = state.unadmitted.take();
        let switches = std::mem::take(&mut state.admission_switches);
        state.routing = Some(route.clone());
        state.audible_graph = Some(route.graph.clone());
        state.gate_owners = owners.map(Arc::new);
        state.compiled_subchannels = state
            .gate_owners
            .iter()
            .flat_map(|owners| owners.active_subchannels())
            .map(|(key, _, _)| (key.to_owned(), Default::default()))
            .collect();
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
                dynamic_keys: route.dynamic_route_keys(),
                // A saved delay can start off Master. Position alone can
                // distinguish a later move in same_routes.
                transfer: route.startup_warm_transfer(),
                cold: state
                    .gate_owners
                    .as_ref()
                    .map(|owners| owners.cold_placements().to_vec())
                    .unwrap_or_default(),
                private_gain: None,
                manual_gain_values: Vec::new(),
                selectors: vec![],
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
        for (at, document) in switches.into_iter().rev() {
            // Fixed routing publishes a full validated snapshot at delivery.
            // Only the dynamic path can rebase a switch onto current owners.
            let decision = if route.is_dynamic() {
                let Ok(switch) = document.live_mixer_routing_gates(route) else {
                    state.notice = Some(super::DEFERRED.into());
                    continue;
                };
                Some(Arc::new(switch))
            } else {
                None
            };
            let update = RoutingUpdate {
                epoch: state.epoch,
                gain_paste: false,
                compiled_recheck: false,
                gain_preview: None,
                dependency: None,
                declined_bypasses: state.declined_bypasses.clone(),
                cold_refusal: state.blocked_cold_inserts,
                decision,
                confirmed_levels: Vec::new(),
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
        if let Some(document) = unadmitted {
            state.admitting = Some(document.revision());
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
        mut update: RoutingUpdate,
        session: &mut EngineSession,
        log: &Log,
        audio: Option<&blue_host::Options>,
    ) -> Result<(), DeliveryError> {
        let epoch = update.epoch;
        let handoff = update
            .dependency
            .as_ref()
            .filter(|stage| stage.is_independent())
            .cloned();
        let layout = update.layout.clone();
        let mut gates_only = update.decision.as_ref().is_some_and(|c| c.gates_only());
        let revision = update.document.revision();
        let mut confirmed_controls = None;
        let mut confirmed_gains = None;
        let mut gain = update.gain_preview.take();
        let restore = |gain: &mut Option<super::Drag<super::PreviewControl>>,
                       session: &mut EngineSession| {
            super::dynamic_preview::restore(gain, &mut |control, value| {
                control.write(session, value)
            })
            .map_err(delivery_failure)
        };
        let mut adoption = None;
        self.deliver_routing_with(update, log, |candidate, desired| {
            gates_only = candidate.gates_only();
            if let Some(drag) = &gain
                && let super::PreviewControl::Gain(control) = &drag.control
                && !carries_gain(&candidate, control.owner(), control.binding())
            {
                restore(&mut gain, session)?;
                self.delivery_check()?;
            }
            let receipt = match self.prepare_reader(&candidate, audio, &desired, epoch, &layout)? {
                Some(recording) => {
                    session.publish_current_routing_with_sample(candidate, recording, desired)
                }
                None => session.publish_current_routing_and_effect(candidate, desired),
            }?;
            adoption = receipt.as_ref().map(|r| r.audible_revision);
            confirmed_controls = session.confirmed_dynamic_routes();
            // A full no-op also confirms the bindings after Undo of a
            // deferred edit. A refusal never reaches this assignment.
            confirmed_gains = Some(session.confirmed_manual_gains().to_vec());
            Ok(receipt)
        })?;
        // A declined proposal can return normally with the old mix still
        // playing. An unresolved receipt instead exits above without a retry.
        if adoption.is_none() {
            self.delivery_check()?;
            restore(&mut gain, session)?;
        }
        if layout.is_dynamic() {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.owns_routing(epoch, &layout) {
                // A gate-only receipt can refresh existing handles, but
                // cannot establish a topology after a refused publication.
                if adoption.is_some() {
                    state.dynamic_adoption = adoption;
                }
                let fresh = revision >= state.dynamic_floor;
                state
                    .dynamic_lanes
                    .receipt(gates_only, fresh, confirmed_controls.clone());
                if !gates_only {
                    state
                        .dynamic_lanes
                        .finish_topology(revision, fresh && confirmed_controls.is_some());
                }
                state.dynamic_lanes.topology_pending = state.pending.iter().any(|p| {
                    matches!(p, Pending::Routing(r) if !r.decision.as_ref().is_some_and(|c| c.gates_only()))
                });
                if revision >= state.dynamic_floor
                    && (!gates_only || state.dynamic_controls.is_some())
                {
                    state.dynamic_controls = confirmed_controls;
                }
                if fresh {
                    state.manual_gains = gains_after_receipt(
                        std::mem::take(&mut state.manual_gains),
                        gates_only,
                        confirmed_gains,
                        |old, new| {
                            old.owner() == new.owner()
                                && old.binding() == new.binding()
                                && old.amount() == new.amount()
                        },
                    );
                }
                state.dynamic_pending = state
                    .pending
                    .iter()
                    .any(|p| matches!(p, Pending::Routing(_)));
                if !state.dynamic_pending {
                    state.parallel_origin = None;
                    if let Some(handoff) = handoff {
                        handoff.announce(&mut state);
                    }
                }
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
            epoch,
            gain_paste,
            compiled_recheck,
            dependency,
            declined_bypasses,
            cold_refusal,
            decision,
            layout,
            document,
            desired,
            gate,
            block_open,
            confirmed_levels,
            ..
        } = update;
        let revision = document.revision();
        let (owners, gain_rack, shared) = {
            let mut state = self.desired().map_err(delivery_failure)?;
            if !state.owns_routing(epoch, &layout) {
                return Ok(());
            }
            if desired.load(Ordering::Acquire) != revision {
                // A superseded switch cannot authorize the next gain.
                if gate {
                    state.pending_switch =
                        Some(revision.max(state.pending_switch.unwrap_or_default()));
                }
                return Ok(());
            }
            if let Some(stage) = &dependency
                && !stage.ready(&state, &layout)
            {
                return Ok(());
            }
            (
                state.gate_owners.clone(),
                state.bound_gain().then(|| state.audible_rack.clone()),
                state.shared_routes.is_some(),
            )
        };
        let mut deferred_definition = false;
        // The final startup image may combine controls and gates. If
        // attenuation failed, keep only closures on the confirmed buses.
        // Keep the immutable paste available to later receipt checks
        // until the actual owner has been installed or refused.
        let _pending_gain = gain_paste.then(|| decision.clone());
        let mut candidate = match decision {
            Some(proposal) => Ok(Arc::unwrap_or_clone(proposal)),
            None => self.compiled(document.live_mixer_routing_update(&layout)),
        };
        // A non-switch witness is a read barrier only. Compare the original
        // binding, full insert image and even masked switches against the
        // actual receipt in queue order. Never publish its placeholder graph.
        if !gate
            && let Ok(proof) = &candidate
            && proof.proves_inserted_gain_gate()
        {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.epoch != epoch
                || !matches!(state.mixer, Mailbox::Active(_))
                || !state
                    .routing
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &layout))
                || desired.load(Ordering::Acquire) != revision
            {
                return Ok(());
            }
            let exact = proof.inserted_gain_gate_clock() == Some(shared)
                && state.shared_routes.is_some() == shared
                && state.pending_switch.is_none()
                && state.matches_gain_receipt(proof);
            if exact {
                state.confirm_inserts(revision);
            }
            drop(state);
            if compiled_recheck {
                // A read-only comparison never clears a separate replay
                // notice or retries a lost installation.
                return Ok(());
            }
            let outcome = if exact {
                Ok(None)
            } else {
                Err(DeliveryError::Rejected(
                    "The automated gain was not confirmed by the running Score.".into(),
                ))
            };
            return self.report_mixer(revision, outcome, log, None, false);
        }
        if let Ok(proof) = &candidate
            && proof.proves_inserted_gain_gate()
            && {
                let state = self.desired().map_err(delivery_failure)?;
                // A full confirmed restoration in front of this gate also
                // supersedes the earlier refusals captured on enqueue.
                let blocked = |at| revision > at && at >= state.bypasses_confirmed_at;
                proof.inserted_gain_gate_clock() != Some(shared)
                    || state.shared_routes.is_some() != shared
                    || [cold_refusal, state.cold_delivery_refusal]
                        .into_iter()
                        .flatten()
                        .any(blocked)
                    || declined_bypasses.values().any(|&(at, _)| blocked(at))
                    || !owners
                        .as_ref()
                        .is_some_and(|old| old.matches_cold_inserts(proof))
            }
        {
            // Keep a safety closure, but never borrow an unconfirmed owner
            // for a reopening, including after a queued refusal.
            candidate = self.compiled(document.live_mixer_routing_gates(&layout));
        }
        if let Ok(proposal) = &mut candidate {
            proposal.confirm_compiled_faders(&document, &confirmed_levels);
        }
        // Project against actual receipts, including any preceding bypass
        // still in flight at commit. Keep unrelated Sends and gates publishable.
        let held_knob = owners
            .as_ref()
            .zip(candidate.as_mut().ok())
            .is_some_and(|(old, next)| next.hold_bypassed_gain(old));
        // A rejected saved Send must not be retried by an unrelated
        // queued graph, even without an automation writer. Record intent
        // before an attenuation failure can reduce the request to gates.
        let saved_amount = shared
            && !layout.graph.sends.is_empty()
            && owners
                .as_ref()
                .zip(candidate.as_ref().ok())
                .is_some_and(|(old, next)| {
                    if next.gates_only() {
                        return false;
                    }
                    preview_route(next.clone(), old).is_ok_and(|proposed| {
                        old.controls().iter().any(|before| {
                            layout.owns_send(&before.owner)
                                && proposed.owners.controls().iter().any(|after| {
                                    before.owner == after.owner
                                        && before.parameter_id == after.parameter_id
                                        && before.amount != after.amount
                                })
                        })
                    })
                });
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
        let delay_change = layout.startup_warm_transfer().is_some()
            && candidate.as_ref().is_ok_and(|c| {
                !c.gates_only() && !owners.as_ref().is_some_and(|o| o.matches_warm_placement(c))
            });
        let insert_change = cold_change || gain_change || delay_change;
        let mut deferred_inserts = false;
        // Some rejected inserts compile successfully and fail only when
        // resolved against the last delivery. Only the manual Send that
        // this revision actually switched off may close on that receipt.
        if cold_change
            && let Some(confirmed) = &owners
            && let Ok(closure) = document.live_mixer_send_closure(&layout, confirmed)
        {
            candidate = Ok(closure);
            deferred_inserts = true;
        }
        if block_open && layout.is_dynamic() {
            if owners.as_ref().and_then(|o| o.warm_placement()).is_some()
                && let Ok(proposal) = &candidate
                && !proposal.gates_only()
                && let [initial] = layout.initial().processors.as_slice()
            {
                let mut state = self.desired().map_err(delivery_failure)?;
                if state.owns_routing(epoch, &layout)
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
            if gate && !candidate.as_ref().is_ok_and(|c| c.send_closure()) {
                deferred_inserts = insert_change;
                candidate = self.compiled(document.live_mixer_routing_gates(&layout));
            }
        }
        let gates_only = candidate.as_ref().is_ok_and(|c| c.gates_only());
        // Undo has no proposed writer. Check the retiring receipt's clock
        // as well as any incoming lane against this exact session.
        let writers = [
            candidate
                .as_ref()
                .ok()
                .and_then(|c| c.inserted_gain_automation()),
            owners.as_ref().and_then(|o| o.inserted_gain_automation()),
        ];
        let automated = writers.iter().any(Option::is_some);
        let wrong_clock = writers
            .iter()
            .flatten()
            .any(|lane| lane.uses_project_beats() != shared);
        let manual_control_change = !gates_only
            && owners
                .as_ref()
                .zip(candidate.as_ref().ok())
                .is_some_and(|(old, next)| {
                    old.cold_manual_gains() != next.cold_manual_gains()
                        || old.cold_selectors() != next.cold_selectors()
                });
        // Classify the unrestricted switch on a detached copy. A blocked
        // unmute must still let a corrected attenuation through, but a mixed
        // close/open is indivisible. The host alone admits the actual write.
        let mut resolved = None;
        let mut ordered_publication = false;
        if layout.is_dynamic()
            && let (Some(owners), Ok(proposal)) = (owners, &candidate)
            && let Ok(RoutePreview {
                candidate: copy,
                owners: next,
            }) = preview_route(proposal.clone(), &owners)
        {
            ordered_publication = owners.retired_ordered_strip() != next.retired_ordered_strip();
            if cold_change && !deferred_inserts && !gates_only {
                let state = self.desired().map_err(delivery_failure)?;
                if let (Some(graph), Some(rack)) = (&state.audible_graph, &state.audible_rack) {
                    ordered_publication |= graph.sends != copy.graph().sends
                        || graph.chains != copy.graph().chains
                        || ordered_rows_changed(
                            rack,
                            copy.effect(),
                            owners.cold_placements(),
                            next.cold_placements(),
                        );
                }
            }
            resolved = Some((Arc::new(next), copy.graph().clone()));
        }
        if gate {
            let mut state = self.desired().map_err(delivery_failure)?;
            if !state.owns_routing(epoch, &layout) {
                return Ok(());
            }
            // An opening alone must not prevent correcting a declined
            // attenuation. A failed closure must hold later levels until
            // the host confirms the switch or its reversal.
            let proposed = if layout.is_dynamic() {
                resolved
                    .as_ref()
                    .filter(|_| gates_only)
                    .map(|(_, graph)| graph)
            } else {
                candidate.as_ref().ok().map(|c| c.graph())
            };
            let opening_only = proposed
                .zip(state.audible_graph.as_ref())
                .is_some_and(|(next, old)| !opens_gate(next, old));
            if !opening_only {
                state.pending_switch = Some(revision.max(state.pending_switch.unwrap_or_default()));
            }
        }
        self.delivery_check()?;
        // A fixed rack that cannot represent the edit has no engine
        // receipt to reconcile. Keep its correction with the Mixer.
        let refused_projection = !layout.is_dynamic() && !gate && candidate.is_err();
        let mut reader = false;
        let outcome = candidate
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))
            .and_then(|mut candidate| {
                // A newer document may already have been projected here.
                // Rebase only missing owners on the preceding receipt before
                // checking gate openings and recording cancellation amounts.
                let (confirmed_graph, mutes, transferred) = {
                    let state = self.desired().map_err(delivery_failure)?;
                    if let Some(rack) = &state.audible_rack {
                        deferred_definition = candidate.retain_unavailable_effects_against(
                            rack.processors.iter(),
                            state.gate_owners.as_deref(),
                        );
                    }
                    (
                        state.audible_graph.clone().ok_or(DeliveryError::Fenced)?,
                        state.confirmed_mutes.clone(),
                        state.return_transferred,
                    )
                };
                if automated
                    && !gates_only
                    && (resolved.is_none()
                        || wrong_clock
                        || candidate.inserted_gain_automation().is_some()
                            && !gain_paste
                            && !self
                                .desired()
                                .map_err(delivery_failure)?
                                .gate_owners
                                .as_ref()
                                .is_some_and(|old| old.matches_cold_inserts(&candidate)))
                {
                    return Err(DeliveryError::Rejected(
                        "The automated gain no longer matches the running Score.".into(),
                    ));
                }
                if dependency.as_ref().is_some_and(|s| s.shifted.is_some())
                    && (gates_only || deferred_inserts || deferred_definition || resolved.is_none())
                {
                    return Err(DeliveryError::Rejected(
                        "The dependent Mixer image was incomplete.".into(),
                    ));
                }
                if layout.is_dynamic() && !gates_only {
                    let state = self.desired().map_err(delivery_failure)?;
                    // Even after the last curve is released, a strict
                    // proposal must not carry a deferred fader into audio.
                    // Older work already ordered before that edit may land.
                    let lanes = &state.dynamic_lanes;
                    let levels = lanes.deferred_manual.is_some_and(|at| revision > at);
                    let topology = lanes.deferred_topology.is_some_and(|at| revision > at);
                    if (levels || topology)
                        && !resolved.as_ref().is_some_and(|(next, graph)| {
                            same_graph(graph, &confirmed_graph, layout.graph.strips.len())
                                && state
                                    .gate_owners
                                    .as_ref()
                                    .is_some_and(|old| same_manual_controls(old, next))
                        })
                    {
                        let detail = if levels {
                            "levels and Send settings"
                        } else {
                            "routing"
                        };
                        return Err(DeliveryError::Rejected(format!(
                            "Restore the confirmed Mixer {detail} before changing routes."
                        )));
                    }
                    let required = resolved
                        .as_ref()
                        .map_or(&[][..], |(next, _)| next.required_automation());
                    if !state.dynamic_lanes.matches_required(
                        required,
                        revision,
                        state.epoch,
                        state.shared_routes.is_some(),
                    ) || !required.is_empty()
                        && !state
                            .routing
                            .as_ref()
                            .is_some_and(|current| Arc::ptr_eq(current, &layout))
                        || !required.is_empty()
                            && !state.gate_owners.as_ref().is_some_and(|previous| {
                                resolved.as_ref().is_some_and(|(next, _)| {
                                    required
                                        .iter()
                                        .all(|t| next.retains_automation_site(previous, t))
                                })
                            })
                    {
                        return Err(DeliveryError::Rejected(
                            "The Mixer automation owner changed before publication.".into(),
                        ));
                    }
                }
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
                {
                    let mut state = self.desired().map_err(delivery_failure)?;
                    if !state.owns_routing(epoch, &layout) {
                        return Err(DeliveryError::Fenced);
                    }
                    reader = sample::request(&candidate, &state).is_some();
                    if reader {
                        // Cover both Undo while queued and Undo after capture starts.
                        // The host checks this same revision again after Prepare.
                        if state.sample_revision > revision {
                            desired.store(state.sample_revision, Ordering::Release);
                            return Err(DeliveryError::Fenced);
                        }
                        state.preparing_sample = Arc::downgrade(&desired);
                    }
                }
                publish(candidate, desired.clone())
                    .and_then(|receipt| confirmed(revision, receipt))
                    .map(|applied| (applied, graph, rack, mutes, transferred))
            });
        // A newer edit can supersede the document while this pass still
        // hears the receipt. A replacement pass must never inherit it.
        let mut state = self.desired().map_err(delivery_failure)?;
        if !state.owns_routing(epoch, &layout)
            && !matches!(outcome, Err(DeliveryError::Unresolved(_)))
        {
            return Ok(());
        }
        let outcome = outcome.and_then(|(applied, graph, rack, mutes, transferred)| {
            // Gate-only requests are resolved by the host against its
            // confirmed graph. Never install the placeholder as a receipt.
            if gates_only {
                return Ok(applied);
            }
            // A pure route can be a no-op. Changing a saved delay's lifetime
            // or site needs a matching processor publication, even when all
            // Sends, strip outputs and gates remain identical.
            if delay_change && applied.is_none_or(|receipt| receipt.retained_rack) {
                return Err(DeliveryError::Rejected(
                    "The saved delay stayed on its previously confirmed path.".into(),
                ));
            }
            // The host rejects unavailable ordered groups before publication.
            // A contradictory success cannot authorize even the Send handles.
            if manual_control_change
                && (resolved.is_none() || applied.is_none_or(|receipt| receipt.retained_rack))
            {
                return Err(delivery_failure(
                    "Could not confirm the committed Mixer gain.".into(),
                ));
            }
            if (ordered_publication || dependency.is_some())
                && applied
                    .is_none_or(|receipt| receipt.retained_rack || receipt.revision != revision)
            {
                return Err(delivery_failure(
                    "Could not confirm the complete Mixer routing and processor order.".into(),
                ));
            }
            // A mute under Solo can be a confirmed no-op on the wire.
            state.confirmed_mutes = mutes;
            state.return_transferred = transferred;
            if let Some(receipt) = applied {
                if receipt.retained_rack {
                    deferred_definition = true;
                } else if let Some(mut rack) = rack {
                    retain_installed(&mut rack, state.audible_rack.as_ref());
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
        drop(state);
        if !matches!(outcome, Err(DeliveryError::Unresolved(_))) {
            self.delivery_check()?;
        }
        if (saved_amount && (outcome.is_err() || gates_only))
            || (!shared && !gates_only && outcome.is_err() && !layout.graph.sends.is_empty())
        {
            let mut state = self.desired().map_err(delivery_failure)?;
            // Compare physical receipts on the ordered Score path. The
            // startup bank reserves each saved Send token across removal.
            let ordered_change = state
                .gate_owners
                .as_ref()
                .is_some_and(|old| old.supports_cold_placements())
                && state
                    .audible_graph
                    .as_ref()
                    .zip(resolved.as_ref())
                    .is_some_and(|(old, (_, next))| changed_saved_send(&layout.graph, old, next));
            if (saved_amount || ordered_change) && state.owns_routing(epoch, &layout) {
                state.dynamic_lanes.defer_manual(revision);
            }
        }
        // A rejected publication can be followed by the last lane's
        // handback before the next route proposal. Keep that refusal fenced.
        if layout.is_dynamic() && !gates_only && outcome.is_err() {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.owns_routing(epoch, &layout) && state.dynamic_lanes.has_writers() {
                state
                    .dynamic_lanes
                    .deferred_topology
                    .get_or_insert(revision);
            }
        }
        if (deferred_inserts || insert_change && outcome.is_err())
            && desired.load(Ordering::Acquire) == revision
        {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.owns_routing(epoch, &layout) {
                state.cold_delivery_refusal = Some(revision);
            }
        }
        if outcome.is_ok() {
            let mut state = self.desired().map_err(delivery_failure)?;
            // A successful no-op also confirms the switches on the
            // host's current graph. An old or retired receipt never does.
            if state.owns_routing(epoch, &layout)
                && state.pending_switch.is_none_or(|old| revision >= old)
            {
                if let Some(stage) = &dependency
                    && !deferred_definition
                    && !deferred_switch
                    && !deferred_inserts
                    && desired.load(Ordering::Acquire) == revision
                    && stage.ready(&state, &layout)
                    && let Some((owners, _)) = &resolved
                {
                    stage.record(revision, owners);
                }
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
                        state.confirm_inserts(revision);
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
            self.desired()
                .map_err(delivery_failure)?
                .wait_for_mixer(revision, message.clone());
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .mixer_waiting(message);
            return Ok(());
        }
        if held_knob && !gates_only && outcome.is_ok() {
            let message = "The committed gain waits until the effect is enabled.".to_owned();
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.owns_routing(epoch, &layout) && desired.load(Ordering::Acquire) == revision {
                state.wait_for_mixer(revision, message.clone());
                log.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .mixer_waiting(message);
            }
            return Ok(());
        }
        if shared && !matches!(outcome, Err(DeliveryError::Unresolved(_))) {
            let mut state = self.desired().map_err(delivery_failure)?;
            if !state.owns_routing(epoch, &layout) || desired.load(Ordering::Acquire) != revision {
                return Ok(());
            }
            if let Some(feedback) = &mut state.shared_routes
                && feedback.report(revision, gates_only, outcome.as_ref().err())
            {
                if outcome.is_ok() && !gates_only {
                    state.confirm_mixer(
                        revision,
                        &mut log.lock().unwrap_or_else(PoisonError::into_inner),
                    );
                }
                return Ok(());
            }
        }
        if refused_projection && let Err(DeliveryError::InvalidInput(reason)) = &outcome {
            let mut state = self.desired().map_err(delivery_failure)?;
            // A later deferred edit may have no route fence of its own.
            if state.owns_routing(epoch, &layout)
                && desired.load(Ordering::Acquire) == revision
                && revision >= state.waits
            {
                state.wait_for_mixer(revision, format!(
                    "Live mixer revision {revision} was not applied. {reason} The previous mix continues."
                ));
            }
            return Ok(());
        }
        // The saved reader deliberately cannot compile at startup. Retrying
        // Play with the same insert would not correct a declined admission.
        if reader
            && let Err(error) = &outcome
            && !matches!(error, DeliveryError::Unresolved(_))
        {
            let mut state = self.desired().map_err(delivery_failure)?;
            if state.owns_routing(epoch, &layout) && desired.load(Ordering::Acquire) == revision {
                state.wait_for_mixer(revision, sample::correction(error));
            }
            return Ok(());
        }
        self.report_mixer(revision, outcome, log, dependency.as_ref(), gates_only)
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
        self.report_mixer(revision, outcome, log, None, false)
            .map_err(|error| {
                format!("Unconfirmed live mixer revision {revision}. {error} Play again.")
            })
    }

    fn report_mixer(
        &self,
        revision: u32,
        outcome: Result<Option<MixerApplied>, DeliveryError>,
        log: &Log,
        stage: Option<&dependency::Stage>,
        gates_only: bool,
    ) -> Result<(), DeliveryError> {
        #[cfg(test)]
        if let Ok(Some(receipt)) = &outcome {
            log.lock().unwrap().record_mixer_adoption(
                receipt.revision,
                receipt.audible_revision,
                receipt.sample_frame,
            );
        }
        match (outcome, stage.and_then(|s| s.shifted)) {
            // The outer worker reports independent success after it
            // installs the confirmed controls, replacing the UI deferral.
            (Ok(_), _) if stage.is_some_and(|s| s.is_independent()) => {}
            (Ok(_), Some(operation)) => {
                // The delivery slot identifies an earlier, still blocked
                // gesture. Never label that authored revision as sounding.
                log.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .mixer_waiting(format!(
                        "{operation} applied. Other Mixer placements are still waiting."
                    ));
            }
            (Ok(receipt), None) => {
                let detail = receipt.map_or_else(
                    || "audio unchanged".to_string(),
                    |applied| {
                        format!(
                            "audible revision {} at frame {}",
                            applied.audible_revision, applied.sample_frame
                        )
                    },
                );
                // A gate-only receipt confirms protection of the old chain.
                // It says nothing about a waiting change to that chain.
                let mut state = self.desired().map_err(delivery_failure)?;
                let waits = state.waits;
                let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
                if !gates_only {
                    state.confirm_mixer(revision, &mut log);
                }
                if log.has_mixer_warning() {
                    return Ok(());
                }
                if revision > waits || !log.shown().is_some_and(|text| text.contains("next Play")) {
                    log.notice(format!("Live mixer revision {revision} · {detail}"));
                }
            }
            (Err(error @ DeliveryError::Unresolved(_)), _) => return Err(error),
            (Err(error), shifted) => {
                let operation = shifted
                    .map_or_else(|| format!("Live mixer revision {revision}"), str::to_owned);
                self.desired().map_err(delivery_failure)?.event = Some(format!(
                    "{operation} was not applied. {error} The previous mix continues. Play again to hear committed edits."
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod handover_test;
