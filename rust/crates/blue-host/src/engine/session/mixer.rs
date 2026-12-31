//! One revision owner for the ordinary engine worker. Native owns preparation,
//! atomic control-block adoption, fading and processor retirement.
pub(super) mod routing;
mod wire;

use super::{EngineError, Peer, Request, TICK};
use crate::engine::{DeliveryError, EngineState, MixerApplied};
use blue_data::project::{LiveMixerCandidate, LiveMixerProcessor, MAX_LIVE_MIXER_PROCESSORS};
use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Instant,
};
use wire::{Fence, Outcome, Receipt};

const SELECTOR_PREFIX: &str = "gS_blueRustMixerGain_";
const GAIN_PREFIX: &str = "gk_blueRustMixerGain_";

// A generic control must never become a second owner of a private writer.
pub(super) fn reserved_control(name: &str) -> bool {
    name.starts_with("blue_route_")
        || name.starts_with(GAIN_PREFIX)
        || name.starts_with(SELECTOR_PREFIX)
        || name.starts_with("gS_blueRustMixerSample_")
        || name.starts_with("gS_BlueMixerRack")
}

pub(in crate::engine) struct Startup {
    document: String,
    revision: u32,
    site_count: usize,
    post_site: usize,
    pre_owner: Option<String>,
    initial: LiveMixerCandidate,
    delay_layout: Option<(u32, u32)>,
    #[cfg(all(test, unix))]
    transport_fixture: bool,
}

impl Startup {
    #[cfg(all(test, unix))]
    pub(in crate::engine) fn into_transport_fixture(mut self) -> Self {
        self.transport_fixture = true;
        self
    }

    fn validate_projection(
        &self,
        revision: u32,
        candidate: &LiveMixerCandidate,
        chain: &EffectChain,
    ) -> Result<(), DeliveryError> {
        #[cfg(all(test, unix))]
        if self.transport_fixture {
            return Ok(());
        }
        if !candidate.matches_fixed_projection(
            &self.initial,
            revision,
            chain
                .owners
                .iter()
                .map(|owner| owner.processor.key.as_str()),
        ) {
            return Err(DeliveryError::InvalidInput(
                "The rack is not the qualified Mixer projection for this playback revision.".into(),
            ));
        }
        Ok(())
    }

    pub(in crate::engine) fn new(
        document: &str,
        revision: u32,
        site_count: usize,
        post_site: usize,
        pre_owner: Option<String>,
        initial: LiveMixerCandidate,
        delay_layout: Option<(u32, u32)>,
    ) -> Result<Self, EngineError> {
        if !wire::document_id(document)
            || site_count > wire::MAX_SITES
            || post_site >= site_count
            || initial.processors.len() > MAX_LIVE_MIXER_PROCESSORS
            || !initial.matches_delay_layout(delay_layout)
        {
            return Err(EngineError::InvalidInput(
                "Invalid compiled live mixer layout".into(),
            ));
        }
        Ok(Self {
            document: document.into(),
            revision,
            site_count,
            post_site,
            pre_owner,
            initial,
            delay_layout,
            #[cfg(all(test, unix))]
            transport_fixture: false,
        })
    }
}

pub(super) struct Session {
    startup: Startup,
    generation: u64,
    audible: u64,
    request: u64,
    quantum: u32,
    max_entries: usize,
    last_frame: Option<u64>,
    effect: EffectChain,
}

#[derive(Clone)]
struct Owner {
    processor: LiveMixerProcessor,
    slot: u16,
    // Dense zero-based scoped controls declared by this installation.
    // Startup writers and ordinary cold definitions have none.
    numeric_ports: u16,
}

impl Owner {
    fn token(&self) -> u16 {
        self.slot
            | if self.processor.enabled {
                0
            } else {
                wire::BYPASS
            }
    }

    fn matches(&self, desired: &LiveMixerProcessor) -> bool {
        self.processor.matches_owner(desired)
    }
}

struct EffectChain {
    output_channels: u32,
    owners: Vec<Owner>,
    next_slot: u16,
    delay_layout: Option<(u32, u32)>,
}

struct ColdDefinition {
    slot: u16,
    opcode: String,
    source: String,
    initial_gains: Vec<f64>,
    initial_selector: Option<wire::Selector>,
    recording: Option<String>,
}

#[derive(Default)]
struct EffectProposal {
    numeric: Vec<wire::NumericWrite>,
    selectors: Vec<(u16, wire::Selector)>,
    next: Vec<Owner>,
    tokens: Vec<u16>,
    definitions: Vec<ColdDefinition>,
}

impl EffectProposal {
    fn batch(&self) -> Result<wire::ScopedBatch<'_>, DeliveryError> {
        let batch = wire::ScopedBatch::new(&self.numeric, &self.tokens, |slot, ordinal| {
            self.next
                .iter()
                .any(|owner| owner.token() == slot && ordinal < owner.numeric_ports)
        })
        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        for &(slot, _) in &self.selectors {
            if !self.next.iter().any(|owner| {
                owner.token() == slot
                    && matches!(owner.processor.manual_bindings(), [binding] if binding.has_selector())
            }) {
                return Err(DeliveryError::Unsupported);
            }
        }
        batch
            .with_selectors(&self.selectors, &self.tokens)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))
    }

    fn cold(&self) -> impl ExactSizeIterator<Item = wire::Cold<'_>> {
        self.definitions.iter().map(|definition| wire::Cold {
            initial_gains: &definition.initial_gains,
            initial_selector: definition.initial_selector,
            recording: definition.recording.as_deref(),
            opcode: &definition.opcode,
            source: &definition.source,
            slot: definition.slot,
        })
    }
}

