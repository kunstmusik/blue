//! Qualified routing for the ordinary host's fixed and dynamic Mixer passes.
//! The route image follows blue-engine's MIT MixerRoutingProtocol contract.
use super::{EffectChain, EffectProposal, RevisionRequests, wire};
use crate::engine::{
    DeliveryError, DynamicControls, DynamicMixerControl, EngineError, EngineState,
    InsertedGainControl, ManualGainControl, MixerApplied, MixerRouteControlKind, RouteControl,
    RoutedMixerEdit, RoutingReply,
    session::{Peer, Request, TICK},
};
use blue_data::project::{
    DynamicMixerKind, LiveMixerCandidate, LiveMixerRouteSend, LiveMixerRouteStrip,
    LiveMixerRoutingGraph, LiveMixerRoutingOwners, LiveMixerRoutingStartup,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::Instant,
};

mod automated_gain;
pub(in crate::engine::session) use automated_gain::GainPair;
mod automation;
mod cold;
mod private_gain;
mod rows;
pub(super) mod sample;
mod transition;
use rows::Layout;

const VERSION: u8 = 1;
pub(super) const ROUTING: RevisionRequests = RevisionRequests {
    prepare: Request::RoutePrepare,
    publish: Request::RoutePublish,
    cancel: Request::RouteCancel,
    inspect: Request::RouteInspect,
};

fn malformed() -> EngineError {
    EngineError::Protocol("invalid or inconsistent live mixer routing")
}

fn bind_controls(owners: Option<&LiveMixerRoutingOwners>) -> DynamicControls {
    owners.map(|owners| {
        owners
            .controls()
            .iter()
            .cloned()
            .map(|target| DynamicMixerControl(Arc::new(target)))
            .collect()
    })
}

pub(in crate::engine) struct Startup {
    output_channels: u32,
    pub(in crate::engine) controls: DynamicControls,
    document: String,
    revision: u32,
    graph: LiveMixerRoutingGraph,
    owners: Option<Box<LiveMixerRoutingOwners>>,
    mutes: Vec<bool>,
    post_site: usize,
    // Legacy single-site racks use this origin. Indexed placements carry
    // their own physical sites, independent of the Master Post fallback.
    initial_site: usize,
    initial: LiveMixerCandidate,
    delay_layout: Option<(u32, u32)>,
}

// One or two numeric sources, one enabled Post Send into the sole
// Subchannel, and no other processor or Send at its Pre site. The graph
// describes only Sends. The processor token comes from the rack receipt.
fn saved_delay_site(
    graph: &LiveMixerRoutingGraph,
    owners: &LiveMixerRoutingOwners,
    site: usize,
) -> bool {
    let [send] = graph.sends.as_slice() else {
        return false;
    };
    let [target] = owners.controls() else {
        return false;
    };
    if !(3..=4).contains(&graph.strips.len()) || !graph.valid_fixed_layout() {
        return false;
    }
    let sub = graph.strips.len() - 2;
    site == 2 * sub
        && graph.strips[sub].role == 1
        && graph.strips[..sub].iter().all(|s| s.role == 0)
        && graph.strips[..=sub]
            .iter()
            .all(|s| usize::from(s.output) == sub + 1)
        && graph.chains[..site]
            .chunks_exact(2)
            .any(|tap| tap[1] == [send.token])
        && send.enabled
        && usize::from(send.destination) == sub
        && target.kind == DynamicMixerKind::Send
        && target.token == send.token
        && target.incarnation == send.incarnation
        && target.amount == send.amount
        && !target.owner.is_empty()
        && !target.parameter_id.is_empty()
}

/// Compare the admitted startup against an already validated, resolved graph.
/// The new Subchannel precedes Master in authored order but cannot take its
/// physical slot. Likewise a new Pre Send can precede the saved Post Send.
fn preserves_saved_delay(
    start: &LiveMixerRoutingGraph,
    next: &LiveMixerRoutingGraph,
    incarnation: u64,
) -> bool {
    let ([saved], Some((master, compiled)), Some((terminal, current))) = (
        start.sends.as_slice(),
        start.strips.split_last(),
        next.strips.split_last(),
    ) else {
        return false;
    };
    let same = |a: &LiveMixerRouteStrip, b: &LiveMixerRouteStrip| {
        a.slot == b.slot
            && (if a.role == 1 {
                incarnation
            } else {
                a.incarnation
            }) == b.incarnation
            && a.role == b.role
            && a.output == b.output
    };
    if !same(master, terminal)
        || next.ingress_epoch != start.ingress_epoch
        || next.strips.iter().any(|s| s.pan != 0.)
        || current.len() < compiled.len()
        || !compiled.iter().zip(current).all(|(a, b)| same(a, b))
    {
        return false;
    }
    let extra = match &current[compiled.len()..] {
        [] => None,
        [strip]
            if strip.role == 1
                && strip.output == master.slot
                && strip.incarnation > master.incarnation =>
        {
            Some(strip.slot)
        }
        _ => return false,
    };
    let Some(post) = start
        .chains
        .iter()
        .position(|row| row.as_slice() == [saved.token])
    else {
        return false;
    };
    if next.chains[post].first() != Some(&saved.token)
        || !next.sends.iter().any(|s| {
            s.token == saved.token
                && s.incarnation == saved.incarnation
                && (s.destination == saved.destination || s.destination == master.slot)
        })
    {
        return false;
    }
    // Dynamic layout validation already proved every Send occurs exactly once.
    next.sends.len() <= 2
        && next
            .sends
            .iter()
            .filter(|s| s.token != saved.token)
            .all(|s| {
                Some(s.destination) == extra
                    && s.incarnation > saved.incarnation
                    && compiled
                        .iter()
                        .filter(|strip| strip.role == 0)
                        .any(|source| {
                            let pre = usize::from(source.slot) * 2;
                            next.chains[pre].contains(&s.token)
                                || next.chains[pre + 1].contains(&s.token)
                        })
            })
}

impl Startup {
    pub(in crate::engine) fn new(
        document: &str,
        revision: u32,
        startup: &LiveMixerRoutingStartup,
    ) -> Result<Self, EngineError> {
        let owners = startup.dynamic_owners().map(Box::new);
        let graph = &startup.graph;
        let valid = if owners.is_some() {
            graph.valid_dynamic_layout()
        } else {
            graph.valid_fixed_layout()
        };
        let mut initial_site = startup.post_site;
        if let Some(owners) = owners.as_deref()
            && let Some((site, offset)) = owners.warm_placement()
        {
            let [processor] = startup.initial().processors.as_slice() else {
                return Err(EngineError::InvalidInput(
                    "Invalid retained Mixer processor.".into(),
                ));
            };
            let supported = if site == startup.post_site {
                graph.sends.is_empty()
                    && !graph.strips.iter().any(|strip| strip.role == 1)
                    && (processor.stateful.is_some() != processor.binding.is_some())
            } else {
                processor.stateful.is_some()
                    && processor.binding.is_none()
                    && !processor.key.is_empty()
                    && saved_delay_site(graph, owners, site)
            };
            if offset != 0
                || !processor.enabled
                || !supported
                || !startup
                    .initial()
                    .matches_delay_layout(startup.cold_delay_layout())
            {
                return Err(EngineError::InvalidInput(
                    "Invalid retained Mixer processor.".into(),
                ));
            }
            initial_site = site;
        }
        if cold::placements(owners.as_deref()).is_some_and(|positions| {
            owners
                .as_deref()
                .and_then(LiveMixerRoutingOwners::warm_placement)
                .is_some()
                || !cold::valid_order(positions, startup.initial())
        }) || !wire::document_id(document)
            || startup.initial().processors.len() > super::MAX_LIVE_MIXER_PROCESSORS
            || !startup
                .initial()
                .matches_processor_layout(startup.output_channels(), startup.cold_delay_layout())
            || startup.strip_mutes().len() != graph.strips.len()
            || startup.is_dynamic() != owners.is_some()
            // The wider startup bank binds every ordinal to a verified
            // enabled program. It has no dynamic placements or Sends.
            || (startup.output_channels() == 4
                && (owners.is_some()
                    || startup.initial().processors.iter().any(|p| !p.enabled)
                    || !graph.sends.is_empty()))
            || !valid
            || startup.post_site != graph.strips.len() * 2 - 1
        {
            return Err(EngineError::InvalidInput(
                "Invalid compiled mixer routing layout".into(),
            ));
        }
        Ok(Self {
            output_channels: startup.output_channels(),
            document: document.into(),
            revision,
            graph: graph.clone(),
            controls: bind_controls(owners.as_deref()),
            owners,
            mutes: startup.strip_mutes().to_vec(),
            post_site: startup.post_site,
            initial_site,
            initial: startup.initial().clone(),
            delay_layout: startup.cold_delay_layout(),
        })
    }

