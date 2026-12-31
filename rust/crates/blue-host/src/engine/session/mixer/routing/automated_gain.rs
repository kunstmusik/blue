//! A gain inserted with a curve uses two fresh logical
//! channels. The physical rack can change hands without reusing either name.
use super::*;
use crate::engine::session::mixer::Owner;
use crate::engine::{AutomationUpdate, Curve, CurveKind};
use blue_data::project::{
    EngineCurve, LiveMixerGainAutomation, LiveMixerInput, LiveMixerProcessor,
    LiveMixerRoutingCandidate,
};

// No caller outside the routing proposal may choose the two aliases.
pub(in crate::engine::session) struct GainPair([AutomationUpdate; 2]);

impl GainPair {
    pub(in crate::engine::session) fn entries(&self) -> &[AutomationUpdate; 2] {
        &self.0
    }
}

pub(super) enum Change {
    Install(GainPair),
    Remove([String; 2]),
    Keep,
}

fn ports(slot: u16) -> [String; 2] {
    [wire::numeric_port(slot, 0), wire::numeric_port(slot, 1)]
}

// The lane names an authored strip. The resolved placement names the
// physical slot in this pass. Compare both identities and the tap before
// staging the private ports, including on later control updates.
fn automated_site(
    graph: &LiveMixerRoutingGraph,
    authored: usize,
    physical: usize,
    before: usize,
) -> bool {
    let Some(strip) = graph.strips.get(authored / 2) else {
        return false;
    };
    let Some(row) = graph.chains.get(physical) else {
        return false;
    };
    physical == usize::from(strip.slot) * 2 + authored % 2
        && before <= row.len()
        && match strip.role {
            0 | 1 => true,
            2 => authored / 2 == graph.strips.len() - 1 && row.is_empty(),
            _ => false,
        }
}

fn validate(
    lane: &LiveMixerGainAutomation,
    processor: &LiveMixerProcessor,
    owners: &LiveMixerRoutingOwners,
    graph: &LiveMixerRoutingGraph,
) -> Result<(), DeliveryError> {
    let [(key, site, before)] = owners.cold_placements() else {
        return Err(DeliveryError::Unsupported);
    };
    let [left, right] = processor.lanes;
    if key.is_empty()
        || *key != lane.owner
        || *key != processor.key
        || *before != lane.before
        || !automated_site(graph, lane.site, *site, *before)
        || processor.binding.as_ref() != Some(&lane.binding)
        || !processor.enabled
        || processor.stateful.is_some()
        || left.input != LiveMixerInput::Left
        || right.input != LiveMixerInput::Right
        || left.gain != 1.0
        || right.gain != 1.0
        || !owners.cold_manual_processors().is_empty()
        || !matches!(
            lane.automation.curve,
            EngineCurve::Linear | EngineCurve::Step
        )
        || lane.automation.points.first().is_none_or(|p| p.0 != 0.0)
        || lane
            .automation
            .points
            .iter()
            .any(|p| !(0.0..=1.0).contains(&p.1))
    {
        return Err(DeliveryError::Unsupported);
    }
    Ok(())
}

// Recheck the actual effect chain and private writer on the serial worker.
// A missing alias contradicts an earlier adoption and cannot be recreated.
fn installed<'a>(
    lane: &LiveMixerGainAutomation,
    chain: &'a EffectChain,
    current: &LiveMixerRoutingOwners,
    graph: &LiveMixerRoutingGraph,
    peer: &Peer<'_>,
) -> Result<(&'a Owner, [String; 2]), DeliveryError> {
    let [owner] = chain.owners.as_slice() else {
        return Err(DeliveryError::Unsupported);
    };
    validate(lane, &owner.processor, current, graph)?;
    let channels = ports(owner.slot);
    if owner.numeric_ports != 2 || !channels.iter().all(|name| peer.automations.contains(name)) {
        return Err(DeliveryError::Unresolved(malformed()));
    }
    Ok((owner, channels))
}

fn failed_restore(error: DeliveryError) -> DeliveryError {
    match error {
        DeliveryError::Unresolved(_) => error,
        _ => DeliveryError::Unresolved(EngineError::Protocol(
            "could not restore the released Mixer gain",
        )),
    }
}