impl Default for EffectChain {
    fn default() -> Self {
        Self::startup(&LiveMixerCandidate::default())
    }
}

impl EffectChain {
    fn startup(initial: &LiveMixerCandidate) -> Self {
        // Warm tokens follow authored ordinals. Initially bypassed entries
        // leave gaps in the engine's startup chain and need no processor.
        let owners = initial
            .processors
            .iter()
            .enumerate()
            .filter(|(_, processor)| processor.enabled)
            .map(|(slot, processor)| Owner {
                processor: processor.clone(),
                slot: slot as u16,
                numeric_ports: 0,
            })
            .collect();
        Self {
            owners,
            output_channels: 2,
            next_slot: initial.processors.len() as u16,
            delay_layout: None,
        }
    }

    fn unchanged(&self, proposal: &EffectProposal) -> bool {
        proposal.numeric.is_empty()
            && proposal.selectors.is_empty()
            && self
                .owners
                .iter()
                .map(Owner::token)
                .eq(proposal.tokens.iter().copied())
    }

    fn propose_routed(
        &self,
        candidate: Option<LiveMixerCandidate>,
    ) -> Result<EffectProposal, DeliveryError> {
        match candidate {
            Some(chain) => self.propose(chain),
            // A previously projected chain may have been coalesced, fenced
            // or refused. Only an acknowledged proposal changes these owners.
            None => Ok(EffectProposal {
                numeric: Vec::new(),
                selectors: vec![],
                next: self.owners.clone(),
                tokens: self.owners.iter().map(Owner::token).collect(),
                definitions: Vec::new(),
            }),
        }
    }

    // Native Prepare checks physical racks (including bypassed, reserved
    // and draining owners) and the per-session compilation budget.
    fn fresh_slot(&self, count: usize) -> Result<u16, DeliveryError> {
        if count >= usize::from(wire::MAX_COLD_STAGES) {
            return Err(DeliveryError::Rejected(format!(
                "Install at most {} new Mixer processors at once, or replay the project.",
                wire::MAX_COLD_STAGES
            )));
        }
        let slot = self.next_slot + count as u16;
        if slot >= wire::MAX_SLOTS {
            return Err(DeliveryError::Rejected(
                "This performance exhausted its live effect owners. Replay to continue.".into(),
            ));
        }
        Ok(slot)
    }

    fn propose(&self, candidate: LiveMixerCandidate) -> Result<EffectProposal, DeliveryError> {
        self.propose_definition(candidate, routing::Replacement::Ordinary)
    }

    fn propose_definition(
        &self,
        candidate: LiveMixerCandidate,
        replacement: routing::Replacement,
    ) -> Result<EffectProposal, DeliveryError> {
        let processors = &candidate.processors;
        if processors.len() > MAX_LIVE_MIXER_PROCESSORS
            || processors.iter().enumerate().any(|(i, processor)| {
                processor.key.is_empty()
                    || processor.output_channels() != self.output_channels
                    || processor.lanes.iter().any(|lane| !lane.gain.is_finite())
                    || processors[..i]
                        .iter()
                        .any(|prior| prior.key == processor.key)
            })
        {
            return Err(DeliveryError::InvalidInput(
                "Invalid live mixer chain".into(),
            ));
        }
        // Both delivery paths must check the last acknowledged owners, even
        // for native callers supplying their own candidate. Admission by the
        // project compiler alone cannot establish which order actually ran.
        if self.owners.iter().any(|o| o.processor.stateful.is_some())
            || processors.iter().any(|p| p.stateful.is_some())
        {
            let audible = LiveMixerCandidate::from(
                self.owners
                    .iter()
                    .map(|o| o.processor.clone())
                    .collect::<Vec<_>>(),
            );
            if !candidate.matches_processor_layout(self.output_channels, self.delay_layout)
                || replacement != routing::Replacement::FilterCutoff
                    && !candidate.preserves_stateful_owners(&audible)
            {
                return Err(DeliveryError::InvalidInput(
                    "The Mixer layout or a running processor changed. Replay to apply.".into(),
                ));
            }
        }
        // A compiled gain can move or bypass, but retiring it would make
        // restoring its control channel on undo impossible during this pass.
        if self.owners.iter().any(|owner| {
            owner.processor.binding.is_some()
                && !processors.iter().any(|processor| owner.matches(processor))
        }) {
            return Err(DeliveryError::InvalidInput(
                "A bound live gain cannot be replaced during playback. Replay to apply.".into(),
            ));
        }
        let mut next = Vec::new();
        let mut definitions = Vec::new();
        for processor in candidate.processors {
            let (slot, numeric_ports) = if let Some(current) =
                self.owners.iter().find(|owner| owner.matches(&processor))
            {
                (current.slot, current.numeric_ports)
            } else if !processor.enabled && processor.binding.is_none() {
                continue;
            } else {
                let slot = self.fresh_slot(definitions.len())?;
                if processor.sample_request().is_some() {
                    return Err(DeliveryError::InvalidInput(
                        "A live Mixer sample requires an authorized, prepared recording.".into(),
                    ));
                }
                let (opcode, source) = processor.cold_definition().ok_or_else(|| {
                    DeliveryError::InvalidInput(
                        "A bound live gain must be present when playback starts.".into(),
                    )
                })?;
                definitions.push(ColdDefinition {
                    slot,
                    opcode,
                    source,
                    initial_gains: Vec::new(),
                    initial_selector: None,
                    recording: None,
                });
                (slot, 0)
            };
            next.push(Owner {
                processor,
                slot,
                numeric_ports,
            });
        }
        let tokens = next.iter().map(Owner::token).collect();
        Ok(EffectProposal {
            numeric: Vec::new(),
            selectors: vec![],
            next,
            tokens,
            definitions,
        })
    }

