//! An ordinary Score gain inserted with a curve uses two fresh logical
//! channels. The physical rack can change hands without reusing either name.
use super::*;
use crate::engine::unix::mixer::Owner;
use crate::engine::{AutomationUpdate, Curve, CurveKind};
use blue_data::project::{
    EngineCurve, LiveMixerGainAutomation, LiveMixerInput, LiveMixerProcessor,
    LiveMixerRoutingCandidate,
};

pub(super) enum Change {
    Install([AutomationUpdate; 2]),
    Remove([String; 2]),
    Keep,
}

fn ports(slot: u16) -> [String; 2] {
    [wire::numeric_port(slot, 0), wire::numeric_port(slot, 1)]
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
        || !private_gain::manual_site(graph, *site, *before)
        || processor.binding.as_ref() != Some(&lane.binding)
        || !processor.enabled
        || processor.stateful.is_some()
        || left.input != LiveMixerInput::Left
        || right.input != LiveMixerInput::Right
        || left.gain != 1.0
        || right.gain != 1.0
        || !owners.cold_manual_processors().is_empty()
        || lane.automation.curve != EngineCurve::Linear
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

impl Peer<'_> {
    pub(in crate::engine::unix) fn update_inserted_gain(
        &mut self,
        current: InsertedGainControl,
        candidate: LiveMixerRoutingCandidate,
        next: InsertedGainControl,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let result = session.update_gain(self, &current, candidate, next, deadline);
        self.routing = Some(session);
        result
    }
}

impl Session {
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
        if !self
            .inserted_gain
            .as_ref()
            .is_some_and(|handle| Arc::ptr_eq(&handle.0, &current.0))
            || owners.inserted_gain_automation() != Some(current.lane())
            || revision <= self.startup.revision
        {
            return Err(DeliveryError::InvalidInput(
                "Stale inserted gain receipt".into(),
            ));
        }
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
        let pass = self.native_pass.ok_or(DeliveryError::Unsupported)?;
        let check = |state: &crate::engine::EngineState| {
            if !state.running
                || state.pass_id != Some(pass)
                || state.sample_frames < self.completed_frame
                || state.sample_rate != f64::from(self.rate)
                || state.ksmps != self.quantum
                || state.lifecycle != crate::engine::Lifecycle::Running
                || state.stop_reason != crate::engine::StopReason::None
            {
                return Err(DeliveryError::Unresolved(EngineError::Protocol(
                    "Inserted gain playback pass or clock changed",
                )));
            }
            Ok(())
        };
        if current.lane().manual_value != next.lane().manual_value
            || current.lane().automation != next.lane().automation
        {
            let mut updates = vec![amount(channel, next.lane())];
            if mode_change {
                updates.push(mode_control(mode, next.lane()));
            }
            peer.update_automations_checked(&updates, deadline, check)?;
        } else {
            check(&peer.state(deadline).map_err(DeliveryError::Unresolved)?)?;
        }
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
    };
    Ok((
        proposal,
        Change::Install([amount(channel, lane), mode_control(mode, lane)]),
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
        curve: lane
            .manual_value
            .map_or_else(|| Curve::projected(&lane.automation, "-1"), fixed),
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
        peer: &mut Peer<'_>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        if let Self::Install(entries) = self {
            peer.create_automations(entries, deadline)?;
        }
        Ok(())
    }

    // Only definitive non-adoption permits withdrawing a staged definition.
    // On removal, wait for adoption so an audible owner never loses its writer.
    pub(super) fn settle(
        &self,
        peer: &mut Peer<'_>,
        applied: bool,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let names = match (self, applied) {
            (Self::Install(entries), false) => entries.each_ref().map(|entry| &entry.channel),
            (Self::Remove(channels), true) => channels.each_ref(),
            _ => return Ok(()),
        };
        if !names.iter().all(|name| peer.automations.contains(name)) {
            return Err(DeliveryError::Unresolved(malformed()));
        }
        // Delete is single-channel. Any failure, including a definitive
        // refusal after the gain was withdrawn, must retire this pass.
        for name in names {
            peer.delete_automation(name, deadline)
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