    #[cfg(all(test, unix))]
    pub(in crate::engine) fn fixture(graph: LiveMixerRoutingGraph) -> Self {
        assert!(graph.valid_fixed_layout());
        Self {
            output_channels: 2,
            document: "host-test".into(),
            revision: 1,
            mutes: vec![false; graph.strips.len()],
            post_site: graph.strips.len() * 2 - 1,
            initial_site: graph.strips.len() * 2 - 1,
            graph,
            owners: None,
            controls: None,
            initial: LiveMixerCandidate::default(),
            delay_layout: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Limits {
    entries: usize,
    strips: u16,
    sends: u16,
}

impl Limits {
    // Sparse graphs can exceed the negotiated bounds even with few owners.
    fn contains(self, strips: &[LiveMixerRouteStrip], sends: &[LiveMixerRouteSend]) -> bool {
        strips.iter().all(|strip| strip.slot < self.strips)
            && sends.iter().all(|send| {
                (wire::SEND_OFFSET..wire::SEND_OFFSET + self.sends).contains(&send.token)
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Refusal {
    None,
    Gates,
    Routes,
    RetainedRack,
    Cold,
}

pub(in crate::engine::session) struct Session {
    startup: Startup,
    limits: Limits,
    generation: u64,
    base: u64,
    request: u64,
    gain_pass: automated_gain::Pass,
    quantum: u32,
    rate: u32,
    last_applied: Option<wire::Applied>,
    completed_frame: u64,
    audible: LiveMixerRoutingGraph,
    // Only a receipt may retire this identity or authorize a fresh one.
    retired_strip: Option<LiveMixerRouteStrip>,
    refusal: Refusal,
    return_transferred: bool,
    effect: EffectChain,
    scoped_controls: bool,
    manual_gains: Vec<ManualGainControl>,
    inserted_gain: Option<InsertedGainControl>,
    // Only the serial worker knows the last acknowledged provisional amount.
    inserted_preview: Option<f64>,
    preview_ports: Vec<(u16, u16)>,
    capacity: RackCapacity,
    automation: automation::Lanes,
}

impl Session {
    pub(in crate::engine::session) fn has_shared_gain(&self) -> bool {
        self.inserted_gain
            .as_ref()
            .is_some_and(|handle| handle.lane().uses_project_beats())
    }

    pub(in crate::engine::session) fn document(&self) -> &str {
        &self.startup.document
    }

    /// Admission checked this epoch against RouteStatus. Every later
    /// graph keeps the same compiled instrument connections.
    pub(in crate::engine::session) fn ingress_epoch(&self) -> u64 {
        self.startup.graph.ingress_epoch
    }

    /// Shared transactions check completedRevision() (appliedMixer),
    /// distinct from the Orchestra's stable compiled ingress epoch.
    pub(in crate::engine::session) fn applied_revision(&self) -> u64 {
        self.base
    }
}

impl Peer<'_> {
    pub(in crate::engine::session) fn admit_routing(
        &mut self,
        startup: Startup,
        mut state: EngineState,
        route_automation: crate::engine::session::automation::RouteAutomation,
        deadline: Instant,
    ) -> Result<EngineState, EngineError> {
        let mut effect = EffectChain::startup(&startup.initial);
        effect.output_channels = startup.output_channels;
        // The indexed path has an ordinal for every authored insert, even
        // disabled ones. Only sounding owners appear in the native rows.
        let rows = cold::placements(startup.owners.as_deref())
            .map_or(Layout::Rack(startup.initial_site), Layout::Ordered)
            .materialize(&startup.graph, &effect.owners)
            .map_err(|_| malformed())?;
        loop {
            let observed = status(self.send(Request::RouteStatus, &[], deadline)?)?;
            if observed.epoch != startup.graph.ingress_epoch
                || observed.strips != startup.graph.strips
                || observed.sends != startup.graph.sends
                || observed.mixer.generation == 0
                || observed.mixer.audible != 0
            {
                return Err(malformed());
            }
            if let (true, Some(snapshot)) = (observed.mixer.ready, observed.mixer.snapshot) {
                if !observed.mixer.cold
                    || !snapshot.document.is_empty()
                    || snapshot.chains != rows
                    || f64::from(snapshot.rate) != state.sample_rate
                    || state.ksmps == 0
                    || !snapshot.frame.is_multiple_of(u64::from(state.ksmps))
                    || snapshot.cold.settled() != Some(0)
                {
                    return Err(malformed());
                }
                effect.delay_layout = startup
                    .delay_layout
                    .filter(|&clock| clock == (snapshot.rate, state.ksmps));
                if !startup
                    .initial
                    .matches_processor_layout(effect.output_channels, effect.delay_layout)
                {
                    return Err(malformed());
                }
                // The engine reports the start of its last completed block.
                // Even the first adoption must be later than this observation.
                let completed_frame = snapshot.frame;
                let scoped_controls = observed.mixer.scoped_controls;
                let (limits, generation, rate) =
                    (observed.limits, observed.mixer.generation, snapshot.rate);
                if startup
                    .owners
                    .as_deref()
                    .and_then(LiveMixerRoutingOwners::warm_placement)
                    .is_some()
                    && effect.delay_layout.is_none()
                {
                    return Err(malformed());
                }
                if let Some(owners) = startup.owners.as_ref()
                    && (self.shared_returns.is_some()
                        || self.observations.meter_request().is_some())
                {
                    // A newly installed Subchannel can grow PUB before the
                    // topology receipt. Never truncate its first frame.
                    self.meter_buffer
                        .resize(crate::engine::session::meters::STEREO_BUFFER, 0);
                    let returns = self.shared_returns.as_mut().unwrap_or(&mut self.meters);
                    returns.return_clock(rate, state.ksmps);
                    returns.compiled_returns(
                        startup
                            .graph
                            .strips
                            .iter()
                            .filter(|strip| strip.role == 1)
                            .map(|strip| (strip.slot, strip.incarnation)),
                    );
                    returns.bind_returns(owners.fresh_returns());
                }
                let route_automation = if startup.initial_site != startup.post_site {
                    crate::engine::session::automation::RouteAutomation::Unavailable
                } else {
                    route_automation
                };
                self.routing = Some(Session {
                    manual_gains: Vec::new(),
                    inserted_gain: None,
                    inserted_preview: None,
                    preview_ports: Vec::new(),
                    scoped_controls,
                    audible: startup.graph.clone(),
                    retired_strip: None,
                    refusal: Refusal::None,
                    return_transferred: false,
                    startup,
                    limits,
                    generation,
                    base: 0,
                    request: 0,
                    gain_pass: automated_gain::Pass::new(&state),
                    quantum: state.ksmps,
                    rate,
                    last_applied: None,
                    completed_frame,
                    capacity: RackCapacity::default(),
                    automation: automation::Lanes::new(route_automation),
                    effect,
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

    pub(in crate::engine::session) fn publish_routing(
        &mut self,
        revision: u32,
        edit: RoutedMixerEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<RoutingReply, DeliveryError> {
        if matches!(&edit, RoutedMixerEdit::Qualified(candidate, _) if candidate.dynamic_routes_resolved())
        {
            return Err(DeliveryError::InvalidInput(
                "Mixer routing candidate has already been resolved.".into(),
            ));
        }
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let rack_change = session.changes_retained_rack(&edit);
        let cold_update = cold::placements(session.startup.owners.as_deref()).is_some()
            && matches!(&edit, RoutedMixerEdit::Qualified(candidate, _) if !candidate.gates_only());
        let result = session
            .publish(self, revision, edit, desired, deadline)
            .map(|applied| {
                session.inserted_gain = session
                    .startup
                    .owners
                    .as_deref()
                    .and_then(LiveMixerRoutingOwners::inserted_gain_automation)
                    .map(|lane| InsertedGainControl(Arc::new(lane.clone())));
                (
                    applied,
                    session.startup.controls.clone(),
                    session.manual_gains.clone(),
                    session.inserted_gain.clone(),
                )
            });
        // Consume a definitive refusal even before a wire request. Undoing
        // just a concurrent edit must not retry a switch, removal or restore.
        // The caller checked the binding before enqueueing this proposal.
        if (rack_change || cold_update)
            && revision > session.startup.revision
            && desired.load(Ordering::Acquire) == revision
            && matches!(
                result,
                Err(DeliveryError::Rejected(_)
                    | DeliveryError::Unsupported
                    | DeliveryError::InvalidInput(_))
            )
        {
            session.refusal = if rack_change {
                Refusal::RetainedRack
            } else {
                Refusal::Cold
            };
            session.startup.revision = revision;
        }
        self.routing = Some(session);
        result
    }

    pub(in crate::engine::session) fn write_mixer_routing_control(
        &mut self,
        control: RouteControl,
        value: f64,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let result = session.write_control(self, control, value, deadline);
        self.routing = Some(session);
        result
    }
}

// Only the ordered path can provide the two receipts for a cutoff change.
// Reusing a token still requires strict processor equality.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Replacement {
    Ordinary,
    PrivateGain,
    FilterCutoff,
}

impl Replacement {
    fn classify(
        owners: Option<(&LiveMixerRoutingOwners, &LiveMixerRoutingOwners)>,
        chain: &EffectChain,
        rack: Option<&LiveMixerCandidate>,
    ) -> Self {
        let Some(((current, next), rack)) = owners.zip(rack) else {
            return Self::Ordinary;
        };
        if current.same_private_gain_site(next) {
            Self::PrivateGain
        } else if current.confirms_filter_change(
            next,
            chain.owners.iter().map(|owner| &owner.processor),
            rack,
        ) {
            Self::FilterCutoff
        } else {
            Self::Ordinary
        }
    }
}

// A final capacity refusal concerns one rack in one pass. Remember that
// image only long enough to let an independent route or gate through.
// Never infer refusal from a timeout, a cancelled request or a stale reply.
#[derive(Default)]
pub(super) struct RackCapacity(Option<(u32, LiveMixerCandidate)>);

impl RackCapacity {
    pub(super) fn prepare(
        &mut self,
        chain: &EffectChain,
        rack: Option<&LiveMixerCandidate>,
        replacement: Replacement,
        route_changed: bool,
        revision: u32,
    ) -> Result<(EffectProposal, bool), DeliveryError> {
        if let Some((refused, previous)) = &self.0 {
            // A retry must not turn the same refused edit into a partial publish.
            if revision <= *refused {
                return Err(DeliveryError::InvalidInput(
                    "Stale project routing revision".into(),
                ));
            }
            if route_changed && rack == Some(previous) {
                return Ok((chain.propose_routed(None)?, true));
            }
            if rack.is_some() && rack != Some(previous) {
                self.0 = None;
            }
        }
        let proposal = match rack {
            Some(rack) => chain.propose_definition(rack.clone(), replacement),
            None => chain.propose_routed(None),
        };
        match proposal {
            Ok(proposal) => Ok((proposal, false)),
            // A logical limit or an oversized installation batch is final
            // for this proposal. Malformed input stays rejected.
            Err(error @ DeliveryError::Rejected(_)) => {
                self.0 = rack.cloned().map(|rack| (revision, rack));
                Err(error)
            }
            Err(error) => Err(error),
        }
    }
}

// The model checks the authored owner and attachment. Independently
// constrain the physical change against the last acknowledged wire image.
fn closed_send(current: &LiveMixerRoutingGraph, next: &LiveMixerRoutingGraph) -> Option<u16> {
    if current.ingress_epoch != next.ingress_epoch
        || current.strips != next.strips
        || current.chains != next.chains
        || current.sends.len() != next.sends.len()
    {
        return None;
    }
    let mut changed = current
        .sends
        .iter()
        .zip(&next.sends)
        .filter(|(a, b)| a != b);
    let (before, after) = changed.next()?;
    let closed = LiveMixerRouteSend {
        enabled: false,
        gate: 0.,
        ..*before
    };
    (before.enabled && *after == closed && changed.next().is_none()).then_some(before.token)
}

impl Session {
    fn changes_retained_rack(&self, edit: &RoutedMixerEdit) -> bool {
        let Some(owners) = self.startup.owners.as_deref() else {
            return false;
        };
        match edit {
            RoutedMixerEdit::Qualified(candidate, _) => {
                if (owners.warm_placement().is_none() && owners.saved_delay_present().is_none())
                    || !candidate.is_dynamic()
                    || candidate.gates_only()
                    || candidate.retain_effect()
                {
                    return false;
                }
                let processors = &candidate.effect().processors;
                (owners.saved_delay_restored() && !owners.matches_warm_placement(candidate))
                    || owners
                        .saved_delay_present()
                        .is_some_and(|present| present == processors.is_empty())
                    || self.effect.owners.iter().any(|owner| {
                        owner.slot == 0
                            && processors.iter().any(|next| {
                                owner.processor.matches_owner(next)
                                    && owner.processor.enabled != next.enabled
                            })
                    })
            }
            #[cfg(all(test, unix))]
            RoutedMixerEdit::Fixture { .. } => false,
        }
    }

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
        // Allocation is speculative. A failed or fenced transaction must
        // leave the worker's last confirmed owners intact.
        let mut next_owners = None;
        let mut gates_only = false;
        let mut send_closure = false;
        let mut ordered_change = None;
        let private;
        let recording;
        let (mut graph, rack, mutes, transferred) = match edit {
            RoutedMixerEdit::Qualified(mut candidate, sample) => {
                recording = sample;
                candidate.retain_unavailable_effects_against(
                    self.effect.owners.iter().map(|owner| &owner.processor),
                    self.startup.owners.as_deref(),
                );
                private = candidate.cold_private_gain_owner().is_some();
                if candidate.is_dynamic() != self.startup.owners.is_some() {
                    return Err(DeliveryError::Unsupported);
                }
                if let Some(owners) = &self.startup.owners {
                    gates_only = candidate.gates_only();
                    send_closure = candidate.send_closure();
                    if gates_only
                        && (self.refusal != Refusal::None
                            || !self
                                .automation
                                .installed(&self.startup.graph, &peer.automations))
                    {
                        candidate.restrict_gate_openings();
                    }
                    let proposed = candidate
                        .resolve_dynamic(
                            owners,
                            usize::from(self.limits.strips),
                            usize::from(self.limits.sends),
                        )
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                    // Only a full rack attests scoped values. Gate projections
                    // must retain exactly all acknowledged bindings and scalars.
                    if proposed.cold_manual_processors()
                        != if gates_only {
                            owners.cold_manual_processors()
                        } else {
                            candidate.cold_manual_processors()
                        }
                        || proposed.cold_selectors()
                            != if gates_only {
                                owners.cold_selectors()
                            } else {
                                candidate.cold_selectors()
                            }
                        || (peer.clips.is_some()
                            && (!proposed.cold_selectors().is_empty()
                                || !owners.cold_selectors().is_empty()))
                    {
                        return Err(DeliveryError::Unsupported);
                    }
                    let retired = owners.retired_ordered_strip();
                    let retiring = proposed.retired_ordered_strip();
                    if retired != retiring {
                        if gates_only
                            || private
                            || self.refusal != Refusal::None
                            || !proposed.matches_cold_inserts(&candidate)
                            || !proposed.required_automation().is_empty()
                        {
                            return Err(DeliveryError::Unsupported);
                        }
                        ordered_change = Some(match (retired, retiring) {
                            (None, Some(strip)) => transition::Ordered::Remove(strip),
                            (Some(strip), None) => transition::Ordered::Restore(strip),
                            _ => return Err(DeliveryError::Unsupported),
                        });
                    }
                    // Gates reuse the confirmed graph. Its requirement list
                    // can predate later assignments or releases. Only a full
                    // proposal attests the current set of automated sites.
                    if gates_only {
                        self.automation.require_retained(proposed.controls())?;
                    } else {
                        let required = proposed.required_automation();
                        self.automation.require_matching(
                            required,
                            &self.startup.graph,
                            &peer.automations,
                        )?;
                        if required
                            .iter()
                            .any(|target| !proposed.retains_automation_site(owners, target))
                        {
                            return Err(DeliveryError::Rejected(
                                "Release Mixer automation before moving its routing site.".into(),
                            ));
                        }
                    }
                    next_owners = Some(Box::new(proposed));
                } else {
                    candidate
                        .resolve_confirmed_routes(
                            &self.audible,
                            &self.startup.mutes,
                            self.return_transferred,
                        )
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                }
                (
                    candidate.graph().clone(),
                    (!candidate.retain_effect()).then(|| candidate.effect().clone()),
                    candidate.strip_mutes().to_vec(),
                    candidate.transferred_after_receipt(self.return_transferred),
                )
            }
            #[cfg(all(test, unix))]
            RoutedMixerEdit::Fixture { graph, effect } => {
                private = false;
                recording = None;
                (graph, effect, self.startup.mutes.clone(), false)
            }
        };
        let valid = if next_owners.is_some() {
            graph.valid_dynamic_layout()
                && graph.ingress_epoch == self.startup.graph.ingress_epoch
                && self.limits.contains(&graph.strips, &graph.sends)
                && mutes.len() == graph.strips.len()
        } else {
            self.startup.owners.is_none() && graph.valid_fixed_layout() && self.accepts(&graph)
        };
        if !valid {
            return Err(DeliveryError::Unsupported);
        }
        if desired.load(Ordering::Acquire) != revision {
            return Err(DeliveryError::Fenced);
        }
        let confirmed = self
            .startup
            .owners
            .as_deref()
            .and_then(LiveMixerRoutingOwners::warm_placement);
        let placement = next_owners
            .as_deref()
            .and_then(LiveMixerRoutingOwners::warm_placement);
        let saved_delay = self.startup.initial_site != self.startup.post_site;
        let strip_change = placement.is_some() != confirmed.is_some();
        if (strip_change && !saved_delay) || (gates_only && placement != confirmed) {
            return Err(DeliveryError::Unsupported);
        }
        let master = Some((self.startup.post_site, 0));
        let mut retirement = None;
        if saved_delay {
            let saved = Some((self.startup.initial_site, 0));
            let old = DelayOwner::confirmed(self.startup.owners.as_deref())?;
            let new = DelayOwner::confirmed(next_owners.as_deref())?;
            let valid_site = |site: Option<(usize, usize)>, owner| {
                site == saved || site == master || (site.is_none() && owner == DelayOwner::Absent)
            };
            if !valid_site(confirmed, old) || !valid_site(placement, new) {
                return Err(DeliveryError::Unsupported);
            }
            if old != DelayOwner::Original || new != DelayOwner::Original {
                if ((confirmed == master || placement == master)
                    && (old != DelayOwner::Restored || new != DelayOwner::Restored))
                    || !old.permits(new)
                    || !old.matches(&self.effect.owners, &self.startup.initial)
                    || (strip_change && old == new)
                    || (old != new && (gates_only || self.refusal != Refusal::None))
                    || (!gates_only
                        && !rack
                            .as_ref()
                            .is_some_and(|rack| new.accepts(rack, &self.startup.initial)))
                {
                    return Err(DeliveryError::Unsupported);
                }
                retirement = Some((old, new));
            }
            if !strip_change && confirmed.is_some() {
                let sub = self
                    .audible
                    .strips
                    .iter()
                    .find(|strip| usize::from(strip.slot) * 2 == self.startup.initial_site)
                    .ok_or(DeliveryError::Unsupported)?;
                if !preserves_saved_delay(&self.startup.graph, &graph, sub.incarnation) {
                    return Err(DeliveryError::Unsupported);
                }
                // Only an original processor at home may have a parallel path
                // or retarget. Otherwise preserve the admitted Send destination.
                if (placement == master || confirmed == master || retirement.is_some())
                    && (graph.strips.len() != self.startup.graph.strips.len()
                        || !matches!((self.startup.graph.sends.as_slice(), graph.sends.as_slice()),
                            ([before], [after]) if after.enabled && before.destination == after.destination))
                {
                    return Err(DeliveryError::Unsupported);
                }
            }
        }
        // An ordinary Master Post rack can otherwise change in place. A
        // saved Subchannel delay stays pinned to its original token even
        // while it occupies the Master Post site.
        let post_site = self.startup.post_site;
        let away = |position: (usize, usize)| position.0 != post_site;
        let transfer = retirement.is_none()
            && (saved_delay || placement.is_some_and(away) || confirmed.is_some_and(away));
        if transfer {
            if !installed_warm(&self.effect, &self.startup.initial) {
                return Err(DeliveryError::Rejected(
                    "Only the original sounding processor can move. Restore the Master Post rack or replay.".into(),
                ));
            }
            // Never let retention of an unavailable replacement authorize
            // moving the old processor. Only gate projections omit the rack.
            match (gates_only, &rack) {
                (true, None) => {}
                (false, Some(candidate))
                    if matches!(candidate.processors.as_slice(), [next]
                        if next.matches_owner(&self.startup.initial.processors[0])
                            && (placement == confirmed || (next.enabled && self.effect.owners[0].processor.enabled))) =>
                    {}
                _ => return Err(DeliveryError::Unsupported),
            }
        }
        let mut retired_strip = self.retired_strip;
        if next_owners.is_some() {
            // Compiled faders retain their Csound channels. Only the new
            // Subchannels read graph levels. Do not issue a receipt for a stock
            // fader change or treat it as authorization to retry a refusal.
            for strip in &mut graph.strips {
                if let Some(compiled) = self.startup.graph.strips.get(usize::from(strip.slot)) {
                    strip.level_db = compiled.level_db;
                }
            }
            if strip_change {
                let current = (&self.audible, self.startup.mutes.as_slice());
                let next = (&graph, mutes.as_slice());
                let site = self.startup.initial_site;
                if placement.is_none() {
                    retired_strip = Some(transition::retiring_strip(site, current, next)?);
                } else {
                    let restored = transition::retiring_strip(site, next, current)?;
                    if !retired_strip
                        .take()
                        .is_some_and(|old| transition::restores(old, restored))
                    {
                        return Err(DeliveryError::Unsupported);
                    }
                }
            } else if saved_delay && placement.is_none() {
                if self.retired_strip.is_none() || !transition::same_routes(&self.audible, &graph) {
                    return Err(DeliveryError::Unsupported);
                }
            } else if saved_delay
                && (placement != confirmed || retirement.is_some_and(|(old, new)| old != new))
                && (graph != self.audible || mutes != self.startup.mutes)
            {
                return Err(DeliveryError::Unsupported);
            }
            if self.refusal != Refusal::None
                && !gates_only
                && (graph != self.audible || placement != confirmed)
            {
                return Err(DeliveryError::Rejected(
                    "Restore the last confirmed Mixer routes or restart playback before applying more route changes.".into(),
                ));
            }
        }
        let previous = cold::placements(self.startup.owners.as_deref());
        let proposed = cold::placements(next_owners.as_deref());
        if send_closure {
            if !gates_only || previous.is_none() || rack.is_some() || mutes != self.startup.mutes {
                return Err(DeliveryError::Unsupported);
            }
            let token = closed_send(&self.audible, &graph).ok_or(DeliveryError::Unsupported)?;
            if let Err(error) = self.automation.require_manual_send(token) {
                // Releasing the writer later must not replay this closure.
                // Preserve any earlier refusal and all acknowledged owners.
                if desired.load(Ordering::Acquire) == revision {
                    self.startup.revision = revision;
                }
                return Err(error);
            }
        }
        if previous.is_some() != proposed.is_some() || (gates_only && previous != proposed) {
            return Err(DeliveryError::Unsupported);
        }
        if let Some(change) = ordered_change {
            let (old, new) = previous.zip(proposed).ok_or(DeliveryError::Unsupported)?;
            change.validate(
                &self.startup.graph,
                (&self.audible, &self.startup.mutes, old),
                (&graph, &mutes, new),
                &self.effect,
                rack.as_ref().ok_or(DeliveryError::Unsupported)?,
            )?;
            let rows = Layout::Ordered(old).materialize(&self.audible, &self.effect.owners)?;
            self.check_transition(peer, rows, true, deadline)?;
            if desired.load(Ordering::Acquire) != revision {
                return Err(DeliveryError::Fenced);
            }
        }
        let replacement = Replacement::classify(
            self.startup.owners.as_deref().zip(next_owners.as_deref()),
            &self.effect,
            rack.as_ref(),
        );
        let manual = !gates_only
            && [self.startup.owners.as_deref(), next_owners.as_deref()]
                .into_iter()
                .flatten()
                .any(|o| !o.cold_manual_processors().is_empty());
        let automated = [self.startup.owners.as_deref(), next_owners.as_deref()]
            .into_iter()
            .flatten()
            .any(|o| o.inserted_gain_automation().is_some());
        let cancellation = peer.cancellation;
        let check_reader = || {
            if desired.load(Ordering::Acquire) != revision {
                return Err(EngineError::Cancelled);
            }
            cancellation.check()
        };
        // Refuse a missing grant without treating the unchanged dry rack as
        // an unsuccessful switch. Never relax an earlier rack refusal.
        if recording.is_none()
            && self.effect.owners.is_empty()
            && !gates_only
            && rack.as_ref().is_some_and(
                |r| matches!(&r.processors[..], [reader] if reader.sample_request().is_some()),
            )
        {
            self.startup.revision = revision;
            return Err(DeliveryError::InvalidInput(
                "A live Mixer sample requires an authorized, prepared recording.".into(),
            ));
        }
        let mut change = automated_gain::Change::Keep;
        let (mut effect, retained_rack) = if let Some(sample) = &recording {
            if automated
                || private
                || manual
                || gates_only
                || self.refusal != Refusal::None
                || ordered_change.is_some()
                || graph != self.audible
                || mutes != self.startup.mutes
                || !self.scoped_controls
                || peer.clips.is_some()
                || !self.startup.initial.processors.is_empty()
            {
                return Err(DeliveryError::Unsupported);
            }
            let proposal = sample::prepare(
                &self.effect,
                rack.as_ref().ok_or(DeliveryError::Unsupported)?,
                proposed.ok_or(DeliveryError::Unsupported)?,
                &graph,
                sample,
                |capture| {
                    peer.private
                        .stage_mixer_sample(capture, deadline, check_reader)
                },
            );
            if check_reader().is_err() {
                return Err(DeliveryError::Fenced);
            }
            if matches!(proposal, Err(DeliveryError::InvalidInput(_))) {
                // No native request or reservation. Consume this revision,
                // allowing an explicit correction against the same dry rack.
                self.startup.revision = revision;
            }
            (proposal?, false)
        } else if automated {
            if manual
                || private
                || !self.scoped_controls
                || !peer.inserted_gain_automation
                || !self.startup.initial.processors.is_empty()
                || peer.clips.as_ref().is_some_and(|clips| {
                    self.gain_pass.id.is_none() || !clips.supports_gain(self.rate, self.quantum)
                })
            {
                return Err(DeliveryError::Unsupported);
            }
            let (proposal, action) = automated_gain::propose(
                &self.effect,
                rack.as_ref(),
                (&self.audible, &graph),
                self.startup
                    .owners
                    .as_deref()
                    .ok_or(DeliveryError::Unsupported)?,
                next_owners.as_deref().ok_or(DeliveryError::Unsupported)?,
                peer,
            )?;
            change = action;
            (proposal, false)
        } else if manual {
            if private || !self.scoped_controls || !self.startup.initial.processors.is_empty() {
                return Err(DeliveryError::Unsupported);
            }
            (
                private_gain::manual(
                    &self.effect,
                    rack.as_ref().ok_or(DeliveryError::Unsupported)?,
                    (&self.audible, &graph),
                    self.startup
                        .owners
                        .as_deref()
                        .ok_or(DeliveryError::Unsupported)?,
                    next_owners.as_deref().ok_or(DeliveryError::Unsupported)?,
                )?,
                false,
            )
        } else if private {
            if !self.scoped_controls {
                return Err(DeliveryError::Unsupported);
            }
            (
                private_gain::propose(
                    &self.effect,
                    rack.as_ref().ok_or(DeliveryError::Unsupported)?,
                    replacement == Replacement::PrivateGain,
                )?,
                false,
            )
        } else {
            self.capacity.prepare(
                &self.effect,
                rack.as_ref(),
                replacement,
                graph != self.audible || placement != confirmed || mutes != self.startup.mutes,
                revision,
            )?
        };
        let mut moved = false;
        let previous = cold::placements(self.startup.owners.as_deref());
        if let Some((old, new)) = previous.zip(proposed) {
            if retained_rack
                || (!gates_only && rack.is_none())
                || (!gates_only
                    && self.refusal != Refusal::None
                    && (old != new || !self.effect.unchanged(&effect)))
            {
                return Err(DeliveryError::Rejected(
                    "Restore the confirmed Mixer inserts before applying further changes.".into(),
                ));
            }
            // Manual bindings are validated by private_gain::manual. A move
            // across a Send can change only the placement, leaving both
            // the processor list and the Send-only graph unchanged.
            moved = if manual || automated {
                cold::sounding_order_changed(old, new, &effect)
            } else {
                cold::validate_movement(
                    &graph,
                    old,
                    new,
                    replacement,
                    rack.as_ref(),
                    &self.effect,
                    &effect,
                )?
            };
        }
        if let Some((_, next)) = retirement
            && (retained_rack || !next.matches(&effect.next, &self.startup.initial))
        {
            return Err(DeliveryError::Unsupported);
        }
        if transfer && (retained_rack || !warm_token(&effect.tokens)) {
            return Err(DeliveryError::Unsupported);
        }
        if retirement == Some((DelayOwner::Restored, DelayOwner::Restored)) {
            // Moving an installed delay must be a pure reorder, never a
            // second installation or a transfer of the retired warm slot.
            if !self.effect.unchanged(&effect) || !effect.definitions.is_empty() {
                return Err(DeliveryError::Unsupported);
            }
        } else if saved_delay && placement == master && effect.tokens.as_slice() != [0] {
            return Err(DeliveryError::Unsupported);
        }
        if strip_change
            || (retirement == Some((DelayOwner::Restored, DelayOwner::Restored))
                && placement != confirmed)
        {
            let rows =
                Layout::dedicated(confirmed)?.materialize(&self.audible, &self.effect.owners)?;
            self.check_transition(peer, rows, strip_change, deadline)?;
            if desired.load(Ordering::Acquire) != revision {
                return Err(DeliveryError::Fenced);
            }
        }
        // Only a full restoration to the confirmed rack can clear a refused
        // switch or presence change. A gate-only receipt is not proof.
        let warm_switch = confirmed.is_some()
            && self.effect.owners.iter().any(|owner| {
                owner.slot == 0
                    && effect.next.iter().any(|next| {
                        next.slot == 0 && owner.processor.enabled != next.processor.enabled
                    })
            });
        let presence_change = retirement.is_some_and(|(old, new)| old != new);
        if !gates_only
            && ((self.refusal == Refusal::RetainedRack
                && (rack.is_none() || retained_rack || !self.effect.unchanged(&effect)))
                || (warm_switch && self.refusal != Refusal::None))
        {
            return Err(DeliveryError::Rejected(
                "Restore the confirmed processor switch and routes before applying further edits."
                    .into(),
            ));
        }
        if transfer && warm_switch && graph != self.audible {
            return Err(DeliveryError::Rejected(
                "Apply the processor switch separately from routing changes.".into(),
            ));
        }
        if graph.sends.len() + effect.tokens.len() > self.limits.entries {
            return Err(DeliveryError::InvalidInput(
                "Mixer chain entry capacity exceeded.".into(),
            ));
        }
        if next_owners.is_some()
            && !strip_change
            && ordered_change.is_none()
            && graph.strips.len() < self.audible.strips.len()
            && !self.effect.unchanged(&effect)
        {
            return Err(DeliveryError::Rejected(
                "Subchannel removal requires the confirmed Master chain.".into(),
            ));
        }
        let layout = if let Some(positions) = proposed {
            Layout::Ordered(positions)
        } else if retirement.is_some() {
            Layout::dedicated(placement)?
        } else if let Some((site, offset)) = placement.filter(|&position| away(position)) {
            Layout::Warm(site, offset)
        } else {
            Layout::Rack(self.startup.post_site)
        };
        let rows = layout.materialize(&graph, &effect.next)?;
        // Compiled strip levels use ordinary channel writes. New Subchannels
        // take their level from the graph, so compare the entire image.
        let unchanged = if next_owners.is_some() {
            graph == self.audible && placement == confirmed && !moved
        } else {
            graph
                .strips
                .iter()
                .zip(&self.audible.strips)
                .all(|(next, current)| next.output == current.output && next.gate == current.gate)
                && graph.chains == self.audible.chains
                && graph.sends == self.audible.sends
        };
        // A gate receipt also changes the gain handle. Settle the old
        // gesture only once a validated, current edit can replace it.
        if self.inserted_preview.is_some() {
            if desired.load(Ordering::Acquire) != revision {
                return Err(DeliveryError::Fenced);
            }
            self.restore_inserted_gain(peer, deadline)?;
        }
        if unchanged && self.effect.unchanged(&effect) {
            // A Solo can mask an authored mute without changing any wire gate.
            // Identical dynamic slots and incarnations are already confirmed.
            // Keep their updated removal guards even without a native write.
            // A gate-only candidate deliberately reuses installed routing.
            // It can prove a switch restoration, never a route restoration.
            if !gates_only
                || (self.refusal == Refusal::Gates
                    && self
                        .startup
                        .owners
                        .as_ref()
                        .zip(next_owners.as_ref())
                        .is_some_and(|(current, next)| current.same_switches(next)))
            {
                self.refusal = Refusal::None;
            }
            self.startup.owners = next_owners;
            self.startup.mutes = mutes;
            self.return_transferred = transferred;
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
        // Keep the published graph Send-only for gate reconciliation.
        // Both wire encoding and uncertain receipt recovery must see the
        // same physical row including the retained token.
        let candidate = encode(&fence, &graph, &rows, &effect)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        private_gain::restore_preview(&mut effect, &self.manual_gains, &self.preview_ports);
        let batch = effect.batch()?;
        self.request = request;
        self.startup.revision = revision;
        self.effect.reserve(&effect);
        // A private curve is inert until its fresh logical token is adopted.
        // Keep the alias spent even if the store or the graph declines it.
        self.gain_pass.floor = self.gain_pass.floor.max(self.completed_frame);
        if let Err(error) = change.stage(&mut self.gain_pass, peer, deadline) {
            self.refusal = Refusal::Cold;
            return Err(error);
        }
        if matches!(change, automated_gain::Change::Install(_))
            && desired.load(Ordering::Acquire) != revision
        {
            change.settle(&mut self.gain_pass, peer, false, deadline)?;
            self.refusal = Refusal::Cold;
            return Err(DeliveryError::Fenced);
        }
        let mut sample_error = None;
        let receipt = peer
            .mixer_transaction(
                ROUTING,
                &candidate,
                batch,
                |confirm_by| {
                    // Leave the second half of the transaction budget to
                    // prove cancellation even if the final file check stalls.
                    if let Some(sample) = &recording {
                        sample_error = sample.verify_until(confirm_by, check_reader).err();
                        sample_error.is_none()
                    } else {
                        desired.load(Ordering::Acquire) == revision
                    }
                },
                &fence,
                deadline,
            )
            .map_err(DeliveryError::Unresolved)?;
        // Publication was withheld. Even an apparent adoption cannot
        // authorize a reader after the final verification failed.
        if sample_error.is_some()
            && (receipt.outcome != wire::Outcome::Cancelled || receipt.audible != self.base)
        {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        let (applied, observed_frame) = match receipt.outcome {
            wire::Outcome::Applied => (receipt.applied, receipt.applied.frame),
            wire::Outcome::Unknown | wire::Outcome::Stale => {
                // A missing retained receipt only proves adoption if the
                // native snapshot names this exact request and graph.
                let observed = peer
                    .send(Request::RouteStatus, &[], deadline)
                    .and_then(status)
                    .map_err(DeliveryError::Unresolved)?;
                if observed.limits != self.limits {
                    return Err(DeliveryError::Unresolved(malformed()));
                }
                let cold =
                    transition::cold_count(&effect.next, self.startup.initial.processors.len());
                exact_snapshot(
                    observed,
                    &fence,
                    &graph,
                    self.rate,
                    self.quantum,
                    &rows,
                    if automated
                        || recording.is_some()
                        || next_owners
                            .as_deref()
                            .is_some_and(|owners| !owners.cold_selectors().is_empty())
                    {
                        ColdEvidence::ScopedGain(cold)
                    } else if ordered_change.is_some() {
                        ColdEvidence::Settled(cold)
                    } else {
                        ColdEvidence::MayDrain(cold)
                    },
                )
                .ok_or(DeliveryError::Unresolved(malformed()))?
            }
            _ if receipt.audible != self.base => {
                return Err(DeliveryError::Unresolved(malformed()));
            }
            wire::Outcome::Cancelled => {
                change.settle(&mut self.gain_pass, peer, false, deadline)?;
                if let Some(error) = sample_error {
                    if check_reader().is_err() {
                        return Err(DeliveryError::Fenced);
                    }
                    // The engine confirmed this exact request did not adopt.
                    // Preserve dry ownership and permit a fresh correction.
                    return Err(DeliveryError::Rejected(error.to_string()));
                }
                if proposed.is_some() && !gates_only {
                    self.refusal = Refusal::Cold;
                } else if warm_switch || presence_change {
                    self.refusal = Refusal::RetainedRack;
                }
                return Err(DeliveryError::Fenced);
            }
            wire::Outcome::Unsupported | wire::Outcome::Failed | wire::Outcome::Capacity => {
                change.settle(&mut self.gain_pass, peer, false, deadline)?;
                if matches!(receipt.outcome, wire::Outcome::Capacity)
                    && !effect.definitions.is_empty()
                {
                    self.capacity.0 = rack.map(|rack| (revision, rack));
                }
                if self.refusal == Refusal::Cold || (proposed.is_some() && !gates_only) {
                    self.refusal = Refusal::Cold;
                } else if warm_switch || presence_change || self.refusal == Refusal::RetainedRack {
                    self.refusal = Refusal::RetainedRack;
                } else if next_owners.is_some() && (graph != self.audible || placement != confirmed)
                {
                    // A later edit may still contain the entire declined
                    // opening. Wait for a confirmed return to the safe graph.
                    self.refusal = if gates_only && self.refusal != Refusal::Routes {
                        Refusal::Gates
                    } else {
                        Refusal::Routes
                    };
                }
                let detail = if receipt.detail.is_empty() {
                    "The running mixer could not prepare or adopt the route.".into()
                } else {
                    receipt.detail
                };
                return Err(DeliveryError::Rejected(detail));
            }
            _ => return Err(DeliveryError::Unresolved(malformed())),
        };
        validate_adoption(applied, self.completed_frame, self.quantum)?;
        if automated && peer.clips.is_some() {
            // The current block start can equal the pre-stage State cursor.
            // A recovered snapshot may be later than the adoption it proves.
            if applied.frame < self.gain_pass.floor {
                return Err(DeliveryError::Unresolved(malformed()));
            }
            self.gain_pass.floor = observed_frame;
        }
        change.settle(&mut self.gain_pass, peer, true, deadline)?;
        self.base = fence
            .base
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        self.last_applied = Some(applied);
        self.completed_frame = observed_frame;
        self.startup.mutes = mutes;
        self.return_transferred = transferred;
        // The native revision supersedes all outstanding transient writes.
        if let Some(owners) = next_owners.as_ref()
            && (peer.shared_returns.is_some() || peer.observations.meter_request().is_some())
        {
            peer.shared_returns
                .as_mut()
                .unwrap_or(&mut peer.meters)
                .bind_returns(owners.fresh_returns());
        }
        self.startup.controls = bind_controls(next_owners.as_deref());
        self.startup.owners = next_owners;
        if !gates_only {
            self.refusal = Refusal::None;
        }
        self.retired_strip = retired_strip;
        self.audible = graph;
        self.effect.adopt(effect);
        self.preview_ports.clear();
        if peer.ordered_mixer_preview {
            self.manual_gains = private_gain::bind(self.startup.owners.as_deref(), &self.effect);
        }
        if rack.is_some() && !retained_rack {
            self.capacity.0 = None;
        }
        Ok(Some(MixerApplied {
            retained_rack,
            revision,
            audible_revision: self.base,
            sample_frame: applied.frame,
            order: applied.order,
        }))
    }

    fn control_incarnation(&self, token: u16, kind: MixerRouteControlKind) -> Option<u64> {
        match kind {
            MixerRouteControlKind::Send | MixerRouteControlKind::SendGate => self
                .audible
                .sends
                .iter()
                .find(|send| send.token == token)
                .map(|send| send.incarnation),
            MixerRouteControlKind::Level
            | MixerRouteControlKind::Pan
            | MixerRouteControlKind::Gate => self
                .audible
                .strips
                .iter()
                .find(|strip| strip.slot == token)
                .map(|strip| strip.incarnation),
        }
    }

    fn confirmed_kind(
        &self,
        control: &DynamicMixerControl,
    ) -> Result<MixerRouteControlKind, DeliveryError> {
        if !self.startup.controls.as_ref().is_some_and(|controls| {
            controls
                .iter()
                .any(|current| Arc::ptr_eq(&current.0, &control.0))
        }) {
            return Err(DeliveryError::Fenced);
        }
        let target = control.target();
        let kind = match target.kind {
            DynamicMixerKind::Send => MixerRouteControlKind::Send,
            DynamicMixerKind::Level => MixerRouteControlKind::Level,
            DynamicMixerKind::Pan => MixerRouteControlKind::Pan,
        };
        if self.control_incarnation(target.token, kind) != Some(target.incarnation) {
            return Err(DeliveryError::Fenced);
        }
        Ok(kind)
    }

    fn write_control(
        &mut self,
        peer: &mut Peer<'_>,
        control: RouteControl,
        value: f64,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let (token, kind, incarnation) = match control {
            RouteControl::ManualGain(handle) => {
                return self.preview_gain(peer, &handle, value, deadline);
            }
            RouteControl::Fixed(token, kind) => {
                if self.startup.owners.is_some() {
                    return Err(DeliveryError::Unsupported);
                }
                let incarnation = self
                    .control_incarnation(token, kind)
                    .ok_or(DeliveryError::Unsupported)?;
                (token, kind, incarnation)
            }
            RouteControl::Dynamic(control) => {
                let kind = self.confirmed_kind(&control)?;
                if self.automation.owns(&control) {
                    return Err(DeliveryError::Rejected(
                        "Mixer control is automated.".into(),
                    ));
                }
                let target = control.target();
                if !target.accepts(value) {
                    return Err(DeliveryError::InvalidInput(
                        "Invalid dynamic mixer value.".into(),
                    ));
                }
                (target.token, kind, target.incarnation)
            }
        };
        self.write_confirmed(peer, token, kind, incarnation, value, deadline)
    }

    fn preview_gain(
        &mut self,
        peer: &mut Peer<'_>,
        handle: &ManualGainControl,
        value: f64,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let slot = private_gain::confirmed_slot(
            &self.manual_gains,
            handle,
            self.startup.owners.as_deref(),
            &self.effect,
            value,
        )?;
        let request = self
            .request
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        let fence = wire::Fence {
            document: &self.startup.document,
            generation: self.generation,
            request,
            base: self.base,
            desired: self.startup.revision,
        };
        let ordinal = handle.0.ordinal;
        let payload = wire::NumericWrite {
            slot,
            ordinal,
            value,
        }
        .encode(&fence.encode());
        self.request = request;
        let reply = peer
            .send(Request::MixerNumeric, &payload, deadline)
            .map_err(DeliveryError::Unresolved)?;
        // A Prepared reply belongs to a transaction, never a live write.
        // Even Applied would be inconsistent with this queue-only operation.
        let receipt = wire::control_receipt(reply, &fence).map_err(DeliveryError::Unresolved)?;
        match receipt.outcome {
            wire::Outcome::Pending => {
                if !self.preview_ports.contains(&(slot, ordinal)) {
                    self.preview_ports.push((slot, ordinal));
                }
                Ok(())
            }
            // A local handle mismatch is fenced before dispatch. A remote
            // disagreement invalidates the whole confirmed pass.
            wire::Outcome::Stale | wire::Outcome::Ended => {
                Err(DeliveryError::Unresolved(malformed()))
            }
            wire::Outcome::Unsupported | wire::Outcome::Failed | wire::Outcome::Capacity
                if receipt.audible == fence.base =>
            {
                Err(DeliveryError::Rejected(if receipt.detail.is_empty() {
                    "The running mixer refused the gain preview.".into()
                } else {
                    receipt.detail
                }))
            }
            _ => Err(DeliveryError::Unresolved(malformed())),
        }
    }

    fn write_confirmed(
        &mut self,
        peer: &mut Peer<'_>,
        token: u16,
        kind: MixerRouteControlKind,
        incarnation: u64,
        value: f64,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        for attempt in 0..2 {
            let request = self
                .request
                .checked_add(1)
                .ok_or(DeliveryError::Unresolved(malformed()))?;
            let fence = wire::Fence {
                document: &self.startup.document,
                generation: self.generation,
                request,
                base: self.base,
                desired: self.startup.revision,
            };
            let payload = wire::control_write(&wire::ControlWrite {
                fence: &fence,
                token,
                incarnation,
                sequence: request,
                kind,
                value,
            })
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
            self.request = request;
            let reply = peer
                .send(Request::RouteControl, &payload, deadline)
                .map_err(DeliveryError::Unresolved)?;
            let receipt =
                wire::control_receipt(reply, &fence).map_err(DeliveryError::Unresolved)?;
            match receipt.outcome {
                wire::Outcome::Pending | wire::Outcome::Applied => return Ok(()),
                wire::Outcome::Stale => {
                    if self.startup.owners.is_some() || attempt == 1 {
                        return Err(DeliveryError::Fenced);
                    }
                    let observed = peer
                        .send(Request::RouteStatus, &[], deadline)
                        .and_then(status)
                        .map_err(DeliveryError::Unresolved)?;
                    // A new route may change destinations. The preview owner
                    // still holds the old cancellation amounts, so never
                    // rebase over a change to those values or their owners.
                    let snapshot = observed.mixer.snapshot.ok_or(DeliveryError::Fenced)?;
                    if !observed.mixer.ready
                        || !observed.mixer.cold
                        || observed.mixer.generation != self.generation
                        || observed.mixer.audible <= self.base
                        || observed.mixer.audible < receipt.audible
                        || snapshot.document != self.startup.document
                        || snapshot.rate != self.rate
                        || snapshot.chains
                            != Layout::Rack(self.startup.post_site)
                                .materialize(&self.audible, &self.effect.owners)
                                .map_err(|_| DeliveryError::Fenced)?
                    {
                        return Err(DeliveryError::Fenced);
                    }
                    let refreshed = LiveMixerRoutingGraph {
                        ingress_epoch: observed.epoch,
                        strips: observed.strips,
                        sends: observed.sends,
                        chains: self.audible.chains.clone(),
                    };
                    if !self.accepts(&refreshed)
                        || !refreshed.valid_fixed_layout()
                        || self
                            .audible
                            .sends
                            .iter()
                            .zip(&refreshed.sends)
                            .any(|(before, now)| before.amount != now.amount)
                    {
                        return Err(DeliveryError::Fenced);
                    }
                    self.base = observed.mixer.audible;
                    self.audible = refreshed;
                }
                wire::Outcome::Unsupported | wire::Outcome::Failed | wire::Outcome::Capacity => {
                    let detail = if receipt.detail.is_empty() {
                        "The running mixer refused the routing control write.".into()
                    } else {
                        receipt.detail
                    };
                    return Err(DeliveryError::Rejected(detail));
                }
                wire::Outcome::Ended => return Err(DeliveryError::Fenced),
                _ => return Err(DeliveryError::Unresolved(malformed())),
            }
        }
        Err(DeliveryError::Fenced)
    }

    fn accepts(&self, graph: &LiveMixerRoutingGraph) -> bool {
        let reference = &self.startup.graph;
        reference.ingress_epoch == graph.ingress_epoch
            && reference.strips.len() == graph.strips.len()
            && reference.compatible_send_sites(graph)
            && reference
                .sends
                .iter()
                .map(|send| (send.token, send.incarnation))
                .eq(graph
                    .sends
                    .iter()
                    .map(|send| (send.token, send.incarnation)))
            && reference
                .strips
                .iter()
                .zip(&graph.strips)
                .all(|(initial, next)| {
                    initial.slot == next.slot
                        && initial.role == next.role
                        && initial.incarnation == next.incarnation
                })
    }
}

/// The authored key survives Undo. Only an uninterrupted receipt chain
/// may still use the startup processor. Restored delays have their own token.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DelayOwner {
    Original,
    Absent,
    Restored,
}

impl DelayOwner {
    fn confirmed(owners: Option<&LiveMixerRoutingOwners>) -> Result<Self, DeliveryError> {
        let owners = owners.ok_or(DeliveryError::Unsupported)?;
        match owners.saved_delay_present() {
            Some(false) => Ok(Self::Absent),
            Some(true) if owners.saved_delay_restored() => Ok(Self::Restored),
            Some(true) => Ok(Self::Original),
            None => Err(DeliveryError::Unsupported),
        }
    }

    fn permits(self, next: Self) -> bool {
        self == next || next == Self::Absent || (self == Self::Absent && next == Self::Restored)
    }

    fn matches(self, owners: &[super::Owner], initial: &LiveMixerCandidate) -> bool {
        match owners {
            [] => self == Self::Absent,
            [owner] => {
                owner.processor.enabled
                    && owner.matches(&initial.processors[0])
                    && match self {
                        Self::Original => owner.slot == 0,
                        Self::Restored => owner.slot > 0,
                        Self::Absent => false,
                    }
            }
            _ => false,
        }
    }

    fn accepts(self, rack: &LiveMixerCandidate, initial: &LiveMixerCandidate) -> bool {
        match rack.processors.as_slice() {
            [] => self == Self::Absent,
            [processor] => {
                self == Self::Restored
                    && processor.enabled
                    && processor.matches_owner(&initial.processors[0])
            }
            _ => false,
        }
    }
}

/// Undo after retirement can restore the authored key and definition but
/// must allocate a new cold token with its own, independent memory.
fn installed_warm(chain: &EffectChain, initial: &LiveMixerCandidate) -> bool {
    matches!((chain.owners.as_slice(), initial.processors.as_slice()),
        ([owner], [startup]) if owner.slot == 0 && owner.matches(startup))
}

fn warm_token(tokens: &[u16]) -> bool {
    matches!(tokens, [0] | [wire::BYPASS])
}

fn encode(
    fence: &wire::Fence<'_>,
    graph: &LiveMixerRoutingGraph,
    rows: &[Vec<u16>],
    effect: &EffectProposal,
) -> Result<Vec<u8>, EngineError> {
    let mixer = wire::candidate_chains(
        &fence.encode(),
        rows.iter().map(Vec::as_slice),
        &effect.tokens,
        effect.cold(),
    )?;
    let mut bytes = vec![VERSION];
    bytes.extend_from_slice(&graph.ingress_epoch.to_le_bytes());
    bytes.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&mixer);
    encode_graph(&mut bytes, graph);
    Ok(bytes)
}

fn encode_graph(bytes: &mut Vec<u8>, graph: &LiveMixerRoutingGraph) {
    bytes.extend_from_slice(&(graph.strips.len() as u16).to_le_bytes());
    for strip in &graph.strips {
        bytes.extend_from_slice(&strip.slot.to_le_bytes());
        bytes.push(strip.role);
        bytes.extend_from_slice(&strip.output.to_le_bytes());
        bytes.extend_from_slice(&strip.incarnation.to_le_bytes());
        for value in [strip.level_db, strip.pan, strip.gate] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&(graph.sends.len() as u16).to_le_bytes());
    for send in &graph.sends {
        bytes.extend_from_slice(&send.token.to_le_bytes());
        bytes.extend_from_slice(&send.incarnation.to_le_bytes());
        bytes.extend_from_slice(&send.destination.to_le_bytes());
        bytes.push(u8::from(send.enabled));
        bytes.extend_from_slice(&send.amount.to_le_bytes());
        bytes.extend_from_slice(&send.gate.to_le_bytes());
    }
}

struct Status<'a> {
    limits: Limits,
    epoch: u64,
    mixer: wire::Status<'a>,
    strips: Vec<LiveMixerRouteStrip>,
    sends: Vec<LiveMixerRouteSend>,
}

fn status(bytes: &[u8]) -> Result<Status<'_>, EngineError> {
    let mut reader = wire::Reader(bytes);
    if reader.byte()? != VERSION {
        return Err(malformed());
    }
    let epoch = reader.u64()?;
    let capacity = reader.u16()?;
    let send_capacity = reader.u16()?;
    let mixer_len = reader.u32()? as usize;
    let mixer = wire::status(reader.take(mixer_len)?)?;
    let count = reader.u16()?;
    if epoch == 0
        || capacity > wire::MAX_STRIPS
        || send_capacity > wire::MAX_SENDS
        || !(2..=capacity).contains(&count)
    {
        return Err(malformed());
    }
    let mut strips = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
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
    let count = reader.u16()?;
    if count > send_capacity {
        return Err(malformed());
    }
    let mut sends = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let token = reader.u16()?;
        let incarnation = reader.u64()?;
        let destination = reader.u16()?;
        let enabled = match reader.byte()? {
            0 => false,
            1 => true,
            _ => return Err(malformed()),
        };
        sends.push(LiveMixerRouteSend {
            token,
            incarnation,
            destination,
            enabled,
            amount: f64::from_bits(reader.u64()?),
            gate: f64::from_bits(reader.u64()?),
        });
    }
    reader.end()?;
    let limits = Limits {
        entries: mixer.max_entries,
        strips: capacity,
        sends: send_capacity,
    };
    if !limits.contains(&strips, &sends) {
        return Err(malformed());
    }
    Ok(Status {
        limits,
        epoch,
        mixer,
        strips,
        sends,
    })
}

fn validate_adoption(
    applied: wire::Applied,
    completed_frame: u64,
    quantum: u32,
) -> Result<(), DeliveryError> {
    if applied.frame <= completed_frame
        || !applied.frame.is_multiple_of(u64::from(quantum))
        || applied.order != 0
    {
        return Err(DeliveryError::Unresolved(malformed()));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum ColdEvidence {
    // Ordered removal discards owners with the strip. Neither direction
    // leaves a draining token after a settled preflight. An unknown count
    // could hide a reservation inconsistent with this request.
    Settled(u16),
    MayDrain(u16),
    // The pair can outlive adoption while the old token drains. Its
    // control-port and scoping capabilities must both still be present.
    ScopedGain(u16),
}

fn exact_snapshot(
    status: Status<'_>,
    fence: &wire::Fence<'_>,
    desired: &LiveMixerRoutingGraph,
    rate: u32,
    quantum: u32,
    rows: &[Vec<u16>],
    cold: ColdEvidence,
) -> Option<(wire::Applied, u64)> {
    let snapshot = status.mixer.snapshot?;
    (status.mixer.ready
        && status.mixer.cold
        && status.epoch == desired.ingress_epoch
        && status.mixer.generation == fence.generation
        && status.mixer.audible == fence.base.checked_add(1)?
        && status.strips == desired.strips
        && status.sends == desired.sends
        && snapshot.document == fence.document
        && snapshot.rate == rate
        && snapshot.frame.is_multiple_of(u64::from(quantum))
        // Only an active tail can account for an extra cold position.
        && match cold {
            ColdEvidence::Settled(count) => snapshot.cold.settled() == Some(count),
            ColdEvidence::MayDrain(count) => snapshot.cold.confirms(count),
            ColdEvidence::ScopedGain(count) => status.mixer.scoped_controls && snapshot.cold.confirms(count),
        }
        && snapshot.chains == rows
        && snapshot.applied.request == fence.request
        && snapshot.applied.desired == u64::from(fence.desired))
    .then_some((snapshot.applied, snapshot.frame))
}

#[cfg(test)]
mod tests;