impl Peer<'_> {
    pub(in crate::engine::session) fn preview_inserted_gain(
        &mut self,
        current: InsertedGainControl,
        value: Option<f64>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        self.with_inserted_gain(&current, None, deadline, |session, peer| {
            session.preview_amount(peer, &current, value, deadline)
        })
    }

    pub(in crate::engine::session) fn update_inserted_gain(
        &mut self,
        current: InsertedGainControl,
        candidate: LiveMixerRoutingCandidate,
        next: InsertedGainControl,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        self.with_inserted_gain(
            &current,
            Some(candidate.revision()),
            deadline,
            |session, peer| session.update_gain(peer, &current, candidate, next, deadline),
        )
    }

    fn with_inserted_gain(
        &mut self,
        current: &InsertedGainControl,
        revision: Option<u32>,
        deadline: Instant,
        edit: impl FnOnce(&mut Session, &mut Self) -> Result<(), DeliveryError>,
    ) -> Result<(), DeliveryError> {
        // A shared receipt confirms installation only. It never grants a
        // manual preview, a mode change or a replacement curve.
        if current.lane().uses_project_beats() || self.clips.is_some() {
            return Err(DeliveryError::Unsupported);
        }
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let result = if !session.owns_gain(current)
            || revision.is_some_and(|r| r <= session.startup.revision)
        {
            // A stale caller must never cancel the new owner's gesture.
            Err(DeliveryError::InvalidInput(
                "Stale inserted gain receipt".into(),
            ))
        } else {
            match edit(&mut session, self) {
                // Never retransmit after an ambiguous delivery.
                result @ (Ok(()) | Err(DeliveryError::Unresolved(_))) => result,
                Err(error) => session
                    .restore_inserted_gain(self, deadline)
                    .and(Err(error)),
            }
        };
        self.routing = Some(session);
        result
    }
}

// State reports a cursor, while a Mixer receipt identifies a block start.
// Keep the inclusive cursor floor distinct from the strictly earlier block
// required by validate_adoption. Even a refused stage can advance the cursor.
pub(super) struct Pass {
    pub(super) id: Option<u64>,
    pub(super) floor: u64,
    rate: f64,
    quantum: u32,
}

impl Pass {
    pub(super) fn new(state: &EngineState) -> Self {
        Self {
            id: state.pass_id.filter(|&id| id != 0),
            floor: state.sample_frames,
            rate: state.sample_rate,
            quantum: state.ksmps,
        }
    }

    fn observe(&mut self, state: &EngineState) -> Result<(), DeliveryError> {
        self.check(state, self.floor)?;
        self.floor = state.sample_frames;
        Ok(())
    }

    fn check(&self, state: &EngineState, floor: u64) -> Result<(), DeliveryError> {
        let pass = self.id.ok_or(DeliveryError::Unsupported)?;
        if !state.running
            || state.pass_id != Some(pass)
            || state.sample_frames < floor
            || state.sample_rate != self.rate
            || state.ksmps != self.quantum
            || state.lifecycle != crate::engine::Lifecycle::Running
            || state.stop_reason != crate::engine::StopReason::None
        {
            return Err(DeliveryError::Unresolved(EngineError::Protocol(
                "Inserted gain playback pass or clock changed",
            )));
        }
        Ok(())
    }
}

impl Session {
    fn owns_gain(&self, current: &InsertedGainControl) -> bool {
        self.inserted_gain
            .as_ref()
            .is_some_and(|handle| Arc::ptr_eq(&handle.0, &current.0))
            && self
                .startup
                .owners
                .as_deref()
                .and_then(LiveMixerRoutingOwners::inserted_gain_automation)
                == Some(current.lane())
    }