    fn reserve(&mut self, proposal: &EffectProposal) {
        // Native reuses retired physical racks. New logical owners stay
        // unique even if this request fails or is cancelled during preparation.
        self.next_slot += proposal.definitions.len() as u16;
    }

    fn adopt(&mut self, proposal: EffectProposal) {
        self.owners = proposal.next;
    }

    fn matches_snapshot(&self, chains: &[Vec<u16>], site: usize) -> bool {
        chains.iter().enumerate().all(|(index, chain)| {
            if index == site {
                self.owners
                    .iter()
                    .map(Owner::token)
                    .eq(chain.iter().copied())
            } else {
                chain.is_empty()
            }
        })
    }
}

fn inconsistent() -> EngineError {
    EngineError::Protocol("inconsistent live mixer adoption")
}

#[derive(Clone, Copy)]
struct RevisionRequests {
    prepare: Request,
    publish: Request,
    cancel: Request,
    inspect: Request,
}

const FIXED: RevisionRequests = RevisionRequests {
    prepare: Request::MixerPrepare,
    publish: Request::MixerPublish,
    cancel: Request::MixerCancel,
    inspect: Request::MixerInspect,
};

impl RevisionRequests {
    fn dispatch(
        self,
        candidate: &[u8],
        batch: wire::ScopedBatch<'_>,
        mut current: impl FnMut() -> bool,
        fence: &Fence<'_>,
        bytes: &[u8],
        mut request: impl FnMut(Request, &[u8]) -> Result<Receipt, EngineError>,
    ) -> Result<Receipt, EngineError> {
        let prepared = request(self.prepare, candidate)?;
        if prepared.outcome != Outcome::Prepared {
            if matches!(prepared.outcome, Outcome::Applied | Outcome::Pending) {
                return Err(inconsistent());
            }
            return Ok(prepared);
        }
        if prepared.audible != fence.base {
            return Err(inconsistent());
        }
        // A scoped message is a live write outside the prepared fence.
        // Never race an unanswered write with a standby cancellation.
        let cancel_batch = |reply: Result<Receipt, EngineError>| {
            // No publish was sent. Prove the entire batch was discarded
            // before reporting a refusal or moving to the next revision.
            match reply {
                Ok(receipt)
                    if receipt.outcome == Outcome::Cancelled && receipt.audible == fence.base =>
                {
                    Ok(receipt)
                }
                _ => Err(inconsistent()),
            }
        };
        for (kind, payload) in batch.messages(bytes) {
            if !current() {
                return cancel_batch(request(self.cancel, bytes));
            }
            let staged = request(kind, &payload).map_err(|_| inconsistent())?;
            // Route preparation can report its preparation frame. A staged
            // value must carry neither a preparation frame nor an audio order.
            if staged.audible != fence.base
                || staged.applied.frame != 0
                || staged.applied.order != 0
            {
                return Err(inconsistent());
            }
            match staged.outcome {
                Outcome::Prepared => {}
                Outcome::Unsupported | Outcome::Capacity | Outcome::Failed => {
                    cancel_batch(request(self.cancel, bytes))?;
                    return Ok(staged);
                }
                _ => return Err(inconsistent()),
            }
        }
        if current() {
            request(self.publish, bytes)
        } else if batch.is_empty() {
            request(self.cancel, bytes)
        } else {
            cancel_batch(request(self.cancel, bytes))
        }
    }
}

impl Peer<'_> {
    pub(super) fn admit_mixer(
        &mut self,
        startup: Startup,
        mut state: EngineState,
        deadline: Instant,
    ) -> Result<EngineState, EngineError> {
        let mut effect = EffectChain::startup(&startup.initial);
        loop {
            let status = wire::status(self.send(Request::MixerStatus, &[], deadline)?)?;
            if status.generation == 0 || status.audible != 0 {
                return Err(inconsistent());
            }
            if let (true, Some(snapshot)) = (status.ready, status.snapshot) {
                if !status.cold
                    || !snapshot.document.is_empty()
                    || snapshot.chains.len() != startup.site_count
                    || !effect.matches_snapshot(&snapshot.chains, startup.post_site)
                    || f64::from(snapshot.rate) != state.sample_rate
                    || state.ksmps == 0
                {
                    return Err(inconsistent());
                }
                // The reported engine clock must also match the compiled layout.
                effect.delay_layout = startup
                    .delay_layout
                    .filter(|&clock| clock == (snapshot.rate, state.ksmps));
                if !startup.initial.matches_delay_layout(effect.delay_layout) {
                    return Err(inconsistent());
                }
                self.mixer = Some(Session {
                    startup,
                    generation: status.generation,
                    audible: 0,
                    request: 0,
                    quantum: state.ksmps,
                    max_entries: status.max_entries,
                    last_frame: None,
                    effect,
                });
                return Ok(state);
            }
            if !state.running {
                return Err(EngineError::Protocol(
                    "live mixer did not bind before playback ended",
                ));
            }
            thread::sleep(TICK);
            state = self.state(deadline)?;
        }
    }

    pub(super) fn publish_mixer(
        &mut self,
        revision: u32,
        candidate: LiveMixerCandidate,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let mut session = self.mixer.take().ok_or(DeliveryError::Unsupported)?;
        let result = session.publish(self, revision, candidate, desired, deadline);
        self.mixer = Some(session);
        result
    }

    fn mixer_request(
        &mut self,
        kind: Request,
        payload: &[u8],
        fence: &Fence<'_>,
        deadline: Instant,
    ) -> Result<Receipt, EngineError> {
        wire::receipt(self.send(kind, payload, deadline)?, fence)
    }

    fn mixer_transaction(
        &mut self,
        commands: RevisionRequests,
        candidate: &[u8],
        batch: wire::ScopedBatch<'_>,
        mut current: impl FnMut(Instant) -> bool,
        fence: &Fence<'_>,
        deadline: Instant,
    ) -> Result<Receipt, EngineError> {
        // Leave half of the command's time budget to prove cancellation or
        // adoption. A lost reply never causes a mutation to be retried.
        let bytes = fence.encode();
        let now = Instant::now();
        let confirm_by = now + deadline.saturating_duration_since(now) / 2;
        let early = commands
            .dispatch(
                candidate,
                batch,
                || current(confirm_by),
                fence,
                &bytes,
                |kind, payload| {
                    // A late local check has sent nothing. Preserve the clean
                    // socket for the cancellation below and its full deadline.
                    if Instant::now() >= confirm_by {
                        return Err(EngineError::Timeout("verify Mixer revision"));
                    }
                    self.mixer_request(kind, payload, fence, confirm_by)
                },
            )
            .and_then(|reply| {
                self.settle_mixer(commands.inspect, reply, &bytes, fence, confirm_by)
            });
        match early {
            Err(EngineError::Timeout(_)) if self.clean || self.use_standby() => {
                // Cancellation can only return applied after the same request
                // completed. An unknown outcome cannot fence a delayed write.
                let cancelled = self.mixer_request(commands.cancel, &bytes, fence, deadline)?;
                self.settle_mixer(commands.inspect, cancelled, &bytes, fence, deadline)
            }
            result => result,
        }
    }

    fn settle_mixer(
        &mut self,
        inspect: Request,
        mut reply: Receipt,
        bytes: &[u8],
        fence: &Fence<'_>,
        deadline: Instant,
    ) -> Result<Receipt, EngineError> {
        while matches!(reply.outcome, Outcome::Pending | Outcome::Prepared) {
            // Native may have sampled Pending immediately before the audio
            // thread advanced the revision. Only a final receipt proves it.
            let adopting = reply.outcome == Outcome::Pending
                && fence.base.checked_add(1) == Some(reply.audible);
            if reply.audible != fence.base && !adopting {
                return Err(inconsistent());
            }
            thread::sleep(TICK);
            reply = self.mixer_request(inspect, bytes, fence, deadline)?;
        }
        Ok(reply)
    }
}

