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

pub(in crate::engine) struct Startup {
    document: String,
    revision: u32,
    site_count: usize,
    post_site: usize,
    pre_owner: Option<String>,
    initial: LiveMixerCandidate,
}

impl Startup {
    pub(in crate::engine) fn new(
        document: &str,
        revision: u32,
        site_count: usize,
        post_site: usize,
        pre_owner: Option<String>,
        initial: LiveMixerCandidate,
    ) -> Result<Self, EngineError> {
        if !wire::document_id(document) || site_count > wire::MAX_SITES || post_site >= site_count {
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
        })
    }
}

pub(super) struct Session {
    startup: Startup,
    generation: u64,
    audible: u64,
    request: u64,
    quantum: u32,
    last_frame: Option<u64>,
    effect: EffectChain,
}

#[derive(Clone)]
struct Owner {
    processor: LiveMixerProcessor,
    slot: u16,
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

#[derive(Default)]
struct EffectChain {
    owners: Vec<Owner>,
    next_slot: u16,
}

struct EffectProposal {
    next: Vec<Owner>,
    tokens: Vec<u16>,
    definitions: Vec<(u16, String, String)>,
}

impl EffectProposal {
    fn cold(&self) -> impl ExactSizeIterator<Item = wire::Cold<'_>> {
        self.definitions
            .iter()
            .map(|(slot, opcode, source)| wire::Cold {
                opcode,
                source,
                slot: *slot,
            })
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
            })
            .collect();
        Self {
            owners,
            next_slot: initial.processors.len() as u16,
        }
    }

    fn unchanged(&self, proposal: &EffectProposal) -> bool {
        self.owners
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
                next: self.owners.clone(),
                tokens: self.owners.iter().map(Owner::token).collect(),
                definitions: Vec::new(),
            }),
        }
    }

    fn propose(&self, candidate: LiveMixerCandidate) -> Result<EffectProposal, DeliveryError> {
        // Both delivery paths must check the last acknowledged owners, even
        // for native callers supplying their own candidate. Admission by the
        // project compiler alone cannot establish which order actually ran.
        if self.owners.iter().any(|o| o.processor.stateful.is_some())
            || candidate.processors.iter().any(|p| p.stateful.is_some())
        {
            let audible = LiveMixerCandidate {
                processors: self.owners.iter().map(|o| o.processor.clone()).collect(),
            };
            if !candidate.preserves_stateful_owners(&audible) {
                return Err(DeliveryError::InvalidInput(
                    "A running delay requires the same processors. Replay to apply.".into(),
                ));
            }
        }
        let processors = candidate.processors;
        if processors.len() > MAX_LIVE_MIXER_PROCESSORS
            || processors.iter().enumerate().any(|(i, processor)| {
                processor.key.is_empty()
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
        for processor in processors {
            let slot =
                if let Some(current) = self.owners.iter().find(|owner| owner.matches(&processor)) {
                    current.slot
                } else if !processor.enabled && processor.binding.is_none() {
                    continue;
                } else {
                    let (opcode, source) = processor.cold_definition().ok_or_else(|| {
                        DeliveryError::InvalidInput(
                            "A bound live gain must be present when playback starts.".into(),
                        )
                    })?;
                    let slot = self.next_slot + definitions.len() as u16;
                    if slot >= wire::MAX_SLOTS {
                        return Err(DeliveryError::Rejected(
                        "This performance exhausted its live effect owners. Replay to continue."
                            .into(),
                    ));
                    }
                    definitions.push((slot, opcode, source));
                    slot
                };
            next.push(Owner { processor, slot });
        }
        let tokens = next.iter().map(Owner::token).collect();
        Ok(EffectProposal {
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

impl Peer<'_> {
    pub(super) fn admit_mixer(
        &mut self,
        startup: Startup,
        mut state: EngineState,
        deadline: Instant,
    ) -> Result<EngineState, EngineError> {
        let effect = EffectChain::startup(&startup.initial);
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
                self.mixer = Some(Session {
                    startup,
                    generation: status.generation,
                    audible: 0,
                    request: 0,
                    quantum: state.ksmps,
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
        desired: &AtomicU32,
        fence: &Fence<'_>,
        deadline: Instant,
    ) -> Result<Receipt, EngineError> {
        // Leave half of the command's time budget to prove cancellation or
        // adoption. A lost reply never causes a mutation to be retried.
        let bytes = fence.encode();
        let now = Instant::now();
        let confirm_by = now + deadline.saturating_duration_since(now) / 2;
        let early = (|| {
            let prepared = self.mixer_request(commands.prepare, candidate, fence, confirm_by)?;
            if prepared.outcome != Outcome::Prepared {
                if matches!(prepared.outcome, Outcome::Applied | Outcome::Pending) {
                    return Err(inconsistent());
                }
                return Ok(prepared);
            }
            if prepared.audible != fence.base {
                return Err(inconsistent());
            }
            let action = if desired.load(Ordering::Acquire) == fence.desired {
                commands.publish
            } else {
                commands.cancel
            };
            self.mixer_request(action, &bytes, fence, confirm_by)
                .and_then(|reply| {
                    self.settle_mixer(commands.inspect, reply, &bytes, fence, confirm_by)
                })
        })();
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
    fn publish(
        &mut self,
        peer: &mut Peer<'_>,
        revision: u32,
        candidate: LiveMixerCandidate,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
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
        let proposal = self.effect.propose(candidate)?;
        if self.effect.unchanged(&proposal) {
            if desired.load(Ordering::Acquire) != revision {
                return Err(DeliveryError::Fenced);
            }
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
        self.effect.reserve(&proposal);
        self.request = request;
        self.startup.revision = revision;

        let reply = peer
            .mixer_transaction(FIXED, &candidate, desired, &fence, deadline)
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

    #[test]
    fn a_compiled_gain_can_move_and_bypass_but_not_retire_or_enter_a_cold_slot() {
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
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let initial = startup.initial();
        let mut gain = initial.processors[0].clone();
        assert!(gain.binding.is_some());
        let mut chain = EffectChain::startup(initial);
        let rejected = |chain: &EffectChain, processors| {
            assert!(matches!(
                chain.propose(LiveMixerCandidate { processors }),
                Err(DeliveryError::InvalidInput(_))
            ));
        };
        rejected(&chain, vec![]);
        let mut stripped = gain.clone();
        stripped.binding = None;
        rejected(&chain, vec![stripped.clone()]);
        let literal = EffectChain::startup(&LiveMixerCandidate {
            processors: vec![stripped],
        });
        rejected(&literal, vec![gain.clone()]);
        gain.enabled = false;
        rejected(&literal, vec![gain.clone()]);
        let mut copy = gain.clone();
        copy.key.push_str("-copy");
        rejected(&chain, vec![gain.clone(), copy]);
        assert_eq!(chain.next_slot, 1);
        assert!(chain.matches_snapshot(&[vec![0]], 0));

        let moved = chain
            .propose(LiveMixerCandidate {
                processors: vec![entry("literal", true), gain],
            })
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
                0 => changed.processors[1].key = "replacement".into(),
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
    fn reorder_reuses_survivors_and_rejected_chain_does_not_claim_cold_slots() {
        let a = entry("a", true);
        let b = entry("b", false);
        let c = entry("c", true);
        let initial = LiveMixerCandidate {
            processors: vec![a.clone(), b, c.clone()],
        };
        let mut chain = EffectChain::startup(&initial);
        assert!(chain.matches_snapshot(&[vec![], vec![0, 2]], 1));

        let desired = LiveMixerCandidate {
            processors: vec![c, entry("b", true), entry("a", false), entry("d", true)],
        };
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
        let duplicate = LiveMixerCandidate {
            processors: vec![a.clone(), a],
        };
        assert!(matches!(
            chain.propose(duplicate),
            Err(DeliveryError::InvalidInput(_))
        ));
        chain.reserve(&retry);
        chain.adopt(retry);
        assert!(chain.matches_snapshot(&[vec![], vec![2, 5, wire::BYPASS, 6]], 1));
    }
}