    pub(super) fn restore_inserted_gain(
        &mut self,
        peer: &mut Peer<'_>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        if self.inserted_preview.is_none() {
            return Ok(());
        }
        let current = self
            .inserted_gain
            .clone()
            .filter(|handle| self.owns_gain(handle))
            .ok_or(DeliveryError::Unresolved(malformed()))?;
        self.preview_amount(peer, &current, None, deadline)
            .map_err(failed_restore)
    }

    fn preview_amount(
        &mut self,
        peer: &mut Peer<'_>,
        current: &InsertedGainControl,
        value: Option<f64>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let lane = current.lane();
        let committed = lane.manual_value.ok_or(DeliveryError::Unsupported)?;
        let target = value.unwrap_or(committed);
        // The unit knob stays continuous after release. Its decimal grid
        // belongs only to the retained Score line, never to a manual drag.
        if !(0.0..=1.0).contains(&target) {
            return Err(DeliveryError::InvalidInput(
                "Expected an inserted gain from 0 to 1".into(),
            ));
        }
        let owners = self
            .startup
            .owners
            .as_deref()
            .ok_or(DeliveryError::Unsupported)?;
        let (_, [channel, _]) = installed(lane, &self.effect, owners, &self.audible, peer)?;
        let update =
            (self.inserted_preview.unwrap_or(committed) != target).then(|| AutomationUpdate {
                channel,
                curve: fixed(target),
            });
        let result = self.deliver_gain(peer, update.as_slice(), deadline);
        if target == committed && self.inserted_preview.is_some() {
            // A refused cancellation is itself a failed restore, never retry it.
            result.map_err(failed_restore)?;
        } else {
            result?;
        }
        self.inserted_preview = (target != committed).then_some(target);
        Ok(())
    }

    fn deliver_gain(
        &self,
        peer: &mut Peer<'_>,
        updates: &[AutomationUpdate],
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        if self.gain_pass.id.is_none() {
            return Err(DeliveryError::Unsupported);
        }
        let check = |state: &EngineState| self.gain_pass.check(state, self.completed_frame);
        if updates.is_empty() {
            check(&peer.state(deadline).map_err(DeliveryError::Unresolved)?)
        } else {
            peer.update_automations_checked(updates, deadline, check)
        }
    }

    fn update_gain(
        &mut self,
        peer: &mut Peer<'_>,
        current: &InsertedGainControl,
        candidate: LiveMixerRoutingCandidate,
        next: InsertedGainControl,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let revision = candidate.revision();
        let owners = self
            .startup
            .owners
            .as_deref()
            .ok_or(DeliveryError::Unsupported)?;
        let strips = usize::from(self.limits.strips);
        let sends = usize::from(self.limits.sends);
        let mode_change = candidate.inserted_gain_mode_only();
        let proposed = if mode_change {
            owners.with_inserted_gain_mode(candidate, strips, sends)
        } else if candidate.inserted_gain_amount_only() {
            owners.with_inserted_gain_amount(candidate, strips, sends)
        } else {
            owners.with_inserted_gain_curve(candidate, strips, sends)
        }
        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        if proposed.inserted_gain_automation() != Some(next.lane()) {
            return Err(DeliveryError::Unsupported);
        }
        let (owner, [channel, mode]) =
            installed(current.lane(), &self.effect, owners, &self.audible, peer)?;
        validate(next.lane(), &owner.processor, &proposed, &self.audible)?;
        // Undo can return directly to the sounding curve after a refusal
        // or supersede an undelivered edit. Fence the older revision even
        // when no native update is needed. Rejection retains the old writer.
        self.startup.revision = revision;
        // A matching Undo still renews authority. Check the performer
        // even when no automation write is needed.
        let mut updates = Vec::new();
        if self.inserted_preview.or(current.lane().manual_value) != next.lane().manual_value
            || current.lane().automation != next.lane().automation
        {
            updates.push(amount(channel, next.lane()));
            // Coalesced Undo can leave both receipts in released mode.
            // Only an actual handoff needs a paired mode write.
            if current.lane().manual_value.is_some() != next.lane().manual_value.is_some() {
                updates.push(mode_control(mode, next.lane()));
            }
        }
        self.deliver_gain(peer, &updates, deadline)?;
        self.inserted_preview = None;
        self.startup.owners = Some(Box::new(proposed));
        self.inserted_gain = Some(next);
        Ok(())
    }
}

pub(super) fn propose(
    chain: &EffectChain,
    rack: Option<&LiveMixerCandidate>,
    graphs: (&LiveMixerRoutingGraph, &LiveMixerRoutingGraph),
    current: &LiveMixerRoutingOwners,
    next: &LiveMixerRoutingOwners,
    peer: &Peer<'_>,
) -> Result<(EffectProposal, Change), DeliveryError> {
    use DeliveryError::Unsupported;
    let old = current.inserted_gain_automation();
    let new = next.inserted_gain_automation();
    // Bind both installation and retirement to the admitted session.
    // Elapsed seconds may be numerically identical to authored beats.
    for lane in old.into_iter().chain(new) {
        if lane.uses_project_beats() != peer.clips.is_some()
            || lane.uses_project_beats()
                && (lane.site.checked_add(1) != Some(graphs.0.strips.len() * 2)
                    || lane.before != 0
                    || lane.manual_value.is_some()
                    || lane.automation.curve != EngineCurve::Linear
                    || !lane
                        .binding
                        .resolution()
                        .parse::<f64>()
                        .is_ok_and(|value| value <= 0.)
                    || lane
                        .automation
                        .points
                        .windows(2)
                        .any(|points| points[0].0 >= points[1].0))
        {
            return Err(Unsupported);
        }
    }
    if let Some(lane) = old {
        let (owner, channels) = installed(lane, chain, current, graphs.0, peer)?;
        if new.is_none() {
            if !rack.is_some_and(|r| r.processors.is_empty())
                || !next.cold_placements().is_empty()
                || graphs.0 != graphs.1
            {
                return Err(Unsupported);
            }
            return Ok((EffectProposal::default(), Change::Remove(channels)));
        }
        if old != new
            || current.cold_placements() != next.cold_placements()
            || rack.is_some_and(
                |r| !matches!(r.processors.as_slice(), [p] if owner.matches(p) && p.enabled),
            )
        {
            return Err(Unsupported);
        }
        return Ok((chain.propose_routed(None)?, Change::Keep));
    }
    let lane = new.ok_or(Unsupported)?;
    if lane.manual_value.is_some() {
        return Err(Unsupported);
    }
    let [processor] = rack.ok_or(Unsupported)?.processors.as_slice() else {
        return Err(Unsupported);
    };
    validate(lane, processor, next, graphs.1)?;
    if !chain.owners.is_empty() || !current.cold_placements().is_empty() || graphs.0 != graphs.1 {
        return Err(Unsupported);
    }
    let slot = chain.fresh_slot(0)?;
    let [channel, mode] = ports(slot);
    let definition = private_gain::automated_definition(slot, lane.automation.points[0].1);
    let owner = Owner {
        processor: processor.clone(),
        slot,
        numeric_ports: 2,
    };
    let proposal = EffectProposal {
        tokens: vec![owner.token()],
        next: vec![owner],
        definitions: vec![definition],
        numeric: Vec::new(),
        selectors: vec![],
    };
    Ok((
        proposal,
        Change::Install(GainPair([amount(channel, lane), mode_control(mode, lane)])),
    ))
}