impl Session {
    fn fixed_proposal(
        &mut self,
        revision: u32,
        candidate: LiveMixerCandidate,
        desired: &AtomicU32,
    ) -> Result<EffectProposal, DeliveryError> {
        if desired.load(Ordering::Acquire) != revision {
            return Err(DeliveryError::Fenced);
        }
        if revision <= self.startup.revision {
            return Err(DeliveryError::InvalidInput(
                "Stale project mixer revision".into(),
            ));
        }
        // The usual document projection already excludes the stock Pre owner.
        // Native callers can also supply a rack projected without this pass.
        if let Some(pre) = &self.startup.pre_owner
            && candidate.processors.iter().any(|p| &p.key == pre)
        {
            return Err(DeliveryError::InvalidInput(
                "The effect already runs in Master Pre".into(),
            ));
        }
        self.startup
            .validate_projection(revision, &candidate, &self.effect)?;
        let result = self.effect.propose(candidate).and_then(|proposal| {
            if proposal.tokens.len() > self.max_entries {
                return Err(DeliveryError::Rejected(
                    "The running engine cannot hold this many Mixer entries.".into(),
                ));
            }
            Ok(proposal)
        });
        if desired.load(Ordering::Acquire) != revision {
            return Err(DeliveryError::Fenced);
        }
        if matches!(result, Err(DeliveryError::Rejected(_))) {
            // A definitive refusal supersedes older authored images, but
            // consumes neither an installation nor an audible revision.
            self.startup.revision = revision;
        }
        result
    }

    fn publish(
        &mut self,
        peer: &mut Peer<'_>,
        revision: u32,
        candidate: LiveMixerCandidate,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let proposal = self.fixed_proposal(revision, candidate, desired)?;
        if self.effect.unchanged(&proposal) {
            self.startup.revision = revision;
            return Ok(None);
        }
        let request = self
            .request
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(inconsistent()))?;
        let fence = Fence {
            document: &self.startup.document,
            generation: self.generation,
            request,
            base: self.audible,
            desired: revision,
        };
        let candidate = wire::candidate(
            &fence.encode(),
            self.startup.site_count,
            self.startup.post_site,
            &proposal.tokens,
            proposal.cold(),
        )
        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        if desired.load(Ordering::Acquire) != revision {
            return Err(DeliveryError::Fenced);
        }
        let batch = proposal.batch()?;
        self.effect.reserve(&proposal);
        self.request = request;
        self.startup.revision = revision;

