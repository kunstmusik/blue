//! One revision owner for the ordinary engine worker. Native owns preparation,
//! atomic control-block adoption, fading and processor retirement.
pub(super) mod routing;
mod wire;

use super::{EngineError, Peer, Request, TICK};
use crate::engine::{DeliveryError, EngineState, MixerApplied};
use blue_data::project::{LiveMixerCandidate, LiveMixerGain};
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
}

impl Startup {
    pub(in crate::engine) fn new(
        document: &str,
        revision: u32,
        site_count: usize,
        post_site: usize,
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
        })
    }
}

pub(super) struct Session {
    startup: Startup,
    generation: u64,
    audible: u64,
    request: u64,
    quantum: u32,
    last_frame: u64,
    effect: EffectSlot,
}

#[derive(Clone)]
struct Owner {
    key: String,
    gains: [f64; 2],
    slot: u16,
    enabled: bool,
}

impl Owner {
    fn token(&self) -> u16 {
        self.slot | if self.enabled { 0 } else { wire::BYPASS }
    }

    fn matches(&self, gain: &LiveMixerGain) -> bool {
        self.key == gain.key && self.gains == gain.gains
    }
}

#[derive(Default)]
struct EffectSlot {
    active: Option<Owner>,
    next_slot: u16,
}

struct EffectProposal {
    next: Option<Owner>,
    definition: Option<(String, String)>,
}

impl EffectProposal {
    fn token(&self) -> Option<u16> {
        self.next.as_ref().map(Owner::token)
    }

    fn cold(&self) -> Option<wire::Cold<'_>> {
        let (opcode, source) = self.definition.as_ref()?;
        Some(wire::Cold {
            opcode,
            source,
            slot: self.next.as_ref()?.slot,
        })
    }
}

impl EffectSlot {
    fn token(&self) -> Option<u16> {
        self.active.as_ref().map(Owner::token)
    }

    fn propose(&self, candidate: LiveMixerCandidate) -> Result<EffectProposal, DeliveryError> {
        let mut definition = None;
        let next = match candidate {
            LiveMixerCandidate::Empty => None,
            LiveMixerCandidate::Effect(gain) => match &self.active {
                Some(current) if current.matches(&gain) => Some(Owner {
                    enabled: gain.enabled,
                    ..current.clone()
                }),
                _ if !gain.enabled => None,
                _ => {
                    if gain.key.is_empty() || gain.gains.iter().any(|value| !value.is_finite()) {
                        return Err(DeliveryError::InvalidInput(
                            "Invalid live mixer gain".into(),
                        ));
                    }
                    if self.next_slot >= wire::MAX_SLOTS {
                        return Err(DeliveryError::Rejected(
                            "This performance exhausted its live effect owners. Replay to continue.".into(),
                        ));
                    }
                    definition = Some(gain.cold_definition());
                    Some(Owner {
                        key: gain.key,
                        gains: gain.gains,
                        slot: self.next_slot,
                        enabled: true,
                    })
                }
            },
        };
        Ok(EffectProposal { next, definition })
    }

    fn reserve(&mut self, proposal: &EffectProposal) {
        // Native reuses retired physical racks. A new logical owner stays
        // unique even if this request fails or is cancelled during preparation.
        self.next_slot += u16::from(proposal.definition.is_some());
    }

    fn adopt(&mut self, proposal: EffectProposal) {
        self.active = proposal.next;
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
        loop {
            let status = wire::status(self.send(Request::MixerStatus, &[], deadline)?)?;
            if status.generation == 0 || status.audible != 0 {
                return Err(inconsistent());
            }
            if let (true, Some(snapshot)) = (status.ready, status.snapshot) {
                if !status.cold
                    || !snapshot.document.is_empty()
                    || snapshot.chains.len() != startup.site_count
                    || snapshot.chains.iter().any(|chain| !chain.is_empty())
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
                    last_frame: 0,
                    effect: EffectSlot::default(),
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
        let proposal = self.effect.propose(candidate)?;
        if proposal.token() == self.effect.token() {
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
            proposal.token(),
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
                if frame < self.last_frame || frame % u64::from(self.quantum) != 0 {
                    return Err(DeliveryError::Unresolved(inconsistent()));
                }
                self.effect.adopt(proposal);
                self.audible = reply.audible;
                self.last_frame = frame;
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