// The automation protocol requires at least two points, even for constants.
fn fixed(value: f64) -> Curve {
    Curve {
        kind: CurveKind::Linear,
        resolution: "-1".into(),
        points: vec![(0.0, value), (1.0, value)],
    }
}

fn amount(channel: String, lane: &LiveMixerGainAutomation) -> AutomationUpdate {
    AutomationUpdate {
        channel,
        curve: lane.manual_value.map_or_else(
            || Curve::projected(&lane.automation, lane.binding.resolution()),
            fixed,
        ),
    }
}

fn mode_control(channel: String, lane: &LiveMixerGainAutomation) -> AutomationUpdate {
    AutomationUpdate {
        channel,
        curve: fixed(if lane.manual_value.is_none() {
            1.0
        } else {
            0.0
        }),
    }
}

impl Change {
    pub(super) fn stage(
        &self,
        pass: &mut Pass,
        peer: &mut Peer<'_>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        if let Self::Install(pair) = self {
            if peer.clips.is_some() {
                peer.create_shared_gain(pair, deadline, |state| pass.observe(state))?;
            } else {
                peer.create_automations(pair.entries(), deadline)?;
            }
        }
        Ok(())
    }

    // Only definitive non-adoption permits withdrawing a staged definition.
    // On removal, wait for adoption so an audible owner never loses its writer.
    pub(super) fn settle(
        &self,
        pass: &mut Pass,
        peer: &mut Peer<'_>,
        applied: bool,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let names = match (self, applied) {
            (Self::Install(pair), false) => pair.entries().each_ref().map(|entry| &entry.channel),
            (Self::Remove(channels), true) => channels.each_ref(),
            _ => return Ok(()),
        };
        if !names.iter().all(|name| peer.automations.contains(name)) {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        // Delete is single-channel. Any failure, including a definitive
        // refusal after the gain was withdrawn, must retire this pass.
        for name in names {
            let shared = peer.clips.is_some();
            peer.delete_automation_checked(name, deadline, |state| {
                if shared { pass.observe(state) } else { Ok(()) }
            })
            .map_err(|error| match error {
                DeliveryError::Unresolved(_) => error,
                _ => DeliveryError::Unresolved(EngineError::Protocol(
                    "could not withdraw a private Mixer automation",
                )),
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_site_matches_the_resolved_strip_tap_and_send_prefix() {
        let strip = |slot, role| LiveMixerRouteStrip {
            slot,
            role,
            output: 0,
            incarnation: 1,
            level_db: 0.,
            pan: 0.,
            gate: 1.,
        };
        let mut graph = LiveMixerRoutingGraph {
            ingress_epoch: 1,
            strips: vec![strip(0, 0), strip(3, 1), strip(1, 2)],
            sends: vec![],
            chains: vec![vec![]; 8],
        };
        graph.chains[7].push(42);
        assert!(automated_site(&graph, 3, 7, 1));
        assert!(automated_site(&graph, 4, 2, 0));
        assert!(!automated_site(&graph, 3, 7, 2));
        assert!(!automated_site(&graph, 3, 6, 0));
        assert!(!automated_site(&graph, 3, 3, 0));
        assert!(!automated_site(&graph, 6, 4, 0));
        graph.chains[2].push(43);
        assert!(!automated_site(&graph, 4, 2, 0));
    }
}