        let reply = peer
            .mixer_transaction(
                FIXED,
                &candidate,
                batch,
                |_| desired.load(Ordering::Acquire) == revision,
                &fence,
                deadline,
            )
            .map_err(DeliveryError::Unresolved)?;
        match reply.outcome {
            Outcome::Applied => {
                let frame = reply.applied.frame;
                let order = reply.applied.order;
                if self.last_frame.is_some_and(|previous| frame <= previous)
                    || order != 0
                    || frame % u64::from(self.quantum) != 0
                {
                    return Err(DeliveryError::Unresolved(inconsistent()));
                }
                self.effect.adopt(proposal);
                self.audible = reply.audible;
                self.last_frame = Some(frame);
                Ok(Some(MixerApplied {
                    retained_rack: false,
                    revision,
                    audible_revision: reply.audible,
                    sample_frame: frame,
                    order,
                }))
            }
            _ if reply.audible != self.audible => Err(DeliveryError::Unresolved(inconsistent())),
            Outcome::Cancelled => Err(DeliveryError::Fenced),
            Outcome::Unsupported | Outcome::Failed | Outcome::Capacity => {
                let message = if reply.detail.is_empty() {
                    reply.outcome.rejection().into()
                } else {
                    reply.detail
                };
                Err(DeliveryError::Rejected(message))
            }
            _ => Err(DeliveryError::Unresolved(inconsistent())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{LiveMixerInput, LiveMixerLane};

    fn entry(key: &str, enabled: bool) -> LiveMixerProcessor {
        LiveMixerProcessor {
            key: key.into(),
            enabled,
            binding: None,
            stateful: None,
            lanes: [
                LiveMixerLane {
                    input: LiveMixerInput::Left,
                    gain: 0.5,
                },
                LiveMixerLane {
                    input: LiveMixerInput::Right,
                    gain: 0.25,
                },
            ],
        }
    }

    fn rack(count: usize) -> LiveMixerCandidate {
        LiveMixerCandidate::from(
            (0..count)
                .map(|i| entry(&format!("effect-{i}"), true))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn wider_rack_rejects_a_stereo_descriptor_before_reserving_a_slot() {
        let chain = EffectChain {
            output_channels: 4,
            delay_layout: Some((48000, 64)),
            ..EffectChain::default()
        };
        for enabled in [true, false] {
            let incompatible = LiveMixerCandidate::from(vec![entry("wrong width", enabled)]);
            assert!(matches!(
                chain.propose(incompatible),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        assert_eq!(chain.fresh_slot(0).unwrap(), 0);
        assert!(chain.owners.is_empty());
    }

    #[test]
    fn active_startup_and_generic_cold_owners_have_no_scoped_gain_port() {
        let chain = EffectChain::startup(&rack(1));
        let mut proposal = chain.propose(rack(2)).unwrap();
        assert_eq!(proposal.tokens, [0, 1]);
        for slot in proposal.tokens.clone() {
            proposal.numeric = vec![wire::NumericWrite::gain(slot, 0.25)];
            assert!(matches!(
                proposal.batch(),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
    }

    #[test]
    fn fixed_capacity_refusal_fences_older_qualified_images_without_reserving() {
        use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/live-delay.blue");
        assert!(doc.load_xml(xml, "study.blue", "capacity").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
        let startup = Startup::new(
            &plan.document,
            plan.revision,
            fixed.site_count,
            fixed.post_site,
            None,
            fixed.initial().clone(),
            fixed.cold_delay_layout(),
        )
        .unwrap();
        let mut effect = EffectChain::startup(fixed.initial());
        effect.delay_layout = fixed.cold_delay_layout();
        let mut session = Session {
            startup,
            generation: 1,
            audible: 0,
            request: 0,
            quantum: 64,
            max_entries: 2048,
            last_frame: None,
            effect,
        };
        let add = |doc: &mut ProjectDocument| {
            let edit = MixerEdit::DuplicateEffect {
                target: fixed.initial().processors[1].key.clone(),
            };
            doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                .unwrap()
                .unwrap()
        };
        add(&mut doc);
        let old_rev = doc.revision();
        let old = doc.live_mixer_candidate(&fixed).unwrap();
        for _ in 1..16 {
            add(&mut doc);
        }
        let desired = AtomicU32::new(doc.revision() + 1);
        assert!(matches!(
            session.fixed_proposal(
                doc.revision(),
                doc.live_mixer_candidate(&fixed).unwrap(),
                &desired
            ),
            Err(DeliveryError::Fenced)
        ));
        let last = add(&mut doc);
        let rejected = doc.revision();
        assert!(matches!(
            session.fixed_proposal(
                rejected,
                doc.live_mixer_candidate(&fixed).unwrap(),
                &desired
            ),
            Err(DeliveryError::Rejected(_))
        ));
        assert_eq!(session.startup.revision, rejected);
        assert_eq!(
            (session.effect.next_slot, session.request, session.audible),
            (3, 0, 0)
        );
        assert!(matches!(
            session.fixed_proposal(old_rev, old, &AtomicU32::new(old_rev)),
            Err(DeliveryError::InvalidInput(_))
        ));
        doc.replay(&last.inverse).unwrap();
        let correction = session
            .fixed_proposal(
                doc.revision(),
                doc.live_mixer_candidate(&fixed).unwrap(),
                &AtomicU32::new(doc.revision()),
            )
            .unwrap();
        assert_eq!(correction.definitions.len(), 16);
        assert_eq!(correction.definitions[0].slot, 3);
    }

    #[test]
    fn logical_capacity_reserves_disabled_gaps_and_stops_before_send_tokens() {
        let admission = |initial| Startup::new("capacity", 1, 2, 1, None, initial, None);
        let mut full = rack(1024);
        full.processors[0].enabled = false;
        assert!(admission(full.clone()).is_ok());
        assert!(admission(rack(1025)).is_err());
        let chain = EffectChain::startup(&full);
        assert_eq!(chain.next_slot, wire::SEND_OFFSET);
        assert_eq!(chain.owners.last().unwrap().slot, 1023);
        full.processors.reverse();
        let reversed = chain.propose(full.clone()).unwrap();
        assert_eq!(reversed.tokens[0], 1023);
        assert!(reversed.definitions.is_empty());
        full.processors.last_mut().unwrap().enabled = true;
        assert!(matches!(
            chain.propose(full),
            Err(DeliveryError::Rejected(_))
        ));
        assert_eq!(chain.owners.len(), 1023);
    }

    #[test]
    fn installation_capacity_counts_only_fresh_definitions() {
        let initial = rack(48);
        let mut chain = EffectChain::startup(&initial);
        let mut oversized = rack(65);
        oversized.processors[0].enabled = false;
        assert!(matches!(
            chain.propose(oversized),
            Err(DeliveryError::Rejected(_))
        ));
        assert_eq!(chain.next_slot, 48);
        assert_eq!(chain.owners.len(), 48);
        let mut next = rack(64);
        next.processors[0].enabled = false;
        next.processors.reverse();
        let proposal = chain.propose(next.clone()).unwrap();
        assert_eq!(proposal.definitions.len(), 16);
        assert_eq!(proposal.tokens.last(), Some(&wire::BYPASS));
        wire::candidate(&[], 2, 1, &proposal.tokens, proposal.cold()).unwrap();
        // Reserving a wire request never publishes its proposed rack.
        chain.reserve(&proposal);
        assert_eq!(chain.owners.len(), 48);
        let retry = chain.propose(next.clone()).unwrap();
        assert_eq!(retry.tokens[0], 64);
        chain.reserve(&retry);
        chain.adopt(retry);
        next.processors[0].enabled = false;
        let switched = chain.propose(next).unwrap();
        assert_eq!(switched.tokens[0], wire::BYPASS | 64);
        assert!(switched.definitions.is_empty());
    }

    pub(super) fn bound_gain_doc() -> blue_data::project::ProjectDocument {
        let mut xml = include_str!("../../../../../fixtures/mixer-insert-study.blue")
            .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
        for (open, close) in [
            (r#"<effectsChain bin="pre">"#, "</effectsChain>"),
            ("<opcodeList>", "</opcodeList>"),
        ] {
            let start = xml.find(open).unwrap() + open.len();
            let end = start + xml[start..].find(close).unwrap();
            xml.replace_range(start..end, "");
        }
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(doc.load_xml(&xml, "study.blue", "warm-gain").ok);
        doc
    }

    #[test]
    fn a_movable_gain_keeps_token_zero_when_a_replacement_is_refused() {
        use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};
        let mut doc = bound_gain_doc();
        let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let remove = MixerEdit::RemoveSubchannel { target: room.id };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
            .unwrap()
            .unwrap();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
        routing::Startup::new("warm-gain", doc.revision(), &startup).unwrap();
        let initial = startup.initial();
        let mut chain = EffectChain::startup(initial);
        let owners = startup.dynamic_owners().unwrap();
        assert_eq!(owners.warm_placement(), Some((startup.post_site, 0)));
        let change = MixerEdit::MoveEntryTo {
            target: master.post[0].id.clone(),
            channel: source.id,
            tap: MixerTap::Pre,
            index: 0,
        };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
            .unwrap()
            .unwrap();
        let mut transfer = doc.live_mixer_routing_update(&startup).unwrap();
        let next = transfer.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(next.warm_placement(), Some((0, 0)));
        let moved = chain.propose(transfer.effect().clone()).unwrap();
        assert_eq!(moved.tokens, [0]);
        assert_eq!(moved.cold().len(), 0);
        chain.adopt(moved);
        let mut replacement = initial.clone();
        replacement.processors[0].key.push_str("-replacement");
        assert!(matches!(
            chain.propose(replacement),
            Err(DeliveryError::InvalidInput(_))
        ));
        assert_eq!(chain.next_slot, 1);
        assert_eq!(chain.owners[0].processor, initial.processors[0]);
        assert_eq!(chain.owners[0].token(), 0);
    }

    #[test]
    fn a_compiled_gain_can_move_and_bypass_but_not_retire_or_enter_a_cold_slot() {
        let doc = bound_gain_doc();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let initial = startup.initial();
        let mut gain = initial.processors[0].clone();
        assert!(gain.binding.is_some());
        let mut chain = EffectChain::startup(initial);
        let rejected = |chain: &EffectChain, processors| {
            assert!(matches!(
                chain.propose(LiveMixerCandidate::from(processors)),
                Err(DeliveryError::InvalidInput(_))
            ));
        };
        rejected(&chain, vec![]);
        let mut stripped = gain.clone();
        stripped.binding = None;
        rejected(&chain, vec![stripped.clone()]);
        let literal = EffectChain::startup(&LiveMixerCandidate::from(vec![stripped]));
        rejected(&literal, vec![gain.clone()]);
        gain.enabled = false;
        rejected(&literal, vec![gain.clone()]);
        let mut copy = gain.clone();
        copy.key.push_str("-copy");
        rejected(&chain, vec![gain.clone(), copy]);
        assert_eq!(chain.next_slot, 1);
        assert!(chain.matches_snapshot(&[vec![0]], 0));

        let moved = chain
            .propose(LiveMixerCandidate::from(vec![entry("literal", true), gain]))
            .unwrap();
        assert_eq!(moved.tokens, [1, wire::BYPASS]);
        assert_eq!(moved.cold().len(), 1);
        chain.reserve(&moved);
        chain.adopt(moved);
        // A queued restore can be coalesced or rejected. A following route
        // with an unsupported rack must carry the acknowledged order, bypass
        // bit and cold literal, without compiling anything again.
        let restore = chain.propose_routed(Some(initial.clone())).unwrap();
        chain.reserve(&restore);
        let retained = chain.propose_routed(None).unwrap();
        assert_eq!(retained.tokens, [1, wire::BYPASS]);
        assert_eq!(retained.cold().len(), 0);
        chain.adopt(retained);
        let undo = chain.propose(initial.clone()).unwrap();
        assert_eq!(undo.tokens, [0]);
        assert_eq!(undo.cold().len(), 0);
    }

    #[test]
    fn a_sample_request_alone_cannot_reserve_a_slot_or_compile_a_reader() {
        use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/live-mixer-sample.blue");
        assert!(doc.load_xml(xml, "sample.blue", "request").ok);
        let target = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
            .id
            .clone();
        let patch = doc.mixer_patch(MixerEdit::RemoveEntry { target });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let mut chain = EffectChain::startup(pass.initial());
        chain.delay_layout = pass.cold_delay_layout();
        doc.replay(&change.inverse).unwrap();
        let update = doc.live_mixer_routing_update(&pass).unwrap();
        let slot = chain.fresh_slot(0).unwrap();
        assert!(matches!(
            chain.propose(update.effect().clone()),
            Err(DeliveryError::InvalidInput(message)) if message.contains("prepared recording")
        ));
        assert_eq!(chain.fresh_slot(0).unwrap(), slot);
        assert!(chain.owners.is_empty());
    }

    #[test]
    fn a_ringing_chain_moves_by_identity_without_a_new_compiler_request() {
        let mut doc = blue_data::project::ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/live-delay.blue");
        assert!(doc.load_xml(xml, "delays.blue", "live-delay").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let initial = startup.initial();
        assert_eq!(initial.processors.len(), 3);
        assert!(initial.processors[0].stateful.is_some());
        assert_eq!(
            initial.processors[0].stateful,
            initial.processors[2].stateful
        );
        let mut chain = EffectChain::startup(initial);
        chain.delay_layout = startup.cold_delay_layout();
        let mut moved = initial.clone();
        moved.processors.swap(0, 1);
        // A rejected preparation and a coalesced routing update leave the
        // original order in force until the retry receives an applied reply.
        let rejected = chain.propose(moved.clone()).unwrap();
        chain.reserve(&rejected);
        assert_eq!(chain.propose_routed(None).unwrap().tokens, [0, 1, 2]);
        for (desired, expected) in [
            (&moved, [1, 0, 2]),
            (initial, [0, 1, 2]),
            (&moved, [1, 0, 2]),
        ] {
            let proposal = chain.propose_routed(Some(desired.clone())).unwrap();
            assert_eq!(proposal.tokens, expected);
            assert_eq!(proposal.cold().len(), 0);
            let payload = wire::candidate(&[], 1, 0, &proposal.tokens, proposal.cold()).unwrap();
            // One strip, three tokens, no descriptor section.
            assert_eq!(payload.len(), 2 + 2 + 3 * 2);
            chain.reserve(&proposal);
            chain.adopt(proposal);
            assert_eq!(chain.next_slot, 3);
            assert!(chain.unchanged(&chain.propose(desired.clone()).unwrap()));
        }
        for invalid in 0..4 {
            let mut changed = moved.clone();
            match invalid {
                0 => changed.processors[1].lanes[0].gain = 0.5,
                1 => changed.processors[1].stateful = None,
                2 => changed.processors[0].lanes[0].gain = 0.75,
                _ => changed.processors[2] = changed.processors[1].clone(),
            }
            assert!(matches!(
                chain.propose(changed),
                Err(DeliveryError::InvalidInput(_))
            ));
            assert_eq!(chain.propose_routed(None).unwrap().tokens, [1, 0, 2]);
        }
    }

    #[test]
    fn fixed_admission_rejects_unqualified_tampered_and_foreign_proposals() {
        use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};
        let xml = include_str!("../../../../../fixtures/live-delay.blue");
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "study.blue", "live-delay").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
        let other = doc.prepare_live_mixer_startup(&plan).unwrap();
        assert!(
            Startup::new(
                &plan.document,
                plan.revision,
                fixed.site_count,
                fixed.post_site,
                None,
                fixed.initial().clone(),
                None,
            )
            .is_err()
        );
        let startup = Startup::new(
            &plan.document,
            plan.revision,
            fixed.site_count,
            fixed.post_site,
            None,
            fixed.initial().clone(),
            fixed.cold_delay_layout(),
        )
        .unwrap();
        let chain = EffectChain::startup(fixed.initial());
        let remove = MixerEdit::RemoveEntry {
            target: fixed.initial().processors[0].key.clone(),
        };
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
            .unwrap()
            .unwrap();
        let revision = doc.revision();
        let valid = doc.live_mixer_candidate(&fixed).unwrap();
        let mut foreign = ProjectDocument::default();
        assert!(foreign.load_xml(xml, "study.blue", "live-delay").ok);
        let foreign_plan = foreign.to_realtime_engine_plan().unwrap();
        let foreign_pass = foreign.prepare_live_mixer_startup(&foreign_plan).unwrap();
        let remove = MixerEdit::RemoveEntry {
            target: foreign_pass.initial().processors[0].key.clone(),
        };
        foreign
            .submit(ProjectOperation::Mixer(foreign.mixer_patch(remove)))
            .unwrap()
            .unwrap();
        let copied = foreign.live_mixer_candidate(&foreign_pass).unwrap();
        let mut forged = valid.clone();
        forged.processors.push(copied.processors[1].clone());
        let mut renamed = valid.clone();
        renamed.processors[1].key = "new-owner".into();
        for invalid in [
            doc.live_master_rack().unwrap(),
            doc.live_mixer_candidate(&other).unwrap(),
            copied,
            forged,
            renamed,
            LiveMixerCandidate::default(),
        ] {
            assert!(matches!(
                startup.validate_projection(revision, &invalid, &chain),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        assert!(
            startup
                .validate_projection(revision + 1, &valid, &chain)
                .is_err()
        );
        startup
            .validate_projection(revision, &valid, &chain)
            .unwrap();
    }

    #[test]
    fn fresh_private_delays_survive_bypass_but_never_inherit_a_draining_token() {
        let mut doc = blue_data::project::ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/live-delay.blue");
        assert!(doc.load_xml(xml, "study.blue", "live-delay").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let desired = startup.initial().clone();
        let mut dry = desired.clone();
        dry.processors.retain(|p| p.stateful.is_none());
        let mut chain = EffectChain::startup(&dry);
        for layout in [None, Some((44_100, 64)), Some((48_000, 32))] {
            chain.delay_layout = layout;
            assert!(matches!(
                chain.propose(desired.clone()),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        chain.delay_layout = startup.cold_delay_layout();
        let mut disabled = desired.clone();
        for p in &mut disabled.processors {
            if p.stateful.is_some() {
                p.enabled = false;
            }
        }
        let idle = chain.propose(disabled).unwrap();
        assert_eq!(idle.cold().len(), 0);
        assert_eq!(idle.tokens, [0]);
        chain.adopt(idle);
        let first = chain.propose(desired.clone()).unwrap();
        assert_eq!(first.tokens, [1, 0, 2]);
        let slots = first
            .cold()
            .map(|cold| {
                assert_eq!(cold.opcode, "blueRustMixerDelay");
                assert_eq!(cold.source.matches(" delay ").count(), 2);
                cold.slot
            })
            .collect::<Vec<_>>();
        assert_eq!(slots, [1, 2]);
        wire::candidate(&[], 1, 0, &first.tokens, first.cold()).unwrap();
        chain.reserve(&first);
        // A cancelled prepare consumes its logical slots but never owns a tail.
        assert_eq!(chain.propose_routed(None).unwrap().tokens, [0]);
        let accepted = chain.propose_routed(Some(desired.clone())).unwrap();
        assert_eq!(accepted.tokens, [3, 0, 4]);
        chain.reserve(&accepted);
        chain.adopt(accepted);
        let mut bypass = desired.clone();
        bypass.processors[0].enabled = false;
        let muted = chain.propose(bypass).unwrap();
        assert_eq!(muted.tokens, [3 | wire::BYPASS, 0, 4]);
        assert_eq!(muted.cold().len(), 0);
        chain.adopt(muted);
        let resumed = chain.propose(desired.clone()).unwrap();
        assert_eq!(resumed.tokens, [3, 0, 4]);
        assert_eq!(resumed.cold().len(), 0);
        chain.adopt(resumed);
        let mut cut = desired.clone();
        cut.processors.remove(0);
        let removal = chain.propose(cut).unwrap();
        // An Undo before confirmed adoption does not retire anything.
        assert!(chain.unchanged(&chain.propose(desired.clone()).unwrap()));
        chain.adopt(removal);
        assert_eq!(chain.propose_routed(None).unwrap().tokens, [0, 4]);
        let restored = chain.propose(desired.clone()).unwrap();
        assert_eq!(restored.tokens, [5, 0, 4]);
        assert_eq!(restored.cold().len(), 1);
        chain.next_slot = wire::MAX_SLOTS;
        let mut capacity = routing::RackCapacity::default();
        // Never split the first edit. A later independent gate can retain
        // the exact refused rack without claiming a failed owner.
        assert!(matches!(
            capacity.prepare(
                &chain,
                Some(&desired),
                routing::Replacement::Ordinary,
                true,
                11
            ),
            Err(DeliveryError::Rejected(_))
        ));
        assert!(matches!(
            capacity.prepare(
                &chain,
                Some(&desired),
                routing::Replacement::Ordinary,
                true,
                11
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        let (gate, retained) = capacity
            .prepare(
                &chain,
                Some(&desired),
                routing::Replacement::Ordinary,
                true,
                12,
            )
            .unwrap();
        assert!(retained);
        assert_eq!(gate.tokens, [0, 4]);
        assert_eq!(gate.cold().len(), 0);
        assert!(matches!(
            capacity.prepare(
                &chain,
                Some(&desired),
                routing::Replacement::Ordinary,
                false,
                13
            ),
            Err(DeliveryError::Rejected(_))
        ));
        // A different order must be qualified in its own right.
        let mut desired = desired;
        desired.processors.swap(0, 1);
        assert!(matches!(
            capacity.prepare(
                &chain,
                Some(&desired),
                routing::Replacement::Ordinary,
                true,
                14
            ),
            Err(DeliveryError::Rejected(_))
        ));
    }

    #[test]
    fn reorder_reuses_survivors_and_rejected_chain_does_not_claim_cold_slots() {
        let a = entry("a", true);
        let b = entry("b", false);
        let c = entry("c", true);
        let initial = LiveMixerCandidate::from(vec![a.clone(), b, c.clone()]);
        let mut chain = EffectChain::startup(&initial);
        assert!(chain.matches_snapshot(&[vec![], vec![0, 2]], 1));

        let desired = LiveMixerCandidate::from(vec![
            c,
            entry("b", true),
            entry("a", false),
            entry("d", true),
        ]);
        let rejected = chain.propose(desired.clone()).unwrap();
        assert_eq!(rejected.tokens, [2, 3, wire::BYPASS, 4]);
        assert_eq!(
            rejected.cold().map(|cold| cold.slot).collect::<Vec<_>>(),
            [3, 4]
        );
        chain.reserve(&rejected);
        assert!(chain.matches_snapshot(&[vec![], vec![0, 2]], 1));

        let retry = chain.propose(desired).unwrap();
        assert_eq!(retry.tokens, [2, 5, wire::BYPASS, 6]);
        let duplicate = LiveMixerCandidate::from(vec![a.clone(), a]);
        assert!(matches!(
            chain.propose(duplicate),
            Err(DeliveryError::InvalidInput(_))
        ));
        chain.reserve(&retry);
        chain.adopt(retry);
        assert!(chain.matches_snapshot(&[vec![], vec![2, 5, wire::BYPASS, 6]], 1));
    }
}
